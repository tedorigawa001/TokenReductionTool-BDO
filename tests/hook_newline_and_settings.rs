//! Code audit, low findings for the hook:
//! - a newline ends a shell command, so `head`/`tail` with a newline among
//!   their words must not be rewritten to `bdo read`;
//! - a settings file that exists but cannot be read may hold rules bdo cannot
//!   see, so no allow rule counts then and the hook defers to the host.
#![cfg(unix)]

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

struct Fixture {
    _temp: tempfile::TempDir,
    project: PathBuf,
    home: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let (project, home) = (root.join("project"), root.join("home"));
        fs::create_dir_all(project.join(".claude")).unwrap();
        fs::create_dir_all(home.join(".claude")).unwrap();
        Self {
            _temp: temp,
            project,
            home,
        }
    }

    fn write(&self, path: &Path, body: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }

    fn hook(&self, host: &str, tool: &str, command: &str) -> Value {
        self.hook_at(&self.project, &self.home, host, tool, command)
    }

    fn hook_at(&self, cwd: &Path, home: &Path, host: &str, tool: &str, command: &str) -> Value {
        let mut child = Command::new(env!("CARGO_BIN_EXE_bdo"))
            .args(["hook", host])
            .current_dir(cwd)
            .env_clear()
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .env("HOME", home)
            .env("BDO_DB_PATH", self.home.join("history.db"))
            .env("BDO_TELEMETRY_DISABLED", "1")
            .env("CLAUDE_PROJECT_DIR", &self.project)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let payload = json!({
            "tool_name": tool,
            "tool_input": { "command": command },
            "cwd": cwd,
        });
        child
            .stdin
            .take()
            .unwrap()
            .write_all(payload.to_string().as_bytes())
            .unwrap();
        let start = Instant::now();
        while child.try_wait().unwrap().is_none() {
            if start.elapsed() > Duration::from_secs(15) {
                let _ = child.kill();
                panic!("bdo hook hung");
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success(), "{output:?}");
        let stdout = String::from_utf8_lossy(&output.stdout);
        if stdout.trim().is_empty() {
            Value::Null
        } else {
            serde_json::from_str(stdout.trim()).expect("hook must return valid JSON")
        }
    }

    fn claude(&self, command: &str) -> Value {
        self.hook("claude", "Bash", command)
    }

    fn allow_everything(&self) {
        self.write(
            &self.project.join(".claude/settings.json"),
            r#"{"permissions":{"allow":["Bash(*)"]}}"#,
        );
    }
}

fn allowed(answer: &Value) -> bool {
    answer.pointer("/hookSpecificOutput/permissionDecision") == Some(&json!("allow"))
}

#[test]
fn head_and_tail_across_a_newline_are_not_rewritten() {
    let fixture = Fixture::new();
    fixture.allow_everything();
    for command in [
        "tail -n\n5 x",
        "head -5\nx",
        "head --lines=5\nx",
        "tail -n 5\nx",
        "tail\n-5 x",
    ] {
        let answer = fixture.claude(command);
        assert!(
            !answer.to_string().contains("bdo read"),
            "{command:?}: {answer}"
        );
    }
    // On one line the rewrite still happens.
    let answer = fixture.claude("tail -n 5 x");
    assert!(answer.to_string().contains("bdo read x"), "{answer}");
}

#[test]
fn an_unreadable_claude_settings_file_means_no_allow() {
    // Link errors must not look like an absent settings file.
    type Setup = fn(&Fixture);
    let cases: [(&str, Setup); 5] = [
        ("broken link", |f| {
            std::os::unix::fs::symlink("missing", f.home.join(".claude/settings.json")).unwrap();
        }),
        ("metadata error", |f| {
            let path = f.project.join(".claude/settings.local.json");
            std::os::unix::fs::symlink("settings.local.json", path).unwrap();
        }),
        ("malformed", |f| {
            f.write(&f.home.join(".claude/settings.json"), "{ not json");
        }),
        ("fifo", |f| {
            let path = f.project.join(".claude/settings.local.json");
            let ok = Command::new("mkfifo").arg(&path).status().unwrap();
            assert!(ok.success());
        }),
        ("oversized", |f| {
            let body = format!(
                r#"{{"permissions":{{"deny":["Bash(git status)"]}},"pad":"{}"}}"#,
                "x".repeat(2 * 1024 * 1024)
            );
            f.write(&f.home.join(".claude/settings.json"), &body);
        }),
    ];
    for (name, setup) in cases {
        let fixture = Fixture::new();
        fixture.allow_everything();
        assert!(allowed(&fixture.claude("git status")), "{name}: baseline");
        setup(&fixture);
        let answer = fixture.claude("git status");
        assert!(!allowed(&answer), "{name}: {answer}");
    }
}

#[test]
fn claude_follows_valid_settings_directory_links_but_not_broken_ones() {
    let f = Fixture::new();
    f.allow_everything();
    let dir = f.home.join(".claude");
    fs::remove_dir(&dir).unwrap();
    std::os::unix::fs::symlink("config", &dir).unwrap();
    let target = f.home.join("config");
    fs::create_dir(&target).unwrap();
    assert!(allowed(&f.claude("git status")));
    fs::remove_dir(target).unwrap();
    assert!(!allowed(&f.claude("git status")));
}

#[test]
fn gemini_global_error_disables_project_allow() {
    let f = Fixture::new();
    f.write(
        &f.project.join(".gemini/settings.json"),
        r#"{"tools":{"allowed":["run_shell_command(git)"]}}"#,
    );
    let run = || f.hook("gemini", "run_shell_command", "git status");
    assert!(run()
        .pointer("/hookSpecificOutput/tool_input/command")
        .is_some());
    f.write(&f.home.join(".gemini/settings.json"), "{ broken");
    assert_eq!(run(), json!({}));
}

#[test]
fn gemini_only_workspace_honors_project_settings() {
    let f = Fixture::new();
    fs::remove_dir(f.project.join(".claude")).unwrap();
    f.write(
        &f.home.join(".gemini/settings.json"),
        r#"{"tools":{"allowed":["run_shell_command(git)"]}}"#,
    );
    let run = || f.hook("gemini", "run_shell_command", "git status");
    assert!(run()
        .pointer("/hookSpecificOutput/tool_input/command")
        .is_some());
    let project = f.project.join(".gemini/settings.json");
    f.write(&project, "{ broken");
    assert_eq!(run(), json!({}));
    fs::remove_file(&project).unwrap();
    std::os::unix::fs::symlink("settings.json", &project).unwrap();
    assert_eq!(run(), json!({}));
}

#[test]
fn an_unreadable_gemini_project_file_means_no_allow() {
    let fixture = Fixture::new();
    fixture.write(
        &fixture.home.join(".gemini/settings.json"),
        r#"{"tools":{"allowed":["run_shell_command(git)"]}}"#,
    );
    let answer = fixture.hook("gemini", "run_shell_command", "git status");
    assert_ne!(
        answer,
        json!({}),
        "baseline: an allowed command is rewritten"
    );

    fixture.write(&fixture.project.join(".gemini/settings.json"), "{ not json");
    let answer = fixture.hook("gemini", "run_shell_command", "git status");
    assert_eq!(answer, json!({}), "{answer}");
}

/// Gemini reads the user's file as global settings, not as a project's,
/// also when HOME names the home directory through a link.
#[test]
fn gemini_stops_at_a_linked_home() {
    let f = Fixture::new();
    f.write(
        &f.home.join(".gemini/settings.json"),
        r#"{"tools":{"allowed":["run_shell_command(git)"]}}"#,
    );
    let work = f.home.join("work");
    fs::create_dir_all(&work).unwrap();
    let link = f.home.parent().unwrap().join("home-link");
    std::os::unix::fs::symlink(&f.home, &link).unwrap();
    for home in [&f.home, &link] {
        let answer = f.hook_at(&work, home, "gemini", "run_shell_command", "git status");
        assert!(
            answer
                .pointer("/hookSpecificOutput/tool_input/command")
                .is_some(),
            "HOME={}: {answer}",
            home.display()
        );
    }
}
