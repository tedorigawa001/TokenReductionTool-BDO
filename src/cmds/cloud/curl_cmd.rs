//! Runs curl and condenses long output for human consumption.
//!
//! Pipes / redirects (non-TTY) inherit curl's output handles, forwarding bytes
//! immediately without buffering. Terminal capture is bounded; oversized bodies
//! switch to byte-exact streaming instead of growing memory or a spool file.
//! The condensed-form-with-tee-hint path is reserved for non-JSON bodies on
//! a real terminal where a human reads the output and the tee file gives the
//! LLM a way to recover the raw response.
//!
//! Binary downloads (any non-UTF-8 byte sequence) are written through to
//! stdout as raw bytes, bypassing the UTF-8 lossy conversion that would
//! otherwise replace non-UTF-8 bytes with U+FFFD and corrupt the stream
//! (`#1087`).

use crate::core::tee::force_tee_hint;
use crate::core::tracking;
use crate::core::utils::resolved_command;
use anyhow::{Context, Result};
use std::borrow::Cow;
use std::io::{self, IsTerminal, Read, Write};
use std::process::{Child, Stdio};

const MAX_RESPONSE_SIZE: usize = 500;
const TERMINAL_CAPTURE_LIMIT: usize = 16 * 1024 * 1024;

/// The user's own `-s` / `--silent`, not an attached or separate option value.
fn user_silenced(args: &[String]) -> bool {
    const SHORT_WITH_VALUE: &str = "AbcCdDeEFhHKmoPQrTtuUwxXyYz";
    const LONG_WITH_VALUE: &[&str] = &[
        "--cert", "--config", "--connect-timeout", "--connect-to", "--continue-at",
        "--cookie", "--cookie-jar", "--data", "--data-ascii", "--data-binary", "--data-raw",
        "--data-urlencode", "--dump-header", "--etag-compare", "--etag-save", "--form",
        "--form-string", "--ftp-port", "--header", "--json", "--key", "--limit-rate",
        "--max-time", "--netrc-file", "--output", "--output-dir", "--preproxy", "--proxy",
        "--proxy-header", "--proxy-user", "--quote", "--range", "--referer", "--request",
        "--request-target", "--resolve", "--retry", "--retry-delay", "--retry-max-time",
        "--speed-limit", "--speed-time", "--telnet-option", "--time-cond", "--trace",
        "--trace-ascii", "--upload-file", "--url", "--url-query", "--user", "--user-agent",
        "--write-out",
    ];

    let mut silent = false;
    let mut input = args.iter();
    while let Some(arg) = input.next() {
        match arg.as_str() {
            "--" => break,
            "--silent" => silent = true,
            "--no-silent" => silent = false,
            name if LONG_WITH_VALUE.contains(&name) => {
                input.next();
            }
            _ => {
                if let Some(short) = arg.strip_prefix('-').filter(|s| !s.starts_with('-')) {
                    let mut flags = short.chars();
                    while let Some(flag) = flags.next() {
                        if SHORT_WITH_VALUE.contains(flag) {
                            if flags.as_str().is_empty() {
                                input.next();
                            }
                            break;
                        }
                        if flag == 's' {
                            silent = true;
                        }
                    }
                }
            }
        }
    }
    silent
}

pub fn run(args: &[String], verbose: u8) -> Result<i32> {
    let timer = tracking::TimedExecution::start();
    let mut cmd = resolved_command("curl");
    cmd.arg("-s"); // Silent mode (no progress bar)
    // -s also hides curl's own error messages ("Could not resolve host").
    // -S brings them back, unless the user asked for -s themselves.
    if !user_silenced(args) {
        cmd.arg("-S");
    }

    for arg in args {
        cmd.arg(arg);
    }

    if verbose > 0 {
        eprintln!("Running: curl -s {}", args.join(" "));
    }

    // Never collect piped data (including stderr) in bdo. Native handles let
    // downstream consumers receive bytes immediately and close the transfer.
    // Keep the previous null-stdin behavior of Command::output().
    cmd.stdin(Stdio::null()).stderr(Stdio::inherit());
    if !std::io::stdout().is_terminal() {
        let status = cmd.stdout(Stdio::inherit()).status().context("Failed to run curl")?;
        let exit_code = status.code().unwrap_or(1);
        if !status.success() {
            eprintln!("FAILED: curl (exit code {exit_code})");
        }
        timer.track_passthrough(
            &format!("curl {}", args.join(" ")),
            &format!("bdo curl {}", args.join(" ")),
        );
        return Ok(exit_code);
    }

    let mut child = CurlChild(cmd.stdout(Stdio::piped()).spawn().context("Failed to run curl")?);
    let stdout = child.0.stdout.take().context("No curl stdout handle")?;
    let body = read_terminal_body(stdout, &mut io::stdout().lock(), TERMINAL_CAPTURE_LIMIT)
        .context("Failed to forward curl response")?;
    let status = child.0.wait().context("Failed to wait for curl")?;
    let exit_code = status.code().unwrap_or(1);

    let TerminalBody::Captured(bytes) = body else {
        if !status.success() {
            eprintln!("FAILED: curl (exit code {exit_code})");
        }
        timer.track_passthrough(
            &format!("curl {}", args.join(" ")),
            &format!("bdo curl {}", args.join(" ")),
        );
        return Ok(exit_code);
    };

    // Skip filtering on failure: curl can return HTML error bodies that would
    // be misleading to summarize, and we want the real exit code surfaced.
    if !status.success() {
        // Native stderr has already been forwarded without an unbounded buffer.
        eprintln!("FAILED: curl {}", String::from_utf8_lossy(&bytes).trim());
        return Ok(exit_code);
    }

    // Binary detection: if the body is not valid UTF-8, `from_utf8_lossy`
    // would replace every invalid byte with U+FFFD and corrupt the stream
    // (gzip, zip, png, pdf, elf, ... — any binary format). Write raw bytes
    // through and skip filtering. Tracking is recorded as passthrough
    // (0% savings) since token counts over binary content have no meaning.
    if is_binary(&bytes) {
        let stdout = std::io::stdout();
        let mut handle = stdout.lock();
        handle
            .write_all(&bytes)
            .context("Failed to write binary response to stdout")?;
        timer.track_passthrough(
            &format!("curl {}", args.join(" ")),
            &format!("bdo curl {}", args.join(" ")),
        );
        return Ok(exit_code);
    }

    let raw = String::from_utf8_lossy(&bytes).into_owned();
    let filtered = filter_curl_output(&raw, true);

    println!("{}", filtered.content);
    if let Some(hint) = &filtered.tee_hint {
        println!("{}", hint);
    }

    timer.track(
        &format!("curl {}", args.join(" ")),
        &format!("bdo curl {}", args.join(" ")),
        &raw,
        &filtered.content,
    );

    Ok(exit_code)
}

// A failed write (e.g. a closed consumer) must not leave curl running.
struct CurlChild(Child);

impl Drop for CurlChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[derive(Debug, PartialEq, Eq)]
enum TerminalBody {
    Captured(Vec<u8>),
    Streamed,
}

fn read_terminal_body(
    mut reader: impl Read,
    output: &mut impl Write,
    limit: usize,
) -> io::Result<TerminalBody> {
    let mut prefix = Vec::new();
    reader.by_ref().take(limit as u64 + 1).read_to_end(&mut prefix)?;
    if prefix.len() <= limit {
        return Ok(TerminalBody::Captured(prefix));
    }
    // Do not classify or summarize a partial body: a late binary byte must not
    // corrupt earlier bytes. Oversized text/JSON also remains complete.
    output.write_all(&prefix)?;
    io::copy(&mut reader, output)?;
    output.flush()?;
    Ok(TerminalBody::Streamed)
}

/// Returns `true` if `bytes` is not valid UTF-8 — which is exactly the
/// condition under which `from_utf8_lossy` would replace invalid bytes
/// with U+FFFD and corrupt downstream consumers (`#1087`).
///
/// This is correct by construction: the only reason to passthrough raw
/// bytes is to avoid the lossy conversion, and the only bytes that suffer
/// from it are the non-UTF-8 ones.
fn is_binary(bytes: &[u8]) -> bool {
    std::str::from_utf8(bytes).is_err()
}

fn filter_curl_output(raw: &str, is_tty: bool) -> FilterResult<'_> {
    let trimmed = raw.trim();

    // Heuristic: looks like a top-level JSON document. Numbers / booleans / null
    // are always under MAX_RESPONSE_SIZE so they don't need detection here.
    let looks_like_json = (trimmed.starts_with('{') && trimmed.ends_with('}'))
        || (trimmed.starts_with('[') && trimmed.ends_with(']'))
        || (trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2);

    // JSON bodies are never truncated (a mid-stream cut produces invalid JSON,
    // #1536). On a terminal we minify them — parse and re-serialize compact,
    // which is lossless, keeps the body valid, and drops the indentation/newlines
    // APIs commonly emit. But pipes / redirects must receive the body *unchanged*
    // (#1282): reformatting the byte stream would break consumers that depend on
    // the exact bytes — `curl URL | shasum`, `curl URL > file`, `curl URL | diff`.
    // So minify only when `is_tty`; otherwise pass through. On any parse failure
    // (truncated or non-standard JSON) we also pass through.
    if looks_like_json {
        if is_tty {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
                if let Ok(minified) = serde_json::to_string(&value) {
                    // Only adopt the minified form when it actually saves bytes; an
                    // already-compact body stays borrowed to avoid a needless alloc.
                    if minified.len() < trimmed.len() {
                        return FilterResult {
                            content: Cow::Owned(minified),
                            tee_hint: None,
                        };
                    }
                }
            }
        }
        return FilterResult {
            content: Cow::Borrowed(trimmed),
            tee_hint: None,
        };
    }

    // Pass through unchanged when:
    // - stdout is not a terminal (pipes / redirects need the full body, #1282)
    // - body fits under the truncation threshold
    //
    // Critically, do NOT call `force_tee_hint` on this path — it has a side effect
    // (writes the raw body to a tee log file) and we don't need a recovery file
    // when the consumer already receives the full body.
    if !is_tty || trimmed.len() < MAX_RESPONSE_SIZE {
        return FilterResult {
            content: Cow::Borrowed(trimmed),
            tee_hint: None,
        };
    }

    // We're about to truncate for a human reader. Write a tee file so they (or
    // the LLM in their stead) can recover the full body from the printed hint.
    let Some(hint) = force_tee_hint(raw, "curl") else {
        // Tee disabled (BDO_TEE=0 or below MIN_TEE_SIZE): we have nowhere to
        // point a recovery hint to, so pass through rather than emit an
        // unrecoverable truncation marker.
        return FilterResult {
            content: Cow::Borrowed(trimmed),
            tee_hint: None,
        };
    };

    let mut end = MAX_RESPONSE_SIZE;
    // Don't cut in the middle of a UTF-8 character — .len() counts bytes.
    while !trimmed.is_char_boundary(end) {
        end -= 1;
    }
    FilterResult {
        content: Cow::Owned(format!(
            "{}... ({} bytes total)",
            &trimmed[..end],
            trimmed.len()
        )),
        tee_hint: Some(hint),
    }
}

struct FilterResult<'a> {
    content: Cow<'a, str>,
    tee_hint: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_terminal_capture_boundary_and_raw_overflow() {
        for len in [0, 31, 32, 33, 100_000] {
            let mut input = vec![b'x'; len];
            if len > 32 {
                input[len - 1] = 0xff;
            }
            let mut output = Vec::new();
            let result = read_terminal_body(input.as_slice(), &mut output, 32).unwrap();
            if len <= 32 {
                assert_eq!(result, TerminalBody::Captured(input));
                assert!(output.is_empty());
            } else {
                assert_eq!(result, TerminalBody::Streamed);
                assert_eq!(output, input);
            }
        }
    }

    #[test]
    fn test_terminal_overflow_stops_on_write_failure() {
        struct Closed;
        impl Write for Closed {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::ErrorKind::BrokenPipe.into())
            }
            fn flush(&mut self) -> io::Result<()> { Ok(()) }
        }
        let error = read_terminal_body(&b"oversized"[..], &mut Closed, 2).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
    }

    #[test]
    fn test_filter_curl_json_small_no_tee_hint() {
        let output = r#"{"r2Ready":true,"status":"ok"}"#;
        let result = filter_curl_output(output, true);
        assert_eq!(&*result.content, output);
        assert!(result.tee_hint.is_none());
    }

    #[test]
    fn test_filter_curl_non_json() {
        let output = "Hello, World!\nThis is plain text.";
        let result = filter_curl_output(output, true);
        assert_eq!(&*result.content, output);
    }

    #[test]
    fn test_filter_curl_long_output_truncated() {
        let long: String = "x".repeat(1000);
        let result = filter_curl_output(&long, true);
        assert!(result.content.starts_with('x'));
        assert!(result.content.contains("bytes total"));
        assert!(result.content.contains("1000"));
        assert!(result.content.len() < 600);
        assert!(result.tee_hint.is_some(), "TTY truncation must emit a hint");
    }

    #[test]
    fn test_filter_curl_multibyte_boundary() {
        let content = "a".repeat(499) + "é";
        let result = filter_curl_output(&content, true);
        assert!(result.content.contains("bytes total"));
        assert!(result.content.len() < 600);
    }

    #[test]
    fn test_filter_curl_exact_500_bytes() {
        let content = "a".repeat(500);
        let result = filter_curl_output(&content, true);
        assert!(result.content.contains("bytes total"));
    }

    // --- pretty-printed JSON is minified (lossless), saving tokens ---

    #[test]
    fn test_filter_curl_pretty_json_minified() {
        let pretty = "{\n  \"status\": \"ok\",\n  \"items\": [\n    1,\n    2,\n    3\n  ]\n}";
        let result = filter_curl_output(pretty, true);
        // Minified: valid JSON, no insignificant whitespace, smaller, no tee hint.
        assert_eq!(&*result.content, r#"{"status":"ok","items":[1,2,3]}"#);
        assert!(result.content.len() < pretty.len(), "should be smaller");
        assert!(result.tee_hint.is_none());
        // Still parses as JSON.
        assert!(serde_json::from_str::<serde_json::Value>(&result.content).is_ok());
    }

    #[test]
    fn test_filter_curl_pretty_json_passthrough_when_piped() {
        // Pipes / redirects must receive the body unchanged — never minified
        // (#1282) — so byte-sensitive consumers (shasum, diff, saved files) see
        // exactly what the server sent.
        let pretty = "[\n  {\n    \"a\": 1\n  }\n]";
        let result = filter_curl_output(pretty, false);
        assert_eq!(&*result.content, pretty, "piped JSON must not be reformatted");
        assert!(result.tee_hint.is_none());
    }

    #[test]
    fn test_filter_curl_json_preserves_key_order() {
        // `preserve_order` keeps the original field order through minification.
        let pretty = "{\n  \"z\": 1,\n  \"a\": 2,\n  \"m\": 3\n}";
        let result = filter_curl_output(pretty, true);
        assert_eq!(&*result.content, r#"{"z":1,"a":2,"m":3}"#);
    }

    #[test]
    fn test_filter_curl_invalid_json_passthrough() {
        // Looks like JSON (starts `{` ends `}`) but doesn't parse — must pass
        // through unchanged rather than be dropped or mangled.
        let broken = "{ this is not, valid json }";
        let result = filter_curl_output(broken, true);
        assert_eq!(&*result.content, broken);
        assert!(result.tee_hint.is_none());
    }

    // --- #1536: large JSON must remain parseable for downstream tools ---

    #[test]
    fn test_filter_curl_large_json_object_passthrough() {
        let payload = "x".repeat(600);
        let json = format!(r#"{{"data":"{}"}}"#, payload);
        let result = filter_curl_output(&json, true);
        assert!(!result.content.contains("bytes total"));
        assert!(result.content.starts_with('{'));
        assert!(result.content.ends_with('}'));
        assert!(result.tee_hint.is_none());
    }

    #[test]
    fn test_filter_curl_large_json_array_passthrough() {
        let body = (0..50)
            .map(|i| format!(r#"{{"id":{},"name":"item-{:04}"}}"#, i, i))
            .collect::<Vec<_>>()
            .join(",");
        let json = format!("[{}]", body);
        assert!(
            json.len() >= MAX_RESPONSE_SIZE,
            "fixture must exceed cap, got {}",
            json.len()
        );
        let result = filter_curl_output(&json, true);
        assert!(!result.content.contains("bytes total"));
        assert!(result.content.starts_with('['));
        assert!(result.content.ends_with(']'));
    }

    #[test]
    fn test_filter_curl_large_json_bare_string_passthrough() {
        // Bare top-level JSON string — e.g. an /api/token endpoint returning "<long-token>".
        let token = "z".repeat(800);
        let json = format!(r#""{}""#, token);
        let result = filter_curl_output(&json, true);
        assert!(!result.content.contains("bytes total"));
        assert!(result.content.starts_with('"'));
        assert!(result.content.ends_with('"'));
    }

    // --- #1282: pipes / redirects (non-TTY) must receive full body ---

    #[test]
    fn test_filter_curl_pipe_no_truncation_for_non_json() {
        let long: String = "x".repeat(1000);
        let result = filter_curl_output(&long, false);
        assert!(!result.content.contains("bytes total"));
        assert_eq!(result.content.len(), 1000);
        assert!(result.tee_hint.is_none());
    }

    #[test]
    fn test_filter_curl_pipe_no_truncation_for_json() {
        let payload = "y".repeat(600);
        let json = format!(r#"{{"data":"{}"}}"#, payload);
        let result = filter_curl_output(&json, false);
        assert!(!result.content.contains("bytes total"));
        assert!(result.content.ends_with('}'));
        assert!(result.tee_hint.is_none());
    }

    // --- Cow optimization: passthrough must not allocate ---

    #[test]
    fn test_filter_curl_passthrough_is_borrowed() {
        // Passthrough paths return Cow::Borrowed to avoid copying multi-MB bodies.
        let pipe_payload = "x".repeat(2000);
        let pipe_result = filter_curl_output(&pipe_payload, false);
        assert!(matches!(pipe_result.content, Cow::Borrowed(_)));

        let json_payload = format!(r#"[{}]"#, "1,".repeat(300));
        let json_result = filter_curl_output(&json_payload, true);
        assert!(matches!(json_result.content, Cow::Borrowed(_)));
    }

    // --- is_binary tests ----------------------------------------------------

    #[test]
    fn test_is_binary_gzip_magic_is_not_utf8() {
        // gzip magic 1f 8b — 0x8b is an invalid UTF-8 continuation byte
        let bytes = [0x1f, 0x8b, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x03];
        assert!(is_binary(&bytes));
    }

    #[test]
    fn test_is_binary_valid_utf8_text_is_not_binary() {
        assert!(!is_binary(br#"{"key": "value"}"#));
        assert!(!is_binary(b"<!DOCTYPE html>\n<html><body>Hi</body></html>"));
        assert!(!is_binary(b"Plain ASCII text"));
        assert!(!is_binary("Héllo wörld — emojis 🚀 ✓".as_bytes()));
    }

    #[test]
    fn test_is_binary_empty_is_not_binary() {
        // Empty input is technically valid UTF-8 and trivially safe to filter.
        assert!(!is_binary(&[]));
    }

    #[test]
    fn test_is_binary_text_with_nul_is_not_binary() {
        // NUL is valid UTF-8 (U+0000). Unusual in HTTP responses but the
        // function honors UTF-8 strictly — caller can still filter such
        // content safely. The bug we're fixing is only invalid UTF-8 bytes.
        assert!(!is_binary(b"text with\0embedded nul"));
    }
}
