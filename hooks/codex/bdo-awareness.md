# Bushido - Rust Token Killer (Codex CLI)

**Usage**: Token-optimized CLI proxy for shell commands.

## Rule

Prefix every shell command with plain `bdo`. It works for any command: bdo
filters the output of the commands it knows and runs the rest unchanged.

```bash
bdo git status
bdo cargo test
bdo npm test
bdo rg "pattern" src      # same for grep, find, ls
bdo read src/main.rs      # in place of cat, head, tail
bdo sed -n 1,40p file     # no filter for sed: runs as is
```

Do not reach for `bdo proxy` by default: it turns filtering off, so no tokens
are saved. Use `bdo proxy <cmd>` only to rerun one command whose filtered
output left out something you need.

## Meta Commands

```bash
bdo gain            # Token savings analytics
bdo gain --history  # Recent command savings history
```

## Verification

```bash
bdo --version
bdo gain
which bdo
```
