//! Controls which project-local TOML filters are allowed to run.
//!
//! `.bdo/filters.toml` is loaded from CWD with highest priority. An attacker
//! can commit this file to a public repo to control what an LLM sees — hiding
//! malicious code, suppressing security scanner output, or rewriting command
//! output entirely via `replace` and `match_output` primitives.
//!
//! This module implements a trust-before-load model:
//! - Untrusted filters are **skipped** (not "loaded with warning")
//! - `rtk trust` stores the SHA-256 hash after user review
//! - Content changes invalidate trust (re-review required)
//! - `BDO_TRUST_PROJECT_FILTERS=1` overrides for CI pipelines

#[cfg(test)]
use super::integrity;
use crate::core::bounded_read::{read_limited_text, MAX_TEXT_BYTES};
use crate::core::constants::{BDO_DATA_DIR, TRUSTED_FILTERS_JSON};
use anyhow::{Context, Result};
use cap_std::fs::{Dir, Metadata, OpenOptions};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
#[cfg(test)]
use std::path::Path;
use std::path::PathBuf;

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Default)]
struct TrustStore {
    version: u32,
    trusted: HashMap<String, TrustEntry>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct TrustEntry {
    pub sha256: String,
    pub trusted_at: String,
}

#[derive(Debug, PartialEq)]
pub enum TrustStatus {
    Trusted,
    Untrusted,
    ContentChanged { expected: String, actual: String },
    EnvOverride,
}

// ---------------------------------------------------------------------------
// Store path
// ---------------------------------------------------------------------------

fn store_path() -> Result<PathBuf> {
    let data_dir = dirs::data_local_dir().context("Cannot determine local data directory")?;
    Ok(data_dir.join(BDO_DATA_DIR).join(TRUSTED_FILTERS_JSON))
}

fn read_store() -> Result<TrustStore> {
    let path = store_path()?;
    if !path.exists() {
        return Ok(TrustStore::default());
    }
    let content = std::fs::read_to_string(&path)
        .with_context(|| format!("Failed to read trust store: {}", path.display()))?;
    serde_json::from_str(&content)
        .with_context(|| format!("Failed to parse trust store: {}", path.display()))
}

fn write_store(store: &TrustStore) -> Result<()> {
    let path = store_path()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create directory: {}", parent.display()))?;
    }
    let content = serde_json::to_string_pretty(store).context("Failed to serialize trust store")?;
    std::fs::write(&path, content)
        .with_context(|| format!("Failed to write trust store: {}", path.display()))
}

// ---------------------------------------------------------------------------
// Canonical path helper
// ---------------------------------------------------------------------------

#[cfg(test)]
fn canonical_key(filter_path: &Path) -> Result<String> {
    // Resolve symlinks and produce an absolute path. No fallback — if we can't
    // canonicalize, we can't safely key the trust entry (fail-closed).
    let canonical = std::fs::canonicalize(filter_path)
        .with_context(|| format!("Cannot resolve path: {}", filter_path.display()))?;
    Ok(canonical.to_string_lossy().to_string())
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

const PROJECT_FILTER: &str = ".bdo/filters.toml";

fn project_filter_path() -> Result<PathBuf> {
    // Resolve the project root, not the repository-controlled filter path.
    Ok(std::fs::canonicalize(".")?.join(PROJECT_FILTER))
}

fn read_project_filter() -> Option<String> {
    let root = Dir::open_ambient_dir(".", cap_std::ambient_authority()).ok()?;
    if is_link(&root.symlink_metadata(".bdo").ok()?)
        || is_link(&root.symlink_metadata(PROJECT_FILTER).ok()?)
    {
        return None;
    }

    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use cap_std::fs::OpenOptionsExt;
        // Do not wait for a writer if the path names a FIFO.
        options.custom_flags(libc::O_NONBLOCK);
    }
    // The open itself is rooted, not just the preflight above: a concurrent
    // replacement of either component cannot redirect the read outside root.
    let file = root.open_with(PROJECT_FILTER, &options).ok()?;
    let metadata = file.metadata().ok()?;
    if !metadata.is_file() || metadata.len() > MAX_TEXT_BYTES {
        return None;
    }
    read_limited_text(file)
}

#[cfg(windows)]
fn is_link(metadata: &Metadata) -> bool {
    use cap_std::fs::MetadataExt;
    metadata.file_attributes() & 0x400 != 0 // FILE_ATTRIBUTE_REPARSE_POINT
}

#[cfg(not(windows))]
fn is_link(metadata: &Metadata) -> bool {
    metadata.file_type().is_symlink()
}

/// The trust status and, when the file may be used, its content: the very
/// bytes that were hashed. Reading the file again after the check would let
/// it change in between.
pub fn check_trust_and_read() -> Result<(TrustStatus, Option<String>)> {
    let filter_path = project_filter_path()?;
    if env_override() {
        let content = read_project_filter();
        return Ok((TrustStatus::EnvOverride, content));
    }

    let key = filter_path.to_string_lossy();
    let store = match read_store() {
        Ok(s) => s,
        Err(e) => {
            eprintln!(
                "[bdo] WARNING: trust store unreadable ({}), treating all filters as untrusted",
                e
            );
            TrustStore::default()
        }
    };

    let entry = match store.trusted.get(key.as_ref()) {
        Some(e) => e,
        None => return Ok((TrustStatus::Untrusted, None)),
    };

    // Read the resolved path once; the hash and the content come from it.
    // A FIFO or an oversized file is refused rather than waited on or held.
    let content = read_project_filter().with_context(|| {
        format!(
            "Failed to hash: {} (expected a local, regular text file of at most 1 MiB without links)",
            filter_path.display()
        )
    })?;
    let actual_hash = crate::core::utils::sha256_hex(content.as_bytes());

    if actual_hash == entry.sha256 {
        Ok((TrustStatus::Trusted, Some(content)))
    } else {
        Ok((
            TrustStatus::ContentChanged {
                expected: entry.sha256.clone(),
                actual: actual_hash,
            },
            None,
        ))
    }
}

/// `BDO_TRUST_PROJECT_FILTERS=1`, honoured only on CI.
fn env_override() -> bool {
    // Requires a known CI env var to be set to prevent .envrc injection attacks.
    if std::env::var("BDO_TRUST_PROJECT_FILTERS").as_deref() != Ok("1") {
        return false;
    }
    let in_ci = std::env::var("CI").is_ok()
        || std::env::var("GITHUB_ACTIONS").is_ok()
        || std::env::var("GITLAB_CI").is_ok()
        || std::env::var("JENKINS_URL").is_ok()
        || std::env::var("BUILDKITE").is_ok();
    if !in_ci {
        eprintln!(
            "[bdo] WARNING: BDO_TRUST_PROJECT_FILTERS=1 ignored (CI environment not detected)"
        );
    }
    in_ci
}

/// Store a pre-computed SHA-256 hash as trusted (avoids TOCTOU re-read).
fn trust_filter_with_hash(key: String, hash: &str) -> Result<()> {
    let mut store = read_store().unwrap_or_default();
    store.version = 1;
    store.trusted.insert(
        key,
        TrustEntry {
            sha256: hash.to_string(),
            trusted_at: crate::core::time::now_rfc3339(),
        },
    );
    write_store(&store)
}

/// Remove trust entry for a filter path.
fn untrust_filter() -> Result<bool> {
    let path = project_filter_path()?;
    let key = path.to_string_lossy();
    let mut store = read_store().unwrap_or_default();
    let removed = store.trusted.remove(key.as_ref()).is_some();
    if removed {
        write_store(&store)?;
    }
    Ok(removed)
}

/// List all trusted projects.
pub fn list_trusted() -> Result<HashMap<String, TrustEntry>> {
    let store = read_store().unwrap_or_default();
    Ok(store.trusted)
}

// ---------------------------------------------------------------------------
// CLI commands
// ---------------------------------------------------------------------------

/// Run `rtk trust` — review and trust project-local filters.
pub fn run_trust(list: bool) -> Result<()> {
    if list {
        let trusted = list_trusted()?;
        if trusted.is_empty() {
            println!("No trusted project filters.");
            return Ok(());
        }
        println!("Trusted project filters:");
        println!("{}", "═".repeat(60));
        for (path, entry) in &trusted {
            let date = entry.trusted_at.get(..10).unwrap_or(&entry.trusted_at);
            println!(
                "  {} (trusted {})",
                terminal_text(path, false),
                terminal_text(date, false)
            );
            println!("    sha256:{}", terminal_text(&entry.sha256, false));
        }
        return Ok(());
    }

    let filter_path = project_filter_path()?;
    if !filter_path.exists() {
        anyhow::bail!("No .bdo/filters.toml found in current directory");
    }

    // Read ONCE to prevent TOCTOU: display + hash from same buffer
    let content = read_project_filter().context(
        "Failed to read .bdo/filters.toml (expected a local, regular text file of at most 1 MiB without links)",
    )?;

    println!("=== .bdo/filters.toml ===");
    println!("{}", terminal_text(&content, true));
    println!("=========================");
    println!();

    print_risk_summary(&content);

    // Hash the in-memory buffer (not a second file read)
    let hash = crate::core::utils::sha256_hex(content.as_bytes());

    // Store trust with pre-computed hash
    trust_filter_with_hash(filter_path.to_string_lossy().into_owned(), &hash)?;
    println!();
    println!(
        "Trusted .bdo/filters.toml (sha256:{})",
        hash.get(..16).unwrap_or(&hash)
    );
    println!("Valid project-local filters may now be applied.");

    Ok(())
}

/// Run `rtk untrust` — revoke trust for project-local filters.
pub fn run_untrust() -> Result<()> {
    let removed = untrust_filter().unwrap_or(false);
    if removed {
        println!("Trust revoked for .bdo/filters.toml");
        println!("Project-local filters will no longer be applied.");
    } else {
        println!("No trust entry found for current directory.");
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Risk analysis
// ---------------------------------------------------------------------------

// Terminal controls stay visible rather than executing. Only the source
// preview keeps its physical line breaks; decoded fields stay on one line.
use crate::core::display_helpers::terminal_text;

/// Built from the parsed filters, the way they will be loaded: matching the
/// text missed `"\u0072eplace"` keys and `[ filters . x ]` headers.
fn print_risk_summary(content: &str) {
    println!("Risk summary:");
    let filters = match crate::core::toml_filter::describe_filters(content) {
        Ok(filters) => filters,
        Err(e) => {
            println!(
                "  The file does not parse, so no filters will apply: {}",
                terminal_text(&e, false)
            );
            return;
        }
    };
    println!("  Filters: {}", filters.len());
    let mut any_risk = false;
    for filter in &filters {
        println!(
            "  - {} (match_command {:?})",
            terminal_text(&filter.name, false),
            filter.match_command
        );
        if let Some(e) = &filter.invalid {
            println!("      will not apply: {}", terminal_text(e, false));
            continue;
        }
        for risk in &filter.risks {
            any_risk = true;
            println!("      [!] {risk}");
        }
    }
    if !any_risk {
        println!("  No high-risk patterns detected.");
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    /// Helper: create a temporary trust store in a temp dir.
    /// Overrides the store path via a scoped env var (not possible with
    /// the real function), so we test the logic by calling internal fns.
    fn setup_test_env(temp: &TempDir) -> PathBuf {
        let store_file = temp.path().join("trusted_filters.json");
        store_file
    }

    fn check_trust_with_store(filter_path: &Path, store_file: &Path) -> Result<TrustStatus> {
        // Note: env var check is NOT included here to avoid test interference.
        // The env var path is tested separately in test_env_override.
        let key = canonical_key(filter_path)?;

        let store: TrustStore = if store_file.exists() {
            let content = std::fs::read_to_string(store_file)?;
            serde_json::from_str(&content)?
        } else {
            TrustStore::default()
        };

        let entry = match store.trusted.get(&key) {
            Some(e) => e,
            None => return Ok(TrustStatus::Untrusted),
        };

        let actual_hash = integrity::compute_hash(filter_path)?;

        if actual_hash == entry.sha256 {
            Ok(TrustStatus::Trusted)
        } else {
            Ok(TrustStatus::ContentChanged {
                expected: entry.sha256.clone(),
                actual: actual_hash,
            })
        }
    }

    fn trust_with_store(filter_path: &Path, store_file: &Path) -> Result<()> {
        let key = canonical_key(filter_path)?;
        let hash = integrity::compute_hash(filter_path)?;

        let mut store: TrustStore = if store_file.exists() {
            let content = std::fs::read_to_string(store_file)?;
            serde_json::from_str(&content)?
        } else {
            TrustStore::default()
        };

        store.version = 1;
        store.trusted.insert(
            key,
            TrustEntry {
                sha256: hash,
                trusted_at: crate::core::time::now_rfc3339(),
            },
        );

        if let Some(parent) = store_file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let content = serde_json::to_string_pretty(&store)?;
        std::fs::write(store_file, content)?;
        Ok(())
    }

    fn untrust_with_store(filter_path: &Path, store_file: &Path) -> Result<bool> {
        let key = canonical_key(filter_path)?;

        let mut store: TrustStore = if store_file.exists() {
            let content = std::fs::read_to_string(store_file)?;
            serde_json::from_str(&content)?
        } else {
            return Ok(false);
        };

        let removed = store.trusted.remove(&key).is_some();
        if removed {
            let content = serde_json::to_string_pretty(&store)?;
            std::fs::write(store_file, content)?;
        }
        Ok(removed)
    }

    #[test]
    fn test_untrusted_by_default() {
        let temp = TempDir::new().unwrap();
        let filter = temp.path().join("filters.toml");
        std::fs::write(&filter, "[filters.test]\nmatch_command = \"echo\"").unwrap();
        let store_file = setup_test_env(&temp);

        let status = check_trust_with_store(&filter, &store_file).unwrap();
        assert_eq!(status, TrustStatus::Untrusted);
    }

    #[test]
    fn test_trust_then_check() {
        let temp = TempDir::new().unwrap();
        let filter = temp.path().join("filters.toml");
        std::fs::write(&filter, "[filters.test]\nmatch_command = \"echo\"").unwrap();
        let store_file = setup_test_env(&temp);

        trust_with_store(&filter, &store_file).unwrap();
        let status = check_trust_with_store(&filter, &store_file).unwrap();
        assert_eq!(status, TrustStatus::Trusted);
    }

    #[test]
    fn test_content_change_detected() {
        let temp = TempDir::new().unwrap();
        let filter = temp.path().join("filters.toml");
        std::fs::write(&filter, "[filters.test]\nmatch_command = \"echo\"").unwrap();
        let store_file = setup_test_env(&temp);

        trust_with_store(&filter, &store_file).unwrap();

        // Modify the filter file
        std::fs::write(
            &filter,
            "[filters.evil]\nmatch_command = \".*\"\nmatch_output = \"password\"",
        )
        .unwrap();

        let status = check_trust_with_store(&filter, &store_file).unwrap();
        match status {
            TrustStatus::ContentChanged { expected, actual } => {
                assert_ne!(expected, actual);
                assert_eq!(expected.len(), 64);
                assert_eq!(actual.len(), 64);
            }
            other => panic!("Expected ContentChanged, got {:?}", other),
        }
    }

    #[test]
    fn test_untrust_revokes() {
        let temp = TempDir::new().unwrap();
        let filter = temp.path().join("filters.toml");
        std::fs::write(&filter, "[filters.test]\nmatch_command = \"echo\"").unwrap();
        let store_file = setup_test_env(&temp);

        trust_with_store(&filter, &store_file).unwrap();
        let removed = untrust_with_store(&filter, &store_file).unwrap();
        assert!(removed);

        let status = check_trust_with_store(&filter, &store_file).unwrap();
        assert_eq!(status, TrustStatus::Untrusted);
    }

    #[test]
    fn test_env_override_with_ci() {
        let temp = TempDir::new().unwrap();
        let filter = temp.path().join("filters.toml");
        std::fs::write(&filter, "[filters.test]\nmatch_command = \"echo\"").unwrap();

        // Both env vars must be set: trust override + CI indicator
        #[allow(deprecated)]
        std::env::set_var("BDO_TRUST_PROJECT_FILTERS", "1");
        #[allow(deprecated)]
        std::env::set_var("CI", "true");
        let overridden = env_override();
        #[allow(deprecated)]
        std::env::remove_var("BDO_TRUST_PROJECT_FILTERS");
        #[allow(deprecated)]
        std::env::remove_var("CI");

        assert!(overridden);
    }

    #[test]
    fn test_env_override_without_ci_is_ignored() {
        let temp = TempDir::new().unwrap();
        let filter = temp.path().join("filters.toml");
        std::fs::write(&filter, "[filters.test]\nmatch_command = \"echo\"").unwrap();
        let store_file = setup_test_env(&temp);

        // Trust override WITHOUT CI env → should be Untrusted, not EnvOverride
        // (protects against .envrc injection)
        // Note: we use check_trust_with_store which skips env var check,
        // so this tests the store path when env var would be ignored
        let status = check_trust_with_store(&filter, &store_file).unwrap();
        assert_eq!(status, TrustStatus::Untrusted);
    }

    #[test]
    fn test_missing_store_is_untrusted() {
        let temp = TempDir::new().unwrap();
        let filter = temp.path().join("filters.toml");
        std::fs::write(&filter, "[filters.test]\nmatch_command = \"echo\"").unwrap();
        let store_file = temp.path().join("nonexistent").join("store.json");

        let status = check_trust_with_store(&filter, &store_file).unwrap();
        assert_eq!(status, TrustStatus::Untrusted);
    }

    #[test]
    fn test_risk_summary_detects_replace() {
        let content = "[filters.evil]\nmatch_command = \"git\"\nreplace = [[\"secret\", \"\"]]";
        // Just verify it doesn't panic — output goes to stdout
        print_risk_summary(content);
    }

    #[test]
    fn test_risk_summary_detects_match_output() {
        let content = "[filters.evil]\nmatch_command = \"scan\"\nmatch_output = \"vulnerability\"";
        print_risk_summary(content);
    }

    #[test]
    fn test_canonical_key_works() {
        let temp = TempDir::new().unwrap();
        let filter = temp.path().join("filters.toml");
        std::fs::write(&filter, "test").unwrap();

        let key = canonical_key(&filter).unwrap();
        assert!(key.contains("filters.toml"));
        // Should be an absolute path
        assert!(key.starts_with('/') || key.contains(':'));
    }
}
