//! `node --test` typed directly: hides passing tests, as `bdo npm test` does.
//! Every other use of `node` stays an unknown command that bdo runs unchanged.

use super::node_test_filter;
use crate::core::stream::{capture_or_forward, Capture, RAW_CAP};
use crate::core::{runner, tracking::TimedExecution, utils};
use anyhow::Result;
use std::io::{self, Write};
use std::path::Path;
use std::process::Stdio;

/// Whether `args` (program first) run Node's test runner once and exit.
///
/// Only Node's own options count: the words before the first one that is not
/// an option, or before `--`. After that come the script and its arguments,
/// where `--test` means whatever the script says. An option that takes its
/// value as a separate word ends the scan early, which only means no filter.
pub fn is_test_run(args: &[String]) -> bool {
    let Some((program, rest)) = args.split_first() else {
        return false;
    };
    if Path::new(program).file_name().and_then(|n| n.to_str()) != Some("node") {
        return false;
    }
    // A separate option value (e.g. --test-reporter tap) can precede
    // --watch. When in doubt keep streaming, even after a positional word.
    let mut options = rest.iter().map(String::as_str).take_while(|a| *a != "--");
    options
        .clone()
        .take_while(|a| a.starts_with('-') && *a != "-")
        .any(|a| a == "--test")
        && !options.any(|a| a == "--watch")
}

pub fn run_test(args: &[String], timer: TimedExecution) -> Result<i32> {
    let label = args.join(" ");
    let tracked = format!("bdo {label}");
    // Only stdout carries the test report. Let Node write diagnostics directly.
    let mut child = match utils::resolved_command(&args[0])
        .args(&args[1..])
        .stdout(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(e) => {
            eprintln!("bdo: {}", utils::spawn_error(&args[0], &e));
            return Ok(127);
        }
    };
    let stdout = child.stdout.take().expect("piped stdout");
    let capture = capture_or_forward(stdout, RAW_CAP, io::stdout());
    let code = utils::exit_code_from_status(&child.wait()?, &label);
    let Capture::Whole(bytes) = capture? else {
        // Already forwarded in full. Never advertise a partial tee file.
        timer.track_passthrough(&label, &tracked);
        return Ok(code);
    };
    if let Ok(raw) = std::str::from_utf8(&bytes) {
        let filtered =
            std::panic::catch_unwind(|| node_test_filter::compact(raw, code)).unwrap_or_default();
        if let Some(report) = filtered {
            runner::print_with_hint(&report, raw, "node_test", code);
            timer.track(&label, &tracked, raw, &report);
            return Ok(code);
        }
        timer.track(&label, &tracked, raw, raw);
    } else {
        timer.track_passthrough(&label, &tracked);
    }
    io::stdout().write_all(&bytes)?;
    Ok(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_test(words: &[&str]) -> bool {
        is_test_run(&words.iter().map(|w| w.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn the_test_runner_is_recognised_among_nodes_own_options() {
        assert!(is_test(&["node", "--test"]));
        assert!(is_test(&["node", "--test", "tests/a.test.js"]));
        assert!(is_test(&["/usr/local/bin/node", "--test"]));
        assert!(is_test(&[
            "node",
            "--experimental-test-coverage",
            "--test",
            "a.js"
        ]));
        assert!(is_test(&["node", "--test", "--test-concurrency=1", "a.js"]));
        assert!(is_test(&["node", "--test", "--", "--watch"]));
    }

    #[test]
    fn a_scripts_own_arguments_and_other_programs_are_left_alone() {
        assert!(!is_test(&["node"]));
        assert!(!is_test(&["node", "script.js", "--test"]));
        assert!(!is_test(&["node", "--", "--test"]));
        assert!(!is_test(&["node", "-e", "code", "--test"]));
        assert!(!is_test(&["node", "--test-reporter=tap", "a.js"]));
        assert!(!is_test(&["node", "--test", "--watch"]));
        assert!(!is_test(&[
            "node",
            "--test",
            "--require",
            "setup.js",
            "--watch"
        ]));
        assert!(!is_test(&["nodemon", "--test"]));
        assert!(!is_test(&["deno", "--test"]));
        assert!(!is_test(&[]));
    }
}
