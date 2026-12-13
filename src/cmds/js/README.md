# JavaScript / TypeScript / Node

> Part of [`src/cmds/`](../README.md) — see also [docs/contributing/TECHNICAL.md](../../../docs/contributing/TECHNICAL.md)

## Specifics

- `utils::js_tool_command()` resolves JS tools on PATH, then in `node_modules/.bin` from the current directory up to the repository root. It never starts a package manager (`npx`, `yarn exec`, `pnpm exec`), and fails if the executable is in neither place.
- `lint_cmd.rs` is a cross-ecosystem router: detects Python projects and delegates to `mypy_cmd` or `ruff_cmd`
- `vitest_cmd.rs` uses the `parser/` module for structured output parsing
- `playwright_cmd.rs` uses the `parser/` module for test result extraction
- `node_cmd.rs` handles `bdo node --test …` typed directly: the fallback for unknown commands hands it over when `--test` is among Node's own options (before the script, not with `--watch`), and the run goes through `node_test_filter.rs`. Every other use of `node` still runs unchanged. The hook rewrites `node --test …` to it
- `node_test_filter.rs` hides passing tests of Node's built-in test runner (`node --test`), in the spec reporter's output and in the TAP reporter's (the default of Node 22 and older when the output is not a terminal); `npm_cmd.rs` applies it to every npm script's output. It changes nothing unless the output has the runner's summary (`ℹ tests N`, or `TAP version 13` with `# tests N`), and shows a failed run whole if no test failure explains it
- `vitest_coverage_filter.rs` is specific to `npm run test:coverage`: on a successful, recognized Vitest coverage run it hides only all-passing file rows, leaving the coverage table, test summary, and diagnostics intact. Failed or unrecognized output gets the same npm filter as any other script

## Cross-command

- `lint_cmd` routes to `cmds/python/mypy_cmd` and `cmds/python/ruff_cmd` for Python projects
- `prettier_cmd` is also called by `cmds/system/format_cmd` as a format dispatcher target
