//! `bdo node --test` hides passing tests, as `bdo npm test` does. Any other
//! use of `node` runs unchanged. A fake `node` is the only program on PATH.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output};

/// Logs its argv, then prints `$FAKE_STDOUT` and exits with `$FAKE_EXIT`.
const FAKE: &str = r#"#!/bin/sh
{
  printf '%s' "${0##*/}"
  for a in "$@"; do printf ' [%s]' "$a"; done
  printf '\n'
} >> "$FAKE_LOG"
if [ -f stdout.bin ]; then /bin/cat stdout.bin; fi
if [ -f stderr.bin ]; then /bin/cat stderr.bin >&2; fi
printf '%s' "${FAKE_STDOUT:-}"
exit "${FAKE_EXIT:-0}"
"#;

const TAP: &str = "\
TAP version 13
# Subtest: adds
ok 1 - adds
  ---
  duration_ms: 0.3
  ...
# Subtest: breaks
not ok 2 - breaks
  ---
  duration_ms: 0.5
  error: '1 == 2'
  ...
1..2
# tests 2
# pass 1
# fail 1
";

const SPEC: &str = "\
✔ adds (0.3ms)
✔ subtracts (0.2ms)
ℹ tests 2
ℹ pass 2
ℹ fail 0
";

struct Sandbox {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Sandbox {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        fs::create_dir_all(root.join("bin")).unwrap();
        let node = root.join("bin/node");
        fs::write(&node, FAKE).unwrap();
        fs::set_permissions(&node, fs::Permissions::from_mode(0o755)).unwrap();
        Sandbox { _dir: dir, root }
    }

    fn bdo(&self, args: &[&str], stdout: &str, exit: &str) -> Output {
        Command::new(env!("CARGO_BIN_EXE_bdo"))
            .current_dir(&self.root)
            .args(args)
            .env("PATH", self.root.join("bin"))
            .env("HOME", &self.root)
            .env("FAKE_LOG", self.root.join("argv.log"))
            .env("FAKE_STDOUT", stdout)
            .env("FAKE_EXIT", exit)
            .env("BDO_DB_PATH", self.root.join("track.db"))
            .env("BDO_TEE_DIR", self.root.join("tee"))
            .env("BDO_TELEMETRY_DISABLED", "1")
            .env_remove("BDO_RAW")
            .output()
            .expect("spawn bdo")
    }

    fn log(&self) -> String {
        fs::read_to_string(self.root.join("argv.log")).unwrap_or_default()
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn passing_tests_are_hidden_in_tap_and_spec_output() {
    let sandbox = Sandbox::new();
    let out = sandbox.bdo(&["node", "--test", "a.test.js"], TAP, "1");
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(1));
    assert!(!shown.contains("ok 1 - adds"), "{shown}");
    assert!(shown.contains("not ok 2 - breaks"), "{shown}");
    assert!(shown.contains("  error: '1 == 2'\n  ..."), "{shown}");
    assert!(shown.contains("[bdo] 1 passing tests hidden"), "{shown}");
    assert_eq!(sandbox.log(), "node [--test] [a.test.js]\n");

    let out = sandbox.bdo(&["node", "--test"], SPEC, "0");
    let shown = text(&out.stdout);
    assert!(out.status.success());
    assert!(!shown.contains("adds"), "{shown}");
    assert!(shown.contains("ℹ pass 2"), "{shown}");
}

#[test]
fn a_failed_run_with_no_failing_test_is_shown_whole() {
    let sandbox = Sandbox::new();
    let out = sandbox.bdo(&["node", "--test"], SPEC, "7");
    assert_eq!(out.status.code(), Some(7));
    assert!(text(&out.stdout).contains("✔ adds (0.3ms)"));
}

#[test]
fn other_uses_of_node_run_unchanged() {
    for args in [
        &["node", "script.js", "--test"][..],
        &["node", "-e", "code", "--test"],
        &["node", "--test", "--watch"],
        &["node", "--", "--test"],
    ] {
        let sandbox = Sandbox::new();
        let out = sandbox.bdo(args, TAP, "3");
        assert_eq!(out.status.code(), Some(3), "{args:?}");
        assert_eq!(text(&out.stdout), TAP, "{args:?}");
        let mut expected = String::from("node");
        for arg in &args[1..] {
            expected.push_str(&format!(" [{arg}]"));
        }
        assert_eq!(sandbox.log(), format!("{expected}\n"), "{args:?}");
    }
}

#[test]
fn watch_after_a_separate_option_value_stays_unfiltered() {
    let sandbox = Sandbox::new();
    let args = ["node", "--test", "--test-reporter", "tap", "--watch"];
    let out = sandbox.bdo(&args, SPEC, "0");
    assert!(out.status.success());
    assert_eq!(text(&out.stdout), SPEC);
    assert_eq!(
        sandbox.log(),
        "node [--test] [--test-reporter] [tap] [--watch]\n"
    );
}

#[test]
fn oversized_output_is_forwarded_whole_including_the_final_failure() {
    let sandbox = Sandbox::new();
    let mut bytes = vec![b'x'; 10 * 1024 * 1024 + 1];
    bytes.extend_from_slice(b"\nnot ok 1 - final failure\n# fail 1\n");
    fs::write(sandbox.root.join("stdout.bin"), &bytes).unwrap();
    let out = sandbox.bdo(&["node", "--test"], "", "7");
    assert_eq!(out.status.code(), Some(7));
    assert_eq!(out.stdout.len(), bytes.len());
    assert!(out.stdout == bytes);
    assert_eq!(sandbox.log(), "node [--test]\n");
}

#[test]
fn diagnostics_stay_on_stderr_for_filtered_and_unrecognised_runs() {
    let sandbox = Sandbox::new();
    let diagnostic = b"node: warning\r\n\xff";
    fs::write(sandbox.root.join("stderr.bin"), diagnostic).unwrap();
    let out = sandbox.bdo(&["node", "--test"], SPEC, "0");
    assert_eq!(out.stderr, diagnostic);
    assert!(text(&out.stdout).contains("passing test lines hidden"));
    assert!(!text(&out.stdout).contains("warning"));
    let out = sandbox.bdo(&["node", "--test", "--bad-flag"], "", "9");
    assert_eq!(out.status.code(), Some(9));
    assert_eq!(out.stderr, diagnostic);
    assert!(out.stdout.is_empty());
}

#[test]
fn raw_mode_shows_everything() {
    let sandbox = Sandbox::new();
    let out = sandbox.bdo(&["--raw", "node", "--test"], TAP, "1");
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(text(&out.stdout), TAP);
}
