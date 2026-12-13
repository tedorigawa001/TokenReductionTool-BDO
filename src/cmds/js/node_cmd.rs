//! `node --test` typed directly: hides passing tests, as `bdo npm test` does.
//! Every other use of `node` stays an unknown command that bdo runs unchanged.

use super::node_test_filter;
use crate::core::runner::{self, RunOptions};
use crate::core::utils::resolved_command;
use anyhow::Result;
use std::path::Path;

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
    let options = || {
        rest.iter()
            .map(String::as_str)
            .take_while(|a| a.starts_with('-') && *a != "--" && *a != "-")
    };
    // Watch mode never ends, and bdo shows output only when the run ends.
    options().any(|a| a == "--test") && !options().any(|a| a == "--watch")
}

pub fn run_test(args: &[String]) -> Result<i32> {
    let mut cmd = resolved_command(&args[0]);
    cmd.args(&args[1..]);
    runner::run_filtered_with_exit(
        cmd,
        "node",
        &args[1..].join(" "),
        |output, exit_code| {
            node_test_filter::compact(output, exit_code).unwrap_or_else(|| output.to_string())
        },
        RunOptions::with_tee("node_test").inherit_stdin(),
    )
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
        assert!(is_test(&["node", "--experimental-test-coverage", "--test", "a.js"]));
        assert!(is_test(&["node", "--test", "--test-concurrency=1", "a.js"]));
    }

    #[test]
    fn a_scripts_own_arguments_and_other_programs_are_left_alone() {
        assert!(!is_test(&["node"]));
        assert!(!is_test(&["node", "script.js", "--test"]));
        assert!(!is_test(&["node", "--", "--test"]));
        assert!(!is_test(&["node", "-e", "code", "--test"]));
        assert!(!is_test(&["node", "--test-reporter=tap", "a.js"]));
        assert!(!is_test(&["node", "--test", "--watch"]));
        assert!(!is_test(&["nodemon", "--test"]));
        assert!(!is_test(&["deno", "--test"]));
        assert!(!is_test(&[]));
    }
}
