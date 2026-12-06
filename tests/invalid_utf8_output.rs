//! A byte that is not UTF-8 must not end bdo's reading of a tool's output.
//!
//! bdo read the tool's output with `BufRead::lines()`, which returns an error
//! on such a line, and stopped at the first one. Everything after it was lost:
//! a pytest failure printed after a binary byte never reached the reader, and
//! once bdo stopped reading, a tool that kept writing was killed by SIGPIPE,
//! so a passing run was reported as exit 141.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output};

/// Runs `bdo <args>` with a fake `tool` on PATH whose body is `script`.
fn run(tool: &str, script: &str, args: &[&str]) -> Output {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    fs::create_dir(&bin).unwrap();
    write_script(&bin.join(tool), script);
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    Command::new(env!("CARGO_BIN_EXE_bdo"))
        .args(args)
        .current_dir(dir.path())
        .env("PATH", path)
        .env("BDO_DB_PATH", dir.path().join("track.db"))
        .env("BDO_TELEMETRY_DISABLED", "1")
        .env_remove("BDO_RAW")
        .output()
        .unwrap()
}

fn write_script(path: &Path, body: &str) {
    fs::write(path, format!("#!/bin/sh\n{body}")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn shown(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[test]
fn a_failure_after_a_binary_byte_is_still_reported() {
    let out = run(
        "pytest",
        "printf 'collected 2 items\\n'\n\
         printf 'binary \\377\\376 junk\\n'\n\
         printf 'FAILED test_x.py::test_a - assert 1 == 2\\n'\n\
         printf '========== 1 failed, 1 passed in 0.01s ==========\\n'\n\
         exit 1\n",
        &["pytest"],
    );
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(
        shown(&out).contains("test_x.py::test_a"),
        "the failure was lost: {}",
        shown(&out)
    );
}

#[test]
fn a_binary_byte_does_not_kill_a_tool_that_keeps_writing() {
    let out = run(
        "pytest",
        "printf '\\377\\n'\n\
         i=0; while [ $i -lt 20000 ]; do echo \"line $i\"; i=$((i+1)); done\n\
         printf '========== 3 passed in 0.01s ==========\\n'\n\
         exit 0\n",
        &["pytest"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", shown(&out));
}

#[test]
fn a_binary_byte_on_stderr_does_not_hide_later_errors() {
    let out = run(
        "go",
        "printf 'noise \\377\\n' >&2\n\
         printf './main.go:3:1: undefined: x\\n' >&2\n\
         exit 1\n",
        &["go", "build", "./..."],
    );
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(
        shown(&out).contains("undefined: x"),
        "the error was lost: {}",
        shown(&out)
    );
}

/// Commands filtered by a TOML filter were captured whole before filtering,
/// so a runaway tool could take all memory. Past the capture limit the output
/// now goes through unfiltered, all of it, with the tool's exit code.
#[test]
fn toml_filtered_output_past_the_limit_is_passed_through_whole() {
    // About 11 MiB: 180,000 lines of 64 bytes, then the failure.
    let out = run(
        "make",
        "line=$(printf '%063d' 0)\n\
         i=0; while [ $i -lt 180000 ]; do echo \"$line\"; i=$((i+1)); done\n\
         echo 'make: *** [all] Error 2'\n\
         exit 2\n",
        &["make", "all"],
    );
    assert_eq!(
        out.status.code(),
        Some(2),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        out.stdout.len() >= 180_000 * 64,
        "only {} bytes",
        out.stdout.len()
    );
    assert!(
        String::from_utf8_lossy(&out.stdout).ends_with("make: *** [all] Error 2\n"),
        "the end of the output was lost"
    );
}
