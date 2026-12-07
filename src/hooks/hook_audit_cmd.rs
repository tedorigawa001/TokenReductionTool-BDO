//! Audits hook activity logs to show what commands were rewritten and when.

use crate::core::time;
use crate::core::utils::display_safe;
use anyhow::{Context, Result};
use std::collections::HashMap;
use std::path::PathBuf;

/// Default log file location, honoring `BDO_AUDIT_DIR`. Shared by the audit
/// writer (`hook_cmd::audit_log_inner`) and reader so both resolve the same path.
///
/// `None` when there is no home directory. The log is not written to a shared
/// directory such as `/tmp` instead: another user could create the
/// directories on its path, and `O_NOFOLLOW` guards only the last component.
pub(crate) fn default_log_path() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("BDO_AUDIT_DIR") {
        return Some(PathBuf::from(dir).join("hook-audit.log"));
    }
    let home = std::env::var_os("HOME")
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
        .or_else(dirs::home_dir)?;
    Some(home.join(".local/share/bdo").join("hook-audit.log"))
}

/// The audit log grows with every hook call. Only its last part is read.
const MAX_LOG_READ: u64 = 16 * 1024 * 1024;

/// The text of the log's last [`MAX_LOG_READ`] bytes, from the first whole
/// line. A regular file only: a FIFO or device at the path is refused, and
/// opening it does not wait.
fn read_log_tail(path: &std::path::Path) -> Result<(String, bool)> {
    use std::io::{Read, Seek, SeekFrom};
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK);
    }
    let mut file = options
        .open(path)
        .with_context(|| format!("Failed to open {}", path.display()))?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        anyhow::bail!("{} is not a regular file", path.display());
    }
    let len = metadata.len();
    let cut = len > MAX_LOG_READ;
    if cut {
        // Include one byte of lookbehind: if it is a newline the entire
        // first record in the window is intact.
        file.seek(SeekFrom::Start(len - MAX_LOG_READ - 1))?;
    }
    let mut bytes = Vec::new();
    file.take(MAX_LOG_READ + u64::from(cut))
        .read_to_end(&mut bytes)?;
    let start = if cut {
        bytes
            .iter()
            .position(|&b| b == b'\n')
            .map_or(bytes.len(), |i| i + 1)
    } else {
        0
    };
    Ok((String::from_utf8_lossy(&bytes[start..]).into_owned(), cut))
}

/// A single parsed audit log entry.
struct AuditEntry {
    timestamp: String,
    action: String,
    original_cmd: String,
    _rewritten_cmd: String,
}

/// Parse a single log line: "timestamp | action | original_cmd | rewritten_cmd"
fn parse_line(line: &str) -> Option<AuditEntry> {
    let parts: Vec<&str> = line.splitn(4, " | ").collect();
    if parts.len() < 3 {
        return None;
    }
    Some(AuditEntry {
        timestamp: parts[0].to_string(),
        action: parts[1].to_string(),
        original_cmd: parts[2].to_string(),
        _rewritten_cmd: parts.get(3).unwrap_or(&"-").to_string(),
    })
}

/// Extract the base command (first 1-2 words) for grouping.
fn base_command(cmd: &str) -> String {
    // Strip env var prefixes (FOO=bar ...)
    let stripped = cmd
        .split_whitespace()
        .skip_while(|w| w.contains('='))
        .collect::<Vec<_>>();

    match stripped.len() {
        0 => cmd.to_string(),
        1 => stripped[0].to_string(),
        _ => format!("{} {}", stripped[0], stripped[1]),
    }
}

/// Filter entries to those within the last N days.
fn filter_since_days(entries: &[AuditEntry], days: u64) -> Vec<&AuditEntry> {
    if days == 0 {
        return entries.iter().collect();
    }

    let cutoff = time::days_ago(i64::try_from(days).unwrap_or(i64::MAX));

    entries
        .iter()
        .filter(|e| entry_instant(&e.timestamp).is_some_and(|at| at >= cutoff))
        .collect()
}

/// When an entry was logged. The hook writes UTC with a `Z`; versions up to
/// 0.50.8 wrote the local clock with no offset, read here in the local zone.
fn entry_instant(timestamp: &str) -> Option<jiff::Timestamp> {
    time::parse(timestamp).or_else(|| time::parse_naive_local(timestamp))
}

pub fn run(since_days: u64, verbose: u8) -> Result<()> {
    let Some(log_path) = default_log_path() else {
        println!("No audit log: no home directory (HOME is not set) and BDO_AUDIT_DIR is unset.");
        return Ok(());
    };

    if !log_path.exists() {
        println!("No audit log found at {}", log_path.display());
        println!("Enable audit mode: export BDO_HOOK_AUDIT=1 in your shell, then use Claude Code.");
        return Ok(());
    }

    let (content, cut) = read_log_tail(&log_path)?;
    if cut {
        println!(
            "(audit log over {} MiB: only its last {} MiB is read)",
            MAX_LOG_READ / (1024 * 1024),
            MAX_LOG_READ / (1024 * 1024)
        );
    }

    let entries: Vec<AuditEntry> = content.lines().filter_map(parse_line).collect();

    if entries.is_empty() {
        println!("Audit log is empty.");
        return Ok(());
    }

    let filtered = filter_since_days(&entries, since_days);

    if filtered.is_empty() {
        println!("No entries in the last {} days.", since_days);
        return Ok(());
    }

    // Count by action
    let mut action_counts: HashMap<&str, usize> = HashMap::new();
    let mut cmd_counts: HashMap<String, usize> = HashMap::new();

    for entry in &filtered {
        *action_counts.entry(&entry.action).or_insert(0) += 1;
        if entry.action == "rewrite" {
            *cmd_counts
                .entry(base_command(&entry.original_cmd))
                .or_insert(0) += 1;
        }
    }

    let total = filtered.len();
    let rewrites = action_counts.get("rewrite").copied().unwrap_or(0);
    let skips = total - rewrites;
    let rewrite_pct = if total > 0 {
        rewrites as f64 / total as f64 * 100.0
    } else {
        0.0
    };
    let skip_pct = if total > 0 {
        skips as f64 / total as f64 * 100.0
    } else {
        0.0
    };

    // Period label
    let period = if since_days == 0 {
        "all time".to_string()
    } else {
        format!("last {} days", since_days)
    };

    println!("Hook Audit ({})", period);
    println!("{}", "─".repeat(30));
    println!("Total invocations: {}", total);
    println!("Rewrites:          {} ({:.1}%)", rewrites, rewrite_pct);
    println!("Skips:             {} ({:.1}%)", skips, skip_pct);

    // Skip breakdown
    let skip_actions: Vec<(&str, usize)> = action_counts
        .iter()
        .filter(|(k, _)| k.starts_with("skip:"))
        .map(|(k, v)| (*k, *v))
        .collect();

    if !skip_actions.is_empty() {
        let mut sorted_skips = skip_actions;
        sorted_skips.sort_by_key(|b| std::cmp::Reverse(b.1));
        for (action, count) in &sorted_skips {
            let reason = display_safe(action.strip_prefix("skip:").unwrap_or(action));
            let width = reason.chars().count();
            println!("  {}:{}{}", reason, " ".repeat(14 - width.min(13)), count);
        }
    }

    // Top commands (rewrites only)
    if !cmd_counts.is_empty() {
        let mut sorted_cmds: Vec<_> = cmd_counts.iter().collect();
        sorted_cmds.sort_by(|a, b| b.1.cmp(a.1));
        let top: Vec<String> = sorted_cmds
            .iter()
            .take(5)
            .map(|(cmd, count)| format!("{} ({})", display_safe(cmd), count))
            .collect();
        println!("Top commands: {}", top.join(", "));
    }

    if verbose > 0 {
        println!("\nLog: {}", log_path.display());
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_tail_keeps_whole_first_line_only() {
        use std::io::Write;
        for (prefix, keep) in [(b"old\n", true), (b"part", false)] {
            let mut log = tempfile::NamedTempFile::new().unwrap();
            log.write_all(prefix).unwrap();
            log.write_all(b"first\nsecond\n").unwrap();
            log.as_file()
                .set_len(MAX_LOG_READ + prefix.len() as u64)
                .unwrap();
            let (tail, cut) = read_log_tail(log.path()).unwrap();
            assert!(cut);
            assert_eq!(tail.starts_with("first\n"), keep);
            assert!(tail.starts_with(if keep { "first\nsecond\n" } else { "second\n" }));
        }
    }

    #[test]
    fn test_parse_line_rewrite() {
        let line = "2026-02-16T14:30:01Z | rewrite | git status | bdo git status";
        let entry = parse_line(line).unwrap();
        assert_eq!(entry.action, "rewrite");
        assert_eq!(entry.original_cmd, "git status");
        assert_eq!(entry._rewritten_cmd, "bdo git status");
    }

    #[test]
    fn test_parse_line_skip() {
        let line = "2026-02-16T14:30:02Z | skip:no_match | echo hello | -";
        let entry = parse_line(line).unwrap();
        assert_eq!(entry.action, "skip:no_match");
        assert_eq!(entry.original_cmd, "echo hello");
    }

    #[test]
    fn test_parse_line_invalid() {
        assert!(parse_line("garbage").is_none());
        assert!(parse_line("").is_none());
    }

    #[test]
    fn test_base_command_simple() {
        assert_eq!(base_command("git status"), "git status");
        assert_eq!(base_command("cargo test --nocapture"), "cargo test");
    }

    #[test]
    fn test_base_command_with_env() {
        assert_eq!(base_command("GIT_PAGER=cat git status"), "git status");
        assert_eq!(base_command("NODE_ENV=test CI=1 npx vitest"), "npx vitest");
    }

    #[test]
    fn test_base_command_single_word() {
        assert_eq!(base_command("ls"), "ls");
        assert_eq!(base_command("pytest"), "pytest");
    }

    fn make_entry(action: &str, cmd: &str) -> AuditEntry {
        AuditEntry {
            timestamp: "2026-02-16T14:30:00Z".to_string(),
            action: action.to_string(),
            original_cmd: cmd.to_string(),
            _rewritten_cmd: "-".to_string(),
        }
    }

    #[test]
    fn test_filter_since_days_zero_returns_all() {
        let entries = vec![
            make_entry("rewrite", "git status"),
            make_entry("skip:no_match", "echo hi"),
        ];
        let result = filter_since_days(&entries, 0);
        assert_eq!(result.len(), 2);
    }

    #[test]
    fn test_token_savings() {
        // Simulate what rtk hook-audit would output vs raw log dump
        let raw_log = r#"2026-02-16T14:30:01Z | rewrite | git status | bdo git status
2026-02-16T14:30:02Z | skip:no_match | echo hello | -
2026-02-16T14:30:03Z | rewrite | cargo test | rtk cargo test
2026-02-16T14:30:04Z | skip:already_rtk | rtk git log | -
2026-02-16T14:30:05Z | rewrite | git log --oneline -10 | rtk git log --oneline -10
2026-02-16T14:30:06Z | rewrite | gh pr view 42 | rtk gh pr view 42
2026-02-16T14:30:07Z | skip:no_match | mkdir -p foo | -
2026-02-16T14:30:08Z | rewrite | cargo clippy --all-targets | rtk cargo clippy --all-targets"#;

        let entries: Vec<AuditEntry> = raw_log.lines().filter_map(parse_line).collect();
        assert_eq!(entries.len(), 8);

        let rewrites = entries.iter().filter(|e| e.action == "rewrite").count();
        assert_eq!(rewrites, 5);

        let skips = entries
            .iter()
            .filter(|e| e.action.starts_with("skip:"))
            .count();
        assert_eq!(skips, 3);

        // Compact output would be ~10 lines vs 8 raw lines — savings test:
        // The purpose of hook-audit is metrics, not filtering, so savings are moderate
        let input_tokens: usize = raw_log.split_whitespace().count();
        // Simulated compact output
        let compact = format!(
            "Hook Audit (all time)\nTotal: {}\nRewrites: {} ({:.1}%)\nSkips: {} ({:.1}%)\nTop: git status (1), cargo test (1)",
            entries.len(),
            rewrites,
            rewrites as f64 / entries.len() as f64 * 100.0,
            skips,
            skips as f64 / entries.len() as f64 * 100.0,
        );
        let output_tokens: usize = compact.split_whitespace().count();
        let savings = 100.0 - (output_tokens as f64 / input_tokens as f64 * 100.0);
        assert!(
            savings >= 30.0,
            "Expected >=30% savings for audit summary, got {:.1}%",
            savings
        );
    }
}
