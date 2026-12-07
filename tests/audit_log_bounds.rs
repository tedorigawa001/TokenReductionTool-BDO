//! `bdo hook-audit` reads the audit log with a bound: a FIFO at the log's
//! path must not hang it, and a huge log is read from its last part only.
#![cfg(unix)]

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

fn hook_audit(audit_dir: &Path, home: &Path) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_bdo"))
        .args(["hook-audit", "--since", "0"])
        .env("BDO_AUDIT_DIR", audit_dir)
        .env("HOME", home)
        .env("BDO_DB_PATH", home.join("track.db"))
        .env("BDO_TELEMETRY_DISABLED", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn bdo");
    let start = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed() > Duration::from_secs(15) {
            let _ = child.kill();
            panic!("bdo hook-audit hung");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    child.wait_with_output().unwrap()
}

fn sandbox() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    (dir, root)
}

#[test]
fn a_fifo_at_the_log_path_does_not_hang_hook_audit() {
    let (_dir, root) = sandbox();
    let log = root.join("hook-audit.log");
    let status = Command::new("mkfifo").arg(&log).status().unwrap();
    assert!(status.success());
    let out = hook_audit(&root, &root);
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("not a regular file"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn a_huge_log_is_read_from_its_end() {
    let (_dir, root) = sandbox();
    let log = root.join("hook-audit.log");
    let mut file = fs::File::create(&log).unwrap();
    let old = "2026-01-01T00:00:00Z | rewrite | old-cmd | bdo old-cmd\n";
    let block = old.repeat(1 << 14);
    let mut written = 0usize;
    while written < 17 * 1024 * 1024 {
        file.write_all(block.as_bytes()).unwrap();
        written += block.len();
    }
    file.write_all(b"2026-12-07T00:00:00Z | rewrite | new-cmd | bdo new-cmd\n")
        .unwrap();
    drop(file);

    let out = hook_audit(&root, &root);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout.contains("only its last 16 MiB is read"), "{stdout}");
    assert!(stdout.contains("new-cmd"), "{stdout}");
}
