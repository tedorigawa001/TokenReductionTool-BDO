//! Token savings tracking and analytics system.
//!
//! This module provides comprehensive tracking of Bushido command executions,
//! recording token savings, execution times, and providing aggregation APIs
//! for daily/weekly/monthly statistics.
//!
//! # Architecture
//!
//! - Storage: SQLite database (~/.local/share/bdo/history.db)
//! - Retention: 90-day automatic cleanup
//! - Redaction: known secret formats are masked before persistence (see [`crate::core::redact`])
//! - Metrics: Input/output tokens, savings %, execution time
//!
//! # Quick Start
//!
//! ```no_run
//! use rtk::tracking::{TimedExecution, Tracker};
//!
//! // Track a command execution
//! let timer = TimedExecution::start();
//! let input = "raw output";
//! let output = "filtered output";
//! timer.track("ls -la", "bdo ls", input, output);
//!
//! // Query statistics
//! let tracker = Tracker::new().unwrap();
//! let summary = tracker.get_summary().unwrap();
//! println!("Saved {} tokens", summary.total_saved);
//! ```
//!
//! See [docs/tracking.md](../docs/tracking.md) for full documentation.

use super::time;
use anyhow::{Context, Result};
use jiff::Timestamp;
use rusqlite::{params, Connection};
use serde::Serialize;
use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Instant;

// ── Project path helpers ── // added: project-scoped tracking support

/// Get the canonical project path string for the current working directory.
fn current_project_path_string() -> String {
    std::env::current_dir()
        .ok()
        .and_then(|p| p.canonicalize().ok())
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default()
}

/// Best-effort detection of the AI agent that invoked bdo, for `bdo gain
/// --by-agent` attribution. An explicit `BDO_AGENT` wins; otherwise sniff the
/// agent's ambient env vars (the rewritten command inherits them). Returns an
/// empty string for "unknown / direct" (e.g. a human shell). No command or hook
/// changes needed — the agents already export these.
pub fn detect_agent() -> String {
    let explicit = std::env::var("BDO_AGENT").ok();
    let keys: Vec<String> = std::env::vars_os()
        .map(|(k, _)| k.to_string_lossy().into_owned())
        .collect();
    classify_agent(explicit.as_deref(), &keys)
}

/// Pure classifier behind [`detect_agent`], split out so tests don't have to
/// mutate process-global env vars (racy under the parallel test runner).
fn classify_agent(explicit: Option<&str>, env_keys: &[String]) -> String {
    if let Some(a) = explicit {
        let a = a.trim();
        if !a.is_empty() {
            return a.to_string();
        }
    }
    let has = |name: &str| env_keys.iter().any(|k| k == name);
    let has_prefix = |p: &str| env_keys.iter().any(|k| k.starts_with(p));
    if has("CLAUDECODE") || has_prefix("CLAUDE_CODE") {
        "claude".to_string()
    } else if has("CODEX_THREAD_ID") || has("CODEX_SESSION_ID") {
        // Runtime markers observed in Codex agent shells. Configuration-only
        // variables such as CODEX_HOME must not classify a human shell as Codex.
        "codex".to_string()
    } else if has_prefix("ANTIGRAVITY") {
        // Google Antigravity (Gemini's successor IDE): its agent shell exports
        // ANTIGRAVITY_AGENT=1 plus ANTIGRAVITY_{TRAJECTORY,CONVERSATION,…}_ID.
        // Checked before GEMINI_CLI — Antigravity shares ~/.gemini on disk but
        // its shell env carries no GEMINI_CLI* variables.
        "antigravity".to_string()
    } else if has_prefix("GEMINI_CLI") {
        "gemini".to_string()
    } else if has_prefix("CURSOR") {
        "cursor".to_string()
    } else if has_prefix("GH_COPILOT") || has_prefix("COPILOT") {
        "copilot".to_string()
    } else {
        String::new()
    }
}

/// Build SQL filter params for project-scoped queries.
/// Returns (exact_match, glob_prefix) for WHERE clause.
/// Uses GLOB instead of LIKE to avoid `_` and `%` in paths acting as wildcards. // changed: GLOB
fn project_filter_params(project_path: Option<&str>) -> (Option<String>, Option<String>) {
    match project_path {
        Some(p) => (
            Some(p.to_string()),
            Some(format!("{}{}*", glob_literal(p), std::path::MAIN_SEPARATOR)),
        ),
        None => (None, None),
    }
}

/// `text` as a literal in an SQLite GLOB pattern: `*`, `?` and `[` each go in
/// a one-character class. A project at `/w/a*` must not match `/w/abc/…`.
fn glob_literal(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '*' | '?' | '[' => {
                out.push('[');
                out.push(c);
                out.push(']');
            }
            _ => out.push(c),
        }
    }
    out
}

use super::constants::{BDO_DATA_DIR, HISTORY_DB};

/// Main tracking interface for recording and querying command history.
///
/// Manages SQLite database connection and provides methods for:
/// - Recording command executions with token counts and timing
/// - Querying aggregated statistics (summary, daily, weekly, monthly)
/// - Retrieving recent command history
///
/// # Database Location
///
/// - Linux: `~/.local/share/bdo/history.db`
/// - macOS: `~/Library/Application Support/bdo/history.db`
/// - Windows: `%APPDATA%\bdo\history.db`
///
/// # Examples
///
/// ```no_run
/// use rtk::tracking::Tracker;
///
/// let tracker = Tracker::new()?;
/// tracker.record("ls -la", "bdo ls", 1000, 200, 50)?;
///
/// let summary = tracker.get_summary()?;
/// println!("Total saved: {} tokens", summary.total_saved);
/// # Ok::<(), anyhow::Error>(())
/// ```
pub struct Tracker {
    conn: Connection,
    tracking_enabled: bool,
    history_days: u32,
}

/// Individual command record from tracking history.
///
/// Contains timestamp, command name, and savings metrics for a single execution.
#[derive(Debug)]
pub struct CommandRecord {
    /// UTC timestamp when command was executed
    pub timestamp: Timestamp,
    /// Bushido command that was executed (e.g., "bdo ls")
    pub rtk_cmd: String,
    /// Number of tokens saved (input - output)
    pub saved_tokens: usize,
    /// Savings percentage ((saved / input) * 100)
    pub savings_pct: f64,
}

/// Aggregated statistics across all recorded commands.
///
/// Provides overall metrics and breakdowns by command and by day.
/// Returned by [`Tracker::get_summary`].
#[derive(Debug)]
pub struct GainSummary {
    /// Total number of commands recorded
    pub total_commands: usize,
    /// Total input tokens across all commands
    pub total_input: usize,
    /// Total output tokens across all commands
    pub total_output: usize,
    /// Total tokens saved (input - output)
    pub total_saved: usize,
    /// Average savings percentage across all commands
    pub avg_savings_pct: f64,
    /// Commands run with `bdo proxy`, which never filters
    pub proxy_commands: usize,
    /// Input tokens of those commands (their output is the same)
    pub proxy_input: usize,
    /// Total execution time across all commands (milliseconds)
    pub total_time_ms: u64,
    /// Average execution time per command (milliseconds)
    pub avg_time_ms: u64,
    /// Top 10 commands by tokens saved: (cmd, count, saved, savings_pct, avg_time_ms)
    pub by_command: Vec<(String, usize, usize, f64, u64)>,
    /// Last 30 days of activity: (date, saved_tokens)
    pub by_day: Vec<(String, usize)>,
}

impl GainSummary {
    /// Savings across the commands bdo filtered, leaving out `bdo proxy`,
    /// which an agent uses when it wants output unfiltered.
    pub fn filtered_savings_pct(&self) -> f64 {
        let input = self.total_input.saturating_sub(self.proxy_input);
        if input > 0 {
            (self.total_saved as f64 / input as f64) * 100.0
        } else {
            0.0
        }
    }
}

/// Daily statistics for token savings and execution metrics.
///
/// Serializable to JSON for export via `rtk gain --daily --format json`.
///
/// # JSON Schema
///
/// ```json
/// {
///   "date": "2026-02-03",
///   "commands": 42,
///   "input_tokens": 15420,
///   "output_tokens": 3842,
///   "saved_tokens": 11578,
///   "savings_pct": 75.08,
///   "total_time_ms": 8450,
///   "avg_time_ms": 201
/// }
/// ```
#[derive(Debug, Serialize)]
pub struct DayStats {
    /// ISO date (YYYY-MM-DD)
    pub date: String,
    /// Number of commands executed this day
    pub commands: usize,
    /// Total input tokens for this day
    pub input_tokens: usize,
    /// Total output tokens for this day
    pub output_tokens: usize,
    /// Total tokens saved this day
    pub saved_tokens: usize,
    /// Savings percentage for this day
    pub savings_pct: f64,
    /// Total execution time for this day (milliseconds)
    pub total_time_ms: u64,
    /// Average execution time per command (milliseconds)
    pub avg_time_ms: u64,
}

/// Weekly statistics for token savings and execution metrics.
///
/// Serializable to JSON for export via `rtk gain --weekly --format json`.
/// Weeks run Monday to Sunday, in UTC.
#[derive(Debug, Serialize)]
pub struct WeekStats {
    /// Week start date (YYYY-MM-DD)
    pub week_start: String,
    /// Week end date (YYYY-MM-DD)
    pub week_end: String,
    /// Number of commands executed this week
    pub commands: usize,
    /// Total input tokens for this week
    pub input_tokens: usize,
    /// Total output tokens for this week
    pub output_tokens: usize,
    /// Total tokens saved this week
    pub saved_tokens: usize,
    /// Savings percentage for this week
    pub savings_pct: f64,
    /// Total execution time for this week (milliseconds)
    pub total_time_ms: u64,
    /// Average execution time per command (milliseconds)
    pub avg_time_ms: u64,
}

/// Monthly statistics for token savings and execution metrics.
///
/// Serializable to JSON for export via `rtk gain --monthly --format json`.
#[derive(Debug, Serialize)]
pub struct MonthStats {
    /// Month identifier (YYYY-MM)
    pub month: String,
    /// Number of commands executed this month
    pub commands: usize,
    /// Total input tokens for this month
    pub input_tokens: usize,
    /// Total output tokens for this month
    pub output_tokens: usize,
    /// Total tokens saved this month
    pub saved_tokens: usize,
    /// Savings percentage for this month
    pub savings_pct: f64,
    /// Total execution time for this month (milliseconds)
    pub total_time_ms: u64,
    /// Average execution time per command (milliseconds)
    pub avg_time_ms: u64,
}

/// Type alias for command statistics tuple: (command, count, saved_tokens, savings_pct, avg_time_ms).
/// `savings_pct` is tokens saved over tokens seen, like the overall figure: a
/// mean of per-run percentages lets one-line outputs outvote a 50,000-token one.
type CommandStats = (String, usize, usize, f64, u64);

impl Tracker {
    /// Create a new tracker instance.
    ///
    /// Opens or creates the SQLite database at the platform-specific location.
    /// Automatically creates the `commands` table if it doesn't exist and runs
    /// any necessary schema migrations.
    ///
    /// # Errors
    ///
    /// Returns error if:
    /// - Cannot determine database path
    /// - Cannot create parent directories
    /// - Cannot open/create SQLite database
    /// - Schema creation/migration fails
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use rtk::tracking::Tracker;
    ///
    /// let tracker = Tracker::new()?;
    /// # Ok::<(), anyhow::Error>(())
    /// ```
    pub fn new() -> Result<Self> {
        let tracking = crate::core::config::Config::load()
            .map(|config| config.tracking)
            .unwrap_or_default();
        let (db_path, source) = get_db_path_with_source()?;
        validate_database_path(&db_path)?;
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)?;
            // Lock down bdo's own data dir. An overridden location
            // (BDO_DB_PATH / config database_path) may be a shared directory
            // the user manages — changing its mode is not bdo's call.
            if source == crate::core::utils::PathSource::Default {
                set_private_directory_permissions(parent)?;
            }
            #[cfg(unix)]
            if source == crate::core::utils::PathSource::Override {
                use std::os::unix::fs::PermissionsExt;
                let mode = std::fs::metadata(parent)?.permissions().mode();
                anyhow::ensure!(
                    mode & 0o022 == 0,
                    "Refusing tracking database in group/other-writable directory: {}",
                    parent.display()
                );
            }
        }

        let conn = Connection::open(&db_path)?;
        // WAL mode + busy_timeout for concurrent access (multiple Claude Code instances).
        // Non-fatal: NFS/read-only filesystems may not support WAL.
        let _ = conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA busy_timeout=5000;",
        );
        // Permission hardening is part of the privacy boundary, not best effort.
        set_private_sqlite_permissions(&db_path)?;
        conn.execute(
            "CREATE TABLE IF NOT EXISTS commands (
                id INTEGER PRIMARY KEY,
                timestamp TEXT NOT NULL,
                original_cmd TEXT NOT NULL,
                rtk_cmd TEXT NOT NULL,
                input_tokens INTEGER NOT NULL,
                output_tokens INTEGER NOT NULL,
                saved_tokens INTEGER NOT NULL,
                savings_pct REAL NOT NULL
            )",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_timestamp ON commands(timestamp)",
            [],
        )?;

        // Migration: add exec_time_ms column if it doesn't exist
        let _ = conn.execute(
            "ALTER TABLE commands ADD COLUMN exec_time_ms INTEGER DEFAULT 0",
            [],
        );
        // Migration: add project_path column with DEFAULT '' for new rows // changed: added DEFAULT
        let _ = conn.execute(
            "ALTER TABLE commands ADD COLUMN project_path TEXT DEFAULT ''",
            [],
        );
        // Migration: add agent column (which AI agent invoked bdo) for per-agent
        // gain attribution; DEFAULT '' (= unknown/direct) for pre-existing rows.
        let _ = conn.execute("ALTER TABLE commands ADD COLUMN agent TEXT DEFAULT ''", []);
        let _ = conn.execute("ALTER TABLE commands ADD COLUMN tool_label TEXT", []);
        // One-time migration: normalize NULLs from pre-default schema // changed: guarded with EXISTS
        let has_nulls: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM commands WHERE project_path IS NULL)",
                [],
                |row| row.get(0),
            )
            .unwrap_or(false);
        if has_nulls {
            let _ = conn.execute(
                "UPDATE commands SET project_path = '' WHERE project_path IS NULL",
                [],
            );
        }
        // Index for fast project-scoped gain queries // added
        let _ = conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_project_path_timestamp ON commands(project_path, timestamp)",
            [],
        );

        conn.execute(
            "CREATE TABLE IF NOT EXISTS parse_failures (
                id INTEGER PRIMARY KEY,
                timestamp TEXT NOT NULL,
                raw_command TEXT NOT NULL,
                error_message TEXT NOT NULL,
                fallback_succeeded INTEGER NOT NULL DEFAULT 0
            )",
            [],
        )?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_pf_timestamp ON parse_failures(timestamp)",
            [],
        )?;

        Ok(Self {
            conn,
            tracking_enabled: tracking.enabled,
            history_days: tracking.history_days,
        })
    }

    /// Create an isolated in-memory tracker for tests.
    #[cfg(test)]
    pub fn new_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory().context("Failed to open in-memory DB")?;
        let tracker = Self {
            conn,
            tracking_enabled: true,
            history_days: super::constants::DEFAULT_HISTORY_DAYS as u32,
        };
        tracker.init_schema()?;
        Ok(tracker)
    }

    #[cfg(test)]
    fn init_schema(&self) -> Result<()> {
        self.conn.execute(
            "CREATE TABLE IF NOT EXISTS commands (
                id INTEGER PRIMARY KEY,
                timestamp TEXT NOT NULL,
                original_cmd TEXT NOT NULL,
                rtk_cmd TEXT NOT NULL,
                input_tokens INTEGER NOT NULL,
                output_tokens INTEGER NOT NULL,
                saved_tokens INTEGER NOT NULL,
                savings_pct REAL NOT NULL,
                exec_time_ms INTEGER DEFAULT 0,
                project_path TEXT DEFAULT '',
                agent TEXT DEFAULT '',
                tool_label TEXT
            )",
            [],
        )?;
        self.conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_timestamp ON commands(timestamp)",
            [],
        )?;
        self.conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_project_path_timestamp ON commands(project_path, timestamp)",
            [],
        )?;
        self.conn.execute(
            "CREATE TABLE IF NOT EXISTS parse_failures (
                id INTEGER PRIMARY KEY,
                timestamp TEXT NOT NULL,
                raw_command TEXT NOT NULL,
                error_message TEXT NOT NULL,
                fallback_succeeded INTEGER NOT NULL DEFAULT 0
            )",
            [],
        )?;
        self.conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_pf_timestamp ON parse_failures(timestamp)",
            [],
        )?;
        Ok(())
    }

    /// Record a command execution with token counts and timing.
    ///
    /// Calculates savings metrics and stores the record in the database.
    /// Automatically cleans up records older than 90 days after insertion.
    ///
    /// # Arguments
    ///
    /// - `original_cmd`: The standard command (e.g., "ls -la")
    /// - `rtk_cmd`: The Bushido command used (e.g., "bdo ls")
    /// - `input_tokens`: Estimated tokens from standard command output
    /// - `output_tokens`: Actual tokens from Bushido output
    /// - `exec_time_ms`: Execution time in milliseconds
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use rtk::tracking::Tracker;
    ///
    /// let tracker = Tracker::new()?;
    /// tracker.record("ls -la", "bdo ls", 1000, 200, 50)?;
    /// # Ok::<(), anyhow::Error>(())
    /// ```
    #[cfg(test)]
    pub fn record(
        &self,
        original_cmd: &str,
        rtk_cmd: &str,
        input_tokens: usize,
        output_tokens: usize,
        exec_time_ms: u64,
    ) -> Result<()> {
        self.record_with_tool(
            original_cmd,
            rtk_cmd,
            input_tokens,
            output_tokens,
            exec_time_ms,
            None,
        )
    }

    fn record_with_tool(
        &self,
        original_cmd: &str,
        rtk_cmd: &str,
        input_tokens: usize,
        output_tokens: usize,
        exec_time_ms: u64,
        tool: Option<&str>,
    ) -> Result<()> {
        if !self.tracking_enabled {
            return Ok(());
        }
        let saved = input_tokens.saturating_sub(output_tokens);
        let pct = if input_tokens > 0 {
            (saved as f64 / input_tokens as f64) * 100.0
        } else {
            0.0
        };

        let project_path = current_project_path_string(); // added: record cwd
        let agent = detect_agent(); // which AI agent invoked bdo (best-effort)

        // Command lines can carry secrets (curl -H "Authorization: ...",
        // --password=..., token URLs); mask them before they persist.
        let original_cmd = crate::core::redact::redact_secrets(original_cmd);
        let rtk_cmd = crate::core::redact::redact_secrets(rtk_cmd);

        self.conn.execute(
            "INSERT INTO commands (timestamp, original_cmd, rtk_cmd, project_path, agent, input_tokens, output_tokens, saved_tokens, savings_pct, exec_time_ms, tool_label)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                time::now_rfc3339(),
                original_cmd.as_ref(),
                rtk_cmd.as_ref(),
                project_path, // added
                agent,        // added
                input_tokens as i64,
                output_tokens as i64,
                saved as i64,
                pct,
                exec_time_ms as i64,
                tool.map(passthrough_tool_label).map(|s| crate::core::redact::redact_secrets(&s).into_owned())
            ],
        )?;

        self.cleanup_old()?;
        Ok(())
    }

    fn cleanup_old(&self) -> Result<()> {
        let cutoff = time::rfc3339(time::days_ago(i64::from(self.history_days)));
        self.conn
            .execute("DELETE FROM commands WHERE timestamp < ?1", params![cutoff])?;
        self.conn.execute(
            "DELETE FROM parse_failures WHERE timestamp < ?1",
            params![cutoff],
        )?;
        Ok(())
    }

    /// Delete all tracked data (commands + parse_failures), resetting all stats to zero.
    pub fn reset_all(&self) -> Result<()> {
        self.conn
            .execute_batch(
                "BEGIN;
                 DELETE FROM commands;
                 DELETE FROM parse_failures;
                 COMMIT;",
            )
            .context("Failed to reset tracking database")?;
        Ok(())
    }

    /// Record a parse failure for analytics.
    pub fn record_parse_failure(
        &self,
        raw_command: &str,
        error_message: &str,
        fallback_succeeded: bool,
    ) -> Result<()> {
        if !self.tracking_enabled {
            return Ok(());
        }
        // Failed commands are stored verbatim for diagnostics, and parser
        // errors often echo the offending input — mask secrets in both.
        let raw_command = crate::core::redact::redact_secrets(raw_command);
        let error_message = crate::core::redact::redact_secrets(error_message);
        self.conn.execute(
            "INSERT INTO parse_failures (timestamp, raw_command, error_message, fallback_succeeded)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                time::now_rfc3339(),
                raw_command.as_ref(),
                error_message.as_ref(),
                fallback_succeeded as i32,
            ],
        )?;
        self.cleanup_old()?;
        Ok(())
    }

    /// Get parse failure summary for `rtk gain --failures`.
    pub fn get_parse_failure_summary(&self) -> Result<ParseFailureSummary> {
        let total: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM parse_failures", [], |row| row.get(0))?;

        let succeeded: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM parse_failures WHERE fallback_succeeded = 1",
            [],
            |row| row.get(0),
        )?;

        let recovery_rate = if total > 0 {
            (succeeded as f64 / total as f64) * 100.0
        } else {
            0.0
        };

        // Top commands by frequency
        let mut stmt = self.conn.prepare(
            "SELECT raw_command, COUNT(*) as cnt
             FROM parse_failures
             GROUP BY raw_command
             ORDER BY cnt DESC
             LIMIT 10",
        )?;
        let top_commands = stmt
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)? as usize))
            })?
            .collect::<Result<Vec<_>, _>>()?;

        // Recent 10
        let mut stmt = self.conn.prepare(
            "SELECT timestamp, raw_command, error_message, fallback_succeeded
             FROM parse_failures
             ORDER BY timestamp DESC
             LIMIT 10",
        )?;
        let recent = stmt
            .query_map([], |row| {
                Ok(ParseFailureRecord {
                    timestamp: row.get(0)?,
                    raw_command: row.get(1)?,
                    error_message: row.get(2)?,
                    fallback_succeeded: row.get::<_, i32>(3)? != 0,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(ParseFailureSummary {
            total: total as usize,
            recovery_rate,
            top_commands,
            recent,
        })
    }

    /// Get overall summary statistics across all recorded commands.
    ///
    /// Returns aggregated metrics including:
    /// - Total commands, tokens (input/output/saved)
    /// - Average savings percentage and execution time
    /// - Top 10 commands by tokens saved
    /// - Last 30 days of activity
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use rtk::tracking::Tracker;
    ///
    /// let tracker = Tracker::new()?;
    /// let summary = tracker.get_summary()?;
    /// println!("Saved {} tokens ({:.1}%)",
    ///     summary.total_saved, summary.avg_savings_pct);
    /// # Ok::<(), anyhow::Error>(())
    /// ```
    #[allow(dead_code)]
    pub fn get_summary(&self) -> Result<GainSummary> {
        self.get_summary_filtered(None) // delegate to filtered variant
    }

    /// Get summary statistics filtered by project path. // added
    ///
    /// When `project_path` is `Some`, matches the exact working directory
    /// or any subdirectory (prefix match with path separator).
    pub fn get_summary_filtered(&self, project_path: Option<&str>) -> Result<GainSummary> {
        let (project_exact, project_glob) = project_filter_params(project_path); // added
        let mut total_commands = 0usize;
        let mut total_input = 0usize;
        let mut total_output = 0usize;
        let mut total_saved = 0usize;
        let mut total_time_ms = 0u64;

        let mut stmt = self.conn.prepare(
            "SELECT input_tokens, output_tokens, saved_tokens, exec_time_ms,
                    rtk_cmd LIKE 'bdo proxy %'
             FROM commands
             WHERE (?1 IS NULL OR project_path = ?1 OR project_path GLOB ?2)", // added: project filter
        )?;
        let mut proxy_commands = 0usize;
        let mut proxy_input = 0usize;

        let rows = stmt.query_map(params![project_exact, project_glob], |row| {
            // added: params
            Ok((
                row.get::<_, i64>(0)? as usize,
                row.get::<_, i64>(1)? as usize,
                row.get::<_, i64>(2)? as usize,
                row.get::<_, i64>(3)? as u64,
                row.get::<_, bool>(4)?,
            ))
        })?;

        for row in rows {
            let (input, output, saved, time_ms, is_proxy) = row?;
            if is_proxy {
                proxy_commands += 1;
                proxy_input += input;
            }
            total_commands += 1;
            total_input += input;
            total_output += output;
            total_saved += saved;
            total_time_ms += time_ms;
        }

        let avg_savings_pct = if total_input > 0 {
            (total_saved as f64 / total_input as f64) * 100.0
        } else {
            0.0
        };

        let avg_time_ms = if total_commands > 0 {
            total_time_ms / total_commands as u64
        } else {
            0
        };

        let by_command = self.get_by_command(project_path)?; // added: pass project filter
        let by_day = self.get_by_day(project_path)?; // added: pass project filter

        Ok(GainSummary {
            total_commands,
            total_input,
            total_output,
            total_saved,
            avg_savings_pct,
            proxy_commands,
            proxy_input,
            total_time_ms,
            avg_time_ms,
            by_command,
            by_day,
        })
    }

    fn get_by_command(
        &self,
        project_path: Option<&str>, // added
    ) -> Result<Vec<CommandStats>> {
        let (project_exact, project_glob) = project_filter_params(project_path); // added
        let mut stmt = self.conn.prepare(
            "SELECT rtk_cmd, COUNT(*), SUM(saved_tokens),
                    SUM(saved_tokens) * 100.0 / MAX(SUM(input_tokens), 1), AVG(exec_time_ms)
             FROM commands
             WHERE (?1 IS NULL OR project_path = ?1 OR project_path GLOB ?2)
             GROUP BY rtk_cmd
             ORDER BY SUM(saved_tokens) DESC
             LIMIT 10", // added: project filter in WHERE
        )?;

        let rows = stmt.query_map(params![project_exact, project_glob], |row| {
            // added: params
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)? as usize,
                row.get::<_, i64>(2)? as usize,
                row.get::<_, f64>(3)?,
                row.get::<_, f64>(4)? as u64,
            ))
        })?;

        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Per-agent savings breakdown: `(agent, count, saved_tokens, savings_pct)`,
    /// ordered by tokens saved. An empty agent string means unknown/direct.
    pub fn get_by_agent(
        &self,
        project_path: Option<&str>,
    ) -> Result<Vec<(String, usize, usize, f64)>> {
        let (project_exact, project_glob) = project_filter_params(project_path);
        let mut stmt = self.conn.prepare(
            "SELECT agent, COUNT(*), SUM(saved_tokens),
                    SUM(saved_tokens) * 100.0 / MAX(SUM(input_tokens), 1)
             FROM commands
             WHERE (?1 IS NULL OR project_path = ?1 OR project_path GLOB ?2)
             GROUP BY agent
             ORDER BY SUM(saved_tokens) DESC",
        )?;

        let rows = stmt.query_map(params![project_exact, project_glob], |row| {
            Ok((
                // Pre-`agent` rows may store NULL; treat as unknown (empty).
                row.get::<_, Option<String>>(0)?.unwrap_or_default(),
                row.get::<_, i64>(1)? as usize,
                row.get::<_, i64>(2)? as usize,
                row.get::<_, f64>(3)?,
            ))
        })?;

        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    fn get_by_day(
        &self,
        project_path: Option<&str>, // added
    ) -> Result<Vec<(String, usize)>> {
        let (project_exact, project_glob) = project_filter_params(project_path); // added
        let mut stmt = self.conn.prepare(
            "SELECT DATE(timestamp), SUM(saved_tokens)
             FROM commands
             WHERE (?1 IS NULL OR project_path = ?1 OR project_path GLOB ?2)
             GROUP BY DATE(timestamp)
             ORDER BY DATE(timestamp) DESC
             LIMIT 30", // added: project filter in WHERE
        )?;

        let rows = stmt.query_map(params![project_exact, project_glob], |row| {
            // added: params
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)? as usize))
        })?;

        let mut result: Vec<_> = rows.collect::<Result<Vec<_>, _>>()?;
        result.reverse();
        Ok(result)
    }

    /// Get daily statistics for all recorded days.
    ///
    /// Returns one [`DayStats`] per day with commands executed, tokens saved,
    /// and execution time metrics. Results are ordered chronologically (oldest first).
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use rtk::tracking::Tracker;
    ///
    /// let tracker = Tracker::new()?;
    /// let days = tracker.get_all_days()?;
    /// for day in days.iter().take(7) {
    ///     println!("{}: {} commands, {} tokens saved",
    ///         day.date, day.commands, day.saved_tokens);
    /// }
    /// # Ok::<(), anyhow::Error>(())
    /// ```
    pub fn get_all_days(&self) -> Result<Vec<DayStats>> {
        self.get_all_days_filtered(None) // delegate to filtered variant
    }

    /// Get daily statistics filtered by project path. // added
    pub fn get_all_days_filtered(&self, project_path: Option<&str>) -> Result<Vec<DayStats>> {
        let (project_exact, project_glob) = project_filter_params(project_path); // added
        let mut stmt = self.conn.prepare(
            "SELECT
                DATE(timestamp) as date,
                COUNT(*) as commands,
                SUM(input_tokens) as input,
                SUM(output_tokens) as output,
                SUM(saved_tokens) as saved,
                SUM(exec_time_ms) as total_time
             FROM commands
             WHERE (?1 IS NULL OR project_path = ?1 OR project_path GLOB ?2)
             GROUP BY DATE(timestamp)
             ORDER BY DATE(timestamp) DESC", // added: project filter
        )?;

        let rows = stmt.query_map(params![project_exact, project_glob], |row| {
            // added: params
            let input = row.get::<_, i64>(2)? as usize;
            let saved = row.get::<_, i64>(4)? as usize;
            let commands = row.get::<_, i64>(1)? as usize;
            let total_time = row.get::<_, i64>(5)? as u64;
            let savings_pct = if input > 0 {
                (saved as f64 / input as f64) * 100.0
            } else {
                0.0
            };
            let avg_time_ms = if commands > 0 {
                total_time / commands as u64
            } else {
                0
            };

            Ok(DayStats {
                date: row.get(0)?,
                commands,
                input_tokens: input,
                output_tokens: row.get::<_, i64>(3)? as usize,
                saved_tokens: saved,
                savings_pct,
                total_time_ms: total_time,
                avg_time_ms,
            })
        })?;

        let mut result: Vec<_> = rows.collect::<Result<Vec<_>, _>>()?;
        result.reverse();
        Ok(result)
    }

    /// Get weekly statistics grouped by week.
    ///
    /// Returns one [`WeekStats`] per week with aggregated metrics.
    /// Weeks run Monday to Sunday, in UTC. Results ordered chronologically.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use rtk::tracking::Tracker;
    ///
    /// let tracker = Tracker::new()?;
    /// let weeks = tracker.get_by_week()?;
    /// for week in weeks {
    ///     println!("{} to {}: {} tokens saved",
    ///         week.week_start, week.week_end, week.saved_tokens);
    /// }
    /// # Ok::<(), anyhow::Error>(())
    /// ```
    pub fn get_by_week(&self) -> Result<Vec<WeekStats>> {
        self.get_by_week_filtered(None) // delegate to filtered variant
    }

    /// Get weekly statistics filtered by project path. // added
    pub fn get_by_week_filtered(&self, project_path: Option<&str>) -> Result<Vec<WeekStats>> {
        let (project_exact, project_glob) = project_filter_params(project_path); // added
        let mut stmt = self.conn.prepare(
            "SELECT
                DATE(timestamp, 'weekday 0', '-6 days') as week_start,
                DATE(timestamp, 'weekday 0') as week_end,
                COUNT(*) as commands,
                SUM(input_tokens) as input,
                SUM(output_tokens) as output,
                SUM(saved_tokens) as saved,
                SUM(exec_time_ms) as total_time
             FROM commands
             WHERE (?1 IS NULL OR project_path = ?1 OR project_path GLOB ?2)
             GROUP BY week_start
             ORDER BY week_start DESC", // added: project filter
        )?;

        let rows = stmt.query_map(params![project_exact, project_glob], |row| {
            // added: params
            let input = row.get::<_, i64>(3)? as usize;
            let saved = row.get::<_, i64>(5)? as usize;
            let commands = row.get::<_, i64>(2)? as usize;
            let total_time = row.get::<_, i64>(6)? as u64;
            let savings_pct = if input > 0 {
                (saved as f64 / input as f64) * 100.0
            } else {
                0.0
            };
            let avg_time_ms = if commands > 0 {
                total_time / commands as u64
            } else {
                0
            };

            Ok(WeekStats {
                week_start: row.get(0)?,
                week_end: row.get(1)?,
                commands,
                input_tokens: input,
                output_tokens: row.get::<_, i64>(4)? as usize,
                saved_tokens: saved,
                savings_pct,
                total_time_ms: total_time,
                avg_time_ms,
            })
        })?;

        let mut result: Vec<_> = rows.collect::<Result<Vec<_>, _>>()?;
        result.reverse();
        Ok(result)
    }

    /// Get monthly statistics grouped by month.
    ///
    /// Returns one [`MonthStats`] per month (YYYY-MM format) with aggregated metrics.
    /// Results ordered chronologically.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use rtk::tracking::Tracker;
    ///
    /// let tracker = Tracker::new()?;
    /// let months = tracker.get_by_month()?;
    /// for month in months {
    ///     println!("{}: {} tokens saved ({:.1}%)",
    ///         month.month, month.saved_tokens, month.savings_pct);
    /// }
    /// # Ok::<(), anyhow::Error>(())
    /// ```
    pub fn get_by_month(&self) -> Result<Vec<MonthStats>> {
        self.get_by_month_filtered(None) // delegate to filtered variant
    }

    /// Get monthly statistics filtered by project path. // added
    pub fn get_by_month_filtered(&self, project_path: Option<&str>) -> Result<Vec<MonthStats>> {
        let (project_exact, project_glob) = project_filter_params(project_path); // added
        let mut stmt = self.conn.prepare(
            "SELECT
                strftime('%Y-%m', timestamp) as month,
                COUNT(*) as commands,
                SUM(input_tokens) as input,
                SUM(output_tokens) as output,
                SUM(saved_tokens) as saved,
                SUM(exec_time_ms) as total_time
             FROM commands
             WHERE (?1 IS NULL OR project_path = ?1 OR project_path GLOB ?2)
             GROUP BY month
             ORDER BY month DESC", // added: project filter
        )?;

        let rows = stmt.query_map(params![project_exact, project_glob], |row| {
            // added: params
            let input = row.get::<_, i64>(2)? as usize;
            let saved = row.get::<_, i64>(4)? as usize;
            let commands = row.get::<_, i64>(1)? as usize;
            let total_time = row.get::<_, i64>(5)? as u64;
            let savings_pct = if input > 0 {
                (saved as f64 / input as f64) * 100.0
            } else {
                0.0
            };
            let avg_time_ms = if commands > 0 {
                total_time / commands as u64
            } else {
                0
            };

            Ok(MonthStats {
                month: row.get(0)?,
                commands,
                input_tokens: input,
                output_tokens: row.get::<_, i64>(3)? as usize,
                saved_tokens: saved,
                savings_pct,
                total_time_ms: total_time,
                avg_time_ms,
            })
        })?;

        let mut result: Vec<_> = rows.collect::<Result<Vec<_>, _>>()?;
        result.reverse();
        Ok(result)
    }

    /// Get recent command history.
    ///
    /// Returns up to `limit` most recent command records, ordered by timestamp (newest first).
    ///
    /// # Arguments
    ///
    /// - `limit`: Maximum number of records to return
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use rtk::tracking::Tracker;
    ///
    /// let tracker = Tracker::new()?;
    /// let recent = tracker.get_recent(10)?;
    /// for cmd in recent {
    ///     println!("{}: {} saved {:.1}%",
    ///         cmd.timestamp, cmd.rtk_cmd, cmd.savings_pct);
    /// }
    /// # Ok::<(), anyhow::Error>(())
    /// ```
    #[allow(dead_code)]
    pub fn get_recent(&self, limit: usize) -> Result<Vec<CommandRecord>> {
        self.get_recent_filtered(limit, None) // delegate to filtered variant
    }

    /// Get recent command history filtered by project path. // added
    pub fn get_recent_filtered(
        &self,
        limit: usize,
        project_path: Option<&str>,
    ) -> Result<Vec<CommandRecord>> {
        let (project_exact, project_glob) = project_filter_params(project_path); // added
        let mut stmt = self.conn.prepare(
            "SELECT timestamp, rtk_cmd, saved_tokens, savings_pct
             FROM commands
             WHERE (?1 IS NULL OR project_path = ?1 OR project_path GLOB ?2)
             ORDER BY timestamp DESC
             LIMIT ?3", // added: project filter
        )?;

        let rows = stmt.query_map(
            params![project_exact, project_glob, limit as i64], // added: project params
            |row| {
                Ok(CommandRecord {
                    timestamp: time::parse(&row.get::<_, String>(0)?).unwrap_or_else(time::now),
                    rtk_cmd: row.get(1)?,
                    saved_tokens: row.get::<_, i64>(2)? as usize,
                    savings_pct: row.get(3)?,
                })
            },
        )?;

        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Count commands since a given timestamp (for telemetry).
    pub fn count_commands_since(&self, since: Timestamp) -> Result<i64> {
        let ts = time::utc_seconds(since);
        let count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM commands WHERE timestamp >= ?1",
            params![ts],
            |row| row.get(0),
        )?;
        Ok(count)
    }

    /// Get top N commands by frequency (for telemetry).
    pub fn top_commands(&self, limit: usize) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT rtk_cmd, tool_label, COUNT(*) as cnt FROM commands
             GROUP BY rtk_cmd, tool_label ORDER BY cnt DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |row| {
            let cmd: String = row.get(0)?;
            // Extract just the command name (e.g. "bdo git status" → "git").
            // A proxied program may be a full path holding the user's name.
            Ok(row
                .get::<_, Option<String>>(1)?
                .unwrap_or_else(|| legacy_label(&cmd, 1)))
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// Get overall savings percentage (for telemetry).
    pub fn overall_savings_pct(&self) -> Result<f64> {
        let (total_input, total_saved): (i64, i64) = self.conn.query_row(
            "SELECT COALESCE(SUM(input_tokens), 0), COALESCE(SUM(saved_tokens), 0) FROM commands",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        if total_input > 0 {
            Ok((total_saved as f64 / total_input as f64) * 100.0)
        } else {
            Ok(0.0)
        }
    }

    /// Get total tokens saved across all tracked commands (for telemetry).
    pub fn total_tokens_saved(&self) -> Result<i64> {
        let saved: i64 = self.conn.query_row(
            "SELECT COALESCE(SUM(saved_tokens), 0) FROM commands",
            [],
            |row| row.get(0),
        )?;
        Ok(saved)
    }

    /// Get tokens saved in the last 24 hours (for telemetry).
    pub fn tokens_saved_24h(&self, since: Timestamp) -> Result<i64> {
        let ts = time::utc_seconds(since);
        let saved: i64 = self.conn.query_row(
            "SELECT COALESCE(SUM(saved_tokens), 0) FROM commands WHERE timestamp >= ?1",
            params![ts],
            |row| row.get(0),
        )?;
        Ok(saved)
    }

    /// Top N passthrough commands (0% savings) — commands missing a filter.
    /// Groups by first word only to avoid leaking arguments into telemetry.
    pub fn top_passthrough(&self, limit: usize) -> Result<Vec<(String, i64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT CASE WHEN rtk_cmd GLOB 'bdo:toml *' OR rtk_cmd GLOB 'bdo fallback: *' OR rtk_cmd GLOB 'bdo proxy *'
                         THEN '(unknown)'
                         ELSE TRIM(SUBSTR(original_cmd, 1, INSTR(original_cmd || ' ', ' ') - 1)) END as tool,
             COUNT(*) as cnt, tool_label FROM commands
             WHERE input_tokens = 0 AND output_tokens = 0
             GROUP BY tool, tool_label ORDER BY cnt DESC LIMIT ?1",
        )?;
        // Ask for every group: names that differ only in their directory merge
        // below, and the limit applies after that.
        let rows = stmt.query_map(params![-1i64], |row| {
            let cmd: String = row.get(0)?;
            let count: i64 = row.get(1)?;
            Ok((
                row.get::<_, Option<String>>(2)?
                    .unwrap_or_else(|| legacy_label(&cmd, 0)),
                count,
            ))
        })?;
        let mut merged: Vec<(String, i64)> = Vec::new();
        for (label, count) in rows.filter_map(|r| r.ok()) {
            match merged.iter_mut().find(|(name, _)| *name == label) {
                Some((_, total)) => *total += count,
                None => merged.push((label, count)),
            }
        }
        merged.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        merged.truncate(limit);
        Ok(merged)
    }

    /// Count parse failures in the last 24 hours.
    pub fn parse_failures_since(&self, since: Timestamp) -> Result<i64> {
        let ts = time::utc_seconds(since);
        let count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM parse_failures WHERE timestamp >= ?1",
            params![ts],
            |row| row.get(0),
        )?;
        Ok(count)
    }

    /// Count commands with low savings (<30%) — filters that need improvement.
    pub fn low_savings_commands(&self, limit: usize) -> Result<Vec<(String, f64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT rtk_cmd, AVG(savings_pct) as avg_sav, tool_label FROM commands
             WHERE input_tokens > 0
             GROUP BY rtk_cmd, tool_label
             HAVING avg_sav < 30.0 AND avg_sav > 0.0
             ORDER BY COUNT(*) DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |row| {
            let cmd: String = row.get(0)?;
            let sav: f64 = row.get(1)?;
            // Telemetry must never include arguments. `rtk_cmd` contains the
            // complete command display string, so retain only the proxied tool.
            // A proxied program may be a full path holding the user's name.
            let tool = row
                .get::<_, Option<String>>(2)?
                .unwrap_or_else(|| legacy_label(&cmd, 1));
            Ok((tool, sav))
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// Average savings percentage per command (unweighted — each command name counts once).
    pub fn avg_savings_per_command(&self) -> Result<f64> {
        let avg: f64 = self.conn.query_row(
            "SELECT COALESCE(AVG(avg_sav), 0.0) FROM (
                SELECT rtk_cmd, AVG(savings_pct) as avg_sav
                FROM commands WHERE input_tokens > 0
                GROUP BY rtk_cmd
            )",
            [],
            |row| row.get(0),
        )?;
        Ok(avg)
    }

    /// Count invocations of a specific meta-command (by rtk_cmd suffix).
    pub fn count_meta_command(&self, name: &str) -> Result<i64> {
        let pattern = format!("bdo {}", name);
        let count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM commands WHERE rtk_cmd LIKE ?1 || '%'",
            params![pattern],
            |row| row.get(0),
        )?;
        Ok(count)
    }

    /// Days since first recorded command (installation age).
    pub fn first_seen_days(&self) -> Result<i64> {
        let oldest: Option<String> =
            match self
                .conn
                .query_row("SELECT MIN(timestamp) FROM commands", [], |row| row.get(0))
            {
                Ok(v) => v,
                Err(rusqlite::Error::QueryReturnedNoRows) => None,
                Err(e) => return Err(anyhow::anyhow!("Failed to query first seen timestamp: {e}")),
            };
        match oldest {
            Some(ts) => {
                // `record()` writes RFC 3339 with an offset; the naive forms are
                // older rows.
                let first = time::parse(&ts)
                    .or_else(|| time::parse_naive_utc(&ts))
                    .unwrap_or_else(time::now);
                let days = time::now().duration_since(first).as_hours() / 24;
                Ok(days.max(0))
            }
            None => Ok(0),
        }
    }

    /// Number of distinct active days in the last 30 days.
    pub fn active_days_30d(&self) -> Result<i64> {
        let since = time::utc_seconds(time::days_ago(30));
        let count: i64 = self.conn.query_row(
            "SELECT COUNT(DISTINCT DATE(timestamp)) FROM commands WHERE timestamp >= ?1",
            params![since],
            |row| row.get(0),
        )?;
        Ok(count)
    }

    /// Total number of recorded commands.
    pub fn commands_total(&self) -> Result<i64> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM commands", [], |row| row.get(0))?;
        Ok(count)
    }

    /// Ecosystem distribution as percentages (top categories by command prefix).
    pub fn ecosystem_mix(&self) -> Result<Vec<(String, f64)>> {
        let total: f64 = self.conn.query_row(
            "SELECT COUNT(*) FROM commands WHERE input_tokens > 0 AND timestamp >= datetime('now', '-90 days')",
            [],
            |row| row.get(0),
        )?;
        if total == 0.0 {
            return Ok(vec![]);
        }
        let mut stmt = self.conn.prepare(
            "SELECT rtk_cmd, COUNT(*) as cnt FROM commands
             WHERE input_tokens > 0 AND timestamp >= datetime('now', '-90 days')
             GROUP BY rtk_cmd ORDER BY cnt DESC",
        )?;
        let mut categories: std::collections::HashMap<String, f64> =
            std::collections::HashMap::new();
        let rows = stmt.query_map([], |row| {
            let cmd: String = row.get(0)?;
            let cnt: f64 = row.get(1)?;
            Ok((cmd, cnt))
        })?;
        for row in rows.flatten() {
            let cat = categorize_command(&row.0);
            *categories.entry(cat).or_default() += row.1;
        }
        let mut result: Vec<(String, f64)> = categories
            .into_iter()
            .map(|(cat, cnt)| (cat, (cnt / total * 100.0).round()))
            .collect();
        result.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        result.truncate(8);
        Ok(result)
    }

    /// Tokens saved in the last 30 days.
    pub fn tokens_saved_30d(&self) -> Result<i64> {
        let since = time::utc_seconds(time::days_ago(30));
        let saved: i64 = self.conn.query_row(
            "SELECT COALESCE(SUM(saved_tokens), 0) FROM commands WHERE timestamp >= ?1",
            params![since],
            |row| row.get(0),
        )?;
        Ok(saved)
    }

    /// Number of distinct project paths.
    pub fn projects_count(&self) -> Result<i64> {
        let count: i64 = self.conn.query_row(
            "SELECT COUNT(DISTINCT project_path) FROM commands WHERE project_path != ''",
            [],
            |row| row.get(0),
        )?;
        Ok(count)
    }
}

/// Map an rtk_cmd to an ecosystem category for telemetry.
fn categorize_command(rtk_cmd: &str) -> String {
    let parts: Vec<&str> = rtk_cmd.split_whitespace().collect();
    let tool = parts.get(1).copied().unwrap_or("other");
    match tool {
        "git" | "gh" | "gt" => "git",
        "cargo" => "cargo",
        "npm" | "npx" | "pnpm" | "vitest" | "tsc" | "lint" | "prettier" | "next" | "playwright"
        | "prisma" => "js",
        "pytest" | "ruff" | "mypy" | "pip" => "python",
        "go" | "golangci-lint" => "go",
        "docker" | "kubectl" => "cloud",
        "rspec" | "rubocop" | "rake" => "ruby",
        "dotnet" => "dotnet",
        "ls" | "tree" | "grep" | "find" | "wc" | "read" | "env" | "json" | "log" | "smart"
        | "diff" | "deps" | "summary" | "format" => "system",
        _ => "other",
    }
    .to_string()
}

// Unit tests must never touch the user's real history DB, and must not see
// each other's rows: every test thread gets its own throwaway DB, removed when
// the thread exits. Thread-local rather than an env var, because mutating
// BDO_DB_PATH races every other test that opens a Tracker concurrently.
// The base is canonicalized because validate_database_path rejects symlinked
// components and macOS's temp dir lives under the /var -> /private/var link.
#[cfg(test)]
thread_local! {
    static TEST_DB_DIR: tempfile::TempDir = {
        let base = std::env::temp_dir();
        #[cfg(unix)]
        let base = base.canonicalize().expect("Failed to resolve temp dir");
        tempfile::tempdir_in(base).expect("Failed to create per-thread test DB dir")
    };
}

#[cfg(test)]
fn get_db_path_with_source() -> Result<(PathBuf, crate::core::utils::PathSource)> {
    let path = TEST_DB_DIR.with(|dir| dir.path().join(HISTORY_DB));
    Ok((path, crate::core::utils::PathSource::Default))
}

#[cfg(not(test))]
fn get_db_path_with_source() -> Result<(PathBuf, crate::core::utils::PathSource)> {
    let env_override = std::env::var("BDO_DB_PATH").ok();
    let config_override = crate::core::config::Config::load()
        .ok()
        .and_then(|config| config.tracking.database_path);
    Ok(resolve_db_path(env_override, config_override))
}

fn validate_database_path(path: &std::path::Path) -> Result<()> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    let mut current = PathBuf::new();
    for component in absolute.components() {
        current.push(component.as_os_str());
        match std::fs::symlink_metadata(&current) {
            Ok(meta) if meta.file_type().is_symlink() => {
                anyhow::bail!(
                    "Refusing tracking database path through symlink: {}",
                    current.display()
                )
            }
            Ok(meta) if current == absolute && !meta.file_type().is_file() => {
                anyhow::bail!(
                    "Tracking database is not a regular file: {}",
                    path.display()
                )
            }
            Ok(_) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => {
                return Err(err).with_context(|| format!("Failed to inspect {}", current.display()))
            }
        }
    }
    Ok(())
}

/// Pure resolution of the DB path and where it came from (testable without
/// touching process-global env). Priority: `BDO_DB_PATH` env var, then the
/// config file's `database_path`, then the platform data dir. The source
/// decides whether bdo may tighten the parent directory's permissions.
fn resolve_db_path(
    env_override: Option<String>,
    config_override: Option<PathBuf>,
) -> (PathBuf, crate::core::utils::PathSource) {
    use crate::core::utils::PathSource;
    if let Some(custom_path) = env_override {
        return (PathBuf::from(custom_path), PathSource::Override);
    }
    if let Some(db_path) = config_override {
        return (db_path, PathSource::Override);
    }
    let data_dir = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
    (
        data_dir.join(BDO_DATA_DIR).join(HISTORY_DB),
        PathSource::Default,
    )
}

fn set_private_directory_permissions(path: &std::path::Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    }
    // No POSIX modes on other platforms (Windows ACLs default to per-user
    // profile protection); keep the parameter used so -D warnings holds.
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

fn set_private_file_permissions(path: &std::path::Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

fn set_private_sqlite_permissions(db_path: &std::path::Path) -> Result<()> {
    set_private_file_permissions(db_path)?;
    for suffix in ["-wal", "-shm"] {
        let sidecar = PathBuf::from(format!("{}{}", db_path.display(), suffix));
        if sidecar.exists() {
            set_private_file_permissions(&sidecar)?;
        }
    }
    Ok(())
}

/// Individual parse failure record.
#[derive(Debug)]
pub struct ParseFailureRecord {
    pub timestamp: String,
    pub raw_command: String,
    #[allow(dead_code)]
    pub error_message: String,
    pub fallback_succeeded: bool,
}

/// Aggregated parse failure summary.
#[derive(Debug)]
pub struct ParseFailureSummary {
    pub total: usize,
    pub recovery_rate: f64,
    pub top_commands: Vec<(String, usize)>,
    pub recent: Vec<ParseFailureRecord>,
}

/// Record a parse failure without ever crashing.
/// Silently ignores all errors — used in the fallback path.
pub fn record_parse_failure_silent(raw_command: &str, error_message: &str, succeeded: bool) {
    if crate::core::config::Config::load()
        .map(|config| !config.tracking.enabled)
        .unwrap_or(false)
    {
        return;
    }
    if let Ok(tracker) = Tracker::new() {
        let _ = tracker.record_parse_failure(raw_command, error_message, succeeded);
    }
}

/// Estimate token count from text using ~4 chars = 1 token heuristic.
///
/// This is a fast approximation suitable for tracking purposes.
/// For precise counts, integrate with your LLM's tokenizer API.
///
/// # Formula
///
/// `tokens = ceil(chars / 4)`
///
/// # Examples
///
/// ```
/// use rtk::tracking::estimate_tokens;
///
/// assert_eq!(estimate_tokens(""), 0);
/// assert_eq!(estimate_tokens("abcd"), 1);  // 4 chars = 1 token
/// assert_eq!(estimate_tokens("abcde"), 2); // 5 chars = ceil(1.25) = 2
/// assert_eq!(estimate_tokens("hello world"), 3); // 11 chars = ceil(2.75) = 3
/// ```
pub fn estimate_tokens(text: &str) -> usize {
    // ~4 chars per token on average
    (text.len() as f64 / 4.0).ceil() as usize
}

/// Helper struct for timing command execution
/// Helper for timing command execution and tracking results.
///
/// Preferred API for tracking commands. Automatically measures execution time
/// and records token savings. Use instead of the deprecated [`track`] function.
///
/// # Examples
///
/// ```no_run
/// use rtk::tracking::TimedExecution;
///
/// let timer = TimedExecution::start();
/// let input = execute_standard_command()?;
/// let output = execute_rtk_command()?;
/// timer.track("ls -la", "bdo ls", &input, &output);
/// # Ok::<(), anyhow::Error>(())
/// ```
pub struct TimedExecution {
    start: Instant,
    tool: Option<String>,
}

impl TimedExecution {
    /// Start timing a command execution.
    ///
    /// Creates a new timer that starts measuring elapsed time immediately.
    /// Call [`track`](Self::track) or [`track_passthrough`](Self::track_passthrough)
    /// when the command completes.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use rtk::tracking::TimedExecution;
    ///
    /// let timer = TimedExecution::start();
    /// // ... execute command ...
    /// timer.track("cmd", "bdo cmd", "input", "output");
    /// ```
    pub fn start() -> Self {
        Self {
            start: Instant::now(),
            tool: None,
        }
    }

    pub fn with_tool(mut self, tool: &str) -> Self {
        self.tool = Some(tool.to_owned());
        self
    }

    /// Track the command with elapsed time and token counts.
    ///
    /// Records the command execution with:
    /// - Elapsed time since [`start`](Self::start)
    /// - Token counts estimated from input/output strings
    /// - Calculated savings metrics
    ///
    /// # Arguments
    ///
    /// - `original_cmd`: Standard command (e.g., "ls -la")
    /// - `rtk_cmd`: Bushido command used (e.g., "bdo ls")
    /// - `input`: Standard command output (for token estimation)
    /// - `output`: Bushido command output (for token estimation)
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use rtk::tracking::TimedExecution;
    ///
    /// let timer = TimedExecution::start();
    /// let input = "long output...";
    /// let output = "short output";
    /// timer.track("ls -la", "bdo ls", input, output);
    /// ```
    pub fn track(&self, original_cmd: &str, rtk_cmd: &str, input: &str, output: &str) {
        let elapsed_ms = self.start.elapsed().as_millis() as u64;
        let input_tokens = estimate_tokens(input);
        let output_tokens = estimate_tokens(output);

        if tracking_is_enabled() {
            if let Ok(tracker) = Tracker::new() {
                let _ = tracker.record_with_tool(
                    original_cmd,
                    rtk_cmd,
                    input_tokens,
                    output_tokens,
                    elapsed_ms,
                    self.tool.as_deref(),
                );
            }
        }
    }

    /// Track passthrough commands (timing-only, no token counting).
    ///
    /// For commands that stream output or run interactively where output
    /// cannot be captured. Records execution time but sets tokens to 0
    /// (does not dilute savings statistics).
    ///
    /// # Arguments
    ///
    /// - `original_cmd`: Standard command (e.g., "git tag --list")
    /// - `rtk_cmd`: Bushido command used (e.g., "bdo git tag --list")
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use rtk::tracking::TimedExecution;
    ///
    /// let timer = TimedExecution::start();
    /// // ... execute streaming command ...
    /// timer.track_passthrough("git tag", "bdo git tag");
    /// ```
    pub fn track_passthrough(&self, original_cmd: &str, rtk_cmd: &str) {
        let elapsed_ms = self.start.elapsed().as_millis() as u64;
        // input_tokens=0, output_tokens=0 won't dilute savings statistics
        if tracking_is_enabled() {
            if let Ok(tracker) = Tracker::new() {
                let _ = tracker.record_with_tool(
                    original_cmd,
                    rtk_cmd,
                    0,
                    0,
                    elapsed_ms,
                    self.tool.as_deref(),
                );
            }
        }
    }
}

fn tracking_is_enabled() -> bool {
    crate::core::config::Config::load()
        .map(|config| config.tracking.enabled)
        .unwrap_or(true)
}

/// Format OsString args for tracking display.
///
/// Joins arguments with spaces, converting each to UTF-8 (lossy).
/// Useful for displaying command arguments in tracking records.
///
/// # Examples
///
/// ```
/// use std::ffi::OsString;
/// use rtk::tracking::args_display;
///
/// let args = vec![OsString::from("status"), OsString::from("--short")];
/// assert_eq!(args_display(&args), "status --short");
/// ```
pub fn args_display(args: &[OsString]) -> String {
    args.iter()
        .map(|a| a.to_string_lossy())
        .collect::<Vec<_>>()
        .join(" ")
}

// Old display strings have lost argv boundaries. A path fragment may end
// in a private directory name rather than the executable.
fn legacy_label(cmd: &str, index: usize) -> String {
    if cmd.starts_with("bdo:toml ") && cmd.contains(['/', '\\']) {
        return "(unknown)".into();
    }
    let word = cmd.split_whitespace().nth(index).unwrap_or(cmd);
    if word.contains(['/', '\\']) {
        "(unknown)".into()
    } else {
        word.to_owned()
    }
}

/// The program name alone: a passthrough can be run by path
/// (`/Users/alice/proj/run.sh`), and the directory names the user.
fn passthrough_tool_label(tool: &str) -> String {
    tool.rsplit(['/', '\\']).next().unwrap_or(tool).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_glob_treats_wildcards_in_the_path_as_literals() {
        let sep = std::path::MAIN_SEPARATOR;
        let (_, glob) = project_filter_params(Some(&format!("{sep}w{sep}a*")));
        let glob = glob.unwrap();
        assert_eq!(glob, format!("{sep}w{sep}a[*]{sep}*"));

        let conn = Connection::open_in_memory().unwrap();
        let matches = |path: String| -> bool {
            conn.query_row("SELECT ?1 GLOB ?2", params![path, glob], |r| r.get(0))
                .unwrap()
        };
        assert!(matches(format!("{sep}w{sep}a*{sep}src")));
        assert!(!matches(format!("{sep}w{sep}abc{sep}src")));
        assert_eq!(glob_literal("a?b[c]"), "a[?]b[[]c]");
    }

    #[test]
    fn legacy_spaced_paths_do_not_expose_directory_fragments() {
        let tracker = Tracker::new_in_memory().unwrap();
        for input in [100, 0] {
            tracker
                .record(
                    "/Users/Private Folder/bin/make all",
                    "bdo:toml /Users/Private Folder/bin/make all",
                    input,
                    input * 9 / 10,
                    1,
                )
                .unwrap();
        }
        assert_eq!(tracker.top_commands(5).unwrap(), ["(unknown)"]);
        assert_eq!(tracker.low_savings_commands(5).unwrap()[0].0, "(unknown)");
        assert_eq!(tracker.top_passthrough(5).unwrap()[0].0, "(unknown)");
    }

    #[test]
    fn telemetry_command_names_leave_out_directories() {
        let tracker = Tracker::new_in_memory().unwrap();
        for input in [100, 0] {
            tracker
                .record_with_tool(
                    "/Users/alice/secret proj/bin/make all",
                    "bdo:toml /Users/alice/secret proj/bin/make all",
                    input,
                    input * 9 / 10,
                    1,
                    Some("/Users/alice/secret proj/bin/make"),
                )
                .unwrap();
        }
        assert_eq!(tracker.top_commands(5).unwrap(), ["make"]);
        assert_eq!(tracker.top_passthrough(5).unwrap(), [("make".into(), 1)]);
        let low = tracker.low_savings_commands(5).unwrap();
        assert_eq!(low.len(), 1);
        assert_eq!(low[0].0, "make");
    }

    #[test]
    fn test_passthrough_label_leaves_out_the_directory() {
        assert_eq!(
            passthrough_tool_label("/Users/alice/proj/run-secret.sh"),
            "run-secret.sh"
        );
        assert_eq!(passthrough_tool_label(r"C:\Users\alice\x.exe"), "x.exe");
        assert_eq!(passthrough_tool_label("make"), "make");
    }

    // classify_agent — pure agent detection from env-var names
    fn keys(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn test_classify_agent_explicit_bdo_agent_wins() {
        assert_eq!(
            classify_agent(Some("gemini"), &keys(&["CLAUDECODE"])),
            "gemini"
        );
        // Blank explicit value falls through to sniffing.
        assert_eq!(classify_agent(Some("  "), &keys(&["CLAUDECODE"])), "claude");
    }

    #[test]
    fn test_classify_agent_codex() {
        for marker in ["CODEX_THREAD_ID", "CODEX_SESSION_ID"] {
            assert_eq!(classify_agent(None, &keys(&[marker, "PATH"])), "codex");
            assert_eq!(classify_agent(Some("  "), &keys(&[marker])), "codex");
            assert_eq!(classify_agent(Some("custom"), &keys(&[marker])), "custom");
        }
    }

    #[test]
    fn test_classify_agent_codex_requires_runtime_marker() {
        assert_eq!(
            classify_agent(
                None,
                &keys(&["CODEX_HOME", "CODEX_VERSION", "CODEX_THREAD_ID_EXTRA"])
            ),
            ""
        );
    }

    #[test]
    fn test_classify_agent_antigravity() {
        // The real shell env observed in Antigravity 2.2.1's agent terminal.
        assert_eq!(
            classify_agent(
                None,
                &keys(&["ANTIGRAVITY_AGENT", "ANTIGRAVITY_TRAJECTORY_ID", "PATH"])
            ),
            "antigravity"
        );
    }

    #[test]
    fn test_classify_agent_known_agents() {
        assert_eq!(classify_agent(None, &keys(&["CLAUDECODE"])), "claude");
        assert_eq!(classify_agent(None, &keys(&["GEMINI_CLI"])), "gemini");
        assert_eq!(classify_agent(None, &keys(&["CURSOR_TRACE_ID"])), "cursor");
        assert_eq!(classify_agent(None, &keys(&["COPILOT_AGENT"])), "copilot");
        assert_eq!(classify_agent(None, &keys(&["PATH", "HOME"])), "");
    }

    #[test]
    fn test_classify_agent_claudecode_must_match_exactly() {
        // CLAUDECODE is an exact-name check, not a prefix: a var like
        // CLAUDECODE_FOO shouldn't claim the claude attribution by accident.
        assert_eq!(classify_agent(None, &keys(&["CLAUDECODE_X"])), "");
    }

    // 1. estimate_tokens — verify ~4 chars/token ratio
    #[test]
    fn test_estimate_tokens() {
        assert_eq!(estimate_tokens(""), 0);
        assert_eq!(estimate_tokens("abcd"), 1); // 4 chars = 1 token
        assert_eq!(estimate_tokens("abcde"), 2); // 5 chars = ceil(1.25) = 2
        assert_eq!(estimate_tokens("a"), 1); // 1 char = ceil(0.25) = 1
        assert_eq!(estimate_tokens("12345678"), 2); // 8 chars = 2 tokens
    }

    // 2. args_display — format OsString vec
    #[test]
    fn test_args_display() {
        let args = vec![OsString::from("status"), OsString::from("--short")];
        assert_eq!(args_display(&args), "status --short");
        assert_eq!(args_display(&[]), "");

        let single = vec![OsString::from("log")];
        assert_eq!(args_display(&single), "log");
    }

    // 3. Tracker::record + get_recent — round-trip DB
    #[test]
    fn test_tracker_record_and_recent() {
        let tracker = Tracker::new().expect("Failed to create tracker");

        // Use unique test identifier to avoid conflicts with other tests
        let test_cmd = format!("bdo git status test_{}", std::process::id());

        tracker
            .record("git status", &test_cmd, 100, 20, 50)
            .expect("Failed to record");

        let recent = tracker.get_recent(10).expect("Failed to get recent");

        // Find our specific test record
        let test_record = recent
            .iter()
            .find(|r| r.rtk_cmd == test_cmd)
            .expect("Test record not found in recent commands");

        assert_eq!(test_record.saved_tokens, 80);
        assert_eq!(test_record.savings_pct, 80.0);
    }

    // 3b. record() masks secrets before they reach the DB
    #[test]
    fn test_record_redacts_secrets_at_rest() {
        let tracker = Tracker::new_in_memory().expect("Failed to create tracker");

        tracker
            .record(
                "curl -H 'Authorization: Bearer ghp_abcdefghijklmnopqrstuvwxyz012345' https://api.github.com",
                "bdo curl secret_roundtrip",
                100,
                20,
                5,
            )
            .expect("Failed to record");

        let stored: String = tracker
            .conn
            .query_row(
                "SELECT original_cmd FROM commands WHERE rtk_cmd = ?1",
                params!["bdo curl secret_roundtrip"],
                |row| row.get(0),
            )
            .expect("record not found");
        assert!(
            !stored.contains("ghp_abcdefghijklmnopqrstuvwxyz012345"),
            "token persisted unredacted: {stored}"
        );
        assert!(stored.contains("[REDACTED]"), "{stored}");
    }

    #[test]
    fn test_tracking_disabled_does_not_record() {
        let mut tracker = Tracker::new_in_memory().unwrap();
        tracker.tracking_enabled = false;

        tracker
            .record("git status", "bdo git status", 100, 20, 5)
            .unwrap();

        let count: i64 = tracker
            .conn
            .query_row("SELECT COUNT(*) FROM commands", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn test_cleanup_uses_configured_history_days() {
        let mut tracker = Tracker::new_in_memory().unwrap();
        tracker.history_days = 1;
        tracker
            .conn
            .execute(
                "INSERT INTO commands (timestamp, original_cmd, rtk_cmd, input_tokens, output_tokens, saved_tokens, savings_pct) VALUES (?1, 'x', 'bdo x', 1, 1, 0, 0)",
                params![time::rfc3339(time::days_ago(2))],
            )
            .unwrap();

        tracker.cleanup_old().unwrap();

        let count: i64 = tracker
            .conn
            .query_row("SELECT COUNT(*) FROM commands", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }

    #[cfg(unix)]
    #[test]
    fn test_database_path_rejects_symlink() {
        use std::os::unix::fs::symlink;

        let temp = tempfile::tempdir().unwrap();
        let victim = temp.path().join("victim.db");
        let link = temp.path().join("history.db");
        std::fs::write(&victim, "safe").unwrap();
        symlink(&victim, &link).unwrap();

        assert!(validate_database_path(&link).is_err());
        assert_eq!(std::fs::read_to_string(victim).unwrap(), "safe");
    }

    // 4. track_passthrough doesn't dilute stats (input=0, output=0)
    #[test]
    fn test_track_passthrough_no_dilution() {
        let tracker = Tracker::new().expect("Failed to create tracker");

        // Use unique test identifiers
        let pid = std::process::id();
        let cmd1 = format!("bdo cmd1_test_{}", pid);
        let cmd2 = format!("bdo cmd2_passthrough_test_{}", pid);

        // Record one real command with 80% savings
        tracker
            .record("cmd1", &cmd1, 1000, 200, 10)
            .expect("Failed to record cmd1");

        // Record passthrough (0, 0)
        tracker
            .record("cmd2", &cmd2, 0, 0, 5)
            .expect("Failed to record passthrough");

        // Verify both records exist in recent history
        let recent = tracker.get_recent(20).expect("Failed to get recent");

        let record1 = recent
            .iter()
            .find(|r| r.rtk_cmd == cmd1)
            .expect("cmd1 record not found");
        let record2 = recent
            .iter()
            .find(|r| r.rtk_cmd == cmd2)
            .expect("passthrough record not found");

        // Verify cmd1 has 80% savings
        assert_eq!(record1.saved_tokens, 800);
        assert_eq!(record1.savings_pct, 80.0);

        // Verify passthrough has 0% savings
        assert_eq!(record2.saved_tokens, 0);
        assert_eq!(record2.savings_pct, 0.0);

        // This validates that passthrough (0 input, 0 output) doesn't dilute stats
        // because the savings calculation is correct for both cases
    }

    #[test]
    fn test_command_percentage_is_weighted_by_tokens() {
        let tracker = Tracker::new().unwrap();
        let cmd = format!("bdo weighted-test-{}", std::process::id());
        // One large run saving 90% and nine tiny ones saving nothing: a mean of
        // per-run percentages would report 9%.
        tracker.record("x", &cmd, 10_000, 1_000, 0).unwrap();
        for _ in 0..9 {
            tracker.record("x", &cmd, 10, 10, 0).unwrap();
        }
        let summary = tracker.get_summary().unwrap();
        let (_, count, saved, pct, _) = summary
            .by_command
            .iter()
            .find(|(name, ..)| *name == cmd)
            .expect("command listed")
            .clone();
        assert_eq!((count, saved), (10, 9_000));
        assert!((pct - 89.2).abs() < 0.1, "{pct}");
    }

    #[test]
    fn test_low_savings_commands_do_not_return_arguments() {
        let tracker = Tracker::new_in_memory().unwrap();
        tracker
            .record(
                "curl https://example.test/?token=secret",
                "bdo curl https://example.test/?token=secret",
                100,
                80,
                1,
            )
            .unwrap();

        let rows = tracker.low_savings_commands(5).unwrap();
        assert_eq!(rows, vec![("curl".to_string(), 20.0)]);
    }

    #[cfg(unix)]
    #[test]
    fn test_private_permissions_are_owner_only() {
        use std::os::unix::fs::PermissionsExt;

        let tmpdir = tempfile::tempdir().unwrap();
        let file = tmpdir.path().join("history.db");
        std::fs::write(&file, "test").unwrap();
        set_private_directory_permissions(tmpdir.path()).unwrap();
        set_private_file_permissions(&file).unwrap();

        assert_eq!(
            std::fs::metadata(tmpdir.path())
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
        assert_eq!(
            std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    #[cfg(unix)]
    #[test]
    fn test_private_sqlite_permissions_cover_sidecars() {
        use std::os::unix::fs::PermissionsExt;

        let tmpdir = tempfile::tempdir().unwrap();
        let db = tmpdir.path().join("history.db");
        std::fs::write(&db, "db").unwrap();
        std::fs::write(format!("{}-wal", db.display()), "wal").unwrap();
        std::fs::write(format!("{}-shm", db.display()), "shm").unwrap();
        set_private_sqlite_permissions(&db).unwrap();

        for path in [
            db.clone(),
            PathBuf::from(format!("{}-wal", db.display())),
            PathBuf::from(format!("{}-shm", db.display())),
        ] {
            assert_eq!(
                std::fs::metadata(path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }

    // get_by_agent groups rows and sums saved tokens. Both records get the same
    // (env-derived) agent, so they collapse into a single group of 2 — stable
    // regardless of the concrete agent value.
    #[test]
    fn test_get_by_agent_groups_and_sums() {
        let tracker = Tracker::new_in_memory().unwrap();
        tracker.record("a", "bdo a", 1000, 100, 5).unwrap();
        tracker.record("b", "bdo b", 1000, 100, 5).unwrap();
        let rows = tracker.get_by_agent(None).unwrap();
        assert_eq!(rows.len(), 1, "one agent group");
        assert_eq!(rows[0].1, 2, "count");
        assert_eq!(rows[0].2, 1800, "summed saved tokens (2 × 900)");
    }

    // 5. TimedExecution::track records with exec_time > 0
    #[test]
    fn test_timed_execution_records_time() {
        let timer = TimedExecution::start();
        std::thread::sleep(std::time::Duration::from_millis(10));
        timer.track("test cmd", "bdo test", "raw input data", "filtered");

        // Verify via DB that record exists
        let tracker = Tracker::new().expect("Failed to create tracker");
        let recent = tracker.get_recent(5).expect("Failed to get recent");
        assert!(recent.iter().any(|r| r.rtk_cmd == "bdo test"));
    }

    // 6. TimedExecution::track_passthrough records with 0 tokens
    #[test]
    fn test_timed_execution_passthrough() {
        let timer = TimedExecution::start();
        timer.track_passthrough("git tag", "bdo git tag (passthrough)");

        let tracker = Tracker::new().expect("Failed to create tracker");
        let recent = tracker.get_recent(5).expect("Failed to get recent");

        let pt = recent
            .iter()
            .find(|r| r.rtk_cmd.contains("passthrough"))
            .expect("Passthrough record not found");

        // savings_pct should be 0 for passthrough
        assert_eq!(pt.savings_pct, 0.0);
        assert_eq!(pt.saved_tokens, 0);
    }

    // 7. Tests run against a per-thread DB, never the user's history.db
    // (BDO_DB_PATH / config / default precedence: test_resolve_db_path_*).
    #[test]
    fn test_tests_use_isolated_per_thread_db() {
        let (here, _) = get_db_path_with_source().unwrap();
        let (default_path, _) = resolve_db_path(None, None);
        assert_ne!(here, default_path);

        let other = std::thread::spawn(|| get_db_path_with_source().unwrap().0)
            .join()
            .unwrap();
        assert_ne!(here, other, "threads must not share a test DB");

        let tracker = Tracker::new().unwrap();
        tracker.record("ls", "bdo ls isolated", 10, 5, 1).unwrap();
        assert_eq!(tracker.get_recent(10).unwrap().len(), 1);
    }

    // resolve_db_path classifies overrides so Tracker::new only chmods the
    // default data dir, never a user-managed directory named by an override.
    #[test]
    fn test_resolve_db_path_env_override_wins_and_is_override() {
        use crate::core::utils::PathSource;
        let (p, s) = resolve_db_path(
            Some("/x/custom.db".to_string()),
            Some(PathBuf::from("/y/config.db")),
        );
        assert_eq!(p, PathBuf::from("/x/custom.db"));
        assert_eq!(s, PathSource::Override);
    }

    #[test]
    fn test_resolve_db_path_config_is_override() {
        use crate::core::utils::PathSource;
        let (p, s) = resolve_db_path(None, Some(PathBuf::from("/y/config.db")));
        assert_eq!(p, PathBuf::from("/y/config.db"));
        assert_eq!(s, PathSource::Override);
    }

    #[test]
    fn test_resolve_db_path_default_is_default() {
        use crate::core::utils::PathSource;
        let (p, s) = resolve_db_path(None, None);
        assert!(p.ends_with("bdo/history.db"));
        assert_eq!(s, PathSource::Default);
    }

    // 9. project_filter_params uses GLOB pattern with * wildcard // added
    #[test]
    fn test_project_filter_params_glob_pattern() {
        let (exact, glob) = project_filter_params(Some("/home/user/project"));
        assert_eq!(exact.unwrap(), "/home/user/project");
        // Must use * (GLOB) not % (LIKE) for subdirectory prefix matching
        let glob_val = glob.unwrap();
        assert!(glob_val.ends_with('*'), "GLOB pattern must end with *");
        assert!(!glob_val.contains('%'), "Must not contain LIKE wildcard %");
        assert_eq!(
            glob_val,
            format!("/home/user/project{}*", std::path::MAIN_SEPARATOR)
        );
    }

    // 10. project_filter_params returns None for None input // added
    #[test]
    fn test_project_filter_params_none() {
        let (exact, glob) = project_filter_params(None);
        assert!(exact.is_none());
        assert!(glob.is_none());
    }

    // 11. GLOB pattern safe with underscores in path names // added
    #[test]
    fn test_project_filter_params_underscore_safe() {
        // In LIKE, _ matches any single char; in GLOB, _ is literal
        let (exact, glob) = project_filter_params(Some("/home/user/my_project"));
        assert_eq!(exact.unwrap(), "/home/user/my_project");
        let glob_val = glob.unwrap();
        // _ must be preserved literally (GLOB treats _ as literal, LIKE does not)
        assert!(glob_val.contains("my_project"));
        assert_eq!(
            glob_val,
            format!("/home/user/my_project{}*", std::path::MAIN_SEPARATOR)
        );
    }

    // 12. record_parse_failure + get_parse_failure_summary roundtrip
    #[test]
    fn test_parse_failure_roundtrip() {
        let tracker = Tracker::new().expect("Failed to create tracker");
        let test_cmd = format!("git -C /path status test_{}", std::process::id());

        tracker
            .record_parse_failure(&test_cmd, "unrecognized subcommand", true)
            .expect("Failed to record parse failure");

        let summary = tracker
            .get_parse_failure_summary()
            .expect("Failed to get summary");

        assert!(summary.total >= 1);
        assert!(summary.recent.iter().any(|r| r.raw_command == test_cmd));
    }

    // 13. recovery_rate calculation
    #[test]
    fn test_parse_failure_recovery_rate() {
        let tracker = Tracker::new().expect("Failed to create tracker");
        let pid = std::process::id();

        // 2 successes, 1 failure
        tracker
            .record_parse_failure(&format!("cmd_ok1_{}", pid), "err", true)
            .unwrap();
        tracker
            .record_parse_failure(&format!("cmd_ok2_{}", pid), "err", true)
            .unwrap();
        tracker
            .record_parse_failure(&format!("cmd_fail_{}", pid), "err", false)
            .unwrap();

        let summary = tracker.get_parse_failure_summary().unwrap();
        // We can't assert exact rate because other tests may have added records,
        // but we can verify recovery_rate is between 0 and 100
        assert!(summary.recovery_rate >= 0.0 && summary.recovery_rate <= 100.0);
    }

    #[test]
    fn test_reset_all_clears_both_tables() {
        let tracker = Tracker::new_in_memory().expect("Failed to create in-memory tracker");
        let pid = std::process::id();

        // Insert into commands
        tracker
            .record(
                "git status",
                &format!("bdo git status reset_test_{}", pid),
                100,
                20,
                50,
            )
            .expect("Failed to record command");

        // Insert into parse_failures
        tracker
            .record_parse_failure(&format!("bad_cmd_reset_test_{}", pid), "parse error", false)
            .expect("Failed to record parse failure");

        // Reset everything
        tracker.reset_all().expect("Failed to reset");

        // Both tables should be empty
        let summary = tracker.get_summary().expect("Failed to get summary");
        assert_eq!(
            summary.total_commands, 0,
            "commands table should be empty after reset"
        );

        let failures = tracker
            .get_parse_failure_summary()
            .expect("Failed to get failure summary");
        assert_eq!(
            failures.total, 0,
            "parse_failures table should be empty after reset"
        );
    }

    // Timestamps are stored the way chrono's `to_rfc3339()` wrote them, and the windows
    // below compare those strings in SQL. A different form would put old and
    // new rows on different sides of a cutoff.

    fn insert_command_at(tracker: &Tracker, at: &str, saved: i64) {
        tracker
            .conn
            .execute(
                "INSERT INTO commands (timestamp, original_cmd, rtk_cmd, input_tokens, output_tokens, saved_tokens, savings_pct) VALUES (?1, 'x', 'bdo x', ?2, 0, ?2, 100)",
                params![at, saved],
            )
            .unwrap();
    }

    fn insert_failure_at(tracker: &Tracker, at: &str) {
        tracker
            .conn
            .execute(
                "INSERT INTO parse_failures (timestamp, raw_command, error_message, fallback_succeeded) VALUES (?1, 'x', 'e', 0)",
                params![at],
            )
            .unwrap();
    }

    fn hours_ago(hours: i64) -> Timestamp {
        time::hours_ago(hours)
    }

    fn count_rows(tracker: &Tracker, table: &str) -> i64 {
        tracker
            .conn
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .unwrap()
    }

    #[test]
    fn test_stored_timestamps_keep_their_rfc3339_form() {
        let form = regex::Regex::new(
            r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d{3}|\.\d{6}|\.\d{9})?\+00:00$",
        )
        .unwrap();
        let tracker = Tracker::new_in_memory().unwrap();
        tracker
            .record("git status", "bdo git status", 100, 20, 5)
            .unwrap();
        tracker.record_parse_failure("bad", "err", true).unwrap();

        for table in ["commands", "parse_failures"] {
            let stored: String = tracker
                .conn
                .query_row(&format!("SELECT timestamp FROM {table}"), [], |row| {
                    row.get(0)
                })
                .unwrap();
            assert!(form.is_match(&stored), "{table}: {stored}");
            let at = time::parse(&stored).unwrap();
            let age = time::now().duration_since(at).as_secs();
            assert!((0..60).contains(&age), "{table}: {stored}");

            if table == "commands" {
                let recent = tracker.get_recent(1).unwrap();
                assert_eq!(recent[0].timestamp, at);
            }
        }
    }

    #[test]
    fn test_windows_count_rows_by_their_time() {
        let mut tracker = Tracker::new_in_memory().unwrap();
        let ages = [1, 23, 25, 24 * 29, 24 * 31];
        for (hours, saved) in ages.iter().zip([1, 10, 100, 1000, 10000]) {
            insert_command_at(&tracker, &time::rfc3339(hours_ago(*hours)), saved);
            insert_failure_at(&tracker, &time::rfc3339(hours_ago(*hours)));
        }

        let day_ago = hours_ago(24);
        assert_eq!(tracker.count_commands_since(day_ago).unwrap(), 2);
        assert_eq!(tracker.tokens_saved_24h(day_ago).unwrap(), 11);
        assert_eq!(tracker.parse_failures_since(day_ago).unwrap(), 2);
        assert_eq!(tracker.tokens_saved_30d().unwrap(), 1111);

        let days: std::collections::HashSet<_> = ages[..4]
            .iter()
            .map(|h| time::utc_seconds(hours_ago(*h))[..10].to_string())
            .collect();
        assert_eq!(tracker.active_days_30d().unwrap(), days.len() as i64);

        tracker.history_days = 30;
        tracker.cleanup_old().unwrap();
        assert_eq!(count_rows(&tracker, "commands"), 4);
        assert_eq!(count_rows(&tracker, "parse_failures"), 4);
    }

    #[test]
    fn test_first_seen_days_counts_from_the_oldest_record() {
        let ten_days_ago = time::days_ago(10);
        let stored_forms = [
            time::rfc3339(ten_days_ago),
            ten_days_ago.strftime("%Y-%m-%dT%H:%M:%S").to_string(),
            ten_days_ago.strftime("%Y-%m-%d %H:%M:%S").to_string(),
        ];
        for oldest in stored_forms {
            let tracker = Tracker::new_in_memory().unwrap();
            insert_command_at(&tracker, &oldest, 1);
            insert_command_at(&tracker, &time::rfc3339(hours_ago(1)), 1);
            assert_eq!(tracker.first_seen_days().unwrap(), 10, "{oldest}");
        }
    }
}
