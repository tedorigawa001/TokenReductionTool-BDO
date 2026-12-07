//! Code audit, low findings: policy the host applies from outside the user's
//! settings files. A deny there does not match the rewritten `bdo …`, so when
//! bdo cannot apply that policy itself it must not rewrite.
#![cfg(unix)]

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

struct Fixture {
    _temp: tempfile::TempDir,
    root: PathBuf,
    project: PathBuf,
    home: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let (project, home) = (root.join("project"), root.join("home"));
        fs::create_dir_all(project.join(".git")).unwrap();
        fs::create_dir_all(home.join(".claude")).unwrap();
        Self {
            _temp: temp,
            root,
            project,
            home,
        }
    }

    fn write(&self, path: &Path, body: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }

    fn hook(&self, host: &str, tool: &str, command: &str, env: &[(&str, &Path)]) -> Value {
        let mut child = Command::new(env!("CARGO_BIN_EXE_bdo"))
            .args(["hook", host])
            .current_dir(&self.project)
            .env_clear()
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .env("HOME", &self.home)
            .env("BDO_DB_PATH", self.home.join("history.db"))
            .env("BDO_TELEMETRY_DISABLED", "1")
            .env("CLAUDE_PROJECT_DIR", &self.project)
            // Keep the machine's own system settings out of the test.
            .env(
                "GEMINI_CLI_SYSTEM_SETTINGS_PATH",
                self.root.join("system/settings.json"),
            )
            .envs(env.iter().map(|(k, v)| (*k, *v)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let payload = json!({
            "tool_name": tool,
            "tool_input": { "command": command },
            "cwd": self.project,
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

    fn gemini(&self, command: &str) -> Value {
        self.hook("gemini", "run_shell_command", command, &[])
    }

    fn allow_git_for_gemini(&self) {
        self.write(
            &self.home.join(".gemini/settings.json"),
            r#"{"tools":{"allowed":["run_shell_command(git)"]}}"#,
        );
    }
}

fn rewritten(answer: &Value) -> bool {
    answer
        .pointer("/hookSpecificOutput/tool_input/command")
        .is_some()
}

#[test]
fn gemini_system_settings_deny_and_stop_the_rewrite() {
    let f = Fixture::new();
    f.allow_git_for_gemini();
    assert!(rewritten(&f.gemini("git push")), "baseline");

    f.write(
        &f.root.join("system/settings.json"),
        r#"{"tools":{"exclude":["run_shell_command(git push)"]}}"#,
    );
    let answer = f.gemini("git push");
    assert_eq!(
        answer.pointer("/decision"),
        Some(&json!("deny")),
        "{answer}"
    );
    // Allows are not merged with system settings bdo cannot rank.
    assert_eq!(f.gemini("git status"), json!({}));
}

#[test]
fn gemini_system_defaults_stop_the_rewrite() {
    let f = Fixture::new();
    f.allow_git_for_gemini();
    assert!(rewritten(&f.gemini("git status")));
    f.write(&f.root.join("system/system-defaults.json"), "{}");
    assert_eq!(f.gemini("git status"), json!({}));
    let custom = f.root.join("custom/defaults.json");
    let run = || {
        f.hook(
            "gemini",
            "run_shell_command",
            "git status",
            &[("GEMINI_CLI_SYSTEM_DEFAULTS_PATH", &custom)],
        )
    };
    assert!(rewritten(&run()));
    f.write(&custom, "{}");
    assert_eq!(run(), json!({}));
}

#[test]
fn gemini_policy_files_stop_the_rewrite() {
    let f = Fixture::new();
    f.allow_git_for_gemini();
    let policies = f.home.join(".gemini/policies");
    fs::create_dir_all(&policies).unwrap();
    // An empty directory holds no rules.
    assert!(rewritten(&f.gemini("git push")));

    f.write(
        &policies.join("rules.toml"),
        "[[rule]]\ntoolName = \"run_shell_command\"\ncommandPrefix = \"git push\"\ndecision = \"deny\"\n",
    );
    assert_eq!(f.gemini("git push"), json!({}));

    // A policies directory beside overridden system settings counts too.
    fs::remove_file(policies.join("rules.toml")).unwrap();
    f.write(&f.root.join("system/policies/admin.toml"), "");
    assert_eq!(f.gemini("git push"), json!({}));
}

#[test]
fn gemini_settings_naming_policy_paths_stop_the_rewrite() {
    let f = Fixture::new();
    f.write(
        &f.home.join(".gemini/settings.json"),
        r#"{"tools":{"allowed":["run_shell_command(git)"]},"policyPaths":["/opt/policies"]}"#,
    );
    assert_eq!(f.gemini("git status"), json!({}));
}

#[test]
fn claude_config_override_covers_user_rules_and_server_cache() {
    let f = Fixture::new();
    let config = f.root.join("custom");
    f.write(
        &config.join("settings.json"),
        r#"{"permissions":{"allow":["Bash(git status)"]}}"#,
    );
    f.write(
        &config.join("settings.local.json"),
        r#"{"permissions":{"ask":["Bash(git log)"]}}"#,
    );
    f.write(&f.home.join(".claude/remote-settings.json"), "{}");
    let run = |cmd| f.hook("claude", "Bash", cmd, &[("CLAUDE_CONFIG_DIR", &config)]);
    for (cmd, decision) in [("git status", "allow"), ("git log", "ask")] {
        assert_eq!(
            run(cmd).pointer("/hookSpecificOutput/permissionDecision"),
            Some(&json!(decision))
        );
    }
    f.write(&config.join("remote-settings.json"), "{}");
    for cmd in ["git status", "git log"] {
        assert!(run(cmd)
            .pointer("/hookSpecificOutput/updatedInput")
            .is_none());
    }
}

#[test]
fn claude_server_managed_settings_stop_the_rewrite() {
    let f = Fixture::new();
    f.write(
        &f.home.join(".claude/settings.json"),
        r#"{"permissions":{"allow":["Bash(git:*)"],"ask":["Bash(git push:*)"],"deny":["Bash(git status --ignored)"]}}"#,
    );
    let claude = |command| f.hook("claude", "Bash", command, &[]);
    let decision = |answer: &Value| {
        answer
            .pointer("/hookSpecificOutput/permissionDecision")
            .cloned()
    };
    assert_eq!(decision(&claude("git status")), Some(json!("allow")));
    assert_eq!(decision(&claude("git push")), Some(json!("ask")));
    let expansion = r#"git status "$X""#;
    assert_eq!(decision(&claude(expansion)), Some(json!("ask")));

    f.write(&f.home.join(".claude/remote-settings.json"), "{}");
    for command in ["git status", "git push", expansion] {
        let answer = claude(command);
        assert!(
            !answer.to_string().contains("bdo git"),
            "{command}: {answer}"
        );
    }
}
