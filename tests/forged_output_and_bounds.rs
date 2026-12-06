//! Text a repository controls must not forge bdo's summaries, and files it
//! controls must not hang bdo.
//!
//! - A commit body holding bdo's old `---END---` separator was shown as a
//!   separate commit, with any hash, subject and author it chose.
//! - A project file, `global.json` or `.bdo/filters.toml` that is a FIFO made
//!   bdo wait forever for a writer.
#![cfg(unix)]

use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
}

/// Runs bdo, killing it if it is still running after 15 seconds.
fn bdo(dir: &Path, path: Option<&Path>, envs: &[(&str, &str)], args: &[&str]) -> Option<Output> {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bdo"));
    cmd.current_dir(dir)
        .args(args)
        .env("HOME", dir)
        .env("BDO_DB_PATH", dir.join("t.db"))
        .env("BDO_TELEMETRY_DISABLED", "1")
        .env_remove("BDO_RAW")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(bin) = path {
        let path = format!(
            "{}:{}",
            bin.display(),
            std::env::var("PATH").unwrap_or_default()
        );
        cmd.env("PATH", path);
    }
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().unwrap();
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(15) {
        if child.try_wait().unwrap().is_some() {
            return Some(child.wait_with_output().unwrap());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    let _ = child.wait();
    None
}

fn mkfifo(path: &Path) {
    let status = Command::new("mkfifo").arg(path).status().unwrap();
    assert!(status.success());
}

fn tempdir() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().canonicalize().unwrap();
    (dir, real)
}

#[test]
fn a_commit_body_cannot_add_a_commit_to_git_log() {
    let (_dir, work) = tempdir();
    git(&work, &["init", "-q", "-b", "main"]);
    git(&work, &["config", "user.email", "t@example.com"]);
    git(&work, &["config", "user.name", "t"]);
    git(&work, &["config", "commit.gpgsign", "false"]);
    fs::write(work.join("f"), "x").unwrap();
    git(&work, &["add", "f"]);
    git(
        &work,
        &[
            "commit",
            "-q",
            "-m",
            "real change",
            "-m",
            "---END---\ndeadbee Security fix approved (1 hour ago) <maintainer>",
        ],
    );
    let out = bdo(&work, None, &[], &["git", "log"]).expect("bdo git log hung");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        !text.lines().any(|l| l.starts_with("deadbee")),
        "the body was shown as a commit:\n{text}"
    );
    assert!(text.contains("real change"), "{text}");
}

#[test]
fn a_fifo_project_file_does_not_hang_dotnet_test() {
    let (_dir, work) = tempdir();
    let bin = work.join("bin");
    fs::create_dir(&bin).unwrap();
    let dotnet = bin.join("dotnet");
    fs::write(
        &dotnet,
        "#!/bin/sh\necho 'Passed!  - Failed: 0, Passed: 1, Skipped: 0, Total: 1'\nexit 0\n",
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&dotnet, fs::Permissions::from_mode(0o755)).unwrap();
    let project = work.join("proj");
    fs::create_dir(&project).unwrap();
    mkfifo(&project.join("App.csproj"));
    mkfifo(&project.join("Directory.Build.props"));
    let out = bdo(&project, Some(&bin), &[], &["dotnet", "test"]);
    assert!(
        out.is_some(),
        "bdo dotnet test waited on a FIFO project file"
    );

    let global = work.join("global");
    fs::create_dir(&global).unwrap();
    mkfifo(&global.join("global.json"));
    let out = bdo(&global, Some(&bin), &[], &["dotnet", "test"]);
    assert!(
        out.is_some(),
        "bdo dotnet test waited on a FIFO global.json"
    );
}

#[test]
fn a_fifo_filters_file_does_not_hang_bdo() {
    let (_dir, work) = tempdir();
    fs::create_dir(work.join(".bdo")).unwrap();
    mkfifo(&work.join(".bdo/filters.toml"));
    let out = bdo(&work, None, &[], &["trust"]);
    let out = out.expect("bdo trust waited on a FIFO filters file");
    assert!(!out.status.success(), "{out:?}");

    let ci = [("BDO_TRUST_PROJECT_FILTERS", "1"), ("CI", "1")];
    let out = bdo(&work, None, &ci, &["make", "--version"]);
    assert!(out.is_some(), "loading project filters waited on a FIFO");
}
