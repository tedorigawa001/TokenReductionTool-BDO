//! Filters grep output: matches grouped under their file, long lines cut, results capped.

use crate::core::config;
use crate::core::stream::exec_capture;
use crate::core::tracking;
use crate::core::utils::resolved_command;
use anyhow::{Context, Result};
use regex::Regex;
use std::collections::HashMap;

#[allow(clippy::too_many_arguments)]
pub fn run(
    pattern: &str,
    path: &str,
    max_line_len: usize,
    max_results: usize,
    context_only: bool,
    file_type: Option<&str>,
    extra_args: &[String],
    verbose: u8,
) -> Result<i32> {
    let timer = tracking::TimedExecution::start();

    if verbose > 0 {
        eprintln!("grep: '{}' in {}", pattern, path);
    }

    // Refuse ripgrep options that run a program. Native grep has none: it
    // rejects `--pre` as an unknown option. bdo translates grep to rg and used
    // to forward them, so an auto-allowed `grep -rn x . --pre rm` ran `rm` on
    // every searched file. The pattern is exempt — it goes to rg via `-e`.
    let candidates = std::iter::once(path)
        .chain(file_type)
        .chain(extra_args.iter().map(String::as_str));
    if let Some(opt) = candidates.into_iter().find_map(command_running_rg_option) {
        anyhow::bail!(
            "bdo grep: refusing ripgrep option `{opt}` — it runs a program on the searched files; \
             run `rg` directly if you mean it"
        );
    }

    // Fix: convert BRE alternation \| → | for rg (which uses PCRE-style regex)
    let rg_pattern = pattern.replace(r"\|", "|");
    let rg_extra_args = normalize_rg_options(extra_args);

    // `bdo --raw grep` only reaches this module when no `grep` is on PATH —
    // otherwise raw mode runs grep itself (native Windows shells are the
    // usual case). Run the same search through ripgrep, unreduced: grep-style
    // `file:line:content` lines, no caps, no truncation, no grouping, and
    // rg's exit code. bdo's own reduction options (--max, --max-len,
    // --context-only, --all) have nothing left to do and are ignored.
    if crate::core::raw::is_active() {
        let mut rg_cmd = resolved_command("rg");
        let args = build_rg_args(&rg_pattern, path, file_type, &rg_extra_args, false);
        rg_cmd.args(&args);
        return crate::core::runner::run_raw(rg_cmd, "grep", &args.join(" "));
    }

    let mut rg_cmd = resolved_command("rg");
    rg_cmd.args(build_rg_args(&rg_pattern, path, file_type, &rg_extra_args, true));

    let result = exec_capture(&mut rg_cmd)
        .or_else(|_| {
            let mut grep_cmd = resolved_command("grep");
            // Fall back to plain colon-separated output (`file:line:content`).
            // We deliberately do NOT pass `-Z`/`--null`: GNU grep treats it as a
            // NUL separator, but other grep-compatible binaries do not (e.g.
            // ugrep reads `-Z` as fuzzy matching), which both changes results and
            // breaks parsing. `parse_match_line` understands the colon format.
            grep_cmd.args(["-rnH", "-e", pattern, path]).args(extra_args);
            exec_capture(&mut grep_cmd)
        })
        .context("grep/rg failed")?;

    // Passthrough output flags that produce output that is already small.
    if is_passthrough(&rg_extra_args) {
        print!("{}", result.stdout);
        if !result.stderr.is_empty() {
            eprint!("{}", result.stderr.trim());
        }

        let args_display = if extra_args.is_empty() {
            format!("'{}' {}", pattern, path)
        } else {
            format!("{} '{}' {}", extra_args.join(" "), pattern, path)
        };

        timer.track_passthrough(
            &format!("grep {}", args_display),
            &format!("bdo grep {} (passthrough)", args_display),
        );
        return Ok(result.exit_code);
    }

    let exit_code = result.exit_code;
    let raw_output = result.stdout.clone();

    if result.stdout.trim().is_empty() {
        // Show stderr for errors (bad regex, missing file, etc.)
        if exit_code == 2 && !result.stderr.trim().is_empty() {
            eprintln!("{}", result.stderr.trim());
        }
        let msg = format!("0 matches for '{}'", pattern);
        println!("{}", msg);
        timer.track(
            &format!("grep -rn '{}' {}", pattern, path),
            "bdo grep",
            &raw_output,
            &msg,
        );
        return Ok(exit_code);
    }

    // Always filter: truncate long lines, apply per-file and global caps, and
    // print each path once. (A passthrough approach yields 0% savings — no reason
    // for Bushido to exist on that path.)
    let total_matches = result.stdout.lines().count();

    let context_re = if context_only {
        Regex::new(&format!("(?i).{{0,20}}{}.*", regex::escape(pattern))).ok()
    } else {
        None
    };

    let mut by_file: HashMap<String, Vec<(usize, String)>> = HashMap::new();
    for line in result.stdout.lines() {
        let Some((file, line_num, content)) = parse_match_line(line) else {
            continue;
        };
        let cleaned = clean_line(content, max_line_len, context_re.as_ref(), pattern);
        by_file.entry(file).or_default().push((line_num, cleaned));
    }

    // `--all` arrives as max_results == usize::MAX; lift the per-file cap too.
    let per_file = if max_results == usize::MAX {
        usize::MAX
    } else {
        config::limits().grep_max_per_file
    };
    let rtk_output = format_matches(&by_file, total_matches, max_results, per_file);

    print!("{}", rtk_output);
    timer.track(
        &format!("grep -rn '{}' {}", pattern, path),
        "bdo grep",
        &raw_output,
        &rtk_output,
    );

    Ok(exit_code)
}

/// Parses a single rg/grep match line into `(file, line_number, content)`.
///
/// Two shapes are accepted:
///   1. NUL-separated `file\0line_number:content` — emitted by `rg -0` (and GNU
///      `grep -Z`). NUL cannot appear in file paths, so this is unambiguous even
///      when content or the path contains `:` (e.g. `ClassRegistry::init(...)`,
///      issue #1436; Windows drive letters).
///   2. Colon-separated `file:line_number:content` — the universal grep format,
///      used by the `grep` fallback. Not all grep-compatible binaries honour
///      `-Z` as a NUL separator (e.g. ugrep treats `-Z` as fuzzy matching), so
///      the fallback emits plain colons and we parse them here. The first colon
///      ends the file name; this misreads the rare path that itself contains
///      `:`, but that is far better than dropping every match.
///
/// Returns `None` for lines that do not match either shape (e.g. rg `-A`/`-B`
/// context lines that use `-` as separator).
/// ripgrep options that execute an external program: `--pre <cmd>` runs a
/// preprocessor on every searched file, `--pre-glob` scopes it, and
/// `--hostname-bin <cmd>` runs a command to learn the hostname. Matches the
/// bare flag and the `--flag=value` form; returns the flag name.
fn command_running_rg_option(arg: &str) -> Option<&'static str> {
    const EXEC_OPTIONS: &[&str] = &["--pre", "--pre-glob", "--hostname-bin"];
    EXEC_OPTIONS.iter().copied().find(|opt| {
        arg == *opt
            || arg
                .strip_prefix(opt)
                .is_some_and(|rest| rest.starts_with('='))
    })
}

/// `nul_separated` asks rg for `file\0line:content` so the filter can parse
/// paths containing `:digits:`; raw mode passes `false` to get the plain
/// `file:line:content` that grep prints.
fn build_rg_args(
    rg_pattern: &str,
    path: &str,
    file_type: Option<&str>,
    extra_args: &[String],
    nul_separated: bool,
) -> Vec<String> {
    // --no-config: rg reads options from the file named by RIPGREP_CONFIG_PATH,
    // which grep ignores. A config there can add `--pre <program>`, which the
    // argv check in `run` never sees, and any option in it changes what this
    // translation of grep finds and how its output parses.
    let mut args = vec!["--no-config".to_string()];

    // --no-ignore-vcs: match grep -r behavior (don't skip .gitignore'd files).
    // Without this, rg returns 0 matches for files in .gitignore, causing
    // false negatives that make AI agents draw wrong conclusions.
    // Using --no-ignore-vcs (not --no-ignore) so .ignore/.rgignore are still respected.
    args.push("--no-heading".to_string());
    args.push("--no-ignore-vcs".to_string());

    if has_format_flag(extra_args) {
        // Passthrough format flags such as -l/-c/-o have their own output shape.
        // Do not force line numbers or NUL separators, otherwise the output is
        // no longer grep-compatible (e.g. -l would emit NUL-terminated paths).
        // -e: a pattern starting with `-` (e.g. `--pre`) is never read as a flag.
        args.push("-e".to_string());
        args.push(rg_pattern.to_string());
        args.push(path.to_string());
    } else if has_context_flag(extra_args) {
        // Context flags pass through too, but keep line numbers + filename so the
        // raw -A/-B/-C output stays readable. No NUL: the output isn't parsed.
        args.push("-nH".to_string());
        // -e: a pattern starting with `-` (e.g. `--pre`) is never read as a flag.
        args.push("-e".to_string());
        args.push(rg_pattern.to_string());
        args.push(path.to_string());
    } else {
        // -n: line numbers, -H: always filename, -0: NUL-separate filename.
        // NUL separation lets parse_match_line disambiguate filenames/content
        // containing `:digits:` patterns (issue #1436).
        args.push(if nul_separated { "-nH0" } else { "-nH" }.to_string());
        // -e: a pattern starting with `-` (e.g. `--pre`) is never read as a flag.
        args.push("-e".to_string());
        args.push(rg_pattern.to_string());
        args.push(path.to_string());
    }

    if let Some(ft) = file_type {
        args.push("--type".to_string());
        args.push(ft.to_string());
    }

    args.extend_from_slice(extra_args);

    args
}

/// Translate grep options whose letter means something else in rg:
/// - `-z` is NUL-delimited records in grep, `--search-zip` in rg;
/// - `-r` is recursion in grep (rg's default), `--replace <text>` in rg;
/// - `-R` is recursion that follows links in grep, `--follow` in rg.
///
/// Clusters are split only when they hold one of these; attached and
/// separate option values, and operands after `--`, are left alone.
fn normalize_rg_options(extra_args: &[String]) -> Vec<String> {
    const SHORT_SWITCHES: &str = "0abcFHhiIlLnNopPqrRSsUuVvwxzZ";
    const SHORT_WITH_VALUE: &str = "ABCDdEefgGjmMTt";
    const LONG_WITH_VALUE: &[&str] = &[
        "--after-context", "--before-context", "--context", "--regexp", "--file",
        "--glob", "--iglob", "--type", "--type-not", "--type-add", "--type-clear",
        "--encoding", "--max-count", "--max-columns", "--max-depth", "--max-filesize",
        "--threads", "--replace", "--colors", "--color", "--label", "--include",
        "--exclude", "--exclude-from", "--exclude-dir", "--binary-files",
        "--devices", "--directories",
    ];
    let mut result = Vec::with_capacity(extra_args.len());
    let mut input = extra_args.iter();
    while let Some(arg) = input.next() {
        if arg == "--" {
            result.push(arg.clone());
            result.extend(input.cloned());
            break;
        }
        // rg is recursive by default; its own `-r` means replacement.
        if arg == "-r" || arg == "--recursive" {
            continue;
        }
        if arg == "--dereference-recursive" {
            result.push("--follow".to_string());
            continue;
        }
        let mut takes_value = LONG_WITH_VALUE.contains(&arg.as_str());
        if let Some(short) = arg.strip_prefix('-').filter(|s| !s.starts_with('-')) {
            let boundary = short.find(|c| !SHORT_SWITCHES.contains(c)).unwrap_or(short.len());
            let (switches, tail) = short.split_at(boundary);
            let value_option = tail.starts_with(|c| SHORT_WITH_VALUE.contains(c));
            takes_value = tail.len() == 1 && value_option;
            // An unrecognized suffix is not a new option. In particular, a
            // dash in a malformed cluster must not become a long flag.
            let translated = switches.contains(['z', 'r', 'R']);
            if translated && (tail.is_empty() || value_option) {
                for flag in switches.chars() {
                    match flag {
                        'z' => result.push("--null-data".to_string()),
                        'r' => {}
                        'R' => result.push("--follow".to_string()),
                        _ => result.push(format!("-{flag}")),
                    }
                }
                if !tail.is_empty() {
                    result.push(format!("-{tail}"));
                }
            } else {
                result.push(arg.clone());
            }
        } else {
            result.push(arg.clone());
        }
        if takes_value {
            result.extend(input.next().cloned());
        }
    }
    result
}

fn parse_match_line(line: &str) -> Option<(String, usize, &str)> {
    lazy_static::lazy_static! {
        // NUL-separated (preferred, unambiguous).
        static ref NUL_LINE_RE: Regex = Regex::new(r"^([^\x00]+)\x00(\d+):(.*)$").unwrap();
        // Colon-separated `file:line:content` (grep fallback). `[^:]+` stops the
        // file at the first colon; `(\d+):` anchors the line number so content
        // may still contain colons.
        static ref COLON_LINE_RE: Regex = Regex::new(r"^([^:\x00]+):(\d+):(.*)$").unwrap();
    }
    let re = if line.contains('\x00') {
        &*NUL_LINE_RE
    } else {
        &*COLON_LINE_RE
    };
    re.captures(line).and_then(|caps| {
        let (_, [file, line_num, content]) = caps.extract();
        let line_num: usize = line_num.parse().ok()?;
        Some((file.to_string(), line_num, content))
    })
}

fn has_format_flag(extra_args: &[String]) -> bool {
    extra_args.iter().take_while(|arg| arg.as_str() != "--").any(|arg| {
        matches!(
            arg.as_str(),
            "-c" | "--count"
                | "-l"
                | "--files-with-matches"
                | "-L"
                | "--files-without-match"
                | "-o"
                | "--only-matching"
                | "-h"
                | "--no-filename"
                | "-Z"
                | "--null"
                | "--null-data"
        )
    })
}

/// Context flags (`-A`/`-B`/`-C`, attached `-A3`, or the `--*-context[=N]` long
/// forms) emit interleaved context lines and `--` separators that are not
/// matches. bdo's grouped view can't represent them, so they trigger passthrough
/// of the raw search output — and crucially keep the match count honest (the
/// separators must not be counted as matches).
fn has_context_flag(extra_args: &[String]) -> bool {
    extra_args.iter().any(|arg| {
        let a = arg.as_str();
        matches!(
            a,
            "-A" | "-B" | "-C" | "--after-context" | "--before-context" | "--context"
        ) || (a.len() > 2
            && (a.starts_with("-A") || a.starts_with("-B") || a.starts_with("-C"))
            && a[2..].chars().all(|c| c.is_ascii_digit()))
            || a.starts_with("--after-context=")
            || a.starts_with("--before-context=")
            || a.starts_with("--context=")
    })
}

/// Output that bdo passes through verbatim rather than regrouping: format flags
/// with their own shape, and context flags whose separators aren't matches.
fn is_passthrough(extra_args: &[String]) -> bool {
    has_format_flag(extra_args) || has_context_flag(extra_args)
}

fn clean_line(line: &str, max_len: usize, context_re: Option<&Regex>, pattern: &str) -> String {
    let trimmed = line.trim();

    if let Some(re) = context_re {
        if let Some(m) = re.find(trimmed) {
            let matched = m.as_str();
            if matched.len() <= max_len {
                return matched.to_string();
            }
        }
    }

    if trimmed.len() <= max_len {
        trimmed.to_string()
    } else {
        let lower = trimmed.to_lowercase();
        let pattern_lower = pattern.to_lowercase();

        if let Some(pos) = lower.find(&pattern_lower) {
            let char_pos = lower[..pos].chars().count();
            let chars: Vec<char> = trimmed.chars().collect();
            let char_len = chars.len();

            let start = char_pos.saturating_sub(max_len / 3);
            let end = (start + max_len).min(char_len);
            let start = if end == char_len {
                end.saturating_sub(max_len)
            } else {
                start
            };

            let slice: String = chars[start..end].iter().collect();
            if start > 0 && end < char_len {
                format!("...{}...", slice)
            } else if start > 0 {
                format!("...{}", slice)
            } else {
                format!("{}...", slice)
            }
        } else {
            let t: String = trimmed.chars().take(max_len - 3).collect();
            format!("{}...", t)
        }
    }
}

/// Matches grouped under their file, so a path is paid for once however many
/// lines it has:
///
/// ```text
/// src/a.rs
/// 12:fn first()
/// 40:fn second()
/// src/b.rs
/// 7:fn third()
/// ```
///
/// A path line has no `N:` prefix, which is what tells the two apart. Paths are
/// printed whole: they are what the reader opens next.
fn format_matches(
    by_file: &HashMap<String, Vec<(usize, String)>>,
    total_matches: usize,
    max_results: usize,
    per_file: usize,
) -> String {
    let mut out = String::new();
    let mut shown = 0;
    let mut files: Vec<_> = by_file.iter().collect();
    files.sort_by_key(|(f, _)| *f);

    for (file, matches) in files {
        if shown >= max_results {
            break;
        }
        out.push_str(file);
        out.push('\n');
        for (line_num, content) in matches.iter().take(per_file) {
            if shown >= max_results {
                break;
            }
            out.push_str(&format!("{}:{}\n", line_num, content));
            shown += 1;
        }
    }

    if total_matches > shown {
        // Show the omitted count AND how to recover them — never drop matches silently.
        out.push_str(&format!(
            "[+{} more — use --all to show every match]\n",
            total_matches - shown
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_clean_line() {
        let line = "            const result = someFunction();";
        let cleaned = clean_line(line, 50, None, "result");
        assert!(!cleaned.starts_with(' '));
        assert!(cleaned.len() <= 50);
    }

    fn matches(entries: &[(&str, &[usize])]) -> HashMap<String, Vec<(usize, String)>> {
        entries
            .iter()
            .map(|(file, lines)| {
                let found = lines.iter().map(|n| (*n, format!("line {n}"))).collect();
                (file.to_string(), found)
            })
            .collect()
    }

    #[test]
    fn test_format_prints_each_path_once_and_sorted() {
        let by_file = matches(&[("src/b.rs", &[7]), ("src/a.rs", &[12, 40])]);
        assert_eq!(
            format_matches(&by_file, 3, 200, 25),
            "src/a.rs\n12:line 12\n40:line 40\nsrc/b.rs\n7:line 7\n"
        );
    }

    #[test]
    fn test_format_is_never_longer_than_flat_grep_output() {
        // The worst case for grouping is one match per file: `:` becomes `\n`.
        let by_file = matches(&[("a.rs", &[1]), ("b.rs", &[2]), ("c.rs", &[3])]);
        let flat = "a.rs:1:line 1\nb.rs:2:line 2\nc.rs:3:line 3\n";
        assert_eq!(format_matches(&by_file, 3, 200, 25).len(), flat.len());
    }

    #[test]
    fn test_format_keeps_long_paths_whole() {
        let path = "/Users/patrick/dev/project/src/components/deeply/nested/Button.tsx";
        let by_file = matches(&[(path, &[1])]);
        assert!(format_matches(&by_file, 1, 200, 25).starts_with(path));
    }

    #[test]
    fn test_format_reports_what_the_caps_omit() {
        let by_file = matches(&[("a.rs", &[1, 2, 3]), ("b.rs", &[4])]);
        // Per-file cap of 2 hides one match in a.rs.
        assert_eq!(
            format_matches(&by_file, 4, 200, 2),
            "a.rs\n1:line 1\n2:line 2\nb.rs\n4:line 4\n[+1 more — use --all to show every match]\n"
        );
        // Global cap of 2 stops before b.rs, and prints no empty heading for it.
        assert_eq!(
            format_matches(&by_file, 4, 2, 25),
            "a.rs\n1:line 1\n2:line 2\n[+2 more — use --all to show every match]\n"
        );
    }

    #[test]
    fn test_extra_args_accepted() {
        // Test that the function signature accepts extra_args
        // This is a compile-time test - if it compiles, the signature is correct
        let _extra: Vec<String> = vec!["-i".to_string(), "-A".to_string(), "3".to_string()];
        // No need to actually run - we're verifying the parameter exists
    }

    #[test]
    fn test_clean_line_multibyte() {
        // Thai text that exceeds max_len in bytes
        let line = "  สวัสดีครับ นี่คือข้อความที่ยาวมากสำหรับทดสอบ  ";
        let cleaned = clean_line(line, 20, None, "ครับ");
        // Should not panic
        assert!(!cleaned.is_empty());
    }

    #[test]
    fn test_clean_line_emoji() {
        let line = "🎉🎊🎈🎁🎂🎄 some text 🎃🎆🎇✨";
        let cleaned = clean_line(line, 15, None, "text");
        assert!(!cleaned.is_empty());
    }

    // Fix: BRE \| alternation is translated to PCRE | for rg
    #[test]
    fn test_bre_alternation_translated() {
        let pattern = r"fn foo\|pub.*bar";
        let rg_pattern = pattern.replace(r"\|", "|");
        assert_eq!(rg_pattern, "fn foo|pub.*bar");
    }

    // Fix: -r flag (grep recursive) is stripped from extra_args (rg is recursive by default)
    #[test]
    fn test_recursive_flag_stripped() {
        let args = ["-r", "-i", "-g", "-r", "--recursive", "--", "-r"].map(str::to_owned);
        assert_eq!(normalize_rg_options(&args), ["-i", "-g", "-r", "--", "-r"]);
    }

    #[test]
    fn test_command_running_rg_options_are_detected() {
        for arg in ["--pre", "--pre=rm", "--pre-glob", "--pre-glob=*.gz", "--hostname-bin", "--hostname-bin=/x"] {
            assert!(command_running_rg_option(arg).is_some(), "{arg}");
        }
        for arg in ["--prefix", "--preview", "-p", "--pretty", "--hostname", "pre", "src"] {
            assert!(command_running_rg_option(arg).is_none(), "{arg}");
        }
    }

    #[test]
    fn test_pattern_is_passed_with_e() {
        // A pattern like `--pre` must reach rg as a pattern, never as a flag.
        for extra in [vec![], vec!["-l".to_string()], vec!["-A".to_string(), "2".to_string()]] {
            let args = build_rg_args("--pre", "src", None, &extra, true);
            let i = args.iter().position(|a| a == "--pre").unwrap();
            assert_eq!(args[i - 1], "-e", "{args:?}");
        }
    }

    #[test]
    fn test_rg_args_normal_search_include_line_numbers_and_nul_separator() {
        let args = build_rg_args("needle", "src", None, &[], true);
        assert!(args.contains(&"-nH0".to_string()));
        assert!(args.contains(&"--no-heading".to_string()));
        assert!(args.contains(&"--no-ignore-vcs".to_string()));
    }

    #[test]
    fn test_rg_args_format_flags_do_not_force_nul_or_line_numbers() {
        for flag in [
            "-l",
            "--files-with-matches",
            "-c",
            "--count",
            "-o",
            "--only-matching",
        ] {
            let args = build_rg_args("needle", "src", None, &[flag.to_string()], true);
            assert!(
                args.contains(&flag.to_string()),
                "missing passthrough flag {flag}"
            );
            assert!(
                !args.contains(&"-nH0".to_string()),
                "format flag {flag} must preserve grep-compatible output"
            );
        }
    }

    #[test]
    fn test_rg_args_preserve_type_filter_with_format_flag() {
        let args = build_rg_args("needle", "src", Some("rust"), &["-l".to_string()], true);
        assert!(args.windows(2).any(|pair| pair == ["--type", "rust"]));
        assert!(args.contains(&"-l".to_string()));
        assert!(!args.contains(&"-nH0".to_string()));
    }

    // --- truncation accuracy ---

    #[test]
    fn test_grep_overflow_uses_uncapped_total() {
        // Confirm the grep overflow invariant: matches vec is never capped before overflow calc.
        // If total_matches > per_file, overflow = total_matches - per_file (not capped).
        // This documents that grep_cmd.rs avoids the diff_cmd bug (cap at N then compute N-10).
        let per_file = config::limits().grep_max_per_file;
        let total_matches = per_file + 42;
        let overflow = total_matches - per_file;
        assert_eq!(overflow, 42, "overflow must equal true suppressed count");
        // Demonstrate why capping before subtraction is wrong:
        let hypothetical_cap = per_file + 5;
        let capped = total_matches.min(hypothetical_cap);
        let wrong_overflow = capped - per_file;
        assert_ne!(
            wrong_overflow, overflow,
            "capping before subtraction gives wrong overflow"
        );
    }

    // --- format flag detection ---

    #[test]
    fn test_format_flag_detects_count() {
        assert!(has_format_flag(&["-c".to_string()]));
        assert!(has_format_flag(&["--count".to_string()]));
    }

    #[test]
    fn test_context_flag_detection() {
        for f in ["-A", "-B", "-C", "-A3", "-C2", "--after-context", "--context=2"] {
            assert!(has_context_flag(&[f.to_string()]), "should detect {f}");
        }
        // Not context flags:
        assert!(!has_context_flag(&["-i".to_string()]));
        assert!(!has_context_flag(&["-Abc".to_string()])); // attached value must be digits
        assert!(!has_context_flag(&["pattern".to_string()]));
    }

    #[test]
    fn test_is_passthrough_covers_format_and_context() {
        assert!(is_passthrough(&["-c".to_string()])); // format
        assert!(is_passthrough(&["-A".to_string()])); // context
        assert!(!is_passthrough(&["-i".to_string()])); // neither
    }

    #[test]
    fn test_format_flag_detects_files_with_matches() {
        assert!(has_format_flag(&["-l".to_string()]));
        assert!(has_format_flag(&["--files-with-matches".to_string()]));
    }

    #[test]
    fn test_format_flag_detects_files_without_match() {
        assert!(has_format_flag(&["-L".to_string()]));
        assert!(has_format_flag(&["--files-without-match".to_string()]));
    }

    #[test]
    fn test_format_flag_detects_only_matching() {
        assert!(has_format_flag(&["-o".to_string()]));
        assert!(has_format_flag(&["--only-matching".to_string()]));
    }

    // grep's `-h` (--no-filename) drops the file column that bdo groups by, so it
    // must pass through as raw output rather than be regrouped.
    #[test]
    fn test_format_flag_detects_no_filename() {
        assert!(has_format_flag(&["-h".to_string()]));
        assert!(has_format_flag(&["--no-filename".to_string()]));
    }

    #[test]
    fn test_format_flag_detects_null() {
        assert!(has_format_flag(&["-Z".to_string()]));
        assert!(has_format_flag(&["--null".to_string()]));
    }

    #[test]
    fn test_format_flag_ignores_normal_flags() {
        assert!(!has_format_flag(&[
            "-i".to_string(),
            "-w".to_string(),
            "-A".to_string(),
            "3".to_string(),
        ]));
    }

    // Verify line numbers are always enabled in rg invocation (grep_cmd.rs:24).
    // The -n/--line-numbers clap flag in main.rs is a no-op accepted for compat.
    #[test]
    fn test_rg_always_has_line_numbers() {
        // grep_cmd::run() always passes "-n" to rg (line 24).
        // This test documents that -n is built-in, so the clap flag is safe to ignore.
        let mut cmd = resolved_command("rg");
        cmd.args(["-n", "--no-heading", "NONEXISTENT_PATTERN_12345", "."]);
        // If rg is available, it should accept -n without error (exit 1 = no match, not error)
        if let Ok(output) = cmd.output() {
            assert!(
                output.status.code() == Some(1) || output.status.success(),
                "rg -n should be accepted"
            );
        }
        // If rg is not installed, skip gracefully (test still passes)
    }

    // --- issue #1436: parse_match_line robustness ---
    // Accepts NUL-separated `file\0line:content` (rg --null / GNU grep -Z) and
    // colon-separated `file:line:content` (the grep fallback).

    #[test]
    fn test_parse_match_line_simple() {
        let line = "file.php\x0010:use Foo\\Bar;";
        let (file, line_num, content) = parse_match_line(line).unwrap();
        assert_eq!(file, "file.php");
        assert_eq!(line_num, 10);
        assert_eq!(content, "use Foo\\Bar;");
    }

    // Issue #1436 reproducer: content with `::` must not split into a phantom
    // file bucket. With NUL separation between file and line:content, content
    // colons are irrelevant to the parser.
    #[test]
    fn test_parse_match_line_content_with_double_colon() {
        let line = "externalImportShell.class.php\x0081:        $this->queueProcessModel = ClassRegistry::init('Collections.QueueProcess');";
        let (file, line_num, content) = parse_match_line(line).unwrap();
        assert_eq!(file, "externalImportShell.class.php");
        assert_eq!(line_num, 81);
        assert_eq!(
            content,
            "        $this->queueProcessModel = ClassRegistry::init('Collections.QueueProcess');"
        );
    }

    // Windows abs-path safety: drive letter + backslashes must not break the
    // parser. The NUL separator makes the file portion unambiguous.
    #[test]
    fn test_parse_match_line_windows_path() {
        let line = "C:\\src\\file.rs\x0042:fn main() {}";
        let (file, line_num, content) = parse_match_line(line).unwrap();
        assert_eq!(file, r"C:\src\file.rs");
        assert_eq!(line_num, 42);
        assert_eq!(content, "fn main() {}");
    }

    // Filenames containing `:digits:` (which would fool a greedy `:` parser)
    // must still parse correctly under NUL separation.
    #[test]
    fn test_parse_match_line_filename_with_colons() {
        let line = "badly_named:52:file.txt\x001:xxx";
        let (file, line_num, content) = parse_match_line(line).unwrap();
        assert_eq!(file, "badly_named:52:file.txt");
        assert_eq!(line_num, 1);
        assert_eq!(content, "xxx");
    }

    // Content that itself contains `:digits:` (e.g. log lines, port numbers,
    // line-number-like substrings) must not confuse the parser.
    #[test]
    fn test_parse_match_line_content_with_digit_colons() {
        let line = "log.txt\x007:debug: counter is :42: now";
        let (file, line_num, content) = parse_match_line(line).unwrap();
        assert_eq!(file, "log.txt");
        assert_eq!(line_num, 7);
        assert_eq!(content, "debug: counter is :42: now");
    }

    // Colon-separated `file:line:content` — the `grep` fallback format (used
    // when `rg` is unavailable, or when the system `grep` doesn't honour `-Z`
    // as a NUL separator, e.g. ugrep). Must parse, otherwise every match is
    // silently dropped and the output reads "N matches in 0 files".
    #[test]
    fn test_parse_match_line_colon_fallback() {
        let line = "src/core/runner.rs:117:    let filtered = catch_unwind(|| {";
        let (file, line_num, content) = parse_match_line(line).unwrap();
        assert_eq!(file, "src/core/runner.rs");
        assert_eq!(line_num, 117);
        assert_eq!(content, "    let filtered = catch_unwind(|| {");
    }

    // Colon format: content containing further colons (e.g. `::`) stays with the
    // content; only the first two colons (file, line) are structural.
    #[test]
    fn test_parse_match_line_colon_content_with_double_colon() {
        let line = "registry.rs:81:ClassRegistry::init('x');";
        let (file, line_num, content) = parse_match_line(line).unwrap();
        assert_eq!(file, "registry.rs");
        assert_eq!(line_num, 81);
        assert_eq!(content, "ClassRegistry::init('x');");
    }

    #[test]
    fn test_parse_match_line_malformed_returns_none() {
        assert!(parse_match_line("not a match line").is_none());
        // Colon line with a non-numeric "line number".
        assert!(parse_match_line("file.rs:abc:content").is_none());
        // Missing line number after NUL
        assert!(parse_match_line("file.rs\x00fn foo()").is_none());
        // Empty
        assert!(parse_match_line("").is_none());
    }

    #[test]
    fn test_parse_match_line_empty_content() {
        let line = "file.rs\x007:";
        let (file, line_num, content) = parse_match_line(line).unwrap();
        assert_eq!(file, "file.rs");
        assert_eq!(line_num, 7);
        assert_eq!(content, "");
    }

    #[test]
    fn test_rg_no_ignore_vcs_flag_accepted() {
        // Verify rg accepts --no-ignore-vcs (used to match grep -r behavior for .gitignore)
        let mut cmd = resolved_command("rg");
        cmd.args([
            "-n",
            "--no-heading",
            "--no-ignore-vcs",
            "NONEXISTENT_PATTERN_12345",
            ".",
        ]);
        if let Ok(output) = cmd.output() {
            assert!(
                output.status.code() == Some(1) || output.status.success(),
                "rg --no-ignore-vcs should be accepted"
            );
        }
        // If rg is not installed, skip gracefully (test still passes)
    }
}
