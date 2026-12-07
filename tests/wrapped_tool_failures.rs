//! Every wrapped tool, through a stand-in that fails in a way no filter expects.
//!
//! A filter recognises the output it knows. A tool can also fail with a bad flag,
//! a broken config or a crash, and the filter then has nothing to report: this is
//! how `tsc` came to say "No errors found", and `cargo nextest` nothing at all,
//! with the error gone. Whatever the tool, the arguments have to arrive, the exit
//! code has to come back, and the tool's own message has to be visible.
//!
//! Unix only: the stand-in is a shell script.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output};

const STANDIN: &str = r#"#!/bin/sh
printf '%s' "$(basename "$0")" >> "$ROOT/log"
for a in "$@"; do printf ' %s' "$a" >> "$ROOT/log"; done
printf '\n' >> "$ROOT/log"
[ -n "$STANDIN_STDOUT" ] && echo "$STANDIN_STDOUT"
[ -n "$STANDIN_STDERR" ] && echo "$STANDIN_STDERR" >&2
exit "$STANDIN_EXIT"
"#;

const MESSAGE: &str = "the-tool-explains-what-went-wrong";

/// `(the tool bdo should run, the arguments to bdo)`. Each contains `zz`, which has
/// to reach the tool.
const COMMANDS: &[(&str, &[&str])] = &[
    ("tree", &["tree", "zzdir"]),
    ("docker", &["docker", "ps", "--zz"]),
    ("docker", &["docker", "images", "--zz"]),
    ("docker", &["docker", "logs", "zzc"]),
    ("docker", &["docker", "compose", "ps", "--zz"]),
    ("kubectl", &["kubectl", "get", "pods", "-n", "zz"]),
    ("kubectl", &["kubectl", "logs", "zzpod"]),
    ("psql", &["psql", "-c", "zzq"]),
    ("aws", &["aws", "sts", "get-caller-identity", "--zz"]),
    ("aws", &["aws", "s3", "ls", "zz"]),
    ("glab", &["glab", "mr", "list", "--zz"]),
    ("glab", &["glab", "issue", "list", "--zz"]),
    ("pnpm", &["pnpm", "list", "--zz"]),
    ("pnpm", &["pnpm", "install", "--zz"]),
    ("pnpm", &["pnpm", "outdated", "--zz"]),
    ("pnpm", &["pnpm", "run", "zz"]),
    ("jest", &["jest", "--zz"]),
    ("vitest", &["vitest", "run", "--zz"]),
    ("prisma", &["prisma", "generate", "--zz"]),
    ("prisma", &["prisma", "migrate", "status", "--zz"]),
    ("tsc", &["tsc", "--noEmit", "--zz"]),
    ("next", &["next", "build", "--zz"]),
    ("eslint", &["lint", "--zz", "src"]),
    ("prettier", &["prettier", "--check", "zz"]),
    ("playwright", &["playwright", "test", "--zz"]),
    ("cargo", &["cargo", "build", "--zz"]),
    ("cargo", &["cargo", "test", "--zz"]),
    ("cargo", &["cargo", "clippy", "--zz"]),
    ("cargo", &["cargo", "check", "--zz"]),
    ("cargo", &["cargo", "install", "zz"]),
    ("cargo", &["cargo", "nextest", "run", "--zz"]),
    ("cargo", &["cargo", "fmt", "--zz"]),
    ("npm", &["npm", "run", "zz"]),
    ("npm", &["npm", "install", "zz"]),
    ("npx", &["npx", "zz", "--yy"]),
    ("curl", &["curl", "https://zz.invalid/x"]),
    ("ruff", &["ruff", "check", "--zz"]),
    ("ruff", &["ruff", "format", "--zz"]),
    ("pytest", &["pytest", "-k", "zz"]),
    ("mypy", &["mypy", "zz"]),
    ("rake", &["rake", "zz"]),
    ("rubocop", &["rubocop", "zz"]),
    ("rspec", &["rspec", "zz"]),
    ("pip", &["pip", "list", "--zz"]),
    ("pip", &["pip", "install", "zz"]),
    ("go", &["go", "test", "./zz"]),
    ("go", &["go", "build", "./zz"]),
    ("go", &["go", "vet", "./zz"]),
    ("gt", &["gt", "log", "--zz"]),
    ("gt", &["gt", "submit", "--zz"]),
    ("golangci-lint", &["golangci-lint", "run", "./zz"]),
    ("mvn", &["mvn", "test", "-Dzz=1"]),
    ("dotnet", &["dotnet", "build", "zz.csproj"]),
    ("dotnet", &["dotnet", "test", "zz.csproj"]),
    ("dotnet", &["dotnet", "restore", "zz"]),
    ("dotnet", &["dotnet", "format", "zz"]),
];

struct Env {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    work: PathBuf,
}

impl Env {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let (bin, work) = (root.join("bin"), root.join("work"));
        fs::create_dir(&bin).unwrap();
        fs::create_dir(&work).unwrap();
        for (tool, _) in COMMANDS {
            let script = bin.join(tool);
            fs::write(&script, STANDIN).unwrap();
            fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        }
        Self {
            _tmp: tmp,
            root,
            work,
        }
    }

    fn bdo(&self, args: &[&str], exit: i32, stdout: &str, stderr: &str) -> Output {
        let _ = fs::remove_file(self.root.join("log"));
        let path = format!(
            "{}:{}",
            self.root.join("bin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        Command::new(env!("CARGO_BIN_EXE_bdo"))
            .args(args)
            .current_dir(&self.work)
            .env("PATH", path)
            .env("ROOT", &self.root)
            .env("HOME", &self.root)
            .env("STANDIN_EXIT", exit.to_string())
            .env("STANDIN_STDOUT", stdout)
            .env("STANDIN_STDERR", stderr)
            .env("BDO_DB_PATH", self.root.join("track.db"))
            .env("BDO_TELEMETRY_DISABLED", "1")
            .output()
            .unwrap()
    }

    fn log(&self) -> String {
        fs::read_to_string(self.root.join("log")).unwrap_or_default()
    }
}

fn shown(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// `output` has every line of `text` that the npm filter keeps, in order. The
/// filter drops blank lines and npm's own lines (`npm WARN`, `npm notice`).
fn assert_npm_filter_kept(output: &str, text: &str) {
    let mut rest = output;
    for line in text.lines() {
        if line.trim().is_empty() || line.trim_start().starts_with("npm WARN") {
            continue;
        }
        let at = rest
            .find(line)
            .unwrap_or_else(|| panic!("missing or out of order: {line:?}\n{output}"));
        rest = &rest[at + line.len()..];
    }
    assert!(!output.contains("npm WARN"), "{output}");
}

const VITEST_COVERAGE: &str = "\
 RUN  v4.1.12 /work
      Coverage enabled with custom

 ✓ |unit| tests/unit/all-pass.test.js (2 tests) 14ms
   ✓ a slow passing test  321ms
 ✓ |unit| tests/unit/partial.test.js (3 tests | 1 skipped) 20ms
stdout | tests/unit/partial.test.js > emits diagnostics
npm WARN keep this diagnostic
text from the test

 Test Files  2 passed (2)
      Tests  4 passed | 1 skipped (5)
 % Coverage report from custom
File       | % Stmts | % Branch | % Funcs | % Lines | Uncovered Line #s
All files  |  91.00  |    92.00 |   93.00 |   94.00 |
sample.js  |  88.00  |    89.00 |   90.00 |   91.00 | 12-15
JSON report written to /work/results.json";

#[test]
fn npm_coverage_only_hides_files_whose_tests_all_passed() {
    let out = Env::new().bdo(
        &["npm", "run", "test:coverage"],
        0,
        VITEST_COVERAGE,
        "diagnostic on stderr",
    );
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let output = shown(&out);
    let expected =
        VITEST_COVERAGE.replace(" ✓ |unit| tests/unit/all-pass.test.js (2 tests) 14ms\n", "");
    assert!(output.contains(&expected), "{output}");
    assert!(output.contains("diagnostic on stderr"), "{output}");
    assert!(!output.contains("all-pass.test.js"), "{output}");
}

#[test]
fn npm_coverage_keeps_pass_rows_and_diagnostics_when_the_runner_fails() {
    let env = Env::new();
    for diagnostic in [
        "ERROR: Coverage for lines (70%) does not meet global threshold (80%)",
        "AssertionError: expected 2 to be 4\nExpected: 4\nReceived: 2",
    ] {
        let out = env.bdo(
            &["npm", "run", "test:coverage", "--", "--coverage"],
            1,
            VITEST_COVERAGE,
            diagnostic,
        );
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        let output = shown(&out);
        // A failed run gets the ordinary npm filter, which keeps the pass rows.
        assert_npm_filter_kept(&output, VITEST_COVERAGE);
        assert!(output.contains(diagnostic), "{output}");
    }
}

#[test]
fn npm_coverage_keeps_ambiguous_results_and_leaves_other_scripts_alone() {
    let env = Env::new();
    let ambiguous = VITEST_COVERAGE.replace(
        "text from the test",
        "text from the test\n ✓ |unit| diagnostic.test.js (1 test) 2ms",
    );
    let out = env.bdo(&["npm", "run", "test:coverage"], 0, &ambiguous, "");
    assert!(out.status.success(), "{out:?}");
    let output = shown(&out);
    assert_npm_filter_kept(&output, &ambiguous);

    let out = env.bdo(&["npm", "run", "test:unit"], 0, VITEST_COVERAGE, "");
    assert!(out.status.success(), "{out:?}");
    let output = shown(&out);
    assert!(output.contains("all-pass.test.js"), "{output}");
}

#[test]
fn npm_coverage_that_is_not_vitest_still_gets_the_npm_filter() {
    // `node --test --experimental-test-coverage`, as some projects name it.
    let node_coverage = "\
> app@1.0.0 test:coverage
> node --test --experimental-test-coverage

✔ adds (0.3ms)
✔ subtracts (0.2ms)
ℹ tests 2
ℹ pass 2
ℹ fail 0
ℹ start of coverage report
ℹ all files | 100.00 | 100.00 | 100.00
ℹ end of coverage report";
    let out = Env::new().bdo(&["npm", "run", "test:coverage"], 0, node_coverage, "");
    assert!(out.status.success(), "{out:?}");
    let output = shown(&out);
    assert!(!output.contains("✔ adds"), "{output}");
    assert!(!output.contains("> app@1.0.0"), "{output}");
    assert!(output.contains("2 passing test lines hidden"), "{output}");
    assert!(output.contains("ℹ all files | 100.00"), "{output}");
}

#[test]
fn every_tool_gets_its_arguments_and_keeps_its_exit_code() {
    let env = Env::new();
    for (tool, args) in COMMANDS {
        let failed = env.bdo(args, 3, "", MESSAGE);
        assert_eq!(failed.status.code(), Some(3), "{args:?}: {failed:?}");
        let log = env.log();
        assert!(
            log.contains(&format!("{tool} ")) || log.starts_with(tool),
            "{args:?}: {log}"
        );
        let wanted = args.iter().find(|a| a.contains("zz")).unwrap();
        assert!(log.contains(wanted), "{args:?}: {log}");

        let passed = env.bdo(args, 0, "", "");
        assert_eq!(passed.status.code(), Some(0), "{args:?}: {passed:?}");
    }
}

#[test]
fn a_failure_on_stderr_is_never_hidden() {
    let env = Env::new();
    for (_, args) in COMMANDS {
        let out = env.bdo(args, 3, "", MESSAGE);
        assert!(shown(&out).contains(MESSAGE), "{args:?}: {out:?}");
    }
}

#[test]
fn a_failure_is_only_reported_once() {
    let env = Env::new();
    let repeated: Vec<_> = COMMANDS
        .iter()
        .filter(|(_, args)| {
            shown(&env.bdo(args, 3, "", MESSAGE))
                .matches(MESSAGE)
                .count()
                > 1
        })
        .map(|(_, args)| args.join(" "))
        .collect();
    assert_eq!(repeated, Vec::<String>::new());
}

#[test]
fn a_failure_on_stdout_is_never_hidden() {
    let env = Env::new();
    let hidden: Vec<_> = COMMANDS
        .iter()
        .filter(|(_, args)| !shown(&env.bdo(args, 3, MESSAGE, "")).contains(MESSAGE))
        .map(|(_, args)| args.join(" "))
        .collect();
    assert_eq!(hidden, Vec::<String>::new());
}

#[test]
fn bracketed_logs_do_not_hide_a_failure() {
    let env = Env::new();
    for stdout in [
        "[ERROR] broken configuration",
        "{broken configuration}",
        "Starting compiler\n[INFO] loading config\nbroken configuration",
    ] {
        let out = env.bdo(&["tsc", "--noEmit"], 3, stdout, "");
        assert_eq!(out.status.code(), Some(3));
        assert!(shown(&out).contains("broken configuration"), "{out:?}");
    }
}

/// With nothing to quote, the failure itself still has to be stated. The exit code
/// alone does not reach a reader of the output.
#[test]
fn a_silent_failure_is_stated() {
    let env = Env::new();
    for args in [
        &["tsc", "--noEmit"][..],
        &["cargo", "clippy"][..],
        &["cargo", "build"][..],
        &["cargo", "nextest", "run"][..],
        &["go", "vet", "./x"][..],
        &["mypy", "x"][..],
        &["prettier", "--check", "x"][..],
    ] {
        let out = env.bdo(args, 3, "", "");
        assert!(
            shown(&out).contains("the command failed (exit 3)"),
            "{args:?}: {out:?}"
        );
    }
}

/// The note is for failures the filter did not understand. On success, and when the
/// filter quoted the tool, it would only cost tokens.
#[test]
fn no_note_when_there_is_nothing_to_add() {
    let env = Env::new();
    let ok = env.bdo(&["tsc", "--noEmit"], 0, "", "");
    assert!(!shown(&ok).contains("[bdo] the command failed"), "{ok:?}");

    // `tsc` understands this one, and groups it.
    let understood = env.bdo(
        &["tsc", "--noEmit"],
        2,
        "src/a.ts(1,2): error TS2304: Cannot find name 'x'.",
        "",
    );
    let text = shown(&understood);
    assert!(text.contains("TS2304"), "{text}");
    assert!(!text.contains("the command failed"), "{text}");
}

/// A failing `cargo test`: the filter read stdout, and stderr is mostly progress.
#[test]
fn when_the_filter_read_stdout_only_errors_are_added_from_stderr() {
    let env = Env::new();
    let stdout = "test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured";

    let out = env.bdo(
        &["cargo", "test"],
        101,
        stdout,
        "Compiling x v0.1.0\nFinished test profile\nerror: test failed, to rerun pass --bin x",
    );
    let text = shown(&out);
    assert!(text.contains("error: test failed, to rerun"), "{text}");
    assert!(!text.contains("Compiling"), "{text}");

    let out = env.bdo(&["cargo", "test"], 101, stdout, "Compiling x v0.1.0");
    let text = shown(&out);
    assert!(!text.contains("the command failed"), "{text}");
}

/// Findings in JSON: the filter reports them in its own words, so none of the
/// tool's lines appear in the output, and that is not a sign of anything lost.
#[test]
fn no_note_when_the_filter_read_structured_output() {
    let env = Env::new();
    let findings = r#"[{"filePath":"a.js","messages":[{"ruleId":"no-undef","severity":2,"message":"x is not defined","line":1,"column":1}],"errorCount":1,"warningCount":0}]"#;
    let out = env.bdo(&["lint", "a.js"], 1, findings, "");
    let text = shown(&out);
    assert!(text.contains("no-undef"), "{text}");
    assert!(!text.contains("the command failed"), "{text}");
}

#[test]
fn structured_stdout_does_not_hide_a_separate_stderr_failure() {
    let env = Env::new();
    let out = env.bdo(&["lint", "a.js"], 3, "[]", "fatal: broken configuration");
    assert_eq!(out.status.code(), Some(3));
    assert!(
        shown(&out).contains("fatal: broken configuration"),
        "{out:?}"
    );
}

#[test]
fn only_the_end_of_a_long_failure_is_added() {
    let env = Env::new();
    let long: String = (1..=50).map(|i| format!("line-{i}\n")).collect();
    let out = env.bdo(&["go", "vet", "./x"], 3, "", long.trim_end());
    let text = shown(&out);
    assert!(text.contains("line-50"), "{text}");
    assert!(!text.contains("line-40\n"), "{text}");
}

#[test]
fn next_build_does_not_build_a_directory_called_build() {
    let env = Env::new();
    env.bdo(&["next", "build"], 0, "", "");
    assert_eq!(env.log().trim(), "next build");
    env.bdo(&["next"], 0, "", "");
    assert_eq!(env.log().trim(), "next build");
}

/// A script's `pnpm outdated && deploy` relies on these.
#[test]
fn findings_keep_the_exit_code_that_reports_them() {
    let env = Env::new();
    let out = env.bdo(&["pnpm", "outdated"], 1, "{}", "");
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let out = env.bdo(&["golangci-lint", "run"], 1, "", "");
    assert_eq!(out.status.code(), Some(1), "{out:?}");
}

fn vitest_json(passed: usize, failed: usize, name: &str) -> String {
    let status = if failed > 0 { "failed" } else { "passed" };
    format!(
        r#"{{"numTotalTests":{t},"numPassedTests":{passed},"numFailedTests":{failed},"numPendingTests":0,"testResults":[{{"name":"{name}","assertionResults":[{{"fullName":"t","status":"{status}","failureMessages":[]}}]}}]}}"#,
        t = passed + failed
    )
}

/// A test can print anything; the reporter's own result is the last JSON.
#[test]
fn a_test_cannot_print_its_way_to_a_passing_summary() {
    let env = Env::new();
    let stdout = format!(
        "{}\n{}",
        vitest_json(5, 0, "spoof.test.ts"),
        vitest_json(0, 1, "real.test.ts")
    );
    let out = env.bdo(&["vitest", "run"], 1, &stdout, "");
    let text = shown(&out);
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(!text.contains("FAIL (0)"), "{text}");
    assert!(text.contains("FAIL (1)"), "{text}");
}

#[test]
fn non_ascii_text_in_the_report_does_not_crash_the_summary() {
    let env = Env::new();
    let stdout = format!("> pnpm vitest\n{}", vitest_json(0, 1, "café€.test.ts"));
    let out = env.bdo(&["vitest", "run"], 1, &stdout, "");
    let text = shown(&out);
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(!text.contains("panicked"), "{text}");
    assert!(text.contains("FAIL (1)"), "{text}");
}

/// When the summary found no failure but the run failed, the summary is not
/// what happened.
#[test]
fn a_failed_run_is_never_summarised_as_passing() {
    let env = Env::new();
    let out = env.bdo(&["vitest", "run"], 1, " Tests  7 passed (7)", "");
    let text = shown(&out);
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(!text.contains("FAIL (0)"), "{text}");
}

/// A declarative filter's "ok" is for a run that worked.
#[test]
fn a_filter_does_not_report_ok_for_a_failed_run() {
    let env = Env::new();
    let gcc = env.root.join("bin/gcc");
    fs::write(&gcc, STANDIN).unwrap();
    fs::set_permissions(&gcc, fs::Permissions::from_mode(0o755)).unwrap();
    let out = env.bdo(
        &["gcc", "foo.c"],
        1,
        "",
        "foo.c:1:1: error: unknown type name x",
    );
    let text = shown(&out);
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(!text.contains("gcc: ok"), "{text}");
    assert!(text.contains("unknown type name"), "{text}");
}
