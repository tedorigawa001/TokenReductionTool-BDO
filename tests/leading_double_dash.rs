//! A `--` right after the subcommand must reach the wrapped tool.
//!
//! clap takes a leading `--` as its own end-of-options marker and drops it, so
//! `bdo git log -- --output=x` used to run `git log --output=x`: the pathspec the
//! user wrote became an option, and git wrote the file. The hook judges the
//! command as written, so a deny rule on `git push --force` did not match
//! `git push -- --force origin main`, and bdo then force-pushed.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

fn git(dir: &Path, args: &[&str]) -> Output {
    Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .expect("run git")
}

fn setup(dir: &Path, args: &[&str]) -> String {
    let out = git(dir, args);
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn bdo(dir: &Path, db: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_bdo"))
        .current_dir(dir)
        .args(args)
        .env("BDO_DB_PATH", db)
        .env("BDO_TELEMETRY_DISABLED", "1")
        .env_remove("BDO_RAW")
        .output()
        .expect("run bdo")
}

/// A repository with one commit, in `<tmp>/work`.
fn repo() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path().join("work");
    fs::create_dir_all(&work).unwrap();
    setup(&work, &["init", "-q", "-b", "main"]);
    setup(&work, &["config", "user.email", "t@example.com"]);
    setup(&work, &["config", "user.name", "t"]);
    setup(&work, &["config", "commit.gpgsign", "false"]);
    fs::write(work.join("f.txt"), "one\n").unwrap();
    setup(&work, &["add", "--", "f.txt"]);
    setup(&work, &["commit", "-q", "-m", "first"]);
    (dir, work)
}

#[test]
fn git_log_does_not_turn_a_pathspec_into_output() {
    let (dir, work) = repo();
    let target = dir.path().join("written");
    let arg = format!("--output={}", target.display());
    let _ = bdo(&work, &dir.path().join("t.db"), &["git", "log", "--", &arg]);
    assert!(!target.exists(), "bdo git log -- {arg} wrote the file");
}

#[test]
fn git_show_does_not_turn_a_pathspec_into_output() {
    let (dir, work) = repo();
    let target = dir.path().join("written");
    let arg = format!("--output={}", target.display());
    let _ = bdo(
        &work,
        &dir.path().join("t.db"),
        &["git", "show", "--", &arg],
    );
    assert!(!target.exists(), "bdo git show -- {arg} wrote the file");
}

#[test]
fn git_add_of_a_file_named_like_an_option_adds_only_that_file() {
    let (dir, work) = repo();
    fs::write(work.join("-A"), "x\n").unwrap();
    fs::write(work.join(".env"), "SECRET=1\n").unwrap();
    let out = bdo(&work, &dir.path().join("t.db"), &["git", "add", "--", "-A"]);
    assert!(out.status.success(), "{out:?}");
    let staged = setup(&work, &["diff", "--cached", "--name-only"]);
    assert_eq!(staged, "-A", "only the file named -A should be staged");
}

#[test]
fn git_push_does_not_turn_a_ref_into_force() {
    let (dir, work) = repo();
    let origin = dir.path().join("origin.git");
    setup(
        dir.path(),
        &["init", "-q", "--bare", "-b", "main", "origin.git"],
    );
    setup(
        &work,
        &["remote", "add", "origin", origin.to_str().unwrap()],
    );
    setup(&work, &["push", "-q", "origin", "main"]);
    let before = setup(&origin, &["rev-parse", "main"]);
    // Rewrite history so that only a force push would be accepted.
    setup(&work, &["commit", "-q", "--amend", "-m", "rewritten"]);

    let out = bdo(
        &work,
        &dir.path().join("t.db"),
        &["git", "push", "--", "--force", "origin", "main"],
    );
    let after = setup(&origin, &["rev-parse", "main"]);
    assert_eq!(before, after, "the remote was force-pushed: {out:?}");
    assert!(!out.status.success(), "real git fails here: {out:?}");
}

/// A script that writes each argument on its own line to `$PROBE_LOG`. It
/// writes to a file because bdo filters what the tool prints.
#[cfg(unix)]
fn probe(dir: &Path, name: &str) {
    use std::os::unix::fs::PermissionsExt;
    let p = dir.join(name);
    fs::write(
        &p,
        "#!/bin/sh\nfor a in \"$@\"; do printf '<%s>\\n' \"$a\" >> \"$PROBE_LOG\"; done\n",
    )
    .unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(unix)]
fn bdo_with_probe(tool: &str, args: &[&str]) -> String {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    fs::create_dir_all(&bin).unwrap();
    probe(&bin, tool);
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let log = dir.path().join("argv.log");
    Command::new(env!("CARGO_BIN_EXE_bdo"))
        .current_dir(dir.path())
        .args(args)
        .env("PATH", path)
        .env("PROBE_LOG", &log)
        .env("BDO_DB_PATH", dir.path().join("t.db"))
        .env("BDO_TELEMETRY_DISABLED", "1")
        .env_remove("BDO_RAW")
        .output()
        .expect("run bdo");
    fs::read_to_string(&log).unwrap_or_default()
}

#[cfg(unix)]
#[test]
fn pytest_keeps_the_double_dash() {
    let text = bdo_with_probe("pytest", &["pytest", "--", "-p", "evil"]);
    assert!(text.contains("<-->"), "-- was dropped: {text}");
}

#[cfg(unix)]
#[test]
fn go_test_keeps_the_double_dash() {
    let text = bdo_with_probe("go", &["go", "test", "--", "-exec=x"]);
    assert!(text.contains("<-->"), "-- was dropped: {text}");
}
