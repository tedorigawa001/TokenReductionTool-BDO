//! Compacts the output of Node's built-in test runner (`node --test`): the
//! spec reporter, and the TAP reporter, which Node 22 and older use when
//! their output is not a terminal.

use crate::core::utils::strip_ansi;
use lazy_static::lazy_static;
use regex::Regex;

lazy_static! {
    /// `ℹ tests 12`: the spec reporter's summary, which marks the output as its own.
    static ref TESTS_SUMMARY: Regex = Regex::new(r"^ℹ tests \d+$").unwrap();
    static ref FAIL_COUNT: Regex = Regex::new(r"^ℹ fail (\d+)$").unwrap();
    /// A test or suite result: `  ✔ name (0.12ms)`. A `# SKIP` or `# TODO`
    /// after the duration does not match, so those lines stay.
    static ref RESULT: Regex = Regex::new(r"^(\s*)([✔✖]) (.*) \(\d+(?:\.\d+)?ms\)$").unwrap();
    /// A suite header: `▶ name`.
    static ref SUITE: Regex = Regex::new(r"^(\s*)▶ (.+)$").unwrap();

    /// `# tests 12`: the TAP reporter's summary.
    static ref TAP_SUMMARY: Regex = Regex::new(r"^# tests \d+$").unwrap();
    static ref TAP_COUNT: Regex = Regex::new(r"^# (suites|pass|fail) (\d+)$").unwrap();
    /// A test point: `ok 3 - name` or `    not ok 1 - name`.
    static ref TAP_POINT: Regex = Regex::new(r"^( *)(ok|not ok) \d+(?: - (.*))?$").unwrap();
    /// `# SKIP` or `# TODO` after the name. Node writes a `#` in a name as `\#`.
    static ref TAP_DIRECTIVE: Regex = Regex::new(r"(?:^|[^\\]) # (?:SKIP|TODO)\b").unwrap();
    static ref TAP_SUBTEST: Regex = Regex::new(r"^( *)# Subtest: ").unwrap();
    /// The plan of a nested group: `    1..4`. The top-level plan has no indent.
    static ref TAP_PLAN: Regex = Regex::new(r"^( +)1\.\.\d+$").unwrap();
}

struct SuiteHeader<'a> {
    indent: usize,
    name: &'a str,
    index: usize,
    kept_after_header: usize,
}

/// The output with passing tests hidden, or `None` when it is not
/// `node --test` output, or when the run failed and no test failure explains it.
pub fn compact(output: &str, exit_code: i32) -> Option<String> {
    let lines: Vec<(&str, String)> = output
        .lines()
        .map(|line| (line, strip_ansi(line)))
        .collect();
    if !lines.iter().any(|(_, plain)| TESTS_SUMMARY.is_match(plain)) {
        return compact_tap(&lines, exit_code);
    }
    let a_test_failed = lines.iter().any(|(_, plain)| {
        RESULT.captures(plain).is_some_and(|c| &c[2] == "✖")
            || FAIL_COUNT
                .captures(plain)
                .is_some_and(|c| c[1].parse::<u64>().map_or(true, |n| n > 0))
    });
    // Only passing lines are hidden, but if nothing says why the run failed,
    // show it whole rather than a page of results that look like a pass.
    if exit_code != 0 && !a_test_failed {
        return None;
    }

    let mut kept: Vec<Option<&str>> = Vec::with_capacity(lines.len());
    let mut kept_count = 0usize;
    let mut open_suites: Vec<SuiteHeader<'_>> = Vec::new();
    let mut hidden = 0usize;
    for (line, plain) in &lines {
        // Keep a potential heading in place until a matching result proves it
        // belongs to a suite. Ordinary logs can start with the same arrow.
        if let Some(c) = SUITE.captures(plain) {
            let (_, [indent, name]) = c.extract();
            let indent = indent.chars().count();
            while open_suites.last().is_some_and(|suite| suite.indent >= indent) {
                open_suites.pop();
            }
            open_suites.push(SuiteHeader {
                indent,
                name,
                index: kept.len(),
                kept_after_header: kept_count + 1,
            });
        } else if let Some(c) = RESULT.captures(plain) {
            let (_, [indent, mark, name]) = c.extract();
            let indent = indent.chars().count();
            while open_suites.last().is_some_and(|suite| suite.indent > indent) {
                open_suites.pop();
            }
            if let Some(suite) = open_suites.pop_if(|suite| suite.indent == indent) {
                // Preserve the heading if any detail is still visible inside
                // it, including a nested suite, a failure, a SKIP/TODO or a log.
                if mark == "✔" && suite.name == name && suite.kept_after_header == kept_count {
                    kept[suite.index] = None;
                    kept_count -= 1;
                }
            }
            if mark == "✔" {
                hidden += 1;
                kept.push(None);
                continue;
            }
        } else if TESTS_SUMMARY.is_match(plain) {
            open_suites.clear();
        }
        kept.push(Some(line));
        kept_count += 1;
    }

    let mut out = kept.into_iter().flatten().collect::<Vec<_>>().join("\n");
    if hidden > 0 {
        out.push_str(&format!("\n[bdo] {hidden} passing test lines hidden"));
    }
    Some(out)
}

struct TapSubtest {
    indent: usize,
    index: usize,
    kept_after_header: usize,
    /// The group's plan line, which goes when the group does.
    plan: Option<usize>,
}

/// [`compact`] for the TAP reporter. A passing test point goes with its
/// `# Subtest:` line and its YAML block, which holds only the duration.
fn compact_tap(lines: &[(&str, String)], exit_code: i32) -> Option<String> {
    let mut start = None;
    let mut copied = 0;
    let mut kept = Vec::new();
    let mut hidden = 0;
    let mut failed = false;
    for (end, (_, plain)) in lines.iter().enumerate() {
        if plain == "TAP version 13" {
            start = Some(end);
        } else if TAP_SUMMARY.is_match(plain) {
            let Some(begin) = start.take() else { continue };
            kept.extend(lines[copied..begin].iter().map(|(raw, _)| Some(*raw)));
            let report = &lines[begin..=end];
            let (count, saw_failure) = compact_tap_report(report, &mut kept);
            // Older reporters omit the YAML type. Their pass total still
            // excludes suites, but includes tests that have subtests.
            let mut fail_count = None;
            let mut pass_count = None;
            for (_, summary) in &lines[end + 1..] {
                let Some(c) = TAP_COUNT.captures(summary) else {
                    break;
                };
                let n = c[2].parse::<usize>().ok();
                match &c[1] {
                    "pass" => pass_count = n,
                    "fail" => {
                        fail_count = n;
                        break;
                    }
                    _ => {}
                }
            }
            failed |= fail_count.map_or(saw_failure, |n| n > 0);
            hidden += count.min(pass_count.unwrap_or(count));
            copied = end + 1;
        }
    }
    if copied == 0 || (exit_code != 0 && !failed) {
        return None;
    }
    kept.extend(lines[copied..].iter().map(|(raw, _)| Some(*raw)));
    let mut out = kept.into_iter().flatten().collect::<Vec<_>>().join("\n");
    if hidden > 0 {
        out.push_str(&format!("\n[bdo] {hidden} passing tests hidden"));
    }
    Some(out)
}

fn compact_tap_report<'a>(
    lines: &[(&'a str, String)],
    kept: &mut Vec<Option<&'a str>>,
) -> (usize, bool) {
    let mut saw_failure = false;
    let mut kept_count = 0usize;
    let mut open: Vec<TapSubtest> = Vec::new();
    let mut hidden = 0usize;
    let mut i = 0usize;
    while i < lines.len() {
        let (line, plain) = &lines[i];
        i += 1;
        if let Some(c) = TAP_SUBTEST.captures(plain) {
            let indent = c[1].len();
            while open.last().is_some_and(|test| test.indent >= indent) {
                open.pop();
            }
            open.push(TapSubtest {
                indent,
                index: kept.len(),
                kept_after_header: kept_count + 1,
                plan: None,
            });
        } else if let Some(c) = TAP_PLAN.captures(plain) {
            let indent = c[1].len();
            if let Some(group) = open.iter_mut().rev().find(|test| test.indent < indent) {
                // Not counted as kept: a plan alone does not keep its group.
                group.plan = Some(kept.len());
                kept.push(Some(line));
                continue;
            }
        } else if let Some(c) = TAP_POINT.captures(plain) {
            let indent = c[1].len();
            let directive = c.get(3).is_some_and(|d| TAP_DIRECTIVE.is_match(d.as_str()));
            let passed = &c[2] == "ok" && !directive;
            saw_failure |= &c[2] == "not ok" && !directive;
            while open.last().is_some_and(|test| test.indent > indent) {
                open.pop();
            }
            let header = open.pop_if(|test| test.indent == indent);
            let block = tap_yaml_block_len(lines, i, indent + 2);
            if !passed {
                // Diagnostics are opaque, even if their text looks like TAP.
                kept.push(Some(line));
                kept.extend(lines[i..i + block].iter().map(|(raw, _)| Some(*raw)));
                kept_count += 1 + block;
                i += block;
                continue;
            }
            // The heading stays if anything inside it is still shown: a
            // failure, a SKIP or TODO, a log line.
            if let Some(test) = header.filter(|t| t.kept_after_header == kept_count) {
                kept[test.index] = None;
                kept_count -= 1;
                if let Some(plan) = test.plan {
                    kept[plan] = None;
                }
            }
            let suite = lines[i..i + block].iter().any(|(_, s)| {
                matches!(
                    s.trim(),
                    "type: 'suite'" | "type: suite" | "type: \"suite\""
                )
            });
            if !suite {
                hidden += 1;
            }
            kept.push(None);
            kept.extend(std::iter::repeat_n(None, block));
            i += block;
            continue;
        }
        kept.push(Some(line));
        kept_count += 1;
    }

    (hidden, saw_failure)
}

/// The number of lines of the YAML block (`---` to `...`, both at `indent`)
/// that starts at `start`, or 0 when there is no complete block there.
fn tap_yaml_block_len(lines: &[(&str, String)], start: usize, indent: usize) -> usize {
    let pad = " ".repeat(indent);
    let is = |index: usize, mark: &str| {
        lines
            .get(index)
            .is_some_and(|(_, plain)| plain.strip_prefix(&pad) == Some(mark))
    };
    if !is(start, "---") {
        return 0;
    }
    for (index, (_, plain)) in lines.iter().enumerate().skip(start + 1) {
        if is(index, "...") {
            return index - start + 1;
        }
        if !plain.is_empty() && !plain.starts_with(&pad) {
            return 0;
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    const TAP_PASSING: &str = "\
TAP version 13
# Subtest: adds
ok 1 - adds
  ---
  duration_ms: 0.335291
  type: 'test'
  ...
# Subtest: group
    # Subtest: inner ok
    ok 1 - inner ok
      ---
      duration_ms: 0.05475
      type: 'test'
      ...
    # Subtest: inner two
    ok 2 - inner two
      ---
      duration_ms: 0.05
      ...
    1..2
ok 2 - group
  ---
  duration_ms: 0.764541
  type: 'suite'
  ...
1..2
# tests 3
# suites 1
# pass 3
# fail 0
# cancelled 0
# skipped 0
# todo 0
# duration_ms 54.744167
";

    const TAP_FAILING: &str = "\
TAP version 13
# a log line
# Subtest: adds
ok 1 - adds
  ---
  duration_ms: 0.335291
  type: 'test'
  ...
# Subtest: group
    # Subtest: inner ok
    ok 1 - inner ok
      ---
      duration_ms: 0.05475
      type: 'test'
      ...
    # Subtest: inner fail
    not ok 2 - inner fail
      ---
      duration_ms: 0.509584
      type: 'test'
      location: '/x/a.test.mjs:6:11'
      failureType: 'testCodeFailure'
      error: '1 == 2'
      code: 'ERR_ASSERTION'
      stack: |-
        TestContext.<anonymous> (file:///x/a.test.mjs:6:72)
      ...
    1..2
not ok 2 - group
  ---
  duration_ms: 0.764541
  type: 'test'
  failureType: 'subtestsFailed'
  error: '1 subtest failed'
  ...
# Subtest: skipped
ok 3 - skipped # SKIP
  ---
  duration_ms: 0.113625
  ...
# Subtest: other
    # Subtest: fine
    ok 1 - fine
      ---
      duration_ms: 0.1
      ...
    1..1
ok 4 - other
  ---
  duration_ms: 0.2
  type: 'suite'
  ...
1..4
# tests 5
# suites 1
# pass 2
# fail 2
# cancelled 0
# skipped 1
# todo 0
# duration_ms 60.1
";

    #[test]
    fn tap_passing_tests_are_hidden_and_the_summary_is_kept() {
        let out = compact(TAP_PASSING, 0).expect("TAP output");
        assert_eq!(
            out,
            "TAP version 13\n1..2\n# tests 3\n# suites 1\n# pass 3\n# fail 0\n\
             # cancelled 0\n# skipped 0\n# todo 0\n# duration_ms 54.744167\n\
             [bdo] 3 passing tests hidden"
        );
    }

    #[test]
    fn tap_keeps_point_shaped_lines_in_diagnostics() {
        let details = "      error: |-\n        expected:\n        ok 1 - keep this\n        end";
        let input = TAP_FAILING.replace("      error: '1 == 2'", details);
        let out = compact(&input, 1).unwrap();
        assert!(out.contains(details), "{out}");
    }

    #[test]
    fn tap_failures_keep_their_group_and_details() {
        let out = compact(TAP_FAILING, 1).expect("TAP output");
        for kept in [
            "# a log line",
            "# Subtest: group\n    # Subtest: inner fail\n    not ok 2 - inner fail\n      ---",
            "      error: '1 == 2'",
            "        TestContext.<anonymous> (file:///x/a.test.mjs:6:72)\n      ...\n    1..2\nnot ok 2 - group",
            "  error: '1 subtest failed'",
            "# Subtest: skipped\nok 3 - skipped # SKIP\n  ---",
            "1..4\n# tests 5",
            "# fail 2",
            "[bdo] 2 passing tests hidden",
        ] {
            assert!(out.contains(kept), "missing {kept:?} in:\n{out}");
        }
        for gone in [
            "adds",
            "inner ok",
            "# Subtest: other",
            "fine",
            "    1..1",
            "ok 4 - other",
        ] {
            assert!(!out.contains(gone), "{gone:?} still in:\n{out}");
        }
    }

    #[test]
    fn tap_todo_does_not_explain_nonzero_exit() {
        let input = "TAP version 13\nok 1 - fine\nnot ok 2 - pending # TODO later\n  ---\n  error: |-\n    not ok 3 - message\n  ...\n1..2\n# tests 2\n# pass 1\n# fail 0\n# todo 1";
        assert_eq!(compact(input, 7), None);
        assert_eq!(compact(&input.replace("# fail 0\n", ""), 7), None);
        let out = compact(input, 0).unwrap();
        assert!(out.contains("not ok 2 - pending # TODO later"));
        assert!(!out.contains("ok 1 - fine"));
        assert_eq!(compact(&format!("not ok 99 - log\n{TAP_PASSING}"), 7), None);
    }

    #[test]
    fn tap_a_failed_run_with_no_test_failure_is_not_summarised() {
        assert_eq!(compact(TAP_PASSING, 1), None);
    }

    #[test]
    fn tap_needs_its_version_line_and_summary() {
        assert_eq!(compact("ok 1 - adds\n# tests 1\n# fail 0\n", 0), None);
        assert_eq!(compact("TAP version 13\nok 1 - adds\n", 0), None);
    }

    #[test]
    fn tap_a_name_with_an_escaped_hash_is_not_a_directive() {
        let input = "TAP version 13\n# Subtest: a \\# TODO later\nok 1 - a \\# TODO later\n\
                     # Subtest: b\nok 2 - b # TODO real\n1..2\n# tests 2\n# fail 0\n";
        let out = compact(input, 0).expect("TAP output");
        assert!(!out.contains("ok 1"), "{out}");
        assert!(out.contains("# Subtest: b\nok 2 - b # TODO real"), "{out}");
    }

    #[test]
    fn tap_an_unterminated_yaml_block_is_kept() {
        let input = "TAP version 13\n# Subtest: a\nok 1 - a\n  ---\n  duration_ms: 1\nplain text\n\
                     1..1\n# tests 1\n# fail 0\n";
        let out = compact(input, 0).expect("TAP output");
        assert!(out.contains("  ---\n  duration_ms: 1\nplain text"), "{out}");
        assert!(!out.contains("ok 1 - a"), "{out}");
    }

    #[test]
    fn tap_only_filters_complete_reports() {
        let before = "ok 99 - before\nTAP version 13\nok 1 - incomplete";
        let between = "ok 2 - between";
        let after = "ok 98 - after\nTAP version 13\nok 3 - unfinished";
        let input = format!("{before}\n{TAP_PASSING}{between}\n{TAP_PASSING}{after}");
        let out = compact(&input, 0).unwrap();
        for log in [before, between, after] {
            assert!(out.contains(log), "lost {log}: {out}");
        }
        assert!(!out.contains("ok 1 - adds"));
    }

    #[test]
    fn tap_through_npm_with_other_output_around_it() {
        let input = format!(
            "> pkg@1.0.0 test\n> node --test\n\n{TAP_PASSING}\n> second\n{TAP_FAILING}done\n"
        );
        let out = compact(&input, 1).expect("TAP output");
        assert!(
            out.starts_with("> pkg@1.0.0 test\n> node --test\n\nTAP version 13\n1..2\n# tests 3"),
            "{out}"
        );
        assert_eq!(out.matches("# tests").count(), 2, "{out}");
        assert!(out.contains("not ok 2 - inner fail"), "{out}");
        assert!(out.ends_with("done\n[bdo] 5 passing tests hidden"), "{out}");
    }

    #[test]
    fn tap_counts_tests_not_suites_even_without_type_metadata() {
        let old = TAP_PASSING.replace("  type: 'suite'\n", "");
        assert!(compact(&old, 0)
            .unwrap()
            .ends_with("3 passing tests hidden"));
        let parent_test = TAP_PASSING
            .replace("type: 'suite'", "type: 'test'")
            .replace("# pass 3", "# pass 4")
            .replace("# tests 3", "# tests 4")
            .replace("# suites 1", "# suites 0");
        assert!(compact(&parent_test, 0)
            .unwrap()
            .ends_with("4 passing tests hidden"));
    }

    const PASSING: &str = "\
✔ adds (0.378792ms)
▶ group
  ✔ inner ok (0.0665ms)
  ✔ inner two (0.1ms)
✔ group (1.366792ms)
ℹ tests 3
ℹ suites 1
ℹ pass 3
ℹ fail 0
ℹ cancelled 0
ℹ skipped 0
ℹ todo 0
ℹ duration_ms 54.744167
";

    const FAILING: &str = "\
✔ adds (0.378792ms)
▶ group
  ✔ inner ok (0.0665ms)
  ✖ inner fail (0.574083ms)
✖ group (1.366792ms)
▶ other
  ✔ fine (0.1ms)
✔ other (0.2ms)
ℹ tests 4
ℹ suites 2
ℹ pass 3
ℹ fail 1
ℹ cancelled 0
ℹ skipped 0
ℹ todo 0
ℹ duration_ms 54.744167

✖ failing tests:

test at a.test.mjs:3:60
✖ inner fail (0.574083ms)
  AssertionError [ERR_ASSERTION]: 1 == 2
      at TestContext.<anonymous> (file:///x/a.test.mjs:3:92)
";

    #[test]
    fn passing_tests_are_hidden_and_the_summary_is_kept() {
        let out = compact(PASSING, 0).expect("node --test output");
        assert!(!out.contains("✔ adds"), "{out}");
        assert!(!out.contains("inner ok"), "{out}");
        assert!(!out.contains("▶ group"), "{out}");
        assert!(out.contains("ℹ tests 3"), "{out}");
        assert!(out.contains("ℹ pass 3"), "{out}");
        assert!(out.contains("ℹ fail 0"), "{out}");
        assert!(out.contains("4 passing test lines hidden"), "{out}");
    }

    #[test]
    fn failures_keep_their_suite_and_details() {
        let out = compact(FAILING, 1).expect("node --test output");
        assert!(out.contains("▶ group"), "{out}");
        assert!(out.contains("  ✖ inner fail (0.574083ms)"), "{out}");
        assert!(out.contains("✖ group (1.366792ms)"), "{out}");
        assert!(out.contains("✖ failing tests:"), "{out}");
        assert!(out.contains("test at a.test.mjs:3:60"), "{out}");
        assert!(out.contains("AssertionError [ERR_ASSERTION]: 1 == 2"), "{out}");
        assert!(out.contains("at TestContext.<anonymous>"), "{out}");
        assert!(out.contains("ℹ fail 1"), "{out}");
        assert!(!out.contains("inner ok"), "{out}");
        assert!(!out.contains("▶ other"), "{out}");
        assert!(!out.contains("fine (0.1ms)"), "{out}");
    }

    #[test]
    fn other_output_around_the_tests_is_kept() {
        let input = format!(
            "building...\n✔ Build complete\nconsole output from a test\n{FAILING}\
             node:internal/modules/cjs/loader:1228\nError: Cannot find module './x'\n"
        );
        let out = compact(&input, 1).expect("node --test output");
        assert!(out.contains("building..."), "{out}");
        // No duration, so not a test result line.
        assert!(out.contains("✔ Build complete"), "{out}");
        assert!(out.contains("console output from a test"), "{out}");
        assert!(out.contains("Error: Cannot find module './x'"), "{out}");
        assert!(!out.contains("inner ok"), "{out}");
    }

    #[test]
    fn ordinary_arrow_logs_stay_in_place() {
        let input = format!("▶ Browser fixture: mock\n{PASSING}▶ Upload complete\n");
        let out = compact(&input, 0).expect("node --test output");
        assert!(out.starts_with("▶ Browser fixture: mock\n"), "{out}");
        assert!(out.contains("ℹ duration_ms 54.744167\n▶ Upload complete"), "{out}");
        assert!(!out.contains("▶ group"), "{out}");
    }

    #[test]
    fn skipped_and_todo_tests_keep_their_suite_path() {
        let input = "\
▶ account
  ▶ checkout
    ﹣ renders empty state (0.1ms) # browser unavailable
    ✔ sends confirmation (0.2ms) # implement later
    ✔ calculates total (0.3ms)
  ✔ checkout (0.5ms)
✔ account (0.6ms)
ℹ tests 3
ℹ pass 1
ℹ fail 0
ℹ skipped 1
ℹ todo 1
";
        let out = compact(input, 0).expect("node --test output");
        assert!(
            out.starts_with(
                "▶ account\n  ▶ checkout\n    ﹣ renders empty state (0.1ms) # browser unavailable\n    ✔ sends confirmation (0.2ms) # implement later\n"
            ),
            "{out}"
        );
        assert!(!out.contains("calculates total"), "{out}");
    }

    #[test]
    fn a_failed_run_with_no_test_failure_is_not_summarised() {
        // Every test passed but the command failed: nothing here explains why.
        assert_eq!(compact(PASSING, 1), None);
    }

    #[test]
    fn output_without_a_node_test_summary_is_left_alone() {
        assert_eq!(compact("✔ adds (0.3ms)\nall good\n", 0), None);
        assert_eq!(compact("", 0), None);
    }

    #[test]
    fn several_runs_in_one_script_are_all_compacted() {
        let input = format!("{PASSING}\n> second\n{FAILING}");
        let out = compact(&input, 1).expect("node --test output");
        assert_eq!(out.matches("ℹ tests").count(), 2, "{out}");
        assert!(out.contains("✖ inner fail"), "{out}");
        assert!(!out.contains("inner ok"), "{out}");
    }

    #[test]
    fn coloured_output_is_recognised() {
        let input = "\u{1b}[32m✔ adds \u{1b}[90m(0.3ms)\u{1b}[39m\u{1b}[39m\n\
                     \u{1b}[34mℹ tests 1\u{1b}[39m\n\u{1b}[34mℹ fail 0\u{1b}[39m\n";
        let out = compact(input, 0).expect("node --test output");
        assert!(!out.contains("adds"), "{out}");
        assert!(out.contains("tests 1"), "{out}");
    }
}
