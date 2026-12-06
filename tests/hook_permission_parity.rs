//! The hook must never hand back a weaker decision than the host would reach
//! on the original command by its own rules.
//!
//! - An `ask` rule still asks after the rewrite; the host would otherwise
//!   match its rules against `bdo …` and could run it without a prompt.
//! - A bare `Bash` rule covers every command.
//! - `Bash(git push)` allows exactly `git push`, not `git push origin main`.
//! - Project settings come from the session's project directory
//!   (`CLAUDE_PROJECT_DIR`), not from the nearest `.claude/` below it.
//! - Gemini has no `ask` value, so a command under `confirmationRequired` is
//!   left as written for Gemini to confirm.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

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
        fs::create_dir(&project).unwrap();
        fs::create_dir(&home).unwrap();
        Self {
            _temp: temp,
            project,
            home,
        }
    }

    fn settings(&self, dir: &Path, permissions: Value) {
        fs::create_dir_all(dir.join(".claude")).unwrap();
        let settings = json!({ "permissions": permissions });
        fs::write(dir.join(".claude/settings.json"), settings.to_string()).unwrap();
    }

    fn run(&self, args: &[&str], cwd: &Path, project_dir: Option<&Path>, stdin: Value) -> Value {
        let mut command = Command::new(env!("CARGO_BIN_EXE_bdo"));
        command
            .args(args)
            .current_dir(cwd)
            .env_clear()
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .env("HOME", &self.home)
            .env("USERPROFILE", &self.home)
            .env("BDO_DB_PATH", self.home.join("history.db"))
            .env("BDO_TELEMETRY_DISABLED", "1")
            .envs(std::env::var("LLVM_PROFILE_FILE").map(|p| ("LLVM_PROFILE_FILE", p)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(dir) = project_dir {
            command.env("CLAUDE_PROJECT_DIR", dir);
        }
        let mut child = command.spawn().unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(stdin.to_string().as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success(), "{output:?}");
        let stdout = String::from_utf8_lossy(&output.stdout);
        if stdout.trim().is_empty() {
            Value::Null
        } else {
            serde_json::from_str(stdout.trim()).expect("hook must return valid JSON")
        }
    }

    fn claude(&self, command: &str, cwd: &Path, project_dir: Option<&Path>) -> Value {
        let payload = json!({
            "tool_name": "Bash",
            "tool_input": { "command": command },
            "cwd": cwd,
        });
        self.run(&["hook", "claude"], cwd, project_dir, payload)
    }
}

fn decision(answer: &Value) -> Option<&str> {
    answer
        .pointer("/hookSpecificOutput/permissionDecision")
        .and_then(Value::as_str)
}

fn rewritten(answer: &Value) -> Option<&str> {
    answer
        .pointer("/hookSpecificOutput/updatedInput/command")
        .and_then(Value::as_str)
}

#[test]
fn an_ask_rule_still_asks_after_the_rewrite() {
    let fixture = Fixture::new();
    fixture.settings(
        &fixture.project,
        json!({ "allow": ["Bash(*)"], "ask": ["Bash(git commit:*)"] }),
    );
    let answer = fixture.claude("git commit -m x", &fixture.project, None);
    assert_eq!(rewritten(&answer), Some("bdo git commit -m x"), "{answer}");
    assert_eq!(decision(&answer), Some("ask"), "{answer}");
    // Commands outside the ask rule keep their allow.
    let answer = fixture.claude("git status", &fixture.project, None);
    assert_eq!(decision(&answer), Some("allow"), "{answer}");
}

#[test]
fn claude_leaves_a_command_without_a_matching_rule_unchanged() {
    let fixture = Fixture::new();
    fixture.settings(&fixture.project, json!({ "allow": ["Bash(git status)"] }));
    let answer = fixture.claude("git status --short", &fixture.project, None);
    assert_eq!(answer, Value::Null, "{answer}");
}

#[test]
fn a_bare_bash_rule_covers_every_command() {
    for (key, expected) in [("ask", Some("ask")), ("deny", None)] {
        let fixture = Fixture::new();
        fixture.settings(
            &fixture.project,
            json!({ "allow": ["Bash(git status:*)"], key: ["Bash"] }),
        );
        let answer = fixture.claude("git status", &fixture.project, None);
        assert_ne!(decision(&answer), Some("allow"), "{key}: {answer}");
        if rewritten(&answer).is_some() {
            assert_eq!(decision(&answer), expected, "{key}: {answer}");
        }
    }

    let fixture = Fixture::new();
    fixture.settings(&fixture.project, json!({ "allow": ["Bash"] }));
    let answer = fixture.claude("git status", &fixture.project, None);
    assert_eq!(decision(&answer), Some("allow"), "{answer}");
}

#[test]
fn an_allow_rule_without_a_wildcard_allows_only_that_command() {
    let fixture = Fixture::new();
    fixture.settings(&fixture.project, json!({ "allow": ["Bash(git push)"] }));
    let answer = fixture.claude("git push", &fixture.project, None);
    assert_eq!(decision(&answer), Some("allow"), "{answer}");
    for command in ["git push origin main", "git push --force-with-lease"] {
        let answer = fixture.claude(command, &fixture.project, None);
        assert_ne!(decision(&answer), Some("allow"), "{command}: {answer}");
    }
}

#[test]
fn a_deny_or_ask_rule_without_a_wildcard_still_covers_longer_commands() {
    let fixture = Fixture::new();
    fixture.settings(
        &fixture.project,
        json!({ "allow": ["Bash(*)"], "ask": ["Bash(git push)"] }),
    );
    let answer = fixture.claude("git push origin main", &fixture.project, None);
    assert_ne!(decision(&answer), Some("allow"), "{answer}");
}

#[test]
fn settings_come_from_the_project_directory_not_a_nested_claude_directory() {
    let fixture = Fixture::new();
    fixture.settings(&fixture.project, json!({ "ask": ["Bash(git push:*)"] }));
    let sub = fixture.project.join("vendor/pkg");
    fixture.settings(&sub, json!({ "allow": ["Bash(git push:*)"] }));
    let answer = fixture.claude("git push origin main", &sub, Some(&fixture.project));
    assert_ne!(decision(&answer), Some("allow"), "{answer}");

    // The project directory's own allow rules still apply from a subdirectory.
    let fixture = Fixture::new();
    fixture.settings(&fixture.project, json!({ "allow": ["Bash(git status:*)"] }));
    let sub = fixture.project.join("src");
    fs::create_dir(&sub).unwrap();
    let answer = fixture.claude("git status", &sub, Some(&fixture.project));
    assert_eq!(decision(&answer), Some("allow"), "{answer}");
}

// Gemini's settings live in the home directory, which `dirs` takes from the OS
// on Windows rather than from HOME or USERPROFILE, so the fixture's home is
// not seen there (as in tests/hook_agents.rs).
#[cfg(unix)]
#[test]
fn gemini_leaves_commands_that_need_confirmation_as_written() {
    let fixture = Fixture::new();
    fs::create_dir(fixture.home.join(".gemini")).unwrap();
    let settings = json!({ "tools": {
        "allowed": ["run_shell_command(git)"],
        "confirmationRequired": ["run_shell_command(git commit)"],
    }});
    fs::write(
        fixture.home.join(".gemini/settings.json"),
        settings.to_string(),
    )
    .unwrap();
    let payload = |command: &str| {
        json!({
            "tool_name": "run_shell_command",
            "tool_input": { "command": command },
            "cwd": fixture.project,
        })
    };
    let answer = fixture.run(
        &["hook", "gemini"],
        &fixture.project,
        None,
        payload("git commit -m x"),
    );
    assert_eq!(answer, json!({}), "{answer}");

    let answer = fixture.run(
        &["hook", "gemini"],
        &fixture.project,
        None,
        payload("git status"),
    );
    assert_ne!(answer, json!({}), "an allowed command is still rewritten");
}

#[test]
fn a_prefix_before_the_command_does_not_hide_it_from_deny_or_ask_rules() {
    // `FOO=1 git push`, `env git push` and `sudo git push` run `git push`;
    // the hook rewrites them, so it must judge them as `git push`.
    for prefix in ["FOO=1 ", "GIT_TRACE=0 ", "env ", "sudo ", "env FOO=1 "] {
        let fixture = Fixture::new();
        fixture.settings(
            &fixture.project,
            json!({ "allow": ["Bash(*)"], "deny": ["Bash(git push --force:*)"] }),
        );
        let command = format!("{prefix}git push --force");
        let answer = fixture.claude(&command, &fixture.project, None);
        assert_ne!(decision(&answer), Some("allow"), "{command}: {answer}");

        let fixture = Fixture::new();
        fixture.settings(
            &fixture.project,
            json!({ "allow": ["Bash(*)"], "ask": ["Bash(git push:*)"] }),
        );
        let command = format!("{prefix}git push");
        let answer = fixture.claude(&command, &fixture.project, None);
        assert_ne!(decision(&answer), Some("allow"), "{command}: {answer}");
    }
}

#[test]
fn shell_builtins_and_git_options_do_not_hide_a_command_from_deny_or_ask_rules() {
    // The rewriter also looks past `command`, `exec`, `builtin`, `noglob`,
    // `nocorrect` and git's global options, so the rules must too.
    let commands = [
        "command git push --force",
        "exec git push --force",
        "builtin git push --force",
        "noglob git push --force",
        "nocorrect git push --force",
        "FOO=1 command git push --force",
        "sudo exec git push --force",
        "git -C . push --force",
        "git --no-pager push --force",
        "git -c core.pager=cat push --force",
    ];
    for command in commands {
        let fixture = Fixture::new();
        fixture.settings(
            &fixture.project,
            json!({ "allow": ["Bash(*)"], "deny": ["Bash(git push --force:*)"] }),
        );
        let answer = fixture.claude(command, &fixture.project, None);
        assert_ne!(decision(&answer), Some("allow"), "{command}: {answer}");

        let fixture = Fixture::new();
        fixture.settings(
            &fixture.project,
            json!({ "allow": ["Bash(*)"], "ask": ["Bash(git push:*)"] }),
        );
        let answer = fixture.claude(command, &fixture.project, None);
        assert_ne!(decision(&answer), Some("allow"), "{command}: {answer}");
    }
}

// `dirs::config_dir()` ignores HOME on Windows.
#[cfg(unix)]
#[test]
fn a_configured_transparent_prefix_does_not_hide_a_command_from_deny_rules() {
    let fixture = Fixture::new();
    fixture.settings(
        &fixture.project,
        json!({ "allow": ["Bash(*)"], "deny": ["Bash(git push --force:*)"] }),
    );
    let config = if cfg!(target_os = "macos") {
        fixture
            .home
            .join("Library/Application Support/bdo/config.toml")
    } else {
        fixture.home.join(".config/bdo/config.toml")
    };
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    fs::write(
        &config,
        "[hooks]\ntransparent_prefixes = [\"direnv exec .\"]\n",
    )
    .unwrap();

    let answer = fixture.claude("direnv exec . git status", &fixture.project, None);
    assert_eq!(
        rewritten(&answer),
        Some("direnv exec . bdo git status"),
        "the prefix must be in effect: {answer}"
    );
    let answer = fixture.claude("direnv exec . git push --force", &fixture.project, None);
    assert_ne!(decision(&answer), Some("allow"), "{answer}");
}

/// Grok Build runs the Claude Code and Cursor hooks it finds in
/// `~/.claude/settings.json` and `~/.cursor/hooks.json`, then matches its own
/// permission rules (`~/.grok/config.toml`, `--deny`) against the rewritten
/// `bdo …`, which they no longer cover. The hook cannot see all of them, so
/// under Grok it leaves the command as written.
#[test]
fn grok_build_gets_no_rewrite_from_the_claude_or_cursor_hook() {
    let fixture = Fixture::new();
    fixture.settings(&fixture.project, json!({ "allow": ["Bash(*)"] }));
    let payload = json!({
        "hookEventName": "pre_tool_use",
        "hook_event_name": "PreToolUse",
        "toolName": "run_terminal_command",
        "tool_name": "run_terminal_command",
        "toolInput": { "command": "git status" },
        "tool_input": { "command": "git status" },
        "cwd": fixture.project,
    });
    // The same rules rewrite the command for Claude Code.
    let claude = fixture.claude("git status", &fixture.project, None);
    assert_eq!(rewritten(&claude), Some("bdo git status"), "{claude}");

    let answer = fixture.run(&["hook", "claude"], &fixture.project, None, payload.clone());
    assert_eq!(answer, Value::Null, "{answer}");
    let answer = fixture.run(&["hook", "cursor"], &fixture.project, None, payload);
    assert_eq!(answer, json!({}), "{answer}");
}

/// Under `Bash(*)`, one rewritable segment used to make the hook allow the
/// whole compound command, while the deny check could not see a denied
/// segment behind a shell keyword, a wrapper or a path. The hook then
/// answered `allow` for a command that ran `git push --force` or `rm`.
#[test]
fn a_denied_segment_behind_a_keyword_or_wrapper_is_never_allowed() {
    let fixture = Fixture::new();
    fixture.settings(
        &fixture.project,
        json!({
            "allow": ["Bash(*)"],
            "deny": ["Bash(git push --force:*)", "Bash(rm:*)"]
        }),
    );
    for denied in [
        "time git push --force",
        "time -p git push --force",
        "! git push --force",
        "if true; then git push --force; fi",
        "while true; do git push --force; done",
        "{ git push --force; }",
        "(git push --force)",
        "timeout 5 git push --force",
        "timeout -s KILL 5 git push --force",
        "nohup git push --force",
        "nice git push --force",
        "nice -n 5 git push --force",
        "xargs git push --force </dev/null",
        "env -i git push --force",
        "sudo -u root git push --force",
        "command -p git push --force",
        "exec -a x git push --force",
        "eval git push --force",
        "sh -c \"git push --force\"",
        "bash -c 'git push --force'",
        "/usr/bin/git push --force",
        "find . -exec rm {} +",
        "bdo proxy rm -rf x",
        "bdo run rm -rf x",
        "bdo git push --force",
        "git -C. push --force",
        "git -P push --force",
        "git --paginate push --force",
        "git --exec-path=. push --force",
        "git --namespace x push --force",
        "git -c alias.p=push p --force",
        "git --unknown-option push --force",
    ] {
        let command = format!("git status; {denied}");
        let answer = fixture.claude(&command, &fixture.project, None);
        assert_ne!(decision(&answer), Some("allow"), "{command}: {answer}");
    }
}

/// When the deny rule only matches once bdo looks past a wrapper the host
/// does not see through (`bdo proxy`, `time`), staying silent lets the host
/// run it under `Bash(*)`. The hook says `deny` itself.
#[test]
fn a_deny_the_host_cannot_see_is_sent_as_deny() {
    let fixture = Fixture::new();
    fixture.settings(
        &fixture.project,
        json!({ "allow": ["Bash(*)"], "deny": ["Bash(git push --force:*)"] }),
    );
    for command in [
        "bdo proxy git push --force",
        "timeout 5 git push --force",
        "git status; nice git push --force",
    ] {
        let answer = fixture.claude(command, &fixture.project, None);
        assert_eq!(decision(&answer), Some("deny"), "{command}: {answer}");
    }
    // As written, the host matches the rule itself; the hook stays out of it.
    let answer = fixture.claude("git push --force", &fixture.project, None);
    assert_eq!(answer, Value::Null, "{answer}");
}

/// The plain forms still get the rewrite: seeing through `time` must not
/// cost the ordinary case.
#[test]
fn plain_and_see_through_forms_are_still_rewritten_when_nothing_is_denied() {
    let fixture = Fixture::new();
    fixture.settings(
        &fixture.project,
        json!({ "allow": ["Bash(*)"], "deny": ["Bash(git push --force:*)"] }),
    );
    let answer = fixture.claude("git status && cargo test", &fixture.project, None);
    assert_eq!(decision(&answer), Some("allow"), "{answer}");
    let answer = fixture.claude("git -C sub status", &fixture.project, None);
    assert_eq!(decision(&answer), Some("allow"), "{answer}");
}

#[test]
fn an_opaque_command_gets_confirmation_without_rewriting() {
    let fixture = Fixture::new();
    fixture.settings(
        &fixture.project,
        json!({ "allow": ["Bash(*)"], "deny": ["Bash(git tag:*)"] }),
    );
    let command = "env -i git status";
    let answer = fixture.claude(command, &fixture.project, None);
    assert_eq!(decision(&answer), Some("ask"), "{answer}");
    assert_eq!(rewritten(&answer), None, "{answer}");

    fixture.settings(&fixture.project, json!({ "allow": ["Bash(*)"] }));
    let answer = fixture.claude(command, &fixture.project, None);
    assert_eq!(decision(&answer), Some("ask"), "{answer}");
    assert_eq!(rewritten(&answer), None, "{answer}");
}

// The Cursor and Gemini settings live in the home directory, which `dirs`
// takes from the OS on Windows rather than from HOME or USERPROFILE.
#[cfg(unix)]
#[test]
fn an_opaque_command_gets_a_safe_host_specific_response() {
    let fixture = Fixture::new();
    fs::create_dir(fixture.home.join(".cursor")).unwrap();
    fs::write(
        fixture.home.join(".cursor/cli-config.json"),
        json!({ "permissions": { "allow": ["Shell(*)"] } }).to_string(),
    )
    .unwrap();
    fs::create_dir(fixture.home.join(".gemini")).unwrap();
    fs::write(
        fixture.home.join(".gemini/settings.json"),
        json!({ "tools": { "confirmationRequired": ["run_shell_command(git tag)"] } }).to_string(),
    )
    .unwrap();

    let command = "env -i git status";
    for (host, tool, field, expected) in [
        ("cursor", "Shell", "permission", "deny"),
        ("gemini", "run_shell_command", "decision", "deny"),
    ] {
        let answer = fixture.run(
            &["hook", host],
            &fixture.project,
            None,
            json!({ "tool_name": tool, "tool_input": { "command": command } }),
        );
        assert_eq!(answer[field], expected, "{host}: {answer}");
        assert!(answer.get("updated_input").is_none(), "{host}: {answer}");
        assert!(
            answer.get("hookSpecificOutput").is_none(),
            "{host}: {answer}"
        );
    }
}

#[test]
fn a_git_option_value_with_spaces_keeps_the_original_permission_boundary() {
    let fixture = Fixture::new();
    fixture.settings(
        &fixture.project,
        json!({ "allow": ["Bash(*)"], "deny": ["Bash(git status:*)"] }),
    );
    let answer = fixture.claude(r#"git -C "work tree" status"#, &fixture.project, None);
    assert_eq!(decision(&answer), Some("deny"), "{answer}");
    assert_eq!(rewritten(&answer), None, "{answer}");
}

/// Running a script file or a wrapper with nothing after it hides no command:
/// `bash build.sh` is `./build.sh`, and a bare `env` prints the environment.
/// Only a command given as a string (`sh -c`, `eval`) or behind options bdo
/// does not take apart counts as opaque, so ordinary commands are neither
/// asked about nor blocked.
#[test]
fn scripts_and_bare_wrappers_are_not_opaque() {
    let fixture = Fixture::new();
    fixture.settings(&fixture.project, json!({ "allow": ["Bash(*)"] }));
    fs::create_dir(fixture.home.join(".gemini")).unwrap();
    fs::write(
        fixture.home.join(".gemini/settings.json"),
        json!({ "tools": { "confirmationRequired": ["run_shell_command(git tag)"] } }).to_string(),
    )
    .unwrap();
    for command in [
        "env",
        "time",
        "bash build.sh",
        "sh ./configure",
        "zsh -l script.zsh",
        "source .venv/bin/activate && pytest",
        ". ./env.sh && git status",
    ] {
        let answer = fixture.claude(command, &fixture.project, None);
        assert_ne!(decision(&answer), Some("ask"), "claude {command}: {answer}");
        let answer = fixture.run(
            &["hook", "gemini"],
            &fixture.project,
            None,
            json!({ "tool_name": "run_shell_command", "tool_input": { "command": command } }),
        );
        assert_ne!(answer["decision"], "deny", "gemini {command}: {answer}");
    }
    for command in [
        "bash -c 'git push --force'",
        "sh -lc 'git push'",
        "eval git push",
        "xargs git push </dev/null",
    ] {
        let answer = fixture.claude(command, &fixture.project, None);
        assert_eq!(decision(&answer), Some("ask"), "claude {command}: {answer}");
    }
}
