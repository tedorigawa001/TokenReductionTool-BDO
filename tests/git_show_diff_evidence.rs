//! `bdo git diff` and `bdo git show` must not hide what git reports.
//!
//! Both run git more than once (a stat run, then the diff). A failure of the
//! diff run was ignored and bdo exited 0; on failure only stderr was printed,
//! so the findings of `--check` and the diff of `--exit-code` were lost; and
//! `git show --output=FILE` was written by every run, so the file ended up
//! holding the last helper run's output instead of what the user asked for.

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

fn setup(dir: &Path, args: &[&str]) {
    let out = git(dir, args);
    assert!(out.status.success(), "git {args:?}: {out:?}");
}

fn bdo(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_bdo"))
        .current_dir(dir)
        .args(args)
        .env("BDO_DB_PATH", dir.join("../t.db"))
        .env("BDO_TELEMETRY_DISABLED", "1")
        .env_remove("BDO_RAW")
        .output()
        .expect("run bdo")
}

fn shown(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// A repository whose second commit adds a line with trailing whitespace,
/// and whose work tree adds another such line.
fn repo() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path().join("work");
    fs::create_dir_all(&work).unwrap();
    setup(&work, &["init", "-q", "-b", "main"]);
    setup(&work, &["config", "user.email", "t@example.com"]);
    setup(&work, &["config", "user.name", "t"]);
    setup(&work, &["config", "commit.gpgsign", "false"]);
    setup(&work, &["config", "core.pager", "cat"]);
    fs::write(work.join("f.txt"), "one\n").unwrap();
    setup(&work, &["add", "--", "f.txt"]);
    setup(&work, &["commit", "-q", "-m", "first"]);
    fs::write(work.join("f.txt"), "one\ntwo \n").unwrap();
    setup(&work, &["commit", "-q", "-am", "second"]);
    fs::write(work.join("f.txt"), "one\ntwo \nthree \n").unwrap();
    (dir, work)
}

#[test]
fn diff_check_reports_whitespace_errors_and_their_exit_code() {
    let (_dir, work) = repo();
    let out = bdo(&work, &["git", "diff", "--check"]);
    assert_eq!(out.status.code(), Some(2), "{}", shown(&out));
    assert!(
        shown(&out).contains("trailing whitespace"),
        "{}",
        shown(&out)
    );
}

#[test]
fn diff_exit_code_still_shows_the_diff() {
    let (_dir, work) = repo();
    let out = bdo(&work, &["git", "diff", "--exit-code"]);
    assert_eq!(out.status.code(), Some(1), "{}", shown(&out));
    assert!(shown(&out).contains("three"), "{}", shown(&out));
}

#[test]
fn a_failed_diff_run_is_not_reported_as_success() {
    let (_dir, work) = repo();
    setup(&work, &["config", "diff.external", "false"]);
    let expected = git(&work, &["diff"]);
    assert!(!expected.status.success(), "git itself should fail here");
    let out = bdo(&work, &["git", "diff"]);
    assert_eq!(out.status.code(), expected.status.code(), "{}", shown(&out));
}

#[test]
fn a_failed_show_diff_run_is_not_reported_as_success() {
    let (_dir, work) = repo();
    setup(&work, &["config", "diff.external", "false"]);
    let expected = git(&work, &["show", "--ext-diff", "HEAD"]);
    assert!(!expected.status.success(), "git itself should fail here");
    let out = bdo(&work, &["git", "show", "--ext-diff", "HEAD"]);
    assert_eq!(out.status.code(), expected.status.code(), "{}", shown(&out));
}

#[test]
fn show_check_reports_whitespace_errors() {
    let (_dir, work) = repo();
    let expected = git(&work, &["show", "--check", "HEAD"]);
    let out = bdo(&work, &["git", "show", "--check", "HEAD"]);
    assert_eq!(out.status.code(), expected.status.code(), "{}", shown(&out));
    assert!(
        shown(&out).contains("trailing whitespace"),
        "{}",
        shown(&out)
    );
}

#[test]
fn show_name_only_lists_the_file() {
    let (_dir, work) = repo();
    let out = bdo(&work, &["git", "show", "--name-only", "HEAD"]);
    assert!(out.status.success(), "{}", shown(&out));
    assert!(shown(&out).contains("f.txt"), "{}", shown(&out));
}

#[test]
fn show_output_file_holds_what_git_writes() {
    let (dir, work) = repo();
    let ours = dir.path().join("ours.txt");
    let theirs = dir.path().join("theirs.txt");
    setup(
        &work,
        &["show", &format!("--output={}", theirs.display()), "HEAD"],
    );
    let out = bdo(
        &work,
        &[
            "git",
            "show",
            &format!("--output={}", ours.display()),
            "HEAD",
        ],
    );
    assert!(out.status.success(), "{}", shown(&out));
    assert_eq!(
        fs::read_to_string(&ours).unwrap(),
        fs::read_to_string(&theirs).unwrap()
    );
}
