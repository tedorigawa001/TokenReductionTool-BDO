# Hook System

> See also [docs/contributing/TECHNICAL.md](../../docs/contributing/TECHNICAL.md) for the full architecture overview | [hooks/](../../hooks/README.md) for deployed hook artifacts

## Scope

The **lifecycle management** layer for LLM agent hooks: install, uninstall, verify integrity, audit usage, and manage trust. This component creates and maintains the hook artifacts that live in `hooks/` (root), but does **not** execute rewrite logic itself — that lives in `discover/registry`.

Owns: `bdo init` installation flows (5 agents via `AgentTarget` enum + 3 special modes: Gemini, Codex, OpenCode), SHA-256 integrity verification, hook version checking, audit log analysis, `bdo rewrite` CLI entry point, and TOML filter trust management.

Does **not** own: the deployed hook scripts themselves (that's `hooks/`), the rewrite pattern registry (that's `discover/`), or command filtering (that's `cmds/`).

Boundary notes:
- `rewrite_cmd.rs` is a thin CLI bridge — it exists to serve hooks (hooks call `bdo rewrite` as a subprocess) and delegates entirely to `discover/registry`.
- `trust.rs` gates project-local TOML filter execution. It lives here because the trust workflow is tied to hook-installed filter discovery, not to the core filter engine.

Project-scoped setup and removal reject repository-controlled symlinks and Windows reparse points before accessing their artifacts, including in dry-run mode. Copilot removal validates both artifact paths before deleting either one. Global configuration retains its intentional symlink support; Cline, Windsurf, Kilo Code and Antigravity rule removal remains project-scoped even with `-g`.

## Purpose
LLM agent integration layer that installs, validates, and executes command-rewriting hooks for AI coding assistants. Hooks intercept raw CLI commands (e.g., `git status`) and rewrite them to Bushido equivalents (e.g., `bdo git status`) so that LLM agents automatically benefit from token savings without explicit user configuration.

## Installation Modes

`bdo init` supports these installation flows:

| Mode | Command | Creates | Patches |
|------|---------|---------|----------|
| Default (global) | `bdo init -g` | Hook, SHA-256 hash, Bushido.md | settings.json, CLAUDE.md |
| Hook only | `bdo init -g --hook-only` | Hook, SHA-256 hash | settings.json |
| Claude-MD (legacy) | `bdo init --claude-md` | 134-line Bushido block | CLAUDE.md |
| Windsurf | `bdo init -g --agent windsurf` | `.windsurfrules` | -- |
| Cline | `bdo init --agent cline` | `.clinerules` | -- |
| Codex | `bdo init --codex` | Bushido.md in `$CODEX_HOME` or `~/.codex` | AGENTS.md |
| Cursor | `bdo init -g --agent cursor` | Cursor hook | hooks.json |
| Pi | `bdo init --agent pi` | `.pi/extensions/bdo.ts` | -- |
| Hermes | `bdo init --agent hermes` | Python plugin in `~/.hermes/plugins/bdo-rewrite/` | `config.yaml` `plugins.enabled` |


## Integrity Verification

The integrity system prevents unauthorized hook modifications:

1. At install: `integrity::store_hash()` computes SHA-256 of the hook file, writes to `~/.claude/hooks/.bdo-hook.sha256` (read-only 0o444)
2. At runtime: `integrity::runtime_check()` re-computes hash and compares; blocks execution if tampered
3. On demand: `bdo verify` prints detailed verification status (PASS/FAIL/WARN/SKIP)

Five integrity states:
- **Verified**: Hash matches stored value
- **Tampered**: Hash mismatch (blocks execution)
- **NoBaseline**: Hook exists but no hash stored (old install)
- **NotInstalled**: No hook, no hash
- **OrphanedHash**: Hash file exists, hook missing

## PatchMode Behavior

Controls how `bdo init` modifies agent settings files:

| Mode | Flag | Behavior |
|------|------|----------|
| Ask (default) | -- | Prompts user `[y/N]`; defaults to No if stdin not terminal |
| Auto | `--auto-patch` | Patches without prompting; for CI/scripted installs |
| Skip | `--no-patch` | Prints manual instructions; user patches manually |

## Atomicity and Safety

All file operations use atomic writes (tempfile + rename) to prevent corruption on crash. Settings files are backed up to `.bak` before modification. All operations are idempotent -- running `bdo init` multiple times is safe.

## Permission Model

Bushido enforces a permission precedence that matches Claude Code's least-privilege default:

```
Deny > Ask > Allow (explicit) > Default (ask)
```

Rules are loaded from all Claude Code `settings.json` files (project + global, including `.local` variants). Only `Bash(...)` rules are extracted; other scopes (Read, Write) are ignored.

| Verdict | Trigger | rewrite_cmd exit | Hook behavior |
|---------|---------|-----------------|---------------|
| Deny | `permissions.deny` rule matched | 2 | Passthrough — host tool handles denial |
| Ask | `permissions.ask` rule matched | 3 | Rewrite + let host tool prompt user |
| Allow | `permissions.allow` rule matched | 0 | Rewrite + auto-allow |
| Default | No rule matched | 3 | Native hooks leave the input unchanged for the host to evaluate |

### Per-tool support

| Native hook | Behavior on explicit Ask | Behavior on Default |
|------|------------|-------------------|
| Claude Code | Rewrites with `permissionDecision: "ask"` | Original input |
| Cursor | Original input | Original input |
| Gemini CLI | Original input | Original input |
| Copilot CLI / VS Code | No permission rules available to the hook | Original input; no automatic rewrite |

### Policy outside the settings files

- Claude Code: `managed-settings.json` and `managed-settings.d/*.json` are merged in. With `allowManagedPermissionRulesOnly`, only managed allow, ask and deny rules count. User settings and `remote-settings.json` follow `CLAUDE_CONFIG_DIR` (default: `~/.claude`). While a server-managed cache, a macOS configuration profile (device-level or in any user's subdirectory) or, under WSL, a Windows managed settings file (`/mnt/c/Program Files/ClaudeCode`) exists, the hook leaves commands unchanged, including when an expansion would require confirmation.
- Gemini CLI: `system-defaults.json` is resolved beside the effective system settings file unless `GEMINI_CLI_SYSTEM_DEFAULTS_PATH` overrides it. While either file exists, or a policy TOML file (user or admin) exists, or settings name `policyPaths`/`adminPolicyPaths`, nothing is rewritten. Known denials still apply.
- Rules from the host's command line (`--disallowedTools`, `--settings`, `--admin-policy`) and Windows registry policy are not visible.

The advisory `bdo rewrite` exit-code protocol is unchanged. Use `bdo hook claude` for Claude Code rather than the legacy shell wrapper.

### Implementation

- `permissions.rs` — loads deny/ask/allow rules, evaluates precedence, returns `PermissionVerdict`
- `rewrite_cmd.rs` — maps verdict to exit code (consumed by shell hook)
- `hook_cmd.rs` — maps verdict to JSON `permissionDecision` field (Copilot/Gemini)

## Exit Code Contract

Hook processors in `hook_cmd.rs` must return `Ok(())` on every path — success, no-match, parse error, and unexpected input. Returning `Err` propagates to `main()` and exits non-zero, which blocks the agent's command from executing. This violates the non-blocking guarantee documented in `hooks/README.md`.

## Adding New Functionality
To add support for a new AI coding agent: (1) add the hook installation logic to `init.rs` following the existing agent patterns, (2) if the agent requires a custom hook protocol (like Gemini's `BeforeTool`), add a processor function in `hook_cmd.rs`, (3) add the agent's hook file path to `hook_check.rs` for validation, and (4) update `integrity.rs` with the expected hash for the new hook file. Test by running `bdo init` in a fresh environment and verifying the hook rewrites commands correctly in the target agent.
