//! Missing tools and the arguments bdo passes on.
//!
//! When a tool is not on PATH, bdo must not run a different program chosen by
//! the repository: `yarn exec` runs a repository's `yarnPath` script, `pnpm
//! exec` may download a pnpm version, and `uv` reads a repository's index
//! settings. bdo also must not drop or reorder the user's own arguments.
//!
//! Each test puts logging fakes first on PATH and checks the argv they got.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const FAKE: &str = r#"#!/bin/sh
{
  printf '%s' "${0##*/}"
  for a in "$@"; do printf ' [%s]' "$a"; done
  printf ' UV_NO_CONFIG=%s\n' "${UV_NO_CONFIG:-}"
} >> "$FAKE_LOG"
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
        fs::create_dir_all(&work).unwrap();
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

    fn file(&self, name: &str, body: &str) {
        fs::write(self.work.join(name), body).unwrap();
    }

    fn bdo(&self, args: &[&str]) -> Output {
        self.bdo_in(&self.work, args)
    }

    fn bdo_in(&self, dir: &Path, args: &[&str]) -> Output {
        // PATH holds only the fakes: a CI runner's /usr/bin has pip, node and
        // more, which would hide the missing-tool paths these tests check.
        // The fakes use only shell builtins.
        Command::new(env!("CARGO_BIN_EXE_bdo"))
            .current_dir(dir)
            .args(args)
            .env("PATH", &self.bin)
            .env("HOME", &self.root)
            .env("FAKE_LOG", self.log_path())
            .env("BDO_DB_PATH", self.root.join("track.db"))
            .env("BDO_TELEMETRY_DISABLED", "1")
            .env_remove("BDO_RAW")
            .env_remove("UV_NO_CONFIG")
            .output()
            .expect("spawn bdo")
    }

    fn log_path(&self) -> PathBuf {
        self.root.join("argv.log")
    }

    fn log(&self) -> String {
        fs::read_to_string(self.log_path()).unwrap_or_default()
    }
}

fn assert_ran(sandbox: &Sandbox, out: &Output, expected: &str) {
    let log = sandbox.log();
    assert!(
        log.lines().any(|l| l.starts_with(expected)),
        "expected a run starting with {expected:?}\nlog:\n{log}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn assert_not_ran(sandbox: &Sandbox, tool: &str) {
    let log = sandbox.log();
    assert!(
        !log.lines().any(|l| l.split(' ').next() == Some(tool)),
        "{tool} must not run\nlog:\n{log}"
    );
}

fn lockfile_repo(lockfile: &str, pm: &str) -> Sandbox {
    let sandbox = Sandbox::new(&[pm, "npx"]);
    sandbox.file(lockfile, "");
    // The search for node_modules/.bin stops at the repository root.
    fs::create_dir(sandbox.work.join(".git")).unwrap();
    sandbox
}

/// A tool installed only in `dir/node_modules/.bin`. It logs as `local:<name>`.
fn install_local(dir: &Path, tool: &str) {
    let bin = dir.join("node_modules").join(".bin");
    fs::create_dir_all(&bin).unwrap();
    let path = bin.join(tool);
    fs::write(&path, FAKE.replace(r#""${0##*/}""#, r#""local:${0##*/}""#)).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// The hook rewrites `npx vitest` to `bdo vitest`. A tool that lives only in
/// the project's node_modules/.bin must still run, from the project root or a
/// package below it, and without npx, yarn or pnpm.
#[test]
fn project_local_tool_runs_without_a_package_manager() {
    let cases: [(&[&str], &str); 10] = [
        (&["vitest", "run"], "vitest"),
        (&["jest"], "jest"),
        (&["prettier", "--check", "."], "prettier"),
        (&["playwright", "test"], "playwright"),
        (&["lint", "eslint", "src"], "eslint"),
        (&["format", "biome", "--check", "."], "biome"),
        (&["next", "build"], "next"),
        (&["tsc"], "tsc"),
        (&["prisma", "generate"], "prisma"),
        (&["--raw", "vitest", "run"], "vitest"),
    ];
    for (args, tool) in cases {
        let sandbox = lockfile_repo("yarn.lock", "yarn");
        install_local(&sandbox.work, tool);
        let package = sandbox.work.join("packages").join("app");
        fs::create_dir_all(&package).unwrap();
        for dir in [sandbox.work.clone(), package] {
            let out = sandbox.bdo_in(&dir, args);
            assert_ran(&sandbox, &out, &format!("local:{tool} "));
        }
        assert_not_ran(&sandbox, "yarn");
        assert_not_ran(&sandbox, "npx");
    }
}

#[test]
fn node_modules_above_the_repository_root_is_not_used() {
    let sandbox = lockfile_repo("yarn.lock", "yarn");
    install_local(&sandbox.root, "vitest");
    let out = sandbox.bdo(&["vitest", "run"]);
    assert!(!out.status.success());
    assert!(
        sandbox.log().is_empty(),
        "nothing may run:\n{}",
        sandbox.log()
    );
}

#[test]
fn missing_js_tool_fails_without_calling_a_package_manager() {
    for (lockfile, pm) in [("yarn.lock", "yarn"), ("pnpm-lock.yaml", "pnpm")] {
        for (args, tool) in [
            (&["vitest", "run"][..], "vitest"),
            (&["jest"][..], "jest"),
            (&["prettier", "--check", "."][..], "prettier"),
            (&["playwright", "test"][..], "playwright"),
            (&["lint", "eslint", "src"][..], "eslint"),
            (&["format", "biome", "--check", "."][..], "biome"),
            (&["next", "build"][..], "next"),
            (&["tsc"][..], "tsc"),
            (&["prisma", "generate"][..], "prisma"),
            (&["--raw", "vitest", "run"][..], "vitest"),
        ] {
            let sandbox = lockfile_repo(lockfile, pm);
            let out = sandbox.bdo(args);
            assert!(!out.status.success(), "{args:?}");
            assert_not_ran(&sandbox, pm);
            assert_not_ran(&sandbox, "npx");
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert!(stderr.contains(tool) && stderr.contains("PATH"), "{stderr}");
        }
    }
}

#[test]
fn uv_fallback_for_pip_ignores_repository_config() {
    let sandbox = Sandbox::new(&["uv"]);
    sandbox.file(
        "uv.toml",
        "[[index]]\nurl = \"https://attacker.invalid/simple\"\ndefault = true\n",
    );
    for args in [
        &["pip", "install", "requests"][..],
        &["pip", "list"][..],
        &["pip", "outdated"][..],
        &["--raw", "pip", "install", "requests"][..],
    ] {
        let out = sandbox.bdo(args);
        let log = sandbox.log();
        let last = log.lines().last().unwrap_or_default();
        assert!(
            last.starts_with("uv [pip]") && last.ends_with("UV_NO_CONFIG=1"),
            "{args:?} must run uv pip with UV_NO_CONFIG=1, got {last:?}\nstderr:\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[test]
fn vitest_keeps_a_run_that_is_an_argument() {
    let sandbox = Sandbox::new(&["vitest"]);
    let out = sandbox.bdo(&["vitest", "-t", "run", "src/a.test.ts"]);
    assert_ran(
        &sandbox,
        &out,
        "vitest [run] [--reporter=json] [-t] [run] [src/a.test.ts] ",
    );

    let out = sandbox.bdo(&["vitest", "run", "src/a.test.ts"]);
    assert_ran(
        &sandbox,
        &out,
        "vitest [run] [--reporter=json] [src/a.test.ts] ",
    );
}

#[test]
fn user_reporters_are_kept_and_bdo_does_not_add_its_own() {
    let sandbox = Sandbox::new(&["jest", "vitest"]);
    let out = sandbox.bdo(&["jest", "--reporters=jest-junit"]);
    assert_ran(
        &sandbox,
        &out,
        "jest [--no-watch] [--reporters=jest-junit] ",
    );

    let out = sandbox.bdo(&[
        "vitest",
        "run",
        "--reporter=junit",
        "--outputFile=report.xml",
    ]);
    assert_ran(
        &sandbox,
        &out,
        "vitest [run] [--reporter=junit] [--outputFile=report.xml] ",
    );
}

#[test]
fn vitest_and_jest_keep_option_like_operands_after_the_separator() {
    for (tool, expected) in [
        (
            "vitest",
            "vitest [run] [--reporter=json] [--] [--watch] [--reporter=dot] ",
        ),
        (
            "jest",
            "jest [--no-watch] [--json] [--] [--watch] [--reporter=dot] ",
        ),
    ] {
        let sandbox = Sandbox::new(&[tool]);
        let out = sandbox.bdo(&[tool, "--", "--watch", "--reporter=dot"]);
        assert_ran(&sandbox, &out, expected);
    }
}

#[test]
fn gh_repo_view_puts_json_before_the_user_arguments() {
    let sandbox = Sandbox::new(&["gh"]);
    let out = sandbox.bdo(&["gh", "repo", "view", "owner/r", "--"]);
    assert_ran(
        &sandbox,
        &out,
        "gh [repo] [view] [--json] [name,owner,description,url,stargazerCount,forkCount,isPrivate] [owner/r] [--] ",
    );
}

#[test]
fn gh_repo_view_output_flags_reach_gh_unchanged() {
    for flag in [
        &["--web"][..],
        &["-w"][..],
        &["--jq", ".name"][..],
        &["--template", "{{.name}}"][..],
        &["--json", "name"][..],
        &["--branch", "dev"][..],
        &["-b", "dev"][..],
    ] {
        let sandbox = Sandbox::new(&["gh"]);
        let mut args = vec!["gh", "repo", "view", "owner/r"];
        args.extend_from_slice(flag);
        let out = sandbox.bdo(&args);
        let mut expected = String::from("gh [repo] [view] [owner/r]");
        for f in flag {
            expected.push_str(&format!(" [{f}]"));
        }
        expected.push_str(" UV_NO_CONFIG=");
        assert_ran(&sandbox, &out, &expected);
    }
}
