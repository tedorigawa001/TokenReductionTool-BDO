//! Arguments bdo must not drop, ignore or override (code audit, low findings).
//!
//! Logging fakes are the only programs on PATH; the tests check the argv,
//! output and exit status that survive bdo's command handling.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output};

const FAKE: &str = r#"#!/bin/sh
{
  printf '%s' "${0##*/}"
  for a in "$@"; do printf ' [%s]' "$a"; done
  printf '\n'
} >> "$FAKE_LOG"
printf '%s' "${FAKE_STDOUT:-}"
printf '%s' "${FAKE_STDERR:-}" >&2
exit "${FAKE_EXIT:-0}"
"#;

struct Sandbox {
    _dir: tempfile::TempDir,
    root: PathBuf,
    bin: PathBuf,
    work: PathBuf,
}

impl Sandbox {
    fn new(fakes: &[&str]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let bin = root.join("bin");
        let work = root.join("work");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(work.join("src")).unwrap();
        fs::write(work.join("src").join("a.rs"), "fn a() {}\n").unwrap();
        for name in fakes {
            let path = bin.join(name);
            fs::write(&path, FAKE).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        Sandbox {
            _dir: dir,
            root,
            bin,
            work,
        }
    }

    fn bdo(&self, args: &[&str]) -> Output {
        self.bdo_with_env(args, &[])
    }

    fn bdo_with_env(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_bdo"))
            .current_dir(&self.work)
            .args(args)
            .env("PATH", &self.bin)
            .env("HOME", &self.root)
            .env("FAKE_LOG", self.root.join("argv.log"))
            .env("BDO_DB_PATH", self.root.join("track.db"))
            .env("BDO_TELEMETRY_DISABLED", "1")
            .env_remove("BDO_RAW")
            .env_remove("FAKE_STDOUT")
            .env_remove("FAKE_STDERR")
            .env_remove("FAKE_EXIT")
            .envs(env.iter().copied())
            .output()
            .expect("spawn bdo")
    }

    fn log(&self) -> String {
        fs::read_to_string(self.root.join("argv.log")).unwrap_or_default()
    }

    fn ran(&self, out: &Output, expected: &str) {
        let log = self.log();
        assert!(
            log.lines().any(|l| l == expected),
            "expected the run {expected:?}\nlog:\n{log}\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

/// bdo's own walker answers only -name, -iname, -type f|d and -maxdepth.
/// Anything else used to be ignored, and every file was listed.
#[test]
fn find_runs_native_find_for_what_its_walker_cannot_answer() {
    for args in [
        &[".", "-user", "root"][..],
        &["-L", ".", "-name", "*.rs"],
        &[".", "-name", "*.rs", "-newer", "src/a.rs"],
        &[".", "-type", "l"],
        &["src", ".", "-name", "*.rs"],
        &["src", "."],
        &["./src", "./src/a.rs"],
        &["./missing", "src"],
        &[".", "-name", "*.rs", "-name", "*.toml"],
        &[".", "-iname", "*.RS", "-name", "*.rs"],
        &[".", "-type", "f", "-type", "d"],
    ] {
        let sandbox = Sandbox::new(&["find"]);
        let mut full = vec!["find"];
        full.extend_from_slice(args);
        let out = sandbox.bdo(&full);
        let mut expected = String::from("find");
        for a in args {
            expected.push_str(&format!(" [{a}]"));
        }
        sandbox.ran(&out, &expected);
        assert!(out.status.success(), "{args:?}");
    }
}

#[test]
fn find_still_answers_supported_queries_itself_and_refuses_actions() {
    let sandbox = Sandbox::new(&["find"]);
    let out = sandbox.bdo(&["find", ".", "-name", "*.rs", "-type", "f"]);
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("a.rs"));

    let out = sandbox.bdo(&["find", ".", "-name", "*.rs", "-delete"]);
    assert!(!out.status.success());
    assert!(
        sandbox.log().is_empty(),
        "nothing may run:\n{}",
        sandbox.log()
    );
    assert!(sandbox.work.join("src").join("a.rs").exists());
}

/// grep -z reads NUL-terminated lines; rg -z searches compressed files.
/// (A leading `-z` already goes to native grep; one after the operands is
/// translated for rg.)
#[test]
fn grep_z_becomes_null_data_for_rg() {
    let sandbox = Sandbox::new(&["rg", "grep"]);
    let out = sandbox.bdo(&["grep", "needle", ".", "-z"]);
    let log = sandbox.log();
    let line = log.lines().next().unwrap_or_default();
    assert!(line.starts_with("rg "), "{line:?}");
    assert!(
        line.contains("[--null-data]") && !line.contains("[-z]"),
        "{line:?}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn grep_normalizes_z_in_short_option_clusters_not_in_values() {
    for (args, expected) in [
        (&["-iz"][..], "[-i] [--null-data]"),
        (&["-zi"][..], "[--null-data] [-i]"),
        (&["-oz"][..], "[-o] [--null-data]"),
        (&["-izA2"][..], "[-i] [--null-data] [-A2]"),
        (&["-g", "-z"][..], "[-g] [-z]"),
        (&["-iz-no-heading"][..], "[-iz-no-heading]"),
        (&["--", "-iz", "-r"][..], "[--] [-iz] [-r]"),
        // grep's -r is recursion; rg would read it as --replace <text>.
        (&["-rn"][..], "[.] [-n]"),
        (&["-rz"][..], "[.] [--null-data]"),
        (&["-zr"][..], "[.] [--null-data]"),
        (&["-Rn"][..], "[.] [--follow] [-n]"),
        (&["-rA2"][..], "[.] [-A2]"),
    ] {
        let sandbox = Sandbox::new(&["rg", "grep"]);
        let full = [&["grep", "needle", "."][..], args].concat();
        let _ = sandbox.bdo(&full);
        let log = sandbox.log();
        let argv = log.lines().next().unwrap_or_default();
        assert!(argv.starts_with("rg "), "{argv:?}");
        assert!(argv.ends_with(expected), "{args:?}: {argv:?}");
    }
}

/// bdo adds -s to hide curl's progress bar. That also hid curl's errors.
#[test]
fn curl_keeps_its_error_messages_unless_the_user_silenced_them() {
    let sandbox = Sandbox::new(&["curl"]);
    let out = sandbox.bdo(&["curl", "https://example.invalid/"]);
    sandbox.ran(&out, "curl [-s] [-S] [https://example.invalid/]");

    let sandbox = Sandbox::new(&["curl"]);
    let out = sandbox.bdo(&["curl", "-s", "https://example.invalid/"]);
    sandbox.ran(&out, "curl [-s] [-s] [https://example.invalid/]");
}

#[test]
fn curl_distinguishes_silent_flags_from_option_values_and_operands() {
    for (args, silent) in [
        (&["-Xs", "https://example.invalid/"][..], false),
        (&["-X", "-s", "https://example.invalid/"][..], false),
        (
            &["--request", "--silent", "https://example.invalid/"][..],
            false,
        ),
        (&["--", "-s"][..], false),
        (&["-fsXPOST", "https://example.invalid/"][..], true),
        (
            &["-s", "--no-silent", "https://example.invalid/"][..],
            false,
        ),
    ] {
        let sandbox = Sandbox::new(&["curl"]);
        let full = [&["curl"][..], args].concat();
        let out = sandbox.bdo(&full);
        let mut expected = String::from(if silent {
            "curl [-s]"
        } else {
            "curl [-s] [-S]"
        });
        for arg in args {
            expected.push_str(&format!(" [{arg}]"));
        }
        sandbox.ran(&out, &expected);
    }
}

/// The user's --output and --query reach aws unchanged, with no
/// `--output json` added after them.
#[test]
fn aws_keeps_the_users_output_format() {
    for args in [
        &[
            "sts",
            "get-caller-identity",
            "--query",
            "Account",
            "--output",
            "text",
        ][..],
        &["ec2", "describe-instances", "--output=table"],
        &["ec2", "describe-vpcs", "--output=text"],
    ] {
        let sandbox = Sandbox::new(&["aws"]);
        let mut full = vec!["aws"];
        full.extend_from_slice(args);
        let out = sandbox.bdo(&full);
        let mut expected = String::from("aws");
        for a in args {
            expected.push_str(&format!(" [{a}]"));
        }
        sandbox.ran(&out, &expected);
    }
}

#[test]
fn aws_explicit_output_or_query_preserves_the_native_streams() {
    let json = "{\"Items\":[1,2,3,4,5,6]}\n";
    let diagnostic = "aws diagnostic\n";
    for (options, exit) in [(["--output", "json"], "0"), (["--query", "Items"], "7")] {
        let sandbox = Sandbox::new(&["aws"]);
        let args = ["aws", "ec2", "describe-instances", options[0], options[1]];
        let out = sandbox.bdo_with_env(
            &args,
            &[
                ("FAKE_STDOUT", json),
                ("FAKE_STDERR", diagnostic),
                ("FAKE_EXIT", exit),
            ],
        );
        assert_eq!(out.status.code(), exit.parse::<i32>().ok());
        assert_eq!(out.stdout, json.as_bytes());
        assert_eq!(out.stderr, diagnostic.as_bytes());
        sandbox.ran(
            &out,
            &format!(
                "aws [ec2] [describe-instances] [{}] [{}]",
                options[0], options[1]
            ),
        );
    }
}
