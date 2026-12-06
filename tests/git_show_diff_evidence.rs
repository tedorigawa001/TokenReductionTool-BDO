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

fn assert_git_output(actual: &Output, expected: &Output) {
    assert_eq!(actual.status.code(), expected.status.code());
    assert_eq!(actual.stdout, expected.stdout, "stdout: {}", shown(actual));
    assert_eq!(actual.stderr, expected.stderr, "stderr: {}", shown(actual));
}

#[test]
fn no_index_diff_keeps_the_patch_and_exit_code() {
    let tmp = tempfile::tempdir().unwrap();
    let work = tmp.path().join("work");
    fs::create_dir(&work).unwrap();
    fs::write(work.join("left.txt"), "before\n").unwrap();
    fs::write(work.join("right.txt"), "after\n").unwrap();

    for (right, code) in [("right.txt", 1), ("left.txt", 0)] {
        let args = ["diff", "--no-index", "--", "left.txt", right];
        let expected = git(&work, &args);
        assert_eq!(expected.status.code(), Some(code));
        if code == 1 {
            assert!(shown(&expected).contains("+after"));
        }
        let actual = bdo(
            &work,
            &["git", "diff", "--no-index", "--", "left.txt", right],
        );
        assert_git_output(&actual, &expected);
    }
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
fn failed_patch_generation_keeps_both_output_streams() {
    let (_dir, work) = repo();
    // Git invokes its own shell for this external diff. Emit to both streams
    // before failing, including a non-UTF-8 byte on stdout.
    setup(
        &work,
        &[
            "config",
            "diff.external",
            r"printf 'partial patch\377\n'; printf 'diff diagnostic\n' >&2; exit 7; :",
        ],
    );
    for args in [
        &["diff"][..],
        &["show", "--ext-diff", "HEAD"][..],
        &["show", "--format=short", "--ext-diff", "HEAD"][..],
    ] {
        let expected = git(&work, args);
        assert!(!expected.status.success(), "{args:?}");
        assert!(expected.stdout.ends_with(b"partial patch\xff\n"));
        assert!(String::from_utf8_lossy(&expected.stderr).contains("diff diagnostic"));
        let bdo_args = [&["git"][..], args].concat();
        assert_git_output(&bdo(&work, &bdo_args), &expected);
    }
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
fn nul_separated_diff_and_show_are_byte_exact() {
    let (_dir, work) = repo();
    let path = std::ffi::OsString::from("name with spaces.txt");
    // macOS filesystems may reject non-UTF-8 names before Git sees them.
    #[cfg(target_os = "linux")]
    let path = {
        use std::os::unix::ffi::OsStringExt;
        let mut bytes = path.into_vec();
        bytes.push(0xff);
        std::ffi::OsString::from_vec(bytes)
    };
    fs::write(work.join(path), "added\n").unwrap();
    setup(&work, &["add", "--all"]);
    setup(&work, &["commit", "-q", "-m", "add awkward filename"]);

    for mode in ["--name-only", "--name-status", "--raw", "--numstat"] {
        for args in [
            &["diff", mode, "-z", "HEAD^", "HEAD"][..],
            &["show", "--format=", mode, "-z", "HEAD"][..],
        ] {
            let expected = git(&work, args);
            assert!(expected.status.success(), "{}", shown(&expected));
            assert_eq!(expected.stdout.last(), Some(&0));
            let bdo_args = [&["git"][..], args].concat();
            assert_git_output(&bdo(&work, &bdo_args), &expected);
        }
    }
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
