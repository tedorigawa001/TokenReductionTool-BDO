//! Reports show text bdo did not write: commands from history, file and
//! directory names, session ids. Cutting it at a byte offset panicked on
//! multibyte text, and printing it as is let an escape sequence in a command
//! drive the user's terminal.
#![cfg(unix)]

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

fn bdo(home: &Path, cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_bdo"))
        .current_dir(cwd)
        .args(args)
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("BDO_DB_PATH", home.join("track.db"))
        .env("BDO_TELEMETRY_DISABLED", "1")
        .env_remove("BDO_RAW")
        .output()
        .expect("run bdo")
}

fn home() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    // bdo refuses a database path that goes through a symlink (/var on macOS).
    let home = dir.path().canonicalize().unwrap();
    (dir, home)
}

fn shown(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[test]
fn gain_failures_shows_multibyte_and_escape_text_safely() {
    let (_dir, home) = home();
    let long = format!("{}\u{1b}[2J\u{1b}]0;owned\u{7}", "あ".repeat(30));
    // `printf` is not a bdo command, so the parse failure is recorded.
    let _ = bdo(&home, &home, &["printf", "%s", &long]);
    let out = bdo(&home, &home, &["gain", "--failures"]);
    assert!(out.status.success(), "{}", shown(&out));
    assert!(
        shown(&out).contains("printf"),
        "nothing recorded: {}",
        shown(&out)
    );
    assert!(!out.stdout.contains(&0x1b), "raw ESC in: {}", shown(&out));
    assert!(!out.stdout.contains(&0x07), "raw BEL in: {}", shown(&out));
}

#[test]
fn session_with_a_multibyte_id_does_not_panic() {
    let (_dir, home) = home();
    let project = home.join(".claude/projects/p");
    fs::create_dir_all(&project).unwrap();
    let line = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"git status"}}]}}"#;
    fs::write(project.join("ああああ.jsonl"), format!("{line}\n")).unwrap();
    let out = bdo(&home, &home, &["session"]);
    assert!(out.status.success(), "{}", shown(&out));
}

#[test]
fn find_with_a_long_multibyte_directory_does_not_panic() {
    let (_dir, home) = home();
    let deep = home.join("d").join("ディレクトリ".repeat(4));
    fs::create_dir_all(&deep).unwrap();
    fs::write(deep.join("x.txt"), "x").unwrap();
    let out = bdo(&home, &home, &["find", ".", "-name", "*.txt"]);
    assert!(out.status.success(), "{}", shown(&out));
    assert!(shown(&out).contains("x.txt"), "{}", shown(&out));
}

#[test]
fn hook_audit_does_not_print_control_bytes() {
    let (_dir, home) = home();
    let log = home.join(".local/share/bdo");
    fs::create_dir_all(&log).unwrap();
    let out = bdo(&home, &home, &["hook-audit"]);
    let shown_text = shown(&out);
    // Find where the log lives, then write an entry with an escape in it.
    let path = shown_text
        .lines()
        .find_map(|l| l.strip_prefix("No audit log found at "))
        .map(|p| p.trim().to_string())
        .expect("log path");
    let path = Path::new(&path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let now = std::process::Command::new("date")
        .args(["-u", "+%Y-%m-%dT%H:%M:%SZ"])
        .output()
        .unwrap();
    let now = String::from_utf8_lossy(&now.stdout).trim().to_string();
    fs::write(
        path,
        format!("{now} | rewrite | git \u{1b}[2Jstatus | bdo git status\n{now} | skip:\u{1b}]0;x\u{7} | ls | -\n"),
    )
    .unwrap();
    let out = bdo(&home, &home, &["hook-audit"]);
    assert!(out.status.success(), "{}", shown(&out));
    assert!(
        shown(&out).contains("Total invocations: 2"),
        "{}",
        shown(&out)
    );
    assert!(!out.stdout.contains(&0x1b), "raw ESC in: {}", shown(&out));
    assert!(!out.stdout.contains(&0x07), "raw BEL in: {}", shown(&out));
}
