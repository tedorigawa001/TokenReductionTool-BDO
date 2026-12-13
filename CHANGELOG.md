# Changelog

All notable changes to Bushido (bdo) will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.51.11] (2026-12-13)

### Fixed

- **`bdo node --test` hides passing tests.** bdo has no `node` command, so a test run
  typed directly passed through whole. It now goes through the filter that
  `bdo npm test` uses, for the spec and the TAP reporter, when `--test` is among Node's
  own options. Failures, the summary, Node's stderr and the exit code are kept. Output
  over 10 MiB, watch mode (`--watch`), `--raw`, a `--test` that belongs to a script and
  every other use of `node` run unchanged. The hook rewrites `node --test …` to
  `bdo node --test …`.
- **`bdo init -g` reports what it did.** It printed "Bushido.md (10 lines)" for a
  29-line file and "@Bushido.md reference added" when the reference was already there.
  It now prints the real line count, and "added" or "already present".

## [0.51.10] (2026-12-13)

### Fixed

- **`bdo npm test` hides passing tests of `node --test` in TAP output.** Node 22 and
  older write TAP when their output is not a terminal, and bdo recognized only the spec
  reporter, so everything passed through. A passing test now goes with its
  `# Subtest:` line and its YAML block. Failures with their details, `# SKIP` and
  `# TODO` tests, log lines and the summary stay. On a project with 1,068 tests the
  output went from 249,908 bytes to 6,130.
- **npm scripts keep TAP's `...` lines.** The npm filter dropped them as progress
  indicators, which cut the end off every YAML block, including failure details.

### Changed

- **Agent instructions no longer present `bdo proxy` as an everyday command.** In the
  usage history, 63% of all tokens went through `bdo proxy`, which turns filtering off;
  most of that came from Codex, which follows the text in `AGENTS.md`. The instructions
  for Codex, Claude Code, Copilot, Gemini CLI, Cline, Kilo Code, Windsurf and
  Antigravity now say that proxy is for rerunning one command whose filtered output left
  something out. The Codex text also says that plain `bdo` works for any command and
  shows `bdo read` and `bdo rg`.
- **`bdo init` updates instructions installed by an older version.** Run it again for
  your agent (for example `bdo init -g --codex`) to get the new text. For Cline,
  Windsurf, Kilo Code, Antigravity and Gemini CLI, an unedited older text is replaced
  and `--uninstall` removes it; a text you edited is left as it is.

## [0.51.9] (2026-12-07)

### Security

The low-severity findings from the code audit of bdo itself.

- **The hook applies policy from outside your own settings files, or does not rewrite.**
  A deny in Claude Code's managed settings, or in Gemini CLI's system settings or policy
  files, was not seen. A user allow such as `Bash(git:*)` then rewrote `git push` to
  `bdo git push` and allowed it, and the host's deny did not match the rewritten command.
  - Claude Code: `managed-settings.json` and `managed-settings.d/*.json` are read.
    `allowManagedPermissionRulesOnly` is honored. While server-managed settings, a macOS
    configuration profile or, under WSL, Windows managed settings exist, the hook leaves
    every command as written. User settings are read under `CLAUDE_CONFIG_DIR`.
  - Gemini CLI: system settings and system defaults add their deny lists. While either
    exists, or a policy TOML file or `policyPaths`/`adminPolicyPaths` is set, the hook
    does not rewrite.
  - Rules given on the agent's command line (`--disallowedTools`, `--settings`,
    `--admin-policy`) cannot be seen; the README says how to cover them.
- **A settings file that exists but cannot be read stops the rewrite.** Malformed JSON,
  a FIFO, a file over 1 MiB, a dangling link or a link loop used to be skipped, while
  other files' allow rules still applied.
- **`head` and `tail` across a newline are not rewritten.** `tail -n<newline>5 x` runs
  two commands in the shell; it was rewritten to one `bdo read x` and allowed.
- **No shared `/tmp` fallbacks.** Without a per-user data directory, the telemetry salt
  and the hook audit log were written under `/tmp`, where other users can create the
  directories first. bdo now writes nothing there, and `telemetry forget` no longer
  tries to delete `./bdo/history.db`.
- **serde_json 1.0.157** (RUSTSEC-2026-0649, RUSTSEC-2026-0650).

### Fixed

- **`bdo find`** runs native find for anything its own walker cannot answer, such as
  `-user`, `-L`, `-newer`, `-type l` or a second path. These were ignored, and every file
  was listed. Find actions (`-exec`, `-delete`, …) are still refused.
- **`bdo grep`** translates grep's `-z` to rg's `--null-data`, drops `-r` (rg's
  `--replace`) and maps `-R` to `--follow`. A trailing `-rn` used to replace every match
  with `n`.
- **`bdo curl`** adds `-S`, so curl's own errors are shown, unless you pass `-s`.
- **`bdo aws`** with `--output` or `--query` runs aws unfiltered; bdo no longer adds
  `--output json` over yours.
- **`bdo hook-audit`** reads at most the last 16 MiB of a regular file; a FIFO no longer
  hangs it.
- **Project-scoped `bdo gain`** matches the project path literally; `*`, `?` and `[` in
  it no longer act as wildcards.

## [0.51.8] (2026-12-07)

### Security

These fixes complete the code audit of bdo itself.

- **A missing JavaScript tool no longer runs a program the repository chooses.** When
  vitest, jest, prettier, biome, a JS linter, playwright, next, tsc or prisma was not on
  PATH, bdo ran it through `yarn exec`, `pnpm exec` or `npx`. Those read the repository's
  `yarnPath`, `packageManager` or `.npmrc`, which can run other code or download a
  package. bdo now runs the tool from PATH, or directly from `node_modules/.bin` between
  the current directory and the repository root, and fails if it is in neither place.
  No package manager starts. `bdo test --changed` does the same.
- **The uv fallback for `bdo pip` ignores repository config.** With no `pip` on PATH,
  bdo runs `uv pip` with `UV_NO_CONFIG=1`, so a repository's `uv.toml` or `[tool.uv]`
  cannot choose the package index.
- **Secrets in more forms are masked before bdo stores a command.** This covers
  `Authorization` with any scheme and `Proxy-Authorization`, `X-*-Key` headers, a token
  as the whole URL userinfo, `?auth=` and `?apikey=`, `*_KEY=`, `*_PASS=` and `*_PWD=`,
  `sshpass -p`, `redis-cli -a`, curl `--oauth2-bearer`, `-U` and `--proxy-user`.
- **Output a repository controls can no longer forge bdo's summaries.**
  - `bdo rspec` uses only the summary that follows RSpec's `Finished in` line. A spec
    that printed `0 examples, 0 failures` hid the real failures.
  - `bdo git log` separates commits with NUL. A commit body could fake extra commits.
- **Repository files are read with a size limit.** `bdo dotnet test` (`*.csproj`,
  `Directory.Build.props`, `global.json`) and `.bdo/filters.toml` read at most 1 MiB of a
  regular file, so a FIFO no longer hangs bdo. `.bdo/filters.toml` is opened inside the
  project with links refused.
- **Reports no longer pass control bytes to the terminal.** `gain --failures`, `learn`,
  `discover` and `hook-audit` show ESC, BEL and other control characters escaped.

### Fixed

- **`bdo git diff` and `bdo git show` keep what git reports.** A failing diff, the output
  of `--check`, `--exit-code`, `--name-only`, `--name-status`, `--raw` and `--quiet`, and
  `--output=FILE` now behave as with git, with git's exit code. `--no-index` and `-z` are
  passed through byte for byte. `bdo git diff --raw` reaches git.
- **Reports no longer panic on multibyte text.** `gain --failures`, `find` and `session`
  cut text by character.
- **`bdo vitest` and `bdo jest` keep the user's arguments.** Only a leading `run` is
  dropped, so `-t run` keeps its meaning, and everything after `--` is passed unchanged.
  With the user's own `--reporter`, `--reporters`, `--outputFile` or `--json`, bdo does
  not add its JSON reporter and shows the output unfiltered.
- **`bdo gh repo view`** puts its `--json` before the user's arguments, and passes
  `--web`, `--jq`, `--template`, `--json` and `--branch` to gh unchanged.
- **`bdo git log -z`** counts commits correctly.

## [0.51.7] (2026-12-06)

### Security

These fixes come from a code audit of bdo itself.

- **A leading `--` reaches the wrapped tool.** clap dropped a `--` placed before a
  subcommand's trailing arguments, so the next word was read as an option. For example,
  `bdo git log -- --output=FILE` wrote the file, `bdo git add -- -A` staged everything, and
  `bdo git push -- --force origin main` force-pushed. A deny rule on the command as written
  did not match. The `--` is now kept for every wrapped tool. `bdo git stash -- <pathspec>`
  runs `git stash push -- <pathspec>`. In `proxy`, `run`, `err`, `test`, `summary` and
  `hook check`, `--` is still bdo's own separator.
- **A ripgrep config file can no longer add options.** `bdo grep` runs rg with
  `--no-config`, so `RIPGREP_CONFIG_PATH` cannot bring in `--pre` or change the search. The
  hook leaves a typed `rg` as written when `RIPGREP_CONFIG_PATH` is set.
- **The hook no longer allows a compound command that hides a denied part.** Deny and ask
  rules now see past `!`, `if`/`while` and similar keywords, `( )` and `{ }`, `time`,
  `nohup`, `nice`, `timeout`, a path to the program, `bdo proxy` or `bdo <cmd>`, and git's
  global options. A command whose real program cannot be read is not allowed automatically
  while any rule exists. That covers `sh -c`, `eval`, `xargs`, `find -exec`, a wrapper with
  options and a git alias. Claude Code asks the user; Cursor and Gemini CLI block it with a
  reason. A deny that matches only past a wrapper is sent to Claude Code and Cursor as an
  explicit deny, since they match rules against the command as written.

### Fixed

- **A byte that is not UTF-8 no longer stops bdo reading a tool's output.** Output after
  the first such line was lost, and a tool that kept writing was killed by SIGPIPE, so a
  passing run was reported as exit 141. Such lines are now converted and read to the end.
- **Output filtered by a TOML filter is no longer held in memory without limit.** Past
  10 MiB, the output is passed through unfiltered, all of it, with a note on stderr and
  the tool's exit code.

## [0.51.6] (2026-12-02)

### Security

- **`chrono` is replaced with `jiff` 1.0 (RUSTSEC-2026-0543).** `chrono` is unmaintained.
  bdo's date and time handling now uses `jiff` 1.0.3, and `chrono` is no longer a
  dependency. Timestamps in the tracking database are written in the same form as before,
  so existing history, `bdo gain` and trust records are read as they were. With the
  advisory gone, `cargo audit` no longer needs to ignore it.

## [0.51.5] (2026-11-28)

### Fixed

- **`git show` output is smaller and says what it leaves out.**
  - Each file is named once, as `path  +A -R` (or `old => new  +A -R`), with Git's exact
    counts. Before, it was named in a separate stat block and again in the patch. Files cut
    by the patch limits keep their counts. If the names cannot be matched, for example with
    `--no-prefix`, a binary file or several commits, Git's own `--stat` is shown instead.
  - A run of five or more unchanged lines between changes is shortened to the line nearest
    each change and `... (N unchanged lines omitted)`. By default, a hunk edge keeps only the
    line next to the change. An explicit `-U`, `--unified` or `-W` keeps the edges you asked
    for.
  - With `-U1` and similar options, each change was shown twice. It is now shown once.
  - The `[full diff: …]` hint names the commits by full id and keeps every option but
    `--output`, so it shows the same diff.
- **`npm run test:coverage` hides passing file rows of a Vitest coverage run.** On a
  successful run that bdo recognises, it hides the file rows whose tests all passed. The
  coverage table, the summary, rows with skipped or todo tests, test output and diagnostics
  all stay. A failed run, or output bdo does not recognise, gets the same npm filter as any
  other script.

## [0.51.4] (2026-11-28)

### Fixed

- **`npm test` hides the passing lines of Node's built-in test runner.** npm scripts that
  run `node --test` printed one line per passing test, and the npm filter only removed
  npm's own lines, so `npm test` saved about 1% of its tokens. When the output has the
  runner's `ℹ tests N` summary, passing result lines and the headers of suites with
  nothing left inside are now hidden, and counted in `[bdo] N passing test lines hidden`.
  Failed tests and their suites, the failure details, the summary, SKIP and TODO lines,
  and all other output stay. A failed run with no failed test is shown whole. `node --test`
  run directly is not covered.
- **`bdo gain` shows the savings without `bdo proxy`.** Proxy runs, which an agent uses to
  get output unfiltered, count at 0% and pulled the total down: 32.3% overall against
  58.7% for the commands bdo filtered. The summary now adds a `Without proxy:` line when
  there are proxy runs, and the JSON summary adds `filtered_savings_pct`,
  `proxy_commands` and `proxy_input`. The total is unchanged.
- **`bdo proxy` does not count binary output as tokens.** Each stream is checked on its
  own: one with a NUL byte or invalid UTF-8, such as `git archive`'s tar output, is left
  out, while text on the other stream still counts. Output is still passed on byte for
  byte, and the run is still recorded. Seven `git archive` runs had counted 1.76M tokens.

## [0.51.3] (2026-11-28)

### Security

- **Under Grok Build, the hook no longer rewrites commands.** Grok Build runs the hooks in
  `~/.claude/settings.json` and `~/.cursor/hooks.json`, so the hook from `bdo init -g`
  rewrote commands there too. Grok then matched its own permission rules
  (`~/.grok/config.toml`, `--deny`) against the rewritten `bdo …`, which they did not
  cover. With `--deny "Bash(git status:*)"`, `git status` became `bdo git status` and
  waited for approval instead of being denied. The hook cannot see `--deny`, so under
  Grok it now leaves the command as written. Checked with Grok Build 1.0.92: the deny
  rule applies again.

### Changed

- **Grok Build is listed as instructions-only.** Grok also reads `~/.claude/CLAUDE.md`, so
  a model told to use bdo may write `bdo …` itself. Write Grok deny rules for both forms,
  e.g. `Bash(git push --force:*)` and `Bash(bdo git push --force:*)`.

## [0.51.2] (2026-11-23)

Fixes from a review of the 0.51.1 fixes and an audit of the output parsers: more prefixes
that hid a command from deny rules, and summaries that showed a failed run as a pass.

### Security

- **Other prefixes still hid a command from deny and ask rules.** 0.51.1 covered
  `VAR=value`, `env` and `sudo`. The hook also looked past several other prefixes and
  still rewrote the command after them:
  - `command`, `exec`, `builtin`, `noglob` and `nocorrect`;
  - a configured `transparent_prefixes` entry;
  - git's global options, such as `git -C dir` and `--no-pager`.

  With `Bash(*)` allowed and `Bash(git push --force:*)` denied, `command git push --force`
  and `git -C . push --force` were allowed. The rules now see the same command the hook
  rewrites.
- **A failed vitest or jest run could be summarised as a pass.** bdo read the first test
  report in the output, so JSON or a ` Tests N passed` line printed by a test was used
  instead of the real result. It now reads the last one. If the run failed but the report
  shows no failed test, bdo does not summarise it: it says so and shows the output.
- **Built-in filters said "ok" for failed runs.** Messages such as `gcc: ok` and
  "already installed" were printed whatever the exit code. A failed run now keeps its own
  output, and the tool's error is shown when nothing else is left.
- **Tee rotation could still delete a user's file** named like `1234567890_app.log` in a
  shared `BDO_TEE_DIR`. Only files with bdo's random suffix are rotated now.
- **The release workflow checks** now parse the workflow as YAML. They fail on any
  expression pasted into a `run:` script, however it is written, and on any workflow-wide
  write permission.
- `url` is updated to 2.5.9 (RUSTSEC-2026-0592).

### Fixed

- `bdo vitest` and `bdo jest` crashed (exit 101, no output) when a report that followed
  other text contained a non-ASCII character, such as `café.test.ts`.

## [0.51.1] (2026-11-20)

Fixes from a second security review of 0.51.0: a way around deny rules in the hook,
git failures that looked like success, files bdo deleted or wrote that it should not
have, and the release workflow.

### Changed

- **`bdo git add` with no arguments stages nothing, as git does.** Before, it ran
  `git add .` and staged every untracked file, `.env` included. Use `git add -A` to
  stage everything.

### Security

- **A prefix hid a command from deny and ask rules.** With `Bash(*)` allowed and
  `Bash(git push --force:*)` denied, `FOO=1 git push --force`, `env git push --force`
  and `sudo git push --force` were rewritten and allowed. The rules now also see the
  command without the prefix.
- **git failures looked like success.** `bdo git status` printed "Clean working tree"
  and exited 0 when git failed for any reason other than "not a git repository", such
  as a broken index. `git stash list`, `git stash show` and `git worktree list` did the
  same. They now show git's error and exit with its code. `git worktree repair` and
  `git worktree list --porcelain` ran a plain `list`; they now run as given.
- **`bdo test --changed` passed file names as options.** A changed file named
  `--deselect=a_test.py` or `--config=evil.ts` reached pytest, vitest or jest as an
  option. Such paths now get a `./`.
- **Tee rotation deleted the user's own logs.** With `BDO_TEE_DIR` pointing at a
  directory of other `.log` files, the oldest by name were deleted. Only bdo's own tee
  files are rotated now.
- **`bdo learn --write-rules` could add lines to the rules file.** A recorded command
  with a newline wrote lines of its own into `.claude/rules/cli-corrections.md`, which
  every later session loads. Such rules are left out, and each command is fenced so a
  backtick cannot end it.
- **Secret variables without a prefix were not masked.** `SECRET_KEY=`, `TOKEN=`,
  `PASSWORD=`, `API_KEY=` and `ACCESS_KEY=` were stored as they were in the history and
  tee files.
- **`bdo gain --history` printed escape sequences.** Control and text-direction
  characters in stored commands are now shown escaped.
- **Telemetry could include a user name.** For a program run by path, the passthrough
  summary sent the full path. Only the file name is sent now. Telemetry is off unless
  you opted in.
- **Project filters were read twice.** The trust check hashed `.bdo/filters.toml`, then
  the loader read it again, so a file swapped in between was loaded without being
  trusted. The loader now uses the bytes that were hashed.
- **The release workflow installed dist from an unverified script** in the jobs that
  sign build attestations. It is now built from crates.io at a pinned version. The
  workflow-wide token is read-only, the Homebrew tap token is no longer left on disk,
  and tag names reach scripts through env.

### Fixed

- **`bdo go tool golangci-lint`** added a second `run` (`run ./...` became
  `run --out-format=json run ./...`), linted when asked to `fmt`, and turned exit 1
  (issues found) into 0. It now keeps the subcommand and the exit code, as
  `bdo golangci-lint` does.
- Links to the old repository name now point at `TokenReductionTool-BDO`.

## [0.51.0] (2026-11-20)

The hook now rewrites a command only when your permission rules decide it, so that a
command never gets a weaker permission through bdo than your own rules would give it.
This changes which commands bdo filters. The other changes fix how commands and
repository files were run, read and written.

### Changed

- **The hook rewrites only commands that an allow or ask rule covers.** Before, it also
  rewrote commands that no rule covered, and the agent then judged `bdo …` instead of
  the command you wrote. A command that no rule covers is now left unchanged for the
  agent to judge. To have a command filtered automatically, allow it, e.g.
  `Bash(git status:*)`. If you have few allow rules, bdo will filter fewer commands
  than before.
- **The Copilot hook (VS Code and CLI) no longer rewrites commands.** The hook cannot
  see Copilot's permission rules. The instructions file still asks Copilot to use `bdo`.
- **`bdo run` and `bdo summary` pass several arguments as they are.** Before, the
  arguments were joined and run through the shell. A single argument is still run as
  a shell command, e.g. `bdo summary "make test | tail"`, and so is `bdo run -c`.

### Security

- **An ask rule was lost when the hook rewrote the command.** With `Bash(*)` allowed
  and `Bash(git commit:*)` set to ask, `git commit` could run without a prompt. Claude
  Code now gets an explicit `ask`. Gemini has no `ask` value, so there the command is
  left unchanged for Gemini to confirm.
- **A bare `Bash` rule was ignored.** With `"deny": ["Bash"]`, the hook still allowed
  `git status`. A bare `Bash` rule now covers every command.
- **`Bash(git push)` allowed `git push origin main`.** Claude Code reads a rule without
  a wildcard as an exact match, and the hook now does the same for allow rules.
- **The hook read the nearest `.claude/` settings instead of the project's.** A nested
  package's allow rules replaced the project's ask rules. The hook now reads the
  settings in `CLAUDE_PROJECT_DIR`.
- **`bdo run` and `bdo summary` could run commands from file names.** A quoted file
  name such as `a$(touch x).txt` became shell syntax again.
- **The mypy fallback ran a repository's `mypy.py`.** When mypy is not installed, bdo
  runs it as a Python module, and that put the working directory first on the module
  path.
- **The tsc, next, prisma and `bdo test --changed` fallbacks could download a package.**
  When the tool is not installed, `npx` installs a package of that name without asking,
  and a repository's `.npmrc` chooses the registry. They now use `npx --no-install`.
- **`bdo trust` could report a filter that rewrites output as harmless.** Its risk
  summary looked for words such as `replace` in the text, which TOML lets a file avoid,
  e.g. with `"replace"`. The summary now reads the filters as they will be loaded
  and lists what each one does. Control characters and text-direction characters are
  shown escaped.
- **dotnet wrote its build log and test results under guessable names in the shared
  temp directory.** Another local user could plant fake test results, or read the build
  log, which holds environment variables. Each run now uses its own private directory.

## [0.50.9] (2026-11-19)

Fixes for commands that ran, read or wrote files a repository controls, and for history
and audit times off by the local time zone.

### Security

- **`bdo rspec`, `bdo rubocop` and `bdo rake` ran Bundler whenever a `Gemfile`
  existed.** Bundler evaluates the `Gemfile` as Ruby code, so a repository could run
  code from a command such as `rspec --version`. bdo now runs the command as given, and
  keeps `bundle exec` only when you wrote it. To run in a bundle on purpose, use
  `bundle exec bdo rspec …`.
- **`gradle` and `mvn`, rewritten by the hook, ran the repository's `./gradlew` or
  `./mvnw` instead.** The program you named is now the one that runs. Typing
  `bdo gradlew` or `bdo mvn` yourself still uses the local wrapper when there is one.
- **The hook read the project's Claude and Gemini settings with no limit.** A FIFO there
  stalled every command, and a link to `/dev/zero` would fill memory. Settings files are
  now read without waiting, only when they are regular files of at most 1 MiB. Linked
  settings still apply. A settings file over 1 MiB is skipped like a malformed one, so
  its deny rules do not apply either.
- **`deps`, `map --changed`, `test-changed`, `format`, `stale` and `review` read
  repository files through links, FIFOs and devices.** A link could copy a file from
  outside the repository into their output. They now skip links, FIFOs and files over
  1 MiB.
- **`learn --write-rules` and project-level `init` and `init --uninstall` followed
  links.** A link in `.claude/rules`, `.github`, `.pi` or similar could make them write
  or delete files outside the project. They now refuse links and Windows junctions,
  including in `--dry-run`. Global configuration may still be linked.
- **rustix is updated to 1.1.6 for RUSTSEC-2026-0486.** bdo doesn't call the affected
  functions.

### Fixed

- **`hook-audit --since N` counted entries by the wrong hours.** The hook wrote the
  local time with no offset and compared it to UTC, so ahead of UTC older entries were
  counted, and behind UTC recent ones were dropped. The hook now writes UTC. Entries from
  0.50.8 and earlier are read as local time.
- **The days since first use, sent with telemetry when it is enabled, were always 0.**
- **`bdo npm add express` ran `npm run add express`.** 61 of npm's own commands and
  aliases, such as `add` and `stage`, were taken as script names. All of npm 11.19.1's
  commands and aliases now reach npm as given.

## [0.50.8] (2026-11-10)

A security update for the bundled SQLite, and fixes for commands that ran a different
program than the one asked for.

### Security

- **The bundled SQLite is updated for RUSTSEC-2026-0459 (CVE-2026-119375).**
  `rusqlite` 0.41 brings `libsqlite3-sys` 0.39.1. Existing tracking databases keep
  working.

### Fixed

- **`eslint sh` ran `sh`.** It was rewritten to `bdo lint sh`, which took the file name
  as the linter, and `bdo npx eslint src` tried to run `src`. ESLint is kept, and only
  the supported linter names choose a linter.
- **`npm run lint` ran ESLint instead of the project's `lint` script.** `npm run X`,
  `pnpm run X` and `pnpm X` run the script named X, which may run another tool or the
  same tool with its own arguments, but were rewritten to run X directly. This affected
  tsc, eslint, biome, lint, prettier, next build, jest, vitest, playwright and prisma.
  `npm run X` and `pnpm run X` now run the script through `bdo npm` and `bdo pnpm`.
  `pnpm X` and a bare `lint` are no longer rewritten.

## [0.50.7] (2026-11-08)

Found by running `bdo glab` and `bdo gh` against stand-ins that record their arguments.

### Fixed

- **`glab` and `gh` opened a different merge request, issue, run or PR than the one
  named.** bdo moved the number to the front, so a value of a flag it didn't know became
  the number: `glab mr view -P 5 42` opened !5, `gh run view -j 111 222` opened run 111,
  and `gh pr checks -i 5 42` showed PR 5. The arguments now reach glab and gh in the
  order given.
- **Output you chose was summarised anyway.** `glab` with `--output=json`, `-Fjson`, or
  `view -w` / `-c`, and `gh` with `--json=…`, or `pr view` / `issue view` with `-w`, `-c`,
  `-q`, `-t`, `--jq=` or `--template=`, now show glab's or gh's own output.
- **A `--` among the arguments turned bdo's own `--json` or `-F json` into an argument.**
- **`glab mr update --title "New title" 42` confirmed `ok updated !New title`.** Only a
  number, `!N` or a merge request URL is taken as the merge request.
- **`glab mr merge` printed `ok merged` even when glab only scheduled the merge.** glab's
  own output is shown, as for `gh pr merge`.
- **`glab ci trace` dropped the job's own lines** starting with `Running on` or
  `Cleaning up`. Only the runner's lines are dropped.
- **`cc-economics` could put spending and savings in different periods** when ccusage
  used a time zone other than UTC. bdo now asks ccusage for UTC, as its own tracking uses.

## [0.50.6] (2026-11-07)

Found by running `bdo cc-economics` against a stand-in `ccusage`.

### Fixed

- **`cc-economics --weekly` never matched spending with savings.** bdo's weeks were
  labelled by a Wednesday, and ccusage's started on Sunday, so every week came out as
  two half-empty rows with no savings. Weeks now start on Monday on both sides, which
  also affects `--all` and the JSON and CSV exports.
- **The summary printed the command count out of line** with the other figures.
- **The docs said weeks start on Sunday.** They start on Monday, in UTC.

## [0.50.5] (2026-11-07)

Found by measuring test coverage correctly, then running the setup paths it showed had
never run.

### Changed

- **A `hooks.json` that is a list is refused** rather than replaced.
- **Uninstalling with a broken `hooks.json` or Gemini `settings.json` warns and changes
  nothing.** Uninstalling Claude Code with broken settings still fails, and now changes
  nothing first.

### Fixed

- **Your own hooks were taken for bdo's**, on Claude Code, Cursor and Gemini. A name such
  as `not-bdo-rewrite.sh`, or a command that only mentions the script as an argument, was
  removed on uninstall and stopped bdo from installing.
- **Uninstalling deleted a script that a remaining hook still used**, on all three. The
  script now stays, with a warning.
- **Moving Cursor off the old script could break its hooks.** With a broken `hooks.json`,
  setup deleted the script and then failed. An entry whose script was already gone was
  reported as set up, though it ran nothing, and the same move on another event deleted
  a script still in use.
- **The Cursor `.bak` didn't hold the original** when moving off the old script.
- **The Cursor dry run left out the change to `hooks.json`.**
- **Broken settings still changed things.** Gemini setup changed `GEMINI.md` before
  failing. Uninstalling Gemini removed the script and the `GEMINI.md` block, and
  uninstalling Claude Code removed `Bushido.md` and its reference from `CLAUDE.md`.

## [0.50.4] (2026-11-05)

Found by running `bdo init` for every agent against a temporary `HOME`.

### Changed

- **`--agent cursor` sets up Cursor alone.** It used to set up Claude Code as well. A
  Claude Code setup made by an earlier version stays until you run
  `bdo init -g --uninstall`, and Cursor's uninstall says so.
- **`-g --agent X --uninstall` and `-g --opencode --uninstall` remove only what was
  named.** They used to remove the Claude Code setup too.
- **`GEMINI.md` now holds a marked block**, so your own instructions can sit beside it.
- **The success message says `Bushido set up`** rather than `Bushido hook registered`,
  which was printed for partial installs too.

### Fixed

- **`GEMINI.md` was overwritten on install and deleted on uninstall.** Content already
  lost this way can't be recovered.
- **Broken Gemini settings were replaced.** They are now refused and left alone.
- **Rules files that aren't UTF-8, such as Shift_JIS, were overwritten.**
- **Uninstalling removed your own hooks** when they shared an entry with bdo's, and your
  own content from rules files bdo had appended to.
- **CRLF files came back as LF.** A Codex install rewrote all of `AGENTS.md` to LF every
  time.
- **A hook mentioning `bdo` anywhere counted as bdo's own.**
- **Setup failed on a fresh `~/.claude`**, as the directory did not exist yet.
- **The Codex dry run wrote files.**
- **Uninstalling left files behind.**

## [0.50.3] (2026-11-05)

Found by comparing `docker` and `kubectl` output with the real clients.

### Changed

- **Log output is laid out differently.** Short logs are shown as they are instead of
  as a summary. Long ones gain `[other] N lines` and their last 10 lines, so they print
  up to 10 more lines. This covers `docker logs`, `kubectl logs`, `docker compose logs`,
  `bdo log` and `bdo pipe`.
- **`kubectl pods` labels its counts:** `8 pods: 1 running, 1 completed, …` rather than
  `8 pods: 4, …`.

### Fixed

- **Log summaries dropped most of the log.** They kept only lines they could call an
  error, warning or info, so a server's ordinary output, stack traces and the last lines
  before a crash were gone, even from a one-line log.
- **Crashing pods looked healthy.** A pod in `CrashLoopBackOff` keeps the phase `Running`,
  and one in `ImagePullBackOff` keeps `Pending`. `kubectl pods` now reads container states
  and names the reason. It also tells apart `OOMKilled`, failing init containers, pods
  that are not ready, terminating and completed, and its counts add up. Faults are listed
  first.
- **`kubectl get pods NAME` and `get svc NAME` said `No pods found`** for pods that exist.
- **The `logs` commands read only the last 100 lines without saying so.** They now say so
  when they reach the limit, and how to get the rest.
- **`kubectl get` summarised what was asked for as a table:** `-L`, `--no-headers`,
  `--sort-by` and `--template` now pass through.
- **Failed `kubectl` commands printed an empty JSON list**, produced by the `-o json` bdo
  adds.
- **`kubectl services` hid** named target ports, node ports and outside addresses.
- **`docker ps -a` called paused containers stopped**, though `docker ps` lists them.
- **Ports published on both IPv4 and IPv6 counted twice** in `docker ps` and
  `docker compose ps`.
- **`docker images` left kB sizes out of its total**, and added units that docker prints
  in decimal as if they were binary.
- **`docker compose build`** found no steps in captured output, and took `[INFO]` from a
  step's output for a service.
- **Error lines in log summaries** were cut at 100 characters, now 200.

## [0.50.2] (2026-11-05)

Found by running the commands no test reached, and comparing them with the real tools.

### Changed

- **`golangci-lint` with findings now exits 1, and `pnpm outdated` keeps the tool's
  exit code.** Both exited 0 before, so a script relying on that will now stop.
- **`ls` says what it hid:** `[hidden: dist/ target/ — use -a to show]`.
- **`bdo gain --format` and `--tier` refuse unknown values, and `bdo deps <missing>`
  exits 1.**
- **`wget` errors use the server's wording:** `500 Internal Server Error`, not
  `500 Server Error`.

### Fixed

- **A failed command could look like a success.** Filters read only the output they
  expect, so on any other failure, such as a bad flag or a broken config, `tsc` said
  `No errors found`, `cargo clippy` and `go vet` `No issues found`, and `prettier`
  `All files formatted`, with the tool's error gone. `cargo nextest`, when not
  installed, printed nothing. A failed command now gains
  `[bdo] the command failed` and up to 10 lines of its output when its filter showed
  none of it. Output grows only on failure.
- **`gh run view` dropped the failed job and the run's outcome.** They are now shown,
  and passed jobs are counted.
- **`gh pr checks` counted a failed check as passed** if its name or URL contained
  `pass`. Timed-out and cancelled checks now count as failures, and `pr status` shows
  requested reviews.
- **`wget URL -qO-` and `wget URL -O-` threw the page away** and reported a file that
  does not exist.
- **`wget` misreported other runs.** Errors carried a timestamp, a redirect hid the
  failure after it, and over several URLs a successful one was called `FAILED`, only
  one failure was named, and pages arrived in reverse order. `-r` reported one file of
  many, `--spider` a file it never wrote, and `-q -P` the wrong path. `-q` failures
  said `Unknown error`. Binary pages are no longer printed.
- **`summary` lost test failures** by overwriting totals, and called failed builds
  successful.
- **`ls` lost or merged entries.** It dropped files ending in a dot, hid regular files
  named like noise directories, such as `build`, and merged the entries of several
  directories.
- **`deps` misread manifests.** It took the rest of a `pyproject.toml` as dependencies,
  and missed Cargo path, git, workspace and target dependencies. It no longer prints
  pip options, which can hold passwords.
- **`gain --history` panicked on non-ASCII commands**, and `gain --format csv` without
  a period was empty.
- **`bdo next build` ran `next build build`.**

## [0.50.1] (2026-11-04)

Found by measuring test coverage and then running the paths no test reached.

### Fixed

- **`cat -n` showed the wrong line numbers.** `bdo read -n` numbered what was left
  after removing comments and collapsing blank lines, so line 7 could show as 4 and
  a later reference or edit landed on the wrong line. It now numbers the unfiltered
  text, so it saves nothing. Levels that rewrite lines (`aggressive`, `outline`) show
  no numbers and say why.
- **`git log` hid that it was capped.** It showed 10 commits, or 50 with a format
  flag, and nothing about the rest. It now ends with
  `[showing the latest 10 — use -n N for more]`. `-n20` counts as an explicit limit.
- **`git log` lost diffs to its summary.** `-p`, `--stat`, `-c`, `-U<n>`,
  `--word-diff` and the other options asking for a commit's changes are now git's
  own output.
- **`git commit` with nothing to commit exited 0**, so `git commit && git push`
  carried on. It now keeps git's exit code. Anything relying on the old 0 will see 1.
- **A conflicting `git stash pop` printed only `FAILED`**, because git reports the
  conflict on stdout. Both streams are shown.
- **Non-ASCII file names printed as `"\346\227\245.txt"`**, which could not be
  opened. Filtered git commands now print them as they are.
- **`bdo env` printed secrets held under ordinary names:** the password in
  `DATABASE_URL`, `SENTRY_DSN`, `SESSION_COOKIE`. Values with URL credentials or
  known token formats are now redacted whatever the name, and more names are masked.
  `--show-all` still shows values.
- **The Gemini hook ignored `tools.exclude` and `excludeTools`.** Its rewrite puts
  `BDO_AGENT=gemini bdo` in front of the command, which a blocklist on `git push`
  might no longer match. The hook now refuses those commands. This follows the
  Gemini settings schema and was not run against the Gemini CLI.
- **`read -l aggressive`** dropped the line after a signature and left bodies
  unclosed.

### Tests

- End-to-end tests for the Claude, Cursor, Gemini and Copilot hooks, `bdo trust`,
  `bdo verify`, `bdo git` against real git, and `bdo gh` against a stand-in.
  Production line coverage went from 59.6% to 65.7%, measured on macOS.
- `scripts/test-all.sh` now runs in CI as `Smoke tests`. It had run nowhere, and 11
  of its checks had gone stale.

## [0.50.0] (2026-11-04)

### Fixed

- **`bdo read` deleted code.** `cat` is rewritten to `bdo read`, so its output is
  what an agent believes a file contains. Any line containing `/*` was taken to
  open a comment, and everything up to the next `*/`, or to the end of the file,
  was dropped: `"src/*.ts"`, `x /* c */ + y`, a `/*` inside a JS template, and
  Python's `SQL = """` all lost code. A new line scanner tracks strings, raw
  strings, regex literals and heredocs, and removes a line only when it starts
  outside a string and is entirely comment. Blank lines collapse only outside
  strings.

  Filtered and original sources were compared with real parsers, which should
  see no difference if only comments went. Files that differed in 0.49.4: Python
  267 of 1,498, JS/TS 130 of 1,500, Go 199 of 2,500, Rust 40 of 3,000, C 417 of
  600, C++ 3 of 300. Now: none in Python, JS/TS (3,060 files), Go and Rust; C and
  C++ had none when last compared, before the final string fixes. Ruby, compared
  only on the fixed code, differs in 2 of 1,006 files, both just CRLF becoming LF.
  Java has unit tests only, and shell a weaker check.
- **`bdo gain` overstated savings.** `head -N` and `tail -N` were compared against
  the whole file, so reading three lines of a large CSV recorded thousands of
  tokens saved. They now record nothing saved. Existing records cannot be
  corrected and age out with the 90-day retention, so totals stay high for a while.

### Changed

- **`bdo grep` prints each path once.** More than half of recorded runs printed
  more than the search they replaced. Matches are grouped under their file, and
  the `N matches in M files:` header is gone; `[+N more]` still reports anything
  the caps omit. Long paths are no longer abbreviated to `a/.../b/c`, which could
  not be opened. Pipelines and redirects are not rewritten to `bdo grep`, and
  `--raw` still prints `file:line:content`.
- **`bdo read` no longer strips files of unknown format.** Their comment syntax is
  unknown, and a `.log` or `.output` line starting with `//` is content. This also
  means no comment removal for formats bdo has no language for, such as `.css`.
- **`bdo gain` per-command and per-agent percentages are tokens saved over tokens
  seen**, not a mean of per-run percentages, which let one-line outputs outvote a
  50,000-token one. The column is renamed from `Avg%` to `Saved%`.

## [0.49.4] (2026-11-04)

### Security

Findings of a differential audit: generated commands were judged by the
permission gate and then really executed in bash, zsh and dash among recording
fake programs. The audit now runs in the test suite.

- **The gate's idea of whitespace was wider than the shell's.** NBSP, CR, VT, FF
  and other Unicode spaces are word characters to a shell, but the tokenizer
  treated them as blanks. Since the 0.49.3 comment fix that hid commands:
  `git status<NBSP># x; cmd` looked like a comment, was auto-approved by a
  `git status` allow rule, and ran `cmd`. Only space, tab and newline separate
  words now, and a comment ends only at a newline.
- **A rewrite could change what was judged.** The gate judges the command as
  written, but the shell runs the rewrite: trimming a trailing NBSP or VT and
  replacing an in-word line continuation with a space turned
  `git push --force\<newline>x` into `git push --force x`. Commands whose words
  a rewrite could change are no longer rewritten (they only lose token savings).
- **File writes behind an fd-dup.** `2>&1x` writes to a file named `1x`, but was
  read as a descriptor duplication and auto-approved. Only a whole word of
  digits (or `-`) is an fd now.
- **Deny and ask rules matched the literal text.** `git push "--force"`,
  `--fo''rce`, `--forc\e` and `git push  --force` all ran `--force` past a
  `git push --force*` deny rule. These rules now also see each segment as the
  shell reads it (quotes and escapes removed, blanks collapsed). Allow rules
  still match the text as written, so anything unusual falls back to a prompt.
- **Expansions could hide a denied argument.** `git push ${X:---force}`,
  `{--force,}` and `--forc?` have values only the shell knows. If a deny or ask
  rule concerns the same program, they are no longer auto-approved: the verdict
  is Ask.

## [0.49.3] (2026-11-03)

### Security

- **Hook permission gate: comments and redirects can no longer hide
  commands or arguments.**
  - A quote inside a comment (`git status # it's`) was read as opening a
    string, so the next line's command was swallowed into "one" `git status`
    and auto-approved by a `git status` allow rule. Comments (a `#` that
    starts a word, outside quotes) now run to the end of the line in the
    tokenizer and in the substitution scan, as in bash.
  - Each permission segment was cut at its first redirect, so
    `git push 2>/dev/null --force` was checked as `git push` and a deny rule
    for `git push --force` never matched. Redirects and their targets are
    now removed and the words after them kept: it is checked as
    `git push --force`.
  - A line continuation split an argument for the check but not for bash:
    `git push --for\<newline>ce` runs `git push --force` yet dodged a deny
    rule for it. Backslash-newlines are now removed before checking, as bash
    does (not inside single quotes, and not at the end of a comment, where
    the next line remains its own command).

## [0.49.2] (2026-10-31)

### Security

- **`bdo grep` no longer lets ripgrep run a program.** bdo translates grep to
  rg and forwarded extra arguments, including rg's `--pre <cmd>` (runs `<cmd>`
  on every searched file) and `--hostname-bin <cmd>`. Native grep rejects
  these as unknown options, so a hook-rewritten `grep -rn x . --pre rm` — which
  a `grep` allow rule auto-approves — deleted the files it searched. bdo grep
  now refuses `--pre`, `--pre-glob` and `--hostname-bin` (also `--opt=value`)
  in the path, `-t` value and extra arguments, including under `--raw`, and
  passes the pattern with `-e` so a pattern like `--pre` is searched for, not
  parsed as a flag.
- **`bdo read` streams instead of loading unbounded input.** `cat` / `head` /
  `tail` become `bdo read`, which loaded the whole file to filter it:
  `/dev/zero` grew memory until the process was killed, a FIFO showed nothing
  until the writer closed, and a multi-gigabyte log was held in memory. Files
  that are not regular files, or are over 16 MiB, are now streamed unfiltered
  and byte-exact (non-UTF-8 included), honouring `-m` / `--tail-lines`, in
  bounded memory: `-m` counts newlines chunk by chunk (~8 MB RSS for 200 MB of
  `/dev/zero`); `--tail-lines` scans a regular file backwards from the end
  (a 300 MB single-line file: ~10 MB RSS) and keeps at most a 16 MiB window of
  input that cannot be seeked (`/dev/zero` holds at ~38 MB RSS, warning when
  the requested lines did not fit).

## [0.49.1] (2026-10-29)

### Security

- **Redaction: values starting with `-` and multi-part shell words.** A secret
  beginning with `-` was left in plain text for env assignments
  (`DATABASE_PASSWORD=-…`), `curl -u alice:-…`, mysql `-p-…` and
  `password=-…` — only a value after a `--flag` may be the next flag. And a
  value the shell reads as one word but built from several quoted and
  unquoted parts was masked only in part (`--password "abc"defgh` kept
  `defgh`) or not at all (`abc"d e"f`). The whole word is now masked; a value
  that is exactly one quoted string still keeps its quotes, so JSON stays
  valid, and `""`, `''` and `$VAR` / `"$VAR"` references are left alone.
- **Redaction: `curl -u` arguments are one shell word too.** A credential
  quoted as a whole and continued after the quote — `curl -u 'alice:abc'defgh`
  — kept `defgh`, because the quoted-argument rule stopped at the closing
  quote. The `-u` / `--user` / `-uUSER` / `--user=` argument is now captured
  as one shell word and split at its first `:`: the user is kept and the rest
  of the word masked, with quotes re-balanced. No `:` (curl prompts) and
  `$VAR` references the shell expands (unquoted or in `"…"`) are left alone,
  while a `$` inside `'…'` is literal and masked
  (`curl -u 'alice:$literalSecret9'`). `--user` must be followed by `=` or a
  space, so `--user-agent=client:1.0` is not touched.

## [0.49.0] (2026-10-29)

### Security

- **Secret redaction covers far more forms.** What bdo stores locally
  (tracking DB, tee recovery files, hook audit fields) is now masked for:
  environment-style assignments whose name ends in a secret word
  (`GITHUB_TOKEN=…`, `OPENAI_API_KEY=…`, `AWS_SECRET_ACCESS_KEY=…`) — the old
  rule missed these because `_TOKEN` has no word boundary; passwords in URL
  userinfo (`https://user:PASS@host`, `postgres://…`); secret-named flags with a
  separate value (`--password X`, `--token X`); mysql `-pPASS` and
  `curl -u user:PASS`; Cookie headers; Slack/Discord webhook URLs; AWS/Azure
  signed-URL parameters; and Hugging Face, Docker Hub, DigitalOcean, PyPI,
  SendGrid, Google OAuth and further GitLab token formats. A probe of 23
  common forms went from 2 masked to all 23. Look-alikes are pinned as
  untouched: `MAX_TOKENS=4096`, `GITHUB_TOKEN=$GH_TOKEN`, `--password-stdin`,
  `--token-file`, `ssh://git@host:22`, `cargo test -p`, `docker run -p`,
  mysql's `-P3306`. Values may be quoted and contain spaces
  (`PASSWORD="my secret pass"`, `--password ' leading'`, `-p'a b'`,
  `curl -u 'alice:a b'`, `my\ pass`): the whole value is masked and its quotes
  kept, and a Cookie value containing quotes (`session="…"`) is masked whole.
  Each rule now compiles only when its trigger substrings appear, so the
  per-command cost dropped despite the larger rule set (e.g. ~0.2 ms for an
  env token, ~0.005 ms for a command with no secret word, vs ~2.8 ms before).

## [0.48.3] (2026-10-27)

### Security

- **sha2 0.10 → 0.11**, which moves `block-buffer` from 0.10.4 to 0.12.1 and
  fixes GHSA-qwgh-2vcv-g2f7 (a caught panic inside a compression callback
  could corrupt the buffer position; not reachable from bdo, which never
  hashes inside `catch_unwind`). Found by an OSV scan; it has no RustSec ID
  yet, so `cargo audit` did not report it. Hashes are unchanged — the three
  call sites now share one `sha256_hex` helper pinned by FIPS test vectors,
  so stored hook-integrity, trust and device hashes stay valid.

## [0.48.2] (2026-10-25)

### Security

- **`install.sh` verifies build provenance.** After the SHA-256 check, an
  authenticated GitHub CLI runs `gh attestation verify`, pinned to this repo's
  `release.yml` and the release tag; a mismatch aborts the install. The
  checksum alone cannot catch a replaced release, since it ships in the same
  release. Without an authenticated `gh` the installer warns and falls back to
  the checksum; `BDO_VERIFY_ATTESTATION=require` refuses that, `=0` skips the
  check. Releases before v0.47.1 have no attestations and are checksum-only.

- **The Homebrew tap is checked daily against the release attestations.** The
  formula pins each archive's sha256, so brew already rejects a replaced
  release asset, but not a rewritten tap (e.g. a leaked tap token pointing url
  and sha256 at another binary). A scheduled CI job now verifies that every
  url in the live formula is this repository's release asset for the formula's
  version, that its sha256 matches, that it carries build provenance from
  `release.yml` at that tag, and that the formula tracks the latest release.
  The README shows how to verify a Homebrew download yourself
  (`gh attestation verify "$(brew --cache bushido)" …`).

### Fixed

- **`bdo --raw grep` without `grep` on PATH** (native Windows shells) still
  capped, truncated and grouped the matches, because raw mode had no `grep` to
  run and bdo's module ignored the switch. It now runs the same search through
  ripgrep and prints every match in full as grep-style `file:line:content`,
  with rg's exit code.
- `install.sh` on x86_64 Linux downloaded `x86_64-unknown-linux-musl`, which
  the release never publishes, so every such install failed. It now uses the
  published `x86_64-unknown-linux-gnu` archive, and a test checks every target
  the installer picks against the release's target list.

## [0.48.1] (2026-10-21)

### Security

- **Hook permission gate: ANSI-C quoting and line-continued substitutions are
  never auto-allowed.** `$'...'` quoting can hide real separators behind
  escaped quotes (`git status $'a\'b'; other-cmd; echo $'c\'d'` looked like
  one allowed `git status`), and a backslash-newline between `$`/`<`/`>` and
  `(` (`$\⏎(…)`) slipped a command substitution past the gate, letting two
  allowed commands combine (`git log $\⏎(echo --output=/path)` writes a file).
  Both now defer to the agent's own permission prompt, across the Claude,
  Cursor, Gemini and Copilot hooks.
- **rustls-webpki 0.103.15 → 0.103.16 and webpki-roots 1.0.6 → 1.0.10**
  (via `ureq`), fixing RUSTSEC-2026-0382 (certificate verification may accept
  distrusted intermediates) and RUSTSEC-2026-0381 (bundled roots trust
  distrusted emSign intermediates). Caught by the daily scheduled audit.
- **`bdo curl` no longer buffers a whole response in memory.** Piped / redirected
  output now goes straight from curl to the consumer (bytes arrive before the
  transfer ends, exit status and failure bodies unchanged). On a terminal,
  bdo captures at most 16 MiB to summarize; a larger response is streamed
  byte-exact instead of growing memory without bound.

## [0.48.0] (2026-10-17)

### Features

- **`bdo map --grep <PATTERN>`**: keep only the signatures matching a regex
  (files with no match are dropped), e.g. `bdo map src --grep 'Tracker'`. The
  footer reports how many of the tree's signatures matched. Combines with
  `--changed`.

### Fixed

- `bdo map <file>` (a single file) printed an empty header line instead of the
  file's path.

## [0.47.1] (2026-10-17)

### Security

- **Release archives carry GitHub build provenance.** Each platform's archive
  is attested by the release workflow, so a download can be checked with
  `gh attestation verify <file> --repo tedorigawa001/TokenReductionTool-BDO`.
  Unlike the `.sha256` sidecar, which ships in the same release, this proves
  the file was built by this repository's workflow from the tagged commit.

- **npm releases are staged and need maintainer approval.** CI now runs
  `npm stage publish` (still via Trusted Publishing), and the trusted publisher
  is allowed nothing else, so a new `bdo-cli` version goes public only when a
  maintainer approves it with 2FA. A compromised CI run can no longer publish
  to npm on its own. The hardening check fails on a direct `npm publish`.

## [0.47.0] (2026-10-17)

### Features

- **`BDO_QUIET=1` silences bdo's advisory notes on stderr** — the
  reduced-view hint after `bdo read`, the daily "no hook installed / hook
  outdated" reminder, and the "--raw has no effect" note. Output, errors, the
  wrapped command's stderr, warnings that bdo misbehaved and the
  `[full output: …]` pointer are unaffected. A suppressed hook reminder is not
  spent: it still shows on the next run without `BDO_QUIET`.

### Fixed

- **Unit tests no longer race on, or write to, the real tracking DB.** A test
  rewrote the process-wide `BDO_DB_PATH` while other tests opened trackers in
  parallel, and several tests recorded rows into the user's own `history.db`
  (visible in `bdo gain`). Each test thread now gets a throwaway DB.

### Security

- **npm publishing moved to Trusted Publishing (OIDC).** The release
  workflow no longer uses a long-lived `NPM_TOKEN` secret: npm verifies a
  short-lived token GitHub issues to the `publish-npm` job, and the package
  gets npm provenance. The hardening check fails if a stored npm token comes
  back (e.g. after `dist generate`).

## [0.46.1] (2026-10-17)

### Security

- **rustls 0.23.45 → 0.23.46** (via `ureq`), fixing RUSTSEC-2026-0346
  (`Debug` impls for client session values expose TLS secrets, medium),
  RUSTSEC-2026-0347, RUSTSEC-2026-0348 and RUSTSEC-2026-0349 (including an
  unauthenticated ServerHello downgrading later connections to classical key
  exchange, low). Caught by the daily scheduled `cargo audit` run. No code
  changes.

- **CI actions pinned to commit SHAs.** `ci.yml` used mutable refs
  (`actions/checkout@v6`, `dtolnay/rust-toolchain@1.91`), so whoever controls
  those tags or branches could change what runs on every PR. They are now
  pinned like `release.yml`, every checkout drops its credentials
  (`persist-credentials: false`), and the hardening check runs against
  `ci.yml` too, so an unpinned action fails CI.

## [0.46.0] (2026-10-04)

### Features

- **`--raw` / `BDO_RAW=1`: unreduced output for every command.** One switch
  replaces the per-command escape hatches, meaning "run as if bdo weren't
  there":

  ```bash
  bdo --raw git log            # identical to `git log`, byte for byte, same exit code
  bdo --raw read src/main.rs   # the whole file
  BDO_RAW=1 bdo cargo test     # env form, e.g. for a whole session
  ```

  A command with a same-named program runs it with your arguments unchanged;
  `err` / `test` / `summary` run what they wrap; `read` shows the full file;
  commands that run a differently named tool (`lint`, `format`, `vitest`,
  `jest`, `prisma`, `playwright`) do the same work with bdo's output
  reduction and parsing-only flags (`--reporter=json` and the like) removed —
  but keep flags that change what runs, such as vitest's `run` and black's
  `--check`, so raw mode never hangs in watch mode or rewrites files.
  bdo-only commands (`gain`, `map`, …) run as usual. Raw runs are tracked at
  0% savings.

  Put `--raw` before the subcommand; `BDO_RAW=1` works anywhere and leaves the
  hook's rewriting unchanged. `bdo read -l none`, `BDO_NO_TOML=1` and
  `bdo proxy` keep working, and `bdo read`'s reduced-view hint now suggests
  `bdo --raw read <file>`.

### Fixes

- **`bdo lint` mangled output-format options.** `bdo lint ruff check
  --output-format text .` ran `ruff text .` — `check` and the option were
  dropped, the option's value left behind. `bdo lint eslint -f stylish` passed
  `-f json -f stylish`, so eslint used stylish and bdo's JSON parse failed.
  Each linter's format option is now handled as one unit, in either spelling.
- **`bdo --raw` or `bdo -v` with no subcommand** tried to run `--raw` / `-v`
  as a program and exited 127. It's now a usage error.

### Chores

- The dependency audit (`cargo audit`) runs daily in CI, not only on push —
  a new advisory against a locked dependency no longer waits for the next
  commit to surface.

## [0.45.7] (2026-09-26)

### Features

- **`bdo stale` / `bdo review` flag package-manager commands that use the
  binary name.** Homebrew, cargo, and the tap all key on the package name —
  `bushido` — not the binary, `bdo`, so `brew install bdo`,
  `cargo uninstall bdo`, `tap/bdo` and friends fail outright. Only
  `cargo install bdo` was caught before. The npm form is deliberately not a
  marker: it would also match the correct `bdo-cli`.

### Fixes

- **Documented install commands.** Every Homebrew instruction said
  `brew install bdo`, which fails with "No available formula" — the formula is
  `bushido`. Uninstall lines, including `cargo uninstall`, had the same
  problem. Fixed in both READMEs, the installation guide, `INSTALL.md`, and
  the OpenClaw README.
- **`brew upgrade` silently not upgrading.** Recent Homebrew skips untrusted
  third-party taps during `brew update` without an error, so the local
  formula goes stale and `brew upgrade bushido` reports up to date. Install
  instructions now run `brew trust --formula tedorigawa001/tap/bushido`
  first; existing users should run it once, then
  `brew update && brew upgrade bushido`.

### Chores

- Removed `Formula/bdo.rb`, an unreferenced hand-written formula from before
  the cargo-dist pipeline (version 0.1.0, placeholder checksums). The
  published formula is generated into the tap as `bushido.rb`. Found by the
  new markers on their first run.

## [0.45.6] (2026-09-26)

### Features

- **`bdo gain --by-agent` recognizes Codex.** Commands run from a Codex
  agent shell are now attributed to `codex` instead of `(other/direct)`,
  detected from `CODEX_THREAD_ID` (or `CODEX_SESSION_ID`), which Codex
  exports into the shells it spawns. Configuration variables such as
  `CODEX_HOME` deliberately don't count — they're set in ordinary human
  shells too.

## [0.45.5] (2026-09-20)

### Fixes

- **The hook no longer rewrites a command that feeds a pipe.** The agent
  only ever sees a pipeline's final output, so rewriting the left side to
  `bdo …` never saved a token — it only changed what the next program
  received. `cat src/main.rs | wc -l` counted bdo's truncated view (400)
  instead of the file (3614); `git log --oneline | wc -l` reported the
  50-entry cap, not the real 105 commits. Every command is now left exactly
  as written when a `|` follows it; in a compound, only that segment is
  exempt (`git status && cat f | wc -l` still becomes
  `bdo git status && cat f | wc -l`). This generalizes the `find`/`fd`-only
  exemption from #439.

  **Visible side effect**: commands on the left of a pipe no longer appear
  in `bdo gain` — bdo isn't in that path anymore. The filtered command whose
  output the agent actually reads (the pipeline's last, or any unpiped
  command) is tracked as before.

- **`bdo test --changed`** aborted the whole plan when one language's runner
  was missing — a machine without `go` never ran the Python tests, with no
  error beyond the printed plan header. That language now fails and the
  rest still run.

## [0.45.4] (2026-09-19)

### Security

- **`bdo err` / `bdo test` command injection.** Both joined their argument
  vector with spaces and handed the string to `sh -c`. An argument containing
  a space was split into several, and shell metacharacters inside an argument
  became executable — `bdo err grep 'x; touch F' file` ran `touch`. Both now
  exec via argv, the shell path is removed, and an empty wrapped command is an
  error instead of `sh -c ""` exiting 0.

  **Behavior change**: packing shell syntax into a single argument
  (`bdo test "cargo test && echo ok"`) no longer works — that form and the
  injection were the same code path. Ask for a shell explicitly and it is
  delivered intact: `bdo test sh -c 'cargo test && echo ok'`. Every documented
  usage (`bdo err cargo build`, `bdo test cargo test`) is unaffected.

### Fixes

- **`bdo find <dir>`** — the most common native form, and what the hook
  produces — was read as a glob pattern searched under `.`, a different command
  that usually found nothing. A lone argument with a path separator and no glob
  characters is now the start path. A missing start path exits 1 with find's
  message instead of reporting zero matches and exiting 0, so `bdo find … &&`
  chains stop where native find would.

  Together these close the ledger's "compound command / exit code
  interference" item: the interference was bdo running a different command
  than the one asked for, not a harness artifact.

## [0.45.3] (2026-09-19)

### Security

- **RUSTSEC-2026-0285**: `rustls` 0.23.37 → 0.23.45 (transitive, via `ureq`
  for telemetry). TLS 1.3 handshake messages were incorrectly accepted across
  encryption level boundaries. Only reachable when telemetry is enabled, which
  is off by default. Caught by the `cargo audit` CI gate on an unrelated
  docs-only PR five days after the advisory was published.

### Fixes

- **README badge**: the CI badge pointed at a `Security Check` workflow that
  does not exist and rendered as a broken image. Now points at `ci.yml`.
  Repository links in both READMEs updated from the pre-rename
  `TokenReductionTool` to `TokenReductionTool-BDO`, and a stale
  `tree/master` link to `tree/main`.

## [0.45.2] (2026-09-11)

### Security

- **Dependency audit**: `quick-xml` 0.37 → 0.41, `anyhow` 1.0.103,
  `crossbeam-epoch` 0.9.20. The quick-xml jump changed its event model
  (entity references now arrive as separate events); both XML consumers —
  `.csproj` project-kind detection and TRX test-result parsing — were
  migrated so their output is byte-for-byte unchanged, with tests locking
  that in.

### Chores

- CI now runs `cargo audit` against `Cargo.lock` on every push and PR, with
  warnings (including unmaintained crates) treated as failures.

## [0.45.1] (2026-09-05)

The `bdo` binary is unchanged from 0.45.0 — this release fixes the installer
and the CI guard around it.

### Fixes

- **`install.sh` could never install anything.** It requested
  `bdo-<target>.tar.gz`, but releases publish `bushido-<target>.tar.xz` — the
  archive is named after the crate, not the binary, and compressed with xz, so
  every download 404'd. Adding checksum verification in 0.45.0 didn't reveal
  this because the failure happens a step earlier. Alongside the name: the
  explicit `-z` is gone (GNU tar applies a compression flag literally and fails
  on a valid archive; both tars auto-detect), and the binary is now taken from
  the `<crate>-<target>/` directory the archive actually contains rather than
  the archive root.
- **The installer reported the wrong binary.** `verify()` resolved `bdo`
  through `PATH`, so another copy shadowing the install directory printed its
  version — making a good install read as a failed upgrade. It now reports the
  binary it just installed, by path, and warns when something else on `PATH`
  will run instead.
- **`scripts/check-release-hardening.sh` passed mutable action refs.** It
  blocklisted `@v<digit>` instead of requiring a 40-char commit SHA, so
  `@main`, `@latest` and `@1.2.3` all reported "hardening intact" — false
  assurance about the workflow that holds the publish tokens. It now asserts
  the allowed shape.

## [0.45.0] (2026-08-16)

A security release. Two changes alter behavior you may notice — see
**Breaking** below.

### Breaking

- **Copilot no longer inherits Claude's allow rules.** Copilot rewrites were
  evaluated against `permissions::Host::Claude`, so a command you allow-listed
  in Claude Code was auto-approved in Copilot — which never granted it.
  Copilot now keeps its own confirmation boundary, meaning commands that used
  to run unprompted there will ask.
- **The legacy Cursor shell hook no longer emits `"permission": "allow"`**,
  restoring Cursor's native confirmation for the same reason.
- **`bdo cc-economics` no longer falls back to `npx --yes ccusage`.** Fetching
  and executing a mutable registry package as a side effect of an analytics
  report is not something a report should do. Install `ccusage` explicitly
  (pinned) to keep using economics reports.

### Security

- **Installer integrity**: `install.sh` now downloads the release's SHA-256
  sidecar and verifies the archive before extracting. Previously a tampered
  or truncated download was installed unchecked.
- **Release workflow**: every action is pinned to a commit SHA, and both
  pipe-to-shell installs (cargo-dist, rustup) are gone — replaced by
  `cargo install --locked` and a pinned, checksum-verified `rustup-init`.
- **Tee files** are created with `O_EXCL` and a random nonce in the filename.
  A pre-planted path — symlink or hardlink included — can no longer be
  written through, nor left at permissions bdo doesn't own.
- **Tracking database**: the path is rejected if any component is a symlink,
  or if an overridden parent directory is group/other-writable. Permission
  tightening is enforced rather than best-effort.
- **Hook audit log** opens `O_NOFOLLOW` at 0600 and redacts secrets, matching
  the protection the tracking DB and tee files already had.
- **Child output capture** is bounded per stream instead of buffered without
  limit.

### Fixes

- **The documented one-line install was broken**, and had been since the repo
  rename: every copy pointed at `refs/heads/master`, but the default branch is
  `main`. Because `curl -f` yields an empty body on 404, piping to `sh` was a
  silent no-op rather than a visible error. Fixed in all 7 places.
- `tracking.enabled` and `tracking.history_days` from the config file are now
  honored; tracking previously recorded unconditionally on a hardcoded 90-day
  retention.

### Chores

- CI guards the release workflow's hardening (`scripts/check-release-hardening.sh`)
  and the installer's checksum check. `release.yml` is cargo-dist-generated, so
  `dist generate` reverts its hardening wholesale — and the workflow keeps
  working afterward, just unpinned, which is exactly the kind of regression
  that otherwise surfaces at the next release.

## [0.44.12] (2026-08-16)

### Fixes

- **CLI**: bdo-only subcommands no longer fall back to running their name as
  an external program when argument parsing fails. `bdo map --badflag` used to
  report "not found in PATH" (exit 127) instead of clap's usage error; now
  `map`, `deps`, `json`, `smart`, `telemetry`, `read`, and `log` all show the
  real error.

  `log` was the notable one: macOS ships an unrelated `/usr/bin/log` (Apple's
  unified logging), so a mistyped flag on `bdo log` silently invoked a
  different program with your arguments and exited 0 — reading as success to
  anything gating on the exit code.

### Chores

- CI now gates on `cargo fmt --all --check`, `cargo clippy --all-targets -D
  warnings`, and `cargo test`, on Linux and Windows. The Windows leg exists
  because 0.44.7's release was broken by a Windows-only lint that nothing
  caught until tag time.

## [0.44.11] (2026-08-03)

### Fixes

- Replaced remaining `rtk` references with `bdo` across docs, comments, and the
  hook instruction templates written into agent config, with regression tests
  asserting the generated instructions no longer mention the legacy name.

## [0.44.10] (2026-07-24)

### Chores

- **npm package**: stop generating `npm-shrinkwrap.json` (`npm-shrinkwrap = false`
  in `dist-workspace.toml`). The shrinkwrap matched `package.json` exactly and
  posed no real risk, but security scanners flag any npm package that ships one
  as a supply-chain heuristic — not worth re-justifying every release.

## [0.44.9] (2026-07-22)

### Features

- **`bdo stale`**: new "DOC↔IMPL DRIFT" check — flags `` `bdo <cmd>` ``
  references in markdown that name a subcommand `bdo --help` no longer lists
  (checked against the CLI's own clap definition, so the check can't itself
  drift). Caught a real doc bug on its first run (`bdo eslint` → `bdo lint`).
- **`.bdostaleignore`**: inline suppression — a line containing the literal
  string `bdo-stale-ignore` (any comment syntax) is skipped by both the stale-
  marker scan and the new doc-drift check, for one-off intentional mentions
  that don't warrant a whole-file ignore entry.

### Fixes

- **`bdo stale`**: bound the doc-drift scan's allocation by a cap instead of
  only truncating at display time — a pathological markdown file could
  previously force formatting and allocating a `String` per match before any
  truncation happened.

## [0.44.8] (2026-07-15)

### Security

- **Secret redaction at rest**: mask known secret formats (GitHub/GitLab/npm/
  AWS/Slack/OpenAI/Anthropic/Stripe/Google tokens, JWTs, `Authorization`
  headers, `password=`/`api_key:` assignments, PEM private key blocks) before
  persisting command strings to the tracking DB or raw output to tee recovery
  files. Closes the gap left by 0.44.7's permission hardening: files were
  owner-only, but their contents were still plaintext.

### Fixes

- **Windows build**: fix unused-variable errors in permission helpers that
  only used their path argument under `#[cfg(unix)]`.

## [0.44.7] (2026-07-11)

### Security

- **Local data protection**: tracking DB and tee recovery files are now
  created owner-only (0600 for files, 0700 for their default directories),
  closing a world-readable window for locally stored command history and raw
  output. Override paths (`BDO_DB_PATH`, `BDO_TEE_DIR`, config) skip the
  directory chmod (they may be shared/user-managed) but files are still
  tightened.
- **Telemetry**: `low_savings_commands` now reports only the tool name, not
  the first three words of the command (which could carry URL tokens or other
  incidental data).

## [0.44.6] (2026-07-07)

### Features

- **`bdo ci`**: single pre-merge gate composing `bdo review` (informational
  change summary), `bdo stale` (whole-tree residue audit), and `bdo test
  --changed` (change-set tests) into one exit code. All stages always run
  (no fail-fast) so a single pass surfaces every blocker; a real test exit
  code (e.g. cargo's 101) takes priority over the bare residue-gate `1`.

### Chores

- Shortened the Homebrew formula's `desc` line to stay under rubocop's
  118-column limit. (0.44.5 was an internal version bump that never
  published — its plan failed because the tag didn't point at the version
  bump commit; no user-facing changes beyond what's listed here.)

## [0.44.4] (2026-07-04)

First release distributed via the new [cargo-dist](https://opensource.axo.dev/cargo-dist/)
pipeline — tagged pushes now build and publish to GitHub Releases, npm
(`bdo-cli`), and Homebrew (`tedorigawa001/tap/bushido`) automatically. Also
the first tagged/published release since 0.43.0; covers all work merged in
that window (versions 0.44.0–0.44.3 were internal bumps that were never
independently released).

### Features

- **`bdo gain --by-agent`**: per-agent attribution for Claude Code, Gemini
  CLI, Cursor, GitHub Copilot, and Google Antigravity. Gemini/Copilot
  attribution is embedded directly in the rewritten command
  (`BDO_AGENT=<agent>`) since those hooks don't otherwise expose it.
- **`bdo test --changed`**: multi-language test planning via `core::testplan`
  — Rust (`cargo test -- <stems>`), Go (`go test <changed packages>`), Python
  (`pytest <files> [-k "<stems>"]`), JS/TS (`vitest related --run` /
  `jest --findRelatedTests`, runner auto-detected from `package.json`).

### Security

- **Command injection**: single-quote the `pytest -k` filter value instead of
  interpolating it unescaped.
- **Test execution**: run test commands via argv instead of `sh -c`, removing
  a shell-interpretation step entirely.

### Fixes

- `bdo init` and hook decision output: rebrand stale "RTK" references,
  Codex uses inline `AGENTS.md` (not `@import`), spec-compliant Gemini
  decision format, clarified Copilot formats.
- `bdo review` / `bdo map`: honor `.bdostaleignore`; one-line body signatures
  in map output.

## [0.43.0] (2026-06-18)

First Bushido (bdo) release line — a hardened fork of
[rtk (Rust Token Killer)](https://github.com/rtk-ai/rtk), continuing semver from
upstream 0.42.2.

### Features

- **Rebrand**: full `rtk` → `bdo` rename (crate `bushido`, binary `bdo`), native
  `bdo hook` PreToolUse hook, fail-safe filtering (`panic = "unwind"` +
  `catch_unwind`).
- **Change-review workflow**: `bdo review` (change-set summary: changed files,
  stray artifacts, stale markers, suggested tests), `bdo map` / `bdo map
  --changed` (repo/code map), `bdo test --changed` (run only tests for changed
  files), `bdo stale` (whole-tree residue audit with `.bdostaleignore`, exits 1
  for CI).
- **Reading**: `bdo read -l outline` (signatures only); Python outline handles
  `async def`, multi-line signatures, and a `def foo(): …` body marker; `bdo map`
  supports Rust/Go/JS-TS/C/C++/Java/Python.
- **Search**: `grep --all` to lift caps; `-h` forwarded as `--no-filename`;
  `head`/`tail`/`--max-lines` are byte-faithful with a raw-recovery hint; `find`/
  `grep` never drop matches silently.

### Fixes

- Audit log honors `BDO_AUDIT_DIR`; `curl` JSON minify only on a TTY (pipes pass
  through byte-exact); numerous de-RTK residue fixes across code and docs.

## [0.42.2](https://github.com/rtk-ai/rtk/compare/v0.42.1...v0.42.2) (2026-06-05)


### Bug Fixes

* **permissions:** &gt;&file redirect no allow + scope Gemini/Cursor config ([ce36297](https://github.com/rtk-ai/rtk/commit/ce362970e5752bacfd3a356c7fa122fea94ff0b2))
* **permissions:** add test for cursor and gemini settings perm ([f181184](https://github.com/rtk-ai/rtk/commit/f181184b4017d71aa7f557148a2d7f1b872ab6d2))
* **permissions:** cursor and gemini use correct permissions settings file ([6ab149b](https://github.com/rtk-ai/rtk/commit/6ab149ba3e41bb41b99794ef55d384c9be96b91b))
* **permissions:** never auto-allow not evaluable + defer to the agent ([cdcdb68](https://github.com/rtk-ai/rtk/commit/cdcdb6863a3df709603dbed0a6205bf16e4e635f))
* **permissions:** never auto-allow not evaluable cmds, defer to hosts ([e1bc0bd](https://github.com/rtk-ai/rtk/commit/e1bc0bd9d0e52d98323714a3b163c359d6a240d2))
* **permissions:** project-first config lookup for Gemini/Cursor ([084fa84](https://github.com/rtk-ai/rtk/commit/084fa84e9a58387b5d77ca68db8731d361a89f2b))

## [0.42.1](https://github.com/rtk-ai/rtk/compare/v0.42.0...v0.42.1) (2026-06-03)


### Bug Fixes

* **openclaw:** no execSync to avoid async dangerous cmds ([1bb17f4](https://github.com/rtk-ai/rtk/commit/1bb17f4fd18ef9470ba5a0c1341a35b26819da39))

## [0.42.0](https://github.com/rtk-ai/rtk/compare/v0.41.0...v0.42.0) (2026-05-24)


### Features

* **hook:** add pi support ([805caf7](https://github.com/rtk-ai/rtk/commit/805caf7d069e93370a316682b36aad59d562de2e))


### Bug Fixes

* honor explicit -n N limit for git log on merge commits ([26c8890](https://github.com/rtk-ai/rtk/commit/26c88907d945ec81a25fe631a39dee3830faa0ec))

## [0.41.0](https://github.com/rtk-ai/rtk/compare/v0.40.0...v0.41.0) (2026-05-22)


### Features

* **hints:** add tail hints for tee & hints + address reviews ([46fe7c4](https://github.com/rtk-ai/rtk/commit/46fe7c47293fcbef28159ddc9fcd118a344cc42b))


### Bug Fixes

* '...' ascii to unicode, remove some comments ([3571d52](https://github.com/rtk-ai/rtk/commit/3571d5293dc463c2a0aadfa9a5587b18478ca99a))
* **docker:** forward --tail flag in compose logs ([5f1d8b0](https://github.com/rtk-ai/rtk/commit/5f1d8b0e14f0a0f82cd139443a80e680249c3137))
* **docker:** forward --tail flag in compose logs ([b70b0fe](https://github.com/rtk-ai/rtk/commit/b70b0feec680356db81561d3920a3a9373dd43d8))
* **filters:** add test for aggressive filter batch fix ([f6b28c2](https://github.com/rtk-ai/rtk/commit/f6b28c292b517d55733ad1d3868f320b017901a5))
* **filters:** address adversarial test-suite findings on aggressive filtering ([62fc0e0](https://github.com/rtk-ai/rtk/commit/62fc0e0d2159e82aaa8c36a18d69ca569a1ce0b5))
* **filters:** aggresivity batch fix ([90c285c](https://github.com/rtk-ai/rtk/commit/90c285c38057a552f3e2ea8459fe82d715a9dd17))
* **filters:** split docker ps/-a paths, cap ruff violations at 50 ([f21b864](https://github.com/rtk-ai/rtk/commit/f21b8642dea5ac37ade5308bcf443315d63665e8))
* **git:** drop -uall from compact status so output never exceeds raw ([06476d1](https://github.com/rtk-ai/rtk/commit/06476d17cbd49a8a6d06beae9b4a9f0cb9f96f00))
* **git:** drop -uall from compact status so output never exceeds raw ([7753e48](https://github.com/rtk-ai/rtk/commit/7753e487b3595886d39492be9b43ecad26c826ca))
* **git:** preserve full status paths and untracked files ([3ba1634](https://github.com/rtk-ai/rtk/commit/3ba1634555c0b9818560c4f512af916620946181))
* **git:** stream push output to avoid spurious 30s timeout ([#963](https://github.com/rtk-ai/rtk/issues/963)) ([d6c5647](https://github.com/rtk-ai/rtk/commit/d6c56475e818b52b89906baf3a6631aaa506a4c8))
* **git:** stream push output via FilterMode::Streaming ([#963](https://github.com/rtk-ai/rtk/issues/963)) ([be51783](https://github.com/rtk-ai/rtk/commit/be5178377fd7c155f70fda94dd134aa5a7b9361d))
* **hooks/init:** preserve user content in copilot-instructions.md ([a04aa7e](https://github.com/rtk-ai/rtk/commit/a04aa7e848a28bf5115bfb1d6b706fbff21ea112))
* **hooks/init:** preserve user content in copilot-instructions.md ([d108165](https://github.com/rtk-ai/rtk/commit/d10816516b4c199b06af18278ab53c76d26c2d87))
* **install:** reject archive with path traversal before extraction ([#1250](https://github.com/rtk-ai/rtk/issues/1250)) ([e827184](https://github.com/rtk-ai/rtk/commit/e8271848d7d6b0d34c2ba5c2c3783ddc48247546))
* **kubectl:** compact get pods and services aliases ([2dd0ec9](https://github.com/rtk-ai/rtk/commit/2dd0ec91ab11feea13f5c40755f337208dcb3f7e))
* **kubectl:** compact get pods and services aliases ([b8172e5](https://github.com/rtk-ai/rtk/commit/b8172e5b1de2fd3a27d992ffba484f01b47d84d4))
* re-add env python as noisy dir ([4eefe2f](https://github.com/rtk-ai/rtk/commit/4eefe2f225ea512a2f1bf800dd20c09994721108))
* **rust:** multi-line blocks used with tail hint ([4960630](https://github.com/rtk-ai/rtk/commit/49606303d6738525c250149230752fb6133383d1))
* **tee:** safe truncation caps and compose-ps tee content fix ([548e4dd](https://github.com/rtk-ai/rtk/commit/548e4dd995d5de6e52d7c8e7bb0a0f81fa2c0328))
* **tee:** safe truncation caps and tee/hint coverage ([15a0d2e](https://github.com/rtk-ai/rtk/commit/15a0d2e7d6e3f33442675f502ed8bc868710dfd6))
* **truncate:** global caps reduce (avoid underflow and 0 results) ([d5a1731](https://github.com/rtk-ai/rtk/commit/d5a17315c52487be2d043e0058a4f7d91ec3d2bc))

## [0.40.0](https://github.com/rtk-ai/rtk/compare/v0.39.0...v0.40.0) (2026-05-13)


### Features

* **gradlew:** Gradle support for Android/Kotlin developers ([833026b](https://github.com/rtk-ai/rtk/commit/833026b893822be4e1c64d22d640e979cd9eff51))
* **hermes:** add Hermes Agent support via rtk init --agent hermes ([55f998d](https://github.com/rtk-ai/rtk/commit/55f998d08cd80ece970fe5e61eaae3533512288b))
* **hermes:** add rtk integration ([9d3b99d](https://github.com/rtk-ai/rtk/commit/9d3b99dec8516fd32071d151306b5bb6fd4d06e3))
* **hooks:** add transparent_prefixes config for wrapper commands ([998f1ee](https://github.com/rtk-ai/rtk/commit/998f1ee0a3cf8d73ea0d6d87c121117f351e4992))
* **init:** add --dry-run flag to preview changes without writing ([172ec54](https://github.com/rtk-ai/rtk/commit/172ec54580ddb0d737ef3e3be8a075eaeeb0a01b))


### Bug Fixes

* **cicd:** pr-target clean msg + git app token ([e4c3ed7](https://github.com/rtk-ai/rtk/commit/e4c3ed7d889ede726df7986ade94a4714c7c7f99))
* **cicd:** pr-target clean msg + git app token ([4ebda52](https://github.com/rtk-ai/rtk/commit/4ebda52f5ab898f9c0e8c610cc51b36a63e6eefa))
* **cicd:** set release-please target-branch to master [skip ci] ([0c6a838](https://github.com/rtk-ai/rtk/commit/0c6a838594e87346b67bd13c092b8a46a783af87))
* correct ARCHITECTURE.md path in README links ([2a41e03](https://github.com/rtk-ai/rtk/commit/2a41e039903049543aa6c69482747eddcce9ee5a))
* correct ARCHITECTURE.md path in README links ([f2da381](https://github.com/rtk-ai/rtk/commit/f2da381ae2353d31dd7252af6c868c56f6aa3db8))
* don't inject -json for go test -bench runs ([380a7c9](https://github.com/rtk-ai/rtk/commit/380a7c9f1189fafe7d0b878b3821a720ac6ab4b2))
* don't inject -json for go test -bench runs ([b058c96](https://github.com/rtk-ai/rtk/commit/b058c960f48535227cdec93392a70ee84f3cd2ee)), closes [#1609](https://github.com/rtk-ai/rtk/issues/1609)
* **dotnet:** 🐛 format build/test/restore output sections ([106305b](https://github.com/rtk-ai/rtk/commit/106305b1978ad5fdd47139d3543cfa53a5e8172e))
* **dotnet:** 🐛 format build/test/restore output summaries ([271bc53](https://github.com/rtk-ai/rtk/commit/271bc53f35c23b39dc42002e8eb3032557f845ec))
* **dotnet:** 🐛 format warnings section in build/test/restore outputs ([c5245d7](https://github.com/rtk-ai/rtk/commit/c5245d74fafc066072615d804c27d5c2892db7d9))
* **dotnet:** move build/test/restore status line to the bottom ([ed161b0](https://github.com/rtk-ai/rtk/commit/ed161b0a33a2a784bb933792501aa2747b0df3c3)), closes [#1574](https://github.com/rtk-ai/rtk/issues/1574)
* **gradlew:** use resolved_command for system gradle fallback ([9e3a5ae](https://github.com/rtk-ai/rtk/commit/9e3a5ae68d4adc3d7fc374f36235cb5164e6efc8))
* **hooks:** address transparent prefix review ([fdf0ed0](https://github.com/rtk-ai/rtk/commit/fdf0ed0b597f1ebdc96a2793df2725a1e62bc65c))
* **hooks:** address transparent prefix review comments ([041de2b](https://github.com/rtk-ai/rtk/commit/041de2b6baa6a27af7d9b429d807fbe887780c90))
* **hooks:** compose env and transparent prefixes ([b234bc6](https://github.com/rtk-ai/rtk/commit/b234bc6db1ab301334412409a4cfd67fe99c58f0))
* **hooks:** make Cursor preToolUse rewrites work and stay visible ([2d6e10a](https://github.com/rtk-ai/rtk/commit/2d6e10a923d18e022f5fdc4ed9b69ae0d43b2f79))
* **hooks:** make Cursor preToolUse rewrites work and stay visible ([f00977a](https://github.com/rtk-ai/rtk/commit/f00977aa338ce6bafe8df69c271679951310b045))
* minor code cleanup, avoid duplicating logic ([20cac8a](https://github.com/rtk-ai/rtk/commit/20cac8a4e7c2b7e0e2675dbcab4fbd0fb1ad79ed))
* new rewite_command test call after rebase ([5cfb8e1](https://github.com/rtk-ai/rtk/commit/5cfb8e1d2bdf85d60633868cb420aba9a7b923f4))
* resolve merge conflict artifacts in init.rs ([4830d50](https://github.com/rtk-ai/rtk/commit/4830d50f6e3ad7adbd24ba11f3e392869723a020))
* **security:** pin workflow actions to SHA, clean up tempfile on failure ([26b96ec](https://github.com/rtk-ai/rtk/commit/26b96ec6c4f40f992ccffa190af9a4de8d7636b1))
* **security:** replace insecure tmp, lock git perm, set sha for actions ([54d1f87](https://github.com/rtk-ai/rtk/commit/54d1f8736f4acdd0667eb86c81d0e4c7843306f4))
* **security:** replace insecure tmp, lock git workflow perm ([cd6ac2f](https://github.com/rtk-ai/rtk/commit/cd6ac2f47a008c6dca04b567faf68aaedfd87ca9))

## [0.39.0](https://github.com/rtk-ai/rtk/compare/v0.38.0...v0.39.0) (2026-05-06)


### Features

* **cicd:** add auto next release parser ([bf24972](https://github.com/rtk-ai/rtk/commit/bf24972e7d463f0432b8315e3035e9eb13ff062f))
* **cicd:** target develop branch ([63da7da](https://github.com/rtk-ai/rtk/commit/63da7dafd61b5f65115989aeda01f666a64457ff))


### Bug Fixes

* **cicd:** match ":" for body prefix to catch ([5987333](https://github.com/rtk-ai/rtk/commit/5987333209cd59c1e22f9e0b247ab390cb431dbf))
* **cicd:** match allowed repo list in pr bodies ([b1233ab](https://github.com/rtk-ai/rtk/commit/b1233ab3fbc0927145d5c0f763725b098fc7dd99))
* **curl:** gate force_tee_hint, extend JSON heuristic, avoid full-body alloc ([2ed53c7](https://github.com/rtk-ai/rtk/commit/2ed53c7fa26922860af20c445b39cbb66862f180))
* **curl:** JSON passthrough + IsTerminal gate to prevent invalid JSON output ([02da3d0](https://github.com/rtk-ai/rtk/commit/02da3d070271f800731a94a3249f3feb9dd7c7b8)), closes [#1536](https://github.com/rtk-ai/rtk/issues/1536) [#1282](https://github.com/rtk-ai/rtk/issues/1282)
* dotnet cmd test flakiness ([17ffe62](https://github.com/rtk-ai/rtk/commit/17ffe624d415f05ca4c29e97ca650594778231be))
* **git:** address review feedback on status state surfacing ([316e65e](https://github.com/rtk-ai/rtk/commit/316e65ef5baa6b926725b8d9a08c8d2ab52c159d))
* **git:** compact in-progress status state ([cff391e](https://github.com/rtk-ai/rtk/commit/cff391e50b5fa89ae83eed5fd4274c7c444d37f0))
* **git:** drop state-hint extraction in compact status ([e91dee5](https://github.com/rtk-ai/rtk/commit/e91dee568bdcca0933b137edccc077db9ff006fa))
* **git:** surface in-progress state in compact `rtk git status` ([017d0f9](https://github.com/rtk-ai/rtk/commit/017d0f9ee6bb799717958d9f3fd3eee4b0e6ca3c))
* **grep:** adjust the command to fall through if the output would already be as small as possible ([09e1c0a](https://github.com/rtk-ai/rtk/commit/09e1c0ad4b474631b8e058ce69ca2bbd46484c7f))
* head/tail multi-file rewrite falls back to native command ([#1362](https://github.com/rtk-ai/rtk/issues/1362)) ([f75a10b](https://github.com/rtk-ai/rtk/commit/f75a10b1a2bd824814247a03bded76fa49ddf663))
* **init-uninstall:** uninstall removes --claude-md artifacts on Windows ([d395f97](https://github.com/rtk-ai/rtk/commit/d395f975c3db7e1cbc825006091e1dcc3867844d))
* **init-uninstall:** uninstall removes --claude-md artifacts on Windows ([aad0db8](https://github.com/rtk-ai/rtk/commit/aad0db8b5213bd0940ca05f684ecda87de0d93af))
* **json:** expand char boundary truncation test ([7840030](https://github.com/rtk-ai/rtk/commit/784003055e85b5e6a51f69c2ce0b10662f1b36af))
* **json:** use char boundary when truncating long string values ([533894a](https://github.com/rtk-ai/rtk/commit/533894a77ec5b8f7374547e994124bcf3a730f0b))
* **ls:** handle all file types (device, pipe, socket) in ls filter ([e456be1](https://github.com/rtk-ai/rtk/commit/e456be1c1674a32839694446504310a2c16ce7dd))
* **ls:** handle device files (block, char, pipe, socket) in ls filter ([cac8ce7](https://github.com/rtk-ai/rtk/commit/cac8ce775b695c5837b36ea788ba6812bcae214d)), closes [#844](https://github.com/rtk-ai/rtk/issues/844)
* **ls:** LC_ALL=C + fallback to raw on unrecognized locale ([bf6d4b2](https://github.com/rtk-ai/rtk/commit/bf6d4b2ea22f026d3ec4d909aef81156b0436509))
* **pnpm:** install don't take a list of packages ([492aa76](https://github.com/rtk-ai/rtk/commit/492aa76ed3842549d2a453becbf2782caba765f1))

## [0.38.0](https://github.com/rtk-ai/rtk/compare/v0.37.2...v0.38.0) (2026-04-29)


### Features

* **cicd:** enforce cicd sast & package check ([3bbbb49](https://github.com/rtk-ai/rtk/commit/3bbbb492f33f0e619ab0d1dbce4389ad49e763ae))
* **gains:** add --reset flag ([e3149cb](https://github.com/rtk-ai/rtk/commit/e3149cb7fbed18eae95f753664ddd8eaaaf6cc39))
* **glab:** add GitLab CLI (glab) command support ([048f2f9](https://github.com/rtk-ai/rtk/commit/048f2f980bd95c5918f309d1d7ebc096d196f00d))
* **glab:** add GitLab CLI (glab) command support ([bc31f3f](https://github.com/rtk-ai/rtk/commit/bc31f3f0f39077884e8d52c3508e840b355f682e)), closes [#851](https://github.com/rtk-ai/rtk/issues/851)


### Bug Fixes

* **benchmark:** benchmark capture all fd only stream ([c590bd6](https://github.com/rtk-ai/rtk/commit/c590bd69329bb82608666958c7e06bf169a7d577))
* **benchmark:** capture all fd for stream cmd benchmark ([e6c2523](https://github.com/rtk-ai/rtk/commit/e6c2523be1180772e40c175e2f9a523d349fb13d))
* **benchmark:** extract format_diff_changes + remove wrong diff test ([e7ae6bf](https://github.com/rtk-ai/rtk/commit/e7ae6bf018882dba248f151ba4ec4929300b3e36))
* **cicd:** : no semgrep alert on sh call cicd ([7681daf](https://github.com/rtk-ai/rtk/commit/7681dafc76f164cfad588fe37d9a165dcb476e10))
* **discover:** also encode '_', '\', and non-ASCII chars in project path slug ([73a05c3](https://github.com/rtk-ai/rtk/commit/73a05c3262b6410cb24370d939c428d1dc0c7a77)), closes [#1457](https://github.com/rtk-ai/rtk/issues/1457)
* **discover:** encode '.' as '-' in project path slug ([2d031f3](https://github.com/rtk-ai/rtk/commit/2d031f32e9ad4452c2cc229c030ea6c0936c8bec)), closes [#1457](https://github.com/rtk-ai/rtk/issues/1457)
* **filters:** benchmark ci update + fix stream + filter quality ([137af04](https://github.com/rtk-ai/rtk/commit/137af0493189a86020da1feaa1de74df92466137))
* **filters:** benchmark ci update + fix stream filter quality ([88d9f6a](https://github.com/rtk-ai/rtk/commit/88d9f6a0d94fd2b5b3d40c956e966756670a2704))
* **git:** fix empty output when branch name contains '/' in git diff ([e070226](https://github.com/rtk-ai/rtk/commit/e0702260a94377b6bbec5cb79d91d81cba17b0ec))
* **git:** fix empty output when branch name contains '/' in git diff ([13188a8](https://github.com/rtk-ai/rtk/commit/13188a88b22f692157b89874f4c76287a0b3ecae)), closes [#1431](https://github.com/rtk-ai/rtk/issues/1431)
* grep false negatives, output mangling, and truncation annotations ([de41533](https://github.com/rtk-ai/rtk/commit/de415335ea069c06370855366945a3704579ee18))
* **install:** resolve version via redirect to avoid GitHub API rate limits ([5e1a641](https://github.com/rtk-ai/rtk/commit/5e1a64180f094ae456780a78b675f243312089c6))
* **npm:** regex match end line ([5e84e94](https://github.com/rtk-ai/rtk/commit/5e84e9471736fe58e89094854f4123ecb07c2d3b))
* **npx:** dispatch unknown tools to npx instead of npm ([2c4569c](https://github.com/rtk-ai/rtk/commit/2c4569caa64d013ad4ada0b7580f9f16d8334c19)), closes [#815](https://github.com/rtk-ai/rtk/issues/815)
* remove wrong cicd benchmark + npm test regex ([7e3690a](https://github.com/rtk-ai/rtk/commit/7e3690a23ab158ca8e1e890650554e20e3a0c17b))
* **stream:** add semgrep flag for sh tests ([7cfcdbe](https://github.com/rtk-ai/rtk/commit/7cfcdbec8681b15b794b6aef982ccb38feb79fd7))
* **stream:** add semgrep flag for sh tests ([d327724](https://github.com/rtk-ai/rtk/commit/d327724f814b6875903366db0b0616780b454ad1))
* **stream:** route to respective fd ([605e335](https://github.com/rtk-ai/rtk/commit/605e335f0546d2ed8554a95e7749a0b494c510e3))
* **stream:** route to respective fd ([81a1be6](https://github.com/rtk-ai/rtk/commit/81a1be6a744942515347dd296ddcf7d9f126200d))
* **tracking:** test env path ([70b36b4](https://github.com/rtk-ai/rtk/commit/70b36b4dbc3e147219ad87cf539d073523b86a85))

## [0.37.2](https://github.com/rtk-ai/rtk/compare/v0.37.1...v0.37.2) (2026-04-20)


### Bug Fixes

* **discover:** exclude_commands bypass for env-prefix, sub cmd + regex ([ca4c59c](https://github.com/rtk-ai/rtk/commit/ca4c59c230306d310069bed3c0ba930068dc4dc4))
* **discover:** exclude_commands bypass for env-prefix, sub cmd + regex ([42d3161](https://github.com/rtk-ai/rtk/commit/42d3161872713bc0b20ef49b0714add40c40d5e3))
* **discover:** word boundary in exclude_commands ([0ea115b](https://github.com/rtk-ai/rtk/commit/0ea115bca5fa66daa69fda2f0eeaaf103346b3a4))
* **docs:** add missing docs for exclude commands patterns ([2e401ac](https://github.com/rtk-ai/rtk/commit/2e401ac38feec88de8d5e46f0301c8a532b95614))
* **hooks:** add regression test for windows native ([115e448](https://github.com/rtk-ai/rtk/commit/115e44853b8cdd2d7af3af2b52c9c31e924a45d3))
* **hooks:** windows use 'rtk hook claude' no fallback ([da3c432](https://github.com/rtk-ai/rtk/commit/da3c432201240f0da9627d8cc6bc70e5b7f8bdfe))
* **hooks:** windows use 'rtk hook claude' no fallback ([0e29650](https://github.com/rtk-ai/rtk/commit/0e29650e11959730f4c4a2e6d6c0519e14dc8595))
* **tests:** windows regression test fix path ([13a73dd](https://github.com/rtk-ai/rtk/commit/13a73ddfd78460560a1f5fde94b54b1f848b41b5))

## [0.37.1](https://github.com/rtk-ai/rtk/compare/v0.37.0...v0.37.1) (2026-04-18)


### Bug Fixes

* **docs:** user facing docs ([c8d6878](https://github.com/rtk-ai/rtk/commit/c8d68787fb8b31c52125e9fc7ea62e0aa590485f))

## [0.37.0](https://github.com/rtk-ai/rtk/compare/v0.36.0...v0.37.0) (2026-04-17)


### Features

* **discover:** handle more npm/npx/pnpm/pnpx patterns ([9e96caa](https://github.com/rtk-ai/rtk/commit/9e96caa0a18a95c84da82ba57716a9d3ef86d0c8))
* **refacto-core:** binary hook w/ native cmd exec + streaming ([e7b7f9a](https://github.com/rtk-ai/rtk/commit/e7b7f9ab665a0f7303d41d23ad156d24e5e8964e))


### Bug Fixes

* **docs:** use release please changelog no manual ([7591a14](https://github.com/rtk-ai/rtk/commit/7591a14e4ceb732ab7ca160ac01a852926abe77a))
* isolate cursor hook tests from local settings (determinist) ([d8ddefe](https://github.com/rtk-ai/rtk/commit/d8ddefe78efe25c35bb2a2f9083f2eacb9dd7274))
* P0+P1 fixes from pre-merge review of hook engine ([df8e035](https://github.com/rtk-ai/rtk/commit/df8e03558d4d6cc2f5cbac91c63ab1b3b51d3bcd))
* P0+P1 fixes from pre-merge review of hook engine ([d34389c](https://github.com/rtk-ai/rtk/commit/d34389c3d0936c2b0790e14f450bb50a28a7edf7))
* rename ship.md to ship/SKILL.md to match develop ([5916ecd](https://github.com/rtk-ai/rtk/commit/5916ecd86fb319c2519a0b4fb2891309833a3bb4))
* **runner:** preserve fd separation on command failure ([e92d099](https://github.com/rtk-ai/rtk/commit/e92d0993c93f0b732316dfa932d265aeca7488d6))
* **stream:** missing stderr fields ([a1d46f3](https://github.com/rtk-ai/rtk/commit/a1d46f39c291e3356b9c26a062bde05ba1de591a))

## [0.36.0](https://github.com/rtk-ai/rtk/compare/v0.35.0...v0.36.0) (2026-04-13)


### Features

* **benchmark:** add multipass VM integration test suite ([6e7863b](https://github.com/rtk-ai/rtk/commit/6e7863bf313b0d18a47cf0ca2cdaea03cc2ed900))
* **benchmark:** add multipass VM integration test suite ([d22759b](https://github.com/rtk-ai/rtk/commit/d22759b8c5254ad9c4a455f10cb7de75e92df581))
* **benchmark:** add Swift ecosystem tests (6 commands + savings) ([1fbb6d9](https://github.com/rtk-ai/rtk/commit/1fbb6d935b4a0d031a7862cba312eebe1303ba9b))
* **init:** add native support for Kilo Code and Google Antigravity ([d0a3797](https://github.com/rtk-ai/rtk/commit/d0a3797ec580f96948489d1e7c3329ac22a6c4eb))
* **init:** add support for kilocode and antigravity agents ([66b90f1](https://github.com/rtk-ai/rtk/commit/66b90f1ed3de81acdce61164c068c24ed7ef29db))
* **pnpm:** Add filter argument support ([2ba8d37](https://github.com/rtk-ai/rtk/commit/2ba8d372df186b4056a3b8906fc25cde8586dd42))
* **skills:** add /pr-review skill for batch PR review ([21e67a1](https://github.com/rtk-ai/rtk/commit/21e67a1113041b74542d0285e5f74587dfb30b65))
* **telemetry:** enrich daily ping with gap detection and quality metrics ([644c50f](https://github.com/rtk-ai/rtk/commit/644c50f786e5c567617e7ea907c5f312797b1265))


### Bug Fixes

* **benchmark:** address PR review feedback ([87ee81f](https://github.com/rtk-ai/rtk/commit/87ee81f08be5e7b1ca79513b1a91925d455f4f5c))
* **benchmark:** address review feedback from @FlorianBruniaux ([d13c185](https://github.com/rtk-ai/rtk/commit/d13c185aac64d14288b574df44623723a69e7b95))
* **ccusage:** add --yes flag and warn when falling back to npx ([f68fa00](https://github.com/rtk-ai/rtk/commit/f68fa0087c03d6882993b7b3eaee98e1dbab41b4))
* **clippy:** show full error blocks instead of truncated headline ([95d9d13](https://github.com/rtk-ai/rtk/commit/95d9d134b0b76d83b6162614b0a79269b2135f40))
* **clippy:** show full error blocks instead of truncated headline ([f4074f8](https://github.com/rtk-ai/rtk/commit/f4074f898a9b73b72bbcd8b18afab4831dcda406)), closes [#602](https://github.com/rtk-ai/rtk/issues/602)
* **curl:** skip JSON schema conversion for internal/localhost URLs ([577c311](https://github.com/rtk-ai/rtk/commit/577c311ecaaa8ae94f22dbe252152424d4333d04))
* **discover:** preserve golangci-lint flags in rewrite ([d85303e](https://github.com/rtk-ai/rtk/commit/d85303ec4893deb904260f5dc11b7df906a50c07))
* **docs:** update TELEMETRY.md to match code after review fixes ([be5c057](https://github.com/rtk-ai/rtk/commit/be5c0576d95566f37f266fd9f92e2a1b263697bd))
* **find:** include hidden files when pattern targets dotfiles ([#1101](https://github.com/rtk-ai/rtk/issues/1101)) ([dbeeaed](https://github.com/rtk-ai/rtk/commit/dbeeaed16aee79674ec2fd3778b7b11b10b847c6))
* **git:** re-insert -- separator when clap consumes it from git diff args ([#1215](https://github.com/rtk-ai/rtk/issues/1215)) ([9979c69](https://github.com/rtk-ai/rtk/commit/9979c699307a4adad2c2df0f2bc3b663df653311))
* **git:** remove -u short alias from --ultra-compact to fix git push -u ([6b76fdb](https://github.com/rtk-ai/rtk/commit/6b76fdb87d7c54cfc2a1b0e6117dd78b8430910b))
* **golangci-lint:** restore run wrapper and align guidance ([4f4e4d2](https://github.com/rtk-ai/rtk/commit/4f4e4d2b5a3529030fe4089f60d2f4b8740b5d53))
* **golangci-lint:** support inline global flags before run ([24f2ada](https://github.com/rtk-ai/rtk/commit/24f2adaf8fb541c2564fa7dfb423947932e68fb4))
* **go:** prevent double-counted failures when test-level fail also triggers package-level fail ([#958](https://github.com/rtk-ai/rtk/issues/958)) ([4fc15ef](https://github.com/rtk-ai/rtk/commit/4fc15ef2c1c80336ffaafa4179db4cee6f39236a))
* **go:** prevent double-counting failures when package-level fail cascades from test failures ([#958](https://github.com/rtk-ai/rtk/issues/958)) ([9722d5e](https://github.com/rtk-ai/rtk/commit/9722d5ebd8916f9b398bdc01b1102d42ab2b8795))
* **hooks:** ensure default permission verdict prompts user for confirmation ([40462c0](https://github.com/rtk-ai/rtk/commit/40462c05e66f116928de365a0d271bdfd61cec72))
* **hooks:** require all segments to match allow rules ([#1213](https://github.com/rtk-ai/rtk/issues/1213)) ([40c9dbc](https://github.com/rtk-ai/rtk/commit/40c9dbc7dbbf9332d6859060765c582a880f0fde))
* **init:** honor CODEX_HOME for Codex global paths ([d442799](https://github.com/rtk-ai/rtk/commit/d442799e34d522c87a6eb60c2ff373385d201315))
* **init:** install Codex global instructions in CODEX_HOME ([a257688](https://github.com/rtk-ai/rtk/commit/a2576883a27c5f915ba0ae7883a51006411b3ae5))
* **json:** rename --schema to --keys-only, closes [#621](https://github.com/rtk-ai/rtk/issues/621) ([c16713a](https://github.com/rtk-ai/rtk/commit/c16713a973b563a6cba283c830b67c8c470e419f))
* **ls:** filter quality wrong truncation ([aa6317f](https://github.com/rtk-ai/rtk/commit/aa6317fb83a5d9883623a4d3bee7a25bc99dcb4c))
* **permissions:** glob_matches middle-wildcard matches commands without trailing args ([#1105](https://github.com/rtk-ai/rtk/issues/1105)) ([3db8070](https://github.com/rtk-ai/rtk/commit/3db8070b51b9a312fcca20a8460d3d6259cc38b7))
* **pnpm:** list command not working ([ba235d8](https://github.com/rtk-ai/rtk/commit/ba235d85974c0a85b25e290a8bb83648800438a6))
* **pytest:** -q mode summary line not detected ([57502a5](https://github.com/rtk-ai/rtk/commit/57502a5bef1fb56109a57cf2ea7377fd271253a7))
* report package-level failures (timeouts, signals) in go test summary ([0b1c32b](https://github.com/rtk-ai/rtk/commit/0b1c32b3cc9a3e73418d401d1d481c1611c7ec0b))
* report package-level failures (timeouts, signals) in go test summary ([c85a387](https://github.com/rtk-ai/rtk/commit/c85a387363e2079234b6141aad26418172c0e61a)), closes [#958](https://github.com/rtk-ai/rtk/issues/958)
* **security:** correct email domain from .dev to .app ([47383e8](https://github.com/rtk-ai/rtk/commit/47383e80197fc56e38f880f33a6b54261b82523c))
* **tee:** prevent panic on UTF-8 multi-byte truncation boundary ([da486bf](https://github.com/rtk-ai/rtk/commit/da486bf394330c804cd1cd12e4b6835f18de5205))
* **telemetry:** 7 bugs in enrichment — privacy leak, broken meta_usage, pricing ([15f666d](https://github.com/rtk-ai/rtk/commit/15f666dd8dbd18648cb7bd14a6f9f3cac2f7d10b))
* **telemetry:** clean code ([8156081](https://github.com/rtk-ai/rtk/commit/81560812610686fa5ca3633c2bf0b79c05eaa7d9))
* **telemetry:** consent, erasure, auth, docs ([2e4cc4b](https://github.com/rtk-ai/rtk/commit/2e4cc4bb5226444c8c0bfc827baf0c101c3759e8))
* **telemetry:** non-terminal consent, single config load ([7821e98](https://github.com/rtk-ai/rtk/commit/7821e9872fd1f1ae9b40eb8a4458049869acc36b))
* **telemetry:** RGPD-compliant, consent gate, erasure, privacy controls ([6a5bc84](https://github.com/rtk-ai/rtk/commit/6a5bc847e06cf6066e6f4aeed5a3ad0803a3649b))

## [0.35.0](https://github.com/rtk-ai/rtk/compare/v0.34.3...v0.35.0) (2026-04-06)


### Features

* **aws:** expand CLI filters from 8 to 25 subcommands ([402c48e](https://github.com/rtk-ai/rtk/commit/402c48e66988e638a5b4f4dd193238fc1d0fe18f))


### Bug Fixes

* **cmd:** read/cat multiple file and consistent behavior ([3f58018](https://github.com/rtk-ai/rtk/commit/3f58018f4af1d7206457929cf80bb4534203c3ee))
* **docs:** clean some docs + disclaimer ([deda44f](https://github.com/rtk-ai/rtk/commit/deda44f73607981f3d27ecc6341ce927aab34d37))
* **gh:** pass through gh pr merge instead of canned response ([#938](https://github.com/rtk-ai/rtk/issues/938)) ([8465ca9](https://github.com/rtk-ai/rtk/commit/8465ca953fa9d70dcc971a941c19465d456eb7d4))
* **gh:** pass through gh pr merge instead of canned response ([#938](https://github.com/rtk-ai/rtk/issues/938)) ([e1f2845](https://github.com/rtk-ai/rtk/commit/e1f2845df06a8d8b8325945dc4940ec5f530e4cc))
* **git:** inherit stdin for commit and push to preserve SSH signing ([#733](https://github.com/rtk-ai/rtk/issues/733)) ([eefeae4](https://github.com/rtk-ai/rtk/commit/eefeae45656ff2607c3f519c8eae235e3f0fe411))
* **git:** inherit stdin for commit and push to preserve SSH signing ([#733](https://github.com/rtk-ai/rtk/issues/733)) ([6cee6c6](https://github.com/rtk-ai/rtk/commit/6cee6c60b80f914ed9505e3925d85cadec43ab97))
* **git:** preserve full diff hunk headers ([62f4452](https://github.com/rtk-ai/rtk/commit/62f445227679f3df293fe35e9b18cc5ab39d7963))
* **git:** preserve full diff hunk headers ([09b3ff9](https://github.com/rtk-ai/rtk/commit/09b3ff9424e055f5fe25e535e5b60e077f8344f9))
* **go:** avoid false build errors from download logs ([9c1cf2f](https://github.com/rtk-ai/rtk/commit/9c1cf2f403534fa7874638b1b983c2d7f918a185))
* **go:** avoid false build errors from download logs ([d44fd3e](https://github.com/rtk-ai/rtk/commit/d44fd3e034208e3bcd59c2c46f7720eec4f10c98))
* **go:** cover more build failure shapes ([2425ad6](https://github.com/rtk-ai/rtk/commit/2425ad68e5386d19e5ec9ff1ca151a6d2c9a56d3))
* **go:** preserve failing test location context ([1481bc5](https://github.com/rtk-ai/rtk/commit/1481bc590924031456a6022510275c29c09e330e))
* **go:** preserve failing test location context ([374fe64](https://github.com/rtk-ai/rtk/commit/374fe64cfbedcd676733973e81a63a6dfecbb1b7))
* **go:** restore build error coverage ([1177c9c](https://github.com/rtk-ai/rtk/commit/1177c9c873ac63b6c0bcc9e1b664a705baa0ad7a))
* **grep:** close subprocess stdin to prevent memory leak ([#897](https://github.com/rtk-ai/rtk/issues/897)) ([7217562](https://github.com/rtk-ai/rtk/commit/72175623551f40b581b4a7f6ed966c1e4a9c7358))
* **grep:** close subprocess stdin to prevent memory leak ([#897](https://github.com/rtk-ai/rtk/issues/897)) ([09979cf](https://github.com/rtk-ai/rtk/commit/09979cf29701a1b775bcac761d24ec0e055d1bec))
* **hook_check:** detect missing integrations ([9cf9ccc](https://github.com/rtk-ai/rtk/commit/9cf9ccc1ac39f8bba37e932c7d318a3aa7a34ae9))
* **init:** remove opt-out instruction from telemetry message ([7571c8e](https://github.com/rtk-ai/rtk/commit/7571c8e101c41ee64c51e2bd64697f85f9142423))
* **init:** remove telemetry info lines from init output ([7dbef2c](https://github.com/rtk-ai/rtk/commit/7dbef2ce00824d26f2057e4c3c76e429e2e23088))
* **main:** kill zombie processes + path for rtk md ([d16fc6d](https://github.com/rtk-ai/rtk/commit/d16fc6dacbfec912c21522939b15b7bbd9719487))
* **main:** kill zombie processes + path for rtk md + missing intergrations ([a919335](https://github.com/rtk-ai/rtk/commit/a919335519ed4a5259a212e56407cb312aa99bac))
* **merge:** changelog conflicts ([d92c5d2](https://github.com/rtk-ai/rtk/commit/d92c5d264a49483c8d6079e04d946a79bc990a74))
* **proxy:** kill child process on SIGINT/SIGTERM to prevent orphans ([d813919](https://github.com/rtk-ai/rtk/commit/d813919a24546e044e7844fc7ed05fef4ec24033))
* **proxy:** kill child process on SIGINT/SIGTERM to prevent orphans ([3318510](https://github.com/rtk-ai/rtk/commit/33185101fc122d0c11a25a4e02ac9f3a7dc7e3bb))
* **review:** address ChildGuard disarm, stdin dedup, hook masking ([d85fe33](https://github.com/rtk-ai/rtk/commit/d85fe3384b87c16fafd25ec7bcadbff6e69f3f1f))
* **security:** default to ask when no permission rule matches ([#886](https://github.com/rtk-ai/rtk/issues/886)) ([158c745](https://github.com/rtk-ai/rtk/commit/158c74527f6591d372e40a78cd604d73a20649a9))
* **security:** default to ask when no permission rule matches ([#886](https://github.com/rtk-ai/rtk/issues/886)) ([41a6c6b](https://github.com/rtk-ai/rtk/commit/41a6c6bf6da78a4754794fdc6a1469df2e327920))
* **tracking:** use std::env::temp_dir() for compatibility (instead of unix tmp) ([e918661](https://github.com/rtk-ai/rtk/commit/e918661440d7b50321f0535032f52c5e87aaf3cb))

## [Unreleased]

### Bug Fixes

* **git:** remove `-u` short alias from `--ultra-compact` to fix `git push -u` upstream tracking ([#1086](https://github.com/rtk-ai/rtk/issues/1086))

## [0.35.0](https://github.com/rtk-ai/rtk/compare/v0.34.3...v0.35.0) (2026-04-06)


### Features

* **aws:** expand CLI filters from 8 to 25 subcommands ([402c48e](https://github.com/rtk-ai/rtk/commit/402c48e66988e638a5b4f4dd193238fc1d0fe18f))


### Bug Fixes

* **cmd:** read/cat multiple file and consistent behavior ([3f58018](https://github.com/rtk-ai/rtk/commit/3f58018f4af1d7206457929cf80bb4534203c3ee))
* **docs:** clean some docs + disclaimer ([deda44f](https://github.com/rtk-ai/rtk/commit/deda44f73607981f3d27ecc6341ce927aab34d37))
* **gh:** pass through gh pr merge instead of canned response ([#938](https://github.com/rtk-ai/rtk/issues/938)) ([8465ca9](https://github.com/rtk-ai/rtk/commit/8465ca953fa9d70dcc971a941c19465d456eb7d4))
* **gh:** pass through gh pr merge instead of canned response ([#938](https://github.com/rtk-ai/rtk/issues/938)) ([e1f2845](https://github.com/rtk-ai/rtk/commit/e1f2845df06a8d8b8325945dc4940ec5f530e4cc))
* **git:** inherit stdin for commit and push to preserve SSH signing ([#733](https://github.com/rtk-ai/rtk/issues/733)) ([eefeae4](https://github.com/rtk-ai/rtk/commit/eefeae45656ff2607c3f519c8eae235e3f0fe411))
* **git:** inherit stdin for commit and push to preserve SSH signing ([#733](https://github.com/rtk-ai/rtk/issues/733)) ([6cee6c6](https://github.com/rtk-ai/rtk/commit/6cee6c60b80f914ed9505e3925d85cadec43ab97))
* **git:** preserve full diff hunk headers ([62f4452](https://github.com/rtk-ai/rtk/commit/62f445227679f3df293fe35e9b18cc5ab39d7963))
* **git:** preserve full diff hunk headers ([09b3ff9](https://github.com/rtk-ai/rtk/commit/09b3ff9424e055f5fe25e535e5b60e077f8344f9))
* **go:** avoid false build errors from download logs ([9c1cf2f](https://github.com/rtk-ai/rtk/commit/9c1cf2f403534fa7874638b1b983c2d7f918a185))
* **go:** avoid false build errors from download logs ([d44fd3e](https://github.com/rtk-ai/rtk/commit/d44fd3e034208e3bcd59c2c46f7720eec4f10c98))
* **go:** cover more build failure shapes ([2425ad6](https://github.com/rtk-ai/rtk/commit/2425ad68e5386d19e5ec9ff1ca151a6d2c9a56d3))
* **go:** preserve failing test location context ([1481bc5](https://github.com/rtk-ai/rtk/commit/1481bc590924031456a6022510275c29c09e330e))
* **go:** preserve failing test location context ([374fe64](https://github.com/rtk-ai/rtk/commit/374fe64cfbedcd676733973e81a63a6dfecbb1b7))
* **go:** restore build error coverage ([1177c9c](https://github.com/rtk-ai/rtk/commit/1177c9c873ac63b6c0bcc9e1b664a705baa0ad7a))
* **grep:** close subprocess stdin to prevent memory leak ([#897](https://github.com/rtk-ai/rtk/issues/897)) ([7217562](https://github.com/rtk-ai/rtk/commit/72175623551f40b581b4a7f6ed966c1e4a9c7358))
* **grep:** close subprocess stdin to prevent memory leak ([#897](https://github.com/rtk-ai/rtk/issues/897)) ([09979cf](https://github.com/rtk-ai/rtk/commit/09979cf29701a1b775bcac761d24ec0e055d1bec))
* **hook_check:** detect missing integrations ([9cf9ccc](https://github.com/rtk-ai/rtk/commit/9cf9ccc1ac39f8bba37e932c7d318a3aa7a34ae9))
* **init:** remove opt-out instruction from telemetry message ([7571c8e](https://github.com/rtk-ai/rtk/commit/7571c8e101c41ee64c51e2bd64697f85f9142423))
* **init:** remove telemetry info lines from init output ([7dbef2c](https://github.com/rtk-ai/rtk/commit/7dbef2ce00824d26f2057e4c3c76e429e2e23088))
* **main:** kill zombie processes + path for rtk md ([d16fc6d](https://github.com/rtk-ai/rtk/commit/d16fc6dacbfec912c21522939b15b7bbd9719487))
* **main:** kill zombie processes + path for rtk md + missing intergrations ([a919335](https://github.com/rtk-ai/rtk/commit/a919335519ed4a5259a212e56407cb312aa99bac))
* **merge:** changelog conflicts ([d92c5d2](https://github.com/rtk-ai/rtk/commit/d92c5d264a49483c8d6079e04d946a79bc990a74))
* **proxy:** kill child process on SIGINT/SIGTERM to prevent orphans ([d813919](https://github.com/rtk-ai/rtk/commit/d813919a24546e044e7844fc7ed05fef4ec24033))
* **proxy:** kill child process on SIGINT/SIGTERM to prevent orphans ([3318510](https://github.com/rtk-ai/rtk/commit/33185101fc122d0c11a25a4e02ac9f3a7dc7e3bb))
* **review:** address ChildGuard disarm, stdin dedup, hook masking ([d85fe33](https://github.com/rtk-ai/rtk/commit/d85fe3384b87c16fafd25ec7bcadbff6e69f3f1f))
* **security:** default to ask when no permission rule matches ([#886](https://github.com/rtk-ai/rtk/issues/886)) ([158c745](https://github.com/rtk-ai/rtk/commit/158c74527f6591d372e40a78cd604d73a20649a9))
* **security:** default to ask when no permission rule matches ([#886](https://github.com/rtk-ai/rtk/issues/886)) ([41a6c6b](https://github.com/rtk-ai/rtk/commit/41a6c6bf6da78a4754794fdc6a1469df2e327920))
* **tracking:** use std::env::temp_dir() for compatibility (instead of unix tmp) ([e918661](https://github.com/rtk-ai/rtk/commit/e918661440d7b50321f0535032f52c5e87aaf3cb))

## [Unreleased]

### Features

* **aws:** expand CLI filters from 8 to 25 subcommands — CloudWatch Logs, CloudFormation events, Lambda, IAM, DynamoDB (with type unwrapping), ECS tasks, EC2 security groups, S3API objects, S3 sync/cp, EKS, SQS, Secrets Manager ([#885](https://github.com/rtk-ai/rtk/pull/885))
* **aws:** add shared runner `run_aws_filtered()` eliminating per-handler boilerplate
* **tee:** add `force_tee_hint()` — truncated output saves full data to file with recovery hint

## [0.34.3](https://github.com/rtk-ai/rtk/compare/v0.34.2...v0.34.3) (2026-04-02)


### Bug Fixes

* **automod:** add auto discovery for cmds ([234909d](https://github.com/rtk-ai/rtk/commit/234909d2c754ade2fdc939b0a1435a8e34ffc305))
* **ci:** fix validate-docs.sh broken module count check ([bbe3da6](https://github.com/rtk-ai/rtk/commit/bbe3da642b5fc4b065b13a65647ea0ebf5264e65))
* **cleaning:** constant extract ([aabc016](https://github.com/rtk-ai/rtk/commit/aabc0167bc013fd2d0c61a687580f6e69305500a))
* **cmds:** migrate remaining exit_code to exit_code_from_output ([ba9fa34](https://github.com/rtk-ai/rtk/commit/ba9fa345f3d1d14bd0af236ec9aa8a9a0e5581d6))
* **cmds:** more covering for run_filtered ([e48485a](https://github.com/rtk-ai/rtk/commit/e48485adc6a33d12b70664598020595cf7dfcd7e))
* **docs:** add documentation ([2f7278a](https://github.com/rtk-ai/rtk/commit/2f7278ac5992bf2e84b763fb05642d89900ba495))
* **docs:** add maintainers docs ([14265b4](https://github.com/rtk-ai/rtk/commit/14265b48c3a15e459a31da11250a51ab5830a508))
* **refacto-p1:** unified cmds execution flow  (+ rm dead code) ([75bd607](https://github.com/rtk-ai/rtk/commit/75bd607d55235f313855f5fe8c9eceafd73700a7))
* **refacto-p2:** more standardize ([47a76ea](https://github.com/rtk-ai/rtk/commit/47a76ea35ed2fe02a3600792163f727fa3a94ff2))
* **refacto-p2:** more standardize ([92c671a](https://github.com/rtk-ai/rtk/commit/92c671a175a5e2bf09720fd1a8591140bcb473a0))
* **refacto:** wrappers for standardization, exit codes lexer tokenizer, constants, code clean ([bff0258](https://github.com/rtk-ai/rtk/commit/bff02584243f1b73418418b0c05365acf56fbb36))
* **registry:** quoted env prefix + inline regex cleanup + routing docs ([f3217a4](https://github.com/rtk-ai/rtk/commit/f3217a467b543a3181605b257162f2b3ab5d5df0))
* **review:** address PR [#910](https://github.com/rtk-ai/rtk/issues/910) review feedback ([0a8b8fd](https://github.com/rtk-ai/rtk/commit/0a8b8fd0693fa504f376146cbbcafe9ddf4632c8))
* **review:** PR [#934](https://github.com/rtk-ai/rtk/issues/934) ([5bd35a3](https://github.com/rtk-ai/rtk/commit/5bd35a33ad6abe5278749726bed19912664531c2))
* **review:** PR [#934](https://github.com/rtk-ai/rtk/issues/934) ([bae7930](https://github.com/rtk-ai/rtk/commit/bae79301194bbb48d1cbb39554096c3225f7cb73))
* **rules:** add wc RtkRule with pattern field for develop compat ([d75e864](https://github.com/rtk-ai/rtk/commit/d75e864f20451a5e17918c75f2ea32672f65e1f4))
* **standardize:** git+kube sub wrappers run_filtered ([7fd221f](https://github.com/rtk-ai/rtk/commit/7fd221f44660bcf411aa333d2c35a49ff89e7961))
* **standardize:** merge pattern into rues ([08aabb9](https://github.com/rtk-ai/rtk/commit/08aabb95c3ae6e0b734f696264e1e1a8c0f0b22e))

## [0.34.2](https://github.com/rtk-ai/rtk/compare/v0.34.1...v0.34.2) (2026-03-30)


### Bug Fixes

* **emots:** replace 📊 with "Summary:" ([495a152](https://github.com/rtk-ai/rtk/commit/495a152059feabc7b516b96e804757608b87a10a))
* **refacto-codebase:** technical docs & sub folders ([927daef](https://github.com/rtk-ai/rtk/commit/927daef49b8f771d195201d196378e27e0ee8a2b))

## [0.34.1](https://github.com/rtk-ai/rtk/compare/v0.34.0...v0.34.1) (2026-03-28)


### Bug Fixes

* **security:** missing toml pkg ([51f9c88](https://github.com/rtk-ai/rtk/commit/51f9c888b81169309df92f7fa3a6f705d44adcab))
* **security:** salt device hash for telemetry ([32fdbbb](https://github.com/rtk-ai/rtk/commit/32fdbbbb6923c70d343fab14b4b0ce70424e610f))
* **security:** set 0600 permissions on salt file ([5eae11d](https://github.com/rtk-ai/rtk/commit/5eae11d16410dc4ff26e97672e5367b14efaab76))
* **telemetry:** cache salt in-process ([22dc059](https://github.com/rtk-ai/rtk/commit/22dc059310b0408adedc2d1228de339e16ea6c0a))
* **telemetry:** docs + real info from "rtk init -g" ([33195cc](https://github.com/rtk-ai/rtk/commit/33195cc686318ddcca54edfdd1215bd9fd28f891))
* **telemetry:** hash + salt ([92996b1](https://github.com/rtk-ai/rtk/commit/92996b127257eae16d3e17179592b2899f19254f))

## [0.34.0](https://github.com/rtk-ai/rtk/compare/v0.33.1...v0.34.0) (2026-03-26)


### Features

* **init:** add --copilot flag for GitHub Copilot integration ([9e19aac](https://github.com/rtk-ai/rtk/commit/9e19aac75e790ecbfd1dc5b2d01786f6b9edf506)), closes [#823](https://github.com/rtk-ai/rtk/issues/823)


### Bug Fixes

* **diff:** correct truncation overflow count in condense_unified_diff ([5399f83](https://github.com/rtk-ai/rtk/commit/5399f836a5c642121f0f6e7812ff4131d84d0509))
* **diff:** never truncate diff content — show all changes in full ([80fc29a](https://github.com/rtk-ai/rtk/commit/80fc29a839f51ef605474037e1a8fd86b4aac05a)), closes [#827](https://github.com/rtk-ai/rtk/issues/827)
* **git:** replace vague truncation markers with exact counts ([185fb97](https://github.com/rtk-ai/rtk/commit/185fb97061517922ea5844d8c6008f2eb86fd55d))
* **merge:** resolve conflict with develop in diff_cmd.rs ([6a5ae14](https://github.com/rtk-ai/rtk/commit/6a5ae1484b32c38bd99baca925175ae610e3d1e3))
* **read:** default to no filtering — show full file content ([5e0f3ba](https://github.com/rtk-ai/rtk/commit/5e0f3ba774eab52f8ca2ac603e2ae4eae79b2edc)), closes [#822](https://github.com/rtk-ai/rtk/issues/822)
* **read:** detect binary files and prevent empty output on filter failure ([8886c14](https://github.com/rtk-ai/rtk/commit/8886c14c9cf97fb4413efec3be8e50fdb84824e9)), closes [#822](https://github.com/rtk-ai/rtk/issues/822)
* rewrite swift test commands ([599ad25](https://github.com/rtk-ai/rtk/commit/599ad25deb0f8dc9ecab37f4bbe26324dac07b2e))
* truncation accuracy + Copilot init + binary file detection ([966bcbe](https://github.com/rtk-ai/rtk/commit/966bcbe638be18bbaba4298df985804643f82c85))
* **truncation:** accurate overflow counts and omission indicators ([58a9633](https://github.com/rtk-ai/rtk/commit/58a963347467613d48db05ad56bc8f1f3a06b65d))

## [Unreleased]

### Bug Fixes

* **wc:** `wc` filter was never invoked by the hook — removed `"wc "` from `IGNORED_PREFIXES` and added registry entry so `wc` commands are rewritten to `rtk wc`
* **diff:** correct truncation overflow count in condense_unified_diff ([#833](https://github.com/rtk-ai/rtk/pull/833)) ([5399f83](https://github.com/rtk-ai/rtk/commit/5399f83))
* **git:** replace vague truncation markers with exact counts in log and grep output ([#833](https://github.com/rtk-ai/rtk/pull/833)) ([185fb97](https://github.com/rtk-ai/rtk/commit/185fb97))

## [0.33.1](https://github.com/rtk-ai/rtk/compare/v0.33.0...v0.33.1) (2026-03-25)


### Bug Fixes

* **cicd:** dev- prefix for pre-release tags ([522bd64](https://github.com/rtk-ai/rtk/commit/522bd648c8cae41f6cadedcd40a96d879c6ecf0a))
* **cicd:** use dev- prefix for pre-release tags ([9c21275](https://github.com/rtk-ai/rtk/commit/9c212752fc0401820f8665198f00882684496175))
* **cicd:** use dev- prefix for pre-release tags to avoid polluting release-please ([32c67e0](https://github.com/rtk-ai/rtk/commit/32c67e01326374f0365602f61542a3639a8f121b))
* hook security + stderr redirects + version bump ([#807](https://github.com/rtk-ai/rtk/issues/807)) ([0649e97](https://github.com/rtk-ai/rtk/commit/0649e974fb8f27778ef0d22aa97905d9ebc8f03c))
* **hook:** respect Claude Code deny/ask permission rules on rewrite ([a051a6f](https://github.com/rtk-ai/rtk/commit/a051a6f5e56c7ee59375a365580bced634e29c02))
* strip trailing stderr redirects before rewrite matching ([#530](https://github.com/rtk-ai/rtk/issues/530)) ([edd9c02](https://github.com/rtk-ai/rtk/commit/edd9c02e892b297a7e349031b61ef971c982b53d))
* strip trailing stderr redirects before rewrite matching ([#530](https://github.com/rtk-ai/rtk/issues/530)) ([36a6f48](https://github.com/rtk-ai/rtk/commit/36a6f482296d6fc85f8116040a16de2e128733f8))

## [0.33.0-rc.54](https://github.com/rtk-ai/rtk/compare/v0.32.0-rc.54...v0.33.0-rc.54) (2026-03-24)


### Features

* **ruby:** add Ruby on Rails support (rspec, rubocop, rake, bundle) ([#724](https://github.com/rtk-ai/rtk/issues/724)) ([15bc0f8](https://github.com/rtk-ai/rtk/commit/15bc0f8d6e135371688d5fd42decc6d8a99454f0))


### Bug Fixes

* add telemetry documentation and init notice ([#640](https://github.com/rtk-ai/rtk/issues/640)) ([#788](https://github.com/rtk-ai/rtk/issues/788)) ([0eecee5](https://github.com/rtk-ai/rtk/commit/0eecee5bf35ffd8b13f36a59ec39bd52626948d3))
* **cargo:** preserve test compile diagnostics ([97b6878](https://github.com/rtk-ai/rtk/commit/97b68783f50d209c2c599ae42cc638520749e668))
* **cicd:** explicit fetch tag ([3b94b60](https://github.com/rtk-ai/rtk/commit/3b94b602ed24b9ecec597ce001e59f325caaadd4))
* **cicd:** gete release like tag for pre-release ([53bc81e](https://github.com/rtk-ai/rtk/commit/53bc81e9e6d3d0876fb1a23dbf6f08bc074b68be))
* **cicd:** issue 668 - pre release tag ([200af43](https://github.com/rtk-ai/rtk/commit/200af436d48dd2539cb00652b082f25c57873c9c))
* **cicd:** missing doc ([8657494](https://github.com/rtk-ai/rtk/commit/865749438e67f6da7f719d054bf377d857925ad3))
* **cicd:** pre-release correct tag ([1536667](https://github.com/rtk-ai/rtk/commit/15366678adeece701f38e91204128b070c0e3fc4))
* **dotnet:** TRX injection for Microsoft.Testing.Platform projects ([8eefef1](https://github.com/rtk-ai/rtk/commit/8eefef1b496035ce898effc5446e6851084d6fa4))
* **formatter:** show full error message for test failures ([#690](https://github.com/rtk-ai/rtk/issues/690)) ([dc6b026](https://github.com/rtk-ai/rtk/commit/dc6b0260ab4c1bdbccb4b775d879eb473b212c21))
* **formatter:** show full error message for test failures ([#690](https://github.com/rtk-ai/rtk/issues/690)) ([f7b09fc](https://github.com/rtk-ai/rtk/commit/f7b09fc86a693acf2b52954215ff0c4e6c5d03f9))
* **gh:** passthrough --comments flag in issue/pr view ([75cd223](https://github.com/rtk-ai/rtk/commit/75cd2232e274f898d8a335ba866fc507ce64b949))
* **gh:** passthrough --comments flag in issue/pr view ([fdeb09f](https://github.com/rtk-ai/rtk/commit/fdeb09fb93564e795711e9a531d2e2e20187c3a7)), closes [#720](https://github.com/rtk-ai/rtk/issues/720)
* **gh:** skip compact_diff for --name-only/--stat flags in pr diff ([2ef0690](https://github.com/rtk-ai/rtk/commit/2ef0690767eb733c705e4de56d02c64696a4acc6)), closes [#730](https://github.com/rtk-ai/rtk/issues/730)
* **gh:** skip compact_diff for --name-only/--stat in pr diff ([c576249](https://github.com/rtk-ai/rtk/commit/c57624931a96181f869645817fdd96bc056da044))
* **golangci-lint:** add v2 compatibility with runtime version detection ([95a4961](https://github.com/rtk-ai/rtk/commit/95a4961e4aa3ba5307b3dfad246c6168c4caeab8))
* **golangci:** use resolved_command for version detection, move test fixture to file ([6aa5e90](https://github.com/rtk-ai/rtk/commit/6aa5e90dc466f87c88a2401b4eb2aa0f323379f4))
* increase signal in git diff, git log, and json filters ([#621](https://github.com/rtk-ai/rtk/issues/621)) ([#708](https://github.com/rtk-ai/rtk/issues/708)) ([4edc3fc](https://github.com/rtk-ai/rtk/commit/4edc3fc0838e25ee6d1754c7e987b5507742f600))
* **playwright:** add tee_and_hint pass-through on failure ([#690](https://github.com/rtk-ai/rtk/issues/690)) ([b4ccf04](https://github.com/rtk-ai/rtk/commit/b4ccf046f59ce6ed1396e4d8c46f8a35152d6d09))
* preserve cargo test compile diagnostics ([15d5beb](https://github.com/rtk-ai/rtk/commit/15d5beb9f70caf1f84e9b506faaf840c70c1cf4e))
* **ruby:** use rails test for positional file args in rtk rake ([ec92c43](https://github.com/rtk-ai/rtk/commit/ec92c43f231eb2321a4b423b0eb8487f98161aac))
* **ruby:** use rails test for positional file args in rtk rake ([138e914](https://github.com/rtk-ai/rtk/commit/138e91411b4802e445a97429056cca73282d09e1))
* update Discord invite link ([#711](https://github.com/rtk-ai/rtk/issues/711)) ([#786](https://github.com/rtk-ai/rtk/issues/786)) ([af56573](https://github.com/rtk-ai/rtk/commit/af56573ae2b234123e4685fd945980e644f40fa3))

## [Unreleased]

### Bug Fixes

* **hook:** respect Claude Code deny/ask permission rules on rewrite — hook now checks settings.json before rewriting commands, preventing bypass of user-configured deny/ask permissions
* **git:** replace symbol prefixes (`* branch`, `+ Staged:`, `~ Modified:`, `? Untracked:`) with plain lowercase labels (`branch:`, `staged:`, `modified:`, `untracked:`) in git status output
* **ruby:** use `rails test` instead of `rake test` when positional file args are passed — `rake test` ignores positional files and only supports `TEST=path`

### Features

* **ruby:** add RSpec test runner filter with JSON parsing and text fallback (60%+ reduction)
* **ruby:** add RuboCop linter filter with JSON parsing, grouped by cop/severity (60%+ reduction)
* **ruby:** add Minitest filter for `rake test` / `rails test` with state machine parser (85-90% reduction)
* **ruby:** add TOML filter for `bundle install/update` — strip `Using` lines (90%+ reduction)
* **ruby:** add `ruby_exec()` shared utility for auto-detecting `bundle exec` when Gemfile exists
* **ruby:** add discover/rewrite rules for rake, rails, rspec, rubocop, and bundle commands

### Bug Fixes

* **cargo:** preserve compile diagnostics when `cargo test` fails before any test suites run
## [0.31.0](https://github.com/rtk-ai/rtk/compare/v0.30.1...v0.31.0) (2026-03-19)


### Features

* 9-tool AI agent support + emoji removal ([#704](https://github.com/rtk-ai/rtk/issues/704)) ([737dada](https://github.com/rtk-ai/rtk/commit/737dada4a56c0d7a482cc438e7280340d634f75d))

## [0.30.1](https://github.com/rtk-ai/rtk/compare/v0.30.0...v0.30.1) (2026-03-18)


### Bug Fixes

* remove all decorative emojis from CLI output ([#687](https://github.com/rtk-ai/rtk/issues/687)) ([#686](https://github.com/rtk-ai/rtk/issues/686)) ([4792008](https://github.com/rtk-ai/rtk/commit/4792008fc15553cbb9aeaa602f773a5f8f7f7afe))

## [0.30.0](https://github.com/rtk-ai/rtk/compare/v0.29.0...v0.30.0) (2026-03-16)


### Features

* add rtk session command for adoption overview ([be67d66](https://github.com/rtk-ai/rtk/commit/be67d660100c06a0751c08d943dc884ad5bff6a3))
* add rtk session command for adoption overview ([12d44c4](https://github.com/rtk-ai/rtk/commit/12d44c4068d7d4f65d5bd7551af29ab5a2352ed1)), closes [#487](https://github.com/rtk-ai/rtk/issues/487)
* add worktree slash commands for isolated development ([#364](https://github.com/rtk-ai/rtk/issues/364)) ([ab83e79](https://github.com/rtk-ai/rtk/commit/ab83e7933ebc26ca76f843d33285729875efb913))
* Claude Code tooling — 2 agents, 7 commands, 2 rules, 4 skills ([#491](https://github.com/rtk-ai/rtk/issues/491)) ([7b7a5ae](https://github.com/rtk-ai/rtk/commit/7b7a5ae4b6d23fbb882ed7d5e815e2ed0672c46c))


### Bug Fixes

* 6 critical bugs — exit codes, unwrap, lazy regex ([#626](https://github.com/rtk-ai/rtk/issues/626)) ([3005ebd](https://github.com/rtk-ai/rtk/commit/3005ebd0ad07912ae919687f6d3d49482aabaeac))
* align 7 TOML filter tests with on_empty behavior ([04ed6d8](https://github.com/rtk-ai/rtk/commit/04ed6d8c314dcbf86b147903b5a7f1cd956dc980))
* align 7 TOML filter tests with on_empty behavior ([9a499b9](https://github.com/rtk-ai/rtk/commit/9a499b9714e97a553d5603680ab1f843034acf28))
* **cicd-docs:** add agent reviewer + some contribute guidelines ([de710f4](https://github.com/rtk-ai/rtk/commit/de710f4ea30c333130c46f8a2e2c5b6b9edd4889))
* **cicd-docs:** some logs to understand what is happening when check docs ([191ea9a](https://github.com/rtk-ai/rtk/commit/191ea9af9f99ee78d74385fe1952ce83045e4afe))
* **cicd:** Clean cicd, rework depends and add pre-release ([d24a765](https://github.com/rtk-ai/rtk/commit/d24a7650e26aca89224a3ec5d263f1ce7c7121d6))
* **cicd:** Clean cicd, rework depends and add pre-release ([6303e95](https://github.com/rtk-ai/rtk/commit/6303e9530a379a8e3939e6c122ab4cf07cb16751))
* **cicd:** clippy - do not treat warn as error ([5da5db2](https://github.com/rtk-ai/rtk/commit/5da5db222d9927394995ccaeb3afc103e80c22bd))
* failing context for doc analyze -&gt; cat from files ([c6b7db2](https://github.com/rtk-ai/rtk/commit/c6b7db2e5a6cd9a05262e934b4fc7a44c699c3b0))
* git log --oneline regression drops commits ([#619](https://github.com/rtk-ai/rtk/issues/619)) ([8e85d67](https://github.com/rtk-ai/rtk/commit/8e85d676d78b12d2c421bb892f93971fc222fb39))
* improve adoption metric by detecting hook-rewritten commands ([eb8a2c4](https://github.com/rtk-ai/rtk/commit/eb8a2c4a71072870fca4b64e90189a4453acff84))
* normalize binlogs CRLF ([5344af9](https://github.com/rtk-ai/rtk/commit/5344af9a51f06b5dc42692e42c948ff11a3173c6))
* preserve commit body in git log output ([e189bbb](https://github.com/rtk-ai/rtk/commit/e189bbbe749120eda4d98a2130937269d8c0e92a))
* preserve first line of commit body in git log output ([c3416eb](https://github.com/rtk-ai/rtk/commit/c3416eb45f2f97297ec149d296a6a500697d302b))
* remove version check from validate-docs CI ([#476](https://github.com/rtk-ai/rtk/issues/476)) ([#543](https://github.com/rtk-ai/rtk/issues/543)) ([6e61c24](https://github.com/rtk-ai/rtk/commit/6e61c2447cc03af94220ce6ce83686f155e18086))
* split chained commands in adoption metric ([127f85c](https://github.com/rtk-ai/rtk/commit/127f85c02efd52a64e461005fa142d05f81615f8))
* support git -C &lt;path&gt; in rewrite registry ([c916bab](https://github.com/rtk-ai/rtk/commit/c916bab33ae9760b234fd720c944a849141f0d2e)), closes [#555](https://github.com/rtk-ai/rtk/issues/555)
* test-all.sh aborts when gt not installed ([#500](https://github.com/rtk-ai/rtk/issues/500)) ([#544](https://github.com/rtk-ai/rtk/issues/544)) ([26f5473](https://github.com/rtk-ai/rtk/commit/26f547371798ad32aed3569965303bc4857789ed))
* trust boundary followup — TOML key typo + missing meta commands ([#625](https://github.com/rtk-ai/rtk/issues/625)) ([8d8e188](https://github.com/rtk-ai/rtk/commit/8d8e188705e5784829693a83b2076d6118154764))
* windows path fix for git tests ([0a904e2](https://github.com/rtk-ai/rtk/commit/0a904e264d58f8f4b5f10e37ec3b11f717458fe0))

## [0.29.0](https://github.com/rtk-ai/rtk/compare/v0.28.2...v0.29.0) (2026-03-12)


### Features

* rewrite engine, OpenCode support, hook system improvements ([#539](https://github.com/rtk-ai/rtk/issues/539)) ([c1de10d](https://github.com/rtk-ai/rtk/commit/c1de10d94c0a35f825b71713e2db4624310c03d1))

## [0.28.2](https://github.com/rtk-ai/rtk/compare/v0.28.1...v0.28.2) (2026-03-10)


### Bug Fixes

* add tokens_saved to telemetry payload ([#471](https://github.com/rtk-ai/rtk/issues/471)) ([#472](https://github.com/rtk-ai/rtk/issues/472)) ([f8b7d52](https://github.com/rtk-ai/rtk/commit/f8b7d52d2d25d09a44f391576bad6a7b271f1f8c))

## [0.28.1](https://github.com/rtk-ai/rtk/compare/v0.28.0...v0.28.1) (2026-03-10)


### Bug Fixes

* 4 critical bugs + telemetry enrichment ([#462](https://github.com/rtk-ai/rtk/issues/462)) ([7d76af8](https://github.com/rtk-ai/rtk/commit/7d76af84b95e0f040e8b91a154edb89f80e5c380))
* restore lost telemetry install_method enrichment ([#469](https://github.com/rtk-ai/rtk/issues/469)) ([0c5cde9](https://github.com/rtk-ai/rtk/commit/0c5cde9ec234a2b7b0376adbcb78f2be48a98e86))

## [0.28.0](https://github.com/rtk-ai/rtk/compare/v0.27.2...v0.28.0) (2026-03-10)


### Features

* **gt:** add Graphite CLI support ([#290](https://github.com/rtk-ai/rtk/issues/290)) ([7fbc4ef](https://github.com/rtk-ai/rtk/commit/7fbc4ef4b553d5e61feeb6e73d8f6a96b6df3dd9))
* TOML Part 1 — filter DSL engine + 14 built-in filters ([#349](https://github.com/rtk-ai/rtk/issues/349)) ([adda253](https://github.com/rtk-ai/rtk/commit/adda2537be1fe69625ac280f15e8c8067d08c711))
* TOML Part 2 — user-global config, shadow warning, rtk init templates, 4 new built-in filters ([#351](https://github.com/rtk-ai/rtk/issues/351)) ([926e6a0](https://github.com/rtk-ai/rtk/commit/926e6a0dd4512c4cbb0f5ac133e60cb6134a3174))
* TOML Part 3 — 15 additional built-in filters (ping, rsync, dotnet, swift, shellcheck, hadolint, poetry, composer, brew, df, ps, systemctl, yamllint, markdownlint, uv) ([#386](https://github.com/rtk-ai/rtk/issues/386)) ([b71a8d2](https://github.com/rtk-ai/rtk/commit/b71a8d24e2dbd3ff9bb423c849638bfa23830c0b))

## [0.27.2](https://github.com/rtk-ai/rtk/compare/v0.27.1...v0.27.2) (2026-03-06)


### Bug Fixes

* gh pr edit/comment pass correct subcommand to gh ([#332](https://github.com/rtk-ai/rtk/issues/332)) ([799f085](https://github.com/rtk-ai/rtk/commit/799f0856e4547318230fe150a43f50ab82e1cf03))
* pass through -R/--repo flag in gh view commands ([#328](https://github.com/rtk-ai/rtk/issues/328)) ([0a1bcb0](https://github.com/rtk-ai/rtk/commit/0a1bcb05e5737311211369dcb92b3f756a6230c6)), closes [#223](https://github.com/rtk-ai/rtk/issues/223)
* reduce gh diff / git diff / gh api truncation ([#354](https://github.com/rtk-ai/rtk/issues/354)) ([#370](https://github.com/rtk-ai/rtk/issues/370)) ([e356c12](https://github.com/rtk-ai/rtk/commit/e356c1280da9896195d0dff91e152c5f20347a65))
* strip npx/bunx/pnpm prefixes in lint linter detection ([#186](https://github.com/rtk-ai/rtk/issues/186)) ([#366](https://github.com/rtk-ai/rtk/issues/366)) ([27b35d8](https://github.com/rtk-ai/rtk/commit/27b35d84a341622aa4bf686c2ce8867f8feeb742))

## [0.27.1](https://github.com/rtk-ai/rtk/compare/v0.27.0...v0.27.1) (2026-03-06)


### Bug Fixes

* only rewrite docker compose ps/logs/build, skip unsupported subcommands ([#336](https://github.com/rtk-ai/rtk/issues/336)) ([#363](https://github.com/rtk-ai/rtk/issues/363)) ([dbc9503](https://github.com/rtk-ai/rtk/commit/dbc950395e31b4b0bc48710dc52ad01d4d73f9ba))
* preserve -- separator for cargo commands and silence fallback ([#326](https://github.com/rtk-ai/rtk/issues/326)) ([45f9344](https://github.com/rtk-ai/rtk/commit/45f9344f033d27bc370ff54c4fc0c61e52446076)), closes [#286](https://github.com/rtk-ai/rtk/issues/286) [#287](https://github.com/rtk-ai/rtk/issues/287)
* prettier false positive when not installed ([#221](https://github.com/rtk-ai/rtk/issues/221)) ([#359](https://github.com/rtk-ai/rtk/issues/359)) ([85b0b3e](https://github.com/rtk-ai/rtk/commit/85b0b3eb0bad9cbacdc32d2e9ba525728acd7cbe))
* support git commit -am, --amend and other flags ([#327](https://github.com/rtk-ai/rtk/issues/327)) ([#360](https://github.com/rtk-ai/rtk/issues/360)) ([409aed6](https://github.com/rtk-ai/rtk/commit/409aed6dbcdd7cac2a48ec5655e6f1fd8d5248e3))

## [0.27.0](https://github.com/rtk-ai/rtk/compare/v0.26.0...v0.27.0) (2026-03-05)


### Features

* warn when installed hook is outdated ([#344](https://github.com/rtk-ai/rtk/issues/344)) ([#350](https://github.com/rtk-ai/rtk/issues/350)) ([3141fec](https://github.com/rtk-ai/rtk/commit/3141fecf958af5ae98c232543b913f3ca388254f))


### Bug Fixes

* bugs [#196](https://github.com/rtk-ai/rtk/issues/196) [#344](https://github.com/rtk-ai/rtk/issues/344) [#345](https://github.com/rtk-ai/rtk/issues/345) [#346](https://github.com/rtk-ai/rtk/issues/346) [#347](https://github.com/rtk-ai/rtk/issues/347) — gh --json, hook check, RTK_DISABLED, 2&gt;&1, json TOML ([8953af0](https://github.com/rtk-ai/rtk/commit/8953af0fc06759b37f16743ef383af0a52af2bed))
* RTK_DISABLED ignored, 2&gt;&1 broken, json TOML error ([#345](https://github.com/rtk-ai/rtk/issues/345), [#346](https://github.com/rtk-ai/rtk/issues/346), [#347](https://github.com/rtk-ai/rtk/issues/347)) ([6c13d23](https://github.com/rtk-ai/rtk/commit/6c13d234364d314f53b6698c282a621019635fd6))
* skip rewrite for gh --json/--jq/--template ([#196](https://github.com/rtk-ai/rtk/issues/196)) ([079ee9a](https://github.com/rtk-ai/rtk/commit/079ee9a4ea868ecf4e7beffcbc681ca1ba8b165c))

## [0.26.0](https://github.com/rtk-ai/rtk/compare/v0.25.0...v0.26.0) (2026-03-05)


### Features

* add Claude Code skills for PR and issue triage ([#343](https://github.com/rtk-ai/rtk/issues/343)) ([6ad6ffe](https://github.com/rtk-ai/rtk/commit/6ad6ffeccee9b622013f8e1357b6ca4c94aacb59))
* anonymous telemetry ping (1/day, opt-out) ([#334](https://github.com/rtk-ai/rtk/issues/334)) ([baff6a2](https://github.com/rtk-ai/rtk/commit/baff6a2334b155c0d68f38dba85bd8d6fe9e20af))


### Bug Fixes

* curl JSON size guard ([#297](https://github.com/rtk-ai/rtk/issues/297)) + exclude_commands config ([#243](https://github.com/rtk-ai/rtk/issues/243)) ([#342](https://github.com/rtk-ai/rtk/issues/342)) ([a8d6106](https://github.com/rtk-ai/rtk/commit/a8d6106f736e049013ecb77f0f413167266dd40e))

## [Unreleased]

### Features

* **toml-dsl:** declarative TOML filter engine — add command filters without writing Rust ([#299](https://github.com/rtk-ai/rtk/issues/299))
  * 8 primitives: `strip_ansi`, `replace`, `match_output`, `strip/keep_lines_matching`, `truncate_lines_at`, `head/tail_lines`, `max_lines`, `on_empty`
  * lookup chain: `.rtk/filters.toml` (project-local) → `~/.config/rtk/filters.toml` (user-global) → built-in filters
  * `RTK_NO_TOML=1` bypass, `RTK_TOML_DEBUG=1` debug mode
  * shadow warning when a TOML filter's match_command overlaps a Rust-handled command
  * `rtk init` generates commented filter templates at both project and global level
  * `rtk verify` command with `--require-all` for inline test validation
  * 18 built-in filters: `tofu-plan/init/validate/fmt` ([#240](https://github.com/rtk-ai/rtk/issues/240)), `du` ([#284](https://github.com/rtk-ai/rtk/issues/284)), `fail2ban-client` ([#281](https://github.com/rtk-ai/rtk/issues/281)), `iptables` ([#282](https://github.com/rtk-ai/rtk/issues/282)), `mix-format/compile` ([#310](https://github.com/rtk-ai/rtk/issues/310)), `shopify-theme` ([#280](https://github.com/rtk-ai/rtk/issues/280)), `pio-run` ([#231](https://github.com/rtk-ai/rtk/issues/231)), `mvn-build` ([#338](https://github.com/rtk-ai/rtk/issues/338)), `pre-commit`, `helm`, `gcloud`, `ansible-playbook`
* **hooks:** `exclude_commands` config — exclude specific commands from auto-rewrite ([#243](https://github.com/rtk-ai/rtk/issues/243))

### Bug Fixes

* **cargo clippy:** include actionable error details in compact output instead of summary-only counts ([#602](https://github.com/rtk-ai/rtk/issues/602))
* **curl:** skip JSON schema replacement when schema is larger than original payload ([#297](https://github.com/rtk-ai/rtk/issues/297))
* **init:** `rtk init -g --uninstall` now removes `<!-- rtk-instructions -->` block from CLAUDE.md ([#384](https://github.com/rtk-ai/rtk/issues/384))
* **toml-dsl:** fix regex overmatch on `tofu-plan/init/validate/fmt` and `mix-format/compile` — add `(\s|$)` word boundary to prevent matching subcommands (e.g. `tofu planet`, `mix formats`) ([#349](https://github.com/rtk-ai/rtk/issues/349))
* **toml-dsl:** remove 3 dead built-in filters (`docker-inspect`, `docker-compose-ps`, `pnpm-build`) — Clap routes these commands before `run_fallback`, so the TOML filters never fire ([#351](https://github.com/rtk-ai/rtk/issues/351))
* **toml-dsl:** `uv-sync` — remove `Resolved` short-circuit; it fires before the package list is printed, hiding installed packages ([#386](https://github.com/rtk-ai/rtk/issues/386))
* **toml-dsl:** `dotnet-build` — short-circuit only when both warning and error counts are zero; builds with warnings now pass through ([#386](https://github.com/rtk-ai/rtk/issues/386))
* **toml-dsl:** `poetry-install` — support Poetry 2.x bullet syntax (`•`) and `No changes.` up-to-date message ([#386](https://github.com/rtk-ai/rtk/issues/386))
* **toml-dsl:** `ping` — add Windows format support (`Pinging` header, `Reply from` per-packet lines) ([#386](https://github.com/rtk-ai/rtk/issues/386))

## [0.25.0](https://github.com/rtk-ai/rtk/compare/v0.24.0...v0.25.0) (2026-03-05)


### Features

* `rtk rewrite` — single source of truth for LLM hook rewrites ([#241](https://github.com/rtk-ai/rtk/issues/241)) ([f447a3d](https://github.com/rtk-ai/rtk/commit/f447a3d5b136dd5b1df3d5cc4969e29a68ba3f89))


### Bug Fixes

* **find:** accept native find flags (-name, -type, etc.) ([#211](https://github.com/rtk-ai/rtk/issues/211)) ([7ac5bc4](https://github.com/rtk-ai/rtk/commit/7ac5bc4bd3942841cc1abb53399025b4fcae10c9))

## [Unreleased]

### ⚠️ Migration Required

**Hook must be updated after upgrading** (`rtk init --global`).

The Claude Code hook is now a thin delegator: all rewrite logic lives in the
`rtk rewrite` command (single source of truth). The old hook embedded the full
if-else mapping inline — it still works after upgrading, but won't pick up new
commands automatically.

**Upgrade path:**
```bash
cargo install rtk          # upgrade binary
rtk init --global          # replace old hook with thin delegator
```

Running `rtk init` without `--global` updates the project-level hook only.
Users who skip this step keep the old hook working as before — no immediate
breakage, but future rule additions won't take effect until they migrate.

### Features

* **rewrite**: add `rtk rewrite` command — single source of truth for hook rewrites ([#241](https://github.com/rtk-ai/rtk/pull/241))
  - New `src/discover/registry.rs` handles all command → RTK mapping
  - Hook reduced to ~50 lines (thin delegator), no duplicate logic
  - New commands automatically available in hook without hook file changes
  - Supports compound commands (`&&`, `||`, `;`, `|`, `&`) and env prefixes
* **discover**: extract rules/patterns into `src/discover/rules.rs` — adding a command now means editing one file only
* **fix**: add `aws` and `psql` to rewrite registry (were missing despite modules existing since 0.24.0)

### Tests

* +48 regression tests covering all command categories: aws, psql, Python, Go, JS/TS,
  compound operators, sudo/env prefixes, registry invariants (607 total, was 559)
* +5 tests for uninstall `--claude-md` artifact cleanup (614 total)

## [0.24.0](https://github.com/rtk-ai/rtk/compare/v0.23.0...v0.24.0) (2026-03-04)


### Features

* add AWS CLI and psql modules with token-optimized output ([#216](https://github.com/rtk-ai/rtk/issues/216)) ([b934466](https://github.com/rtk-ai/rtk/commit/b934466364c131de2656eefabe933965f8424e18))
* passthrough fallback when Clap parse fails + review fixes ([#200](https://github.com/rtk-ai/rtk/issues/200)) ([772b501](https://github.com/rtk-ai/rtk/commit/772b5012ede833c3f156816f212d469560449a30))
* **security:** add SHA-256 hook integrity verification ([f2caca3](https://github.com/rtk-ai/rtk/commit/f2caca3abc330fb45a466af6a837ed79c3b00b40))


### Bug Fixes

* **git:** propagate exit codes in push/pull/fetch/stash/worktree ([#234](https://github.com/rtk-ai/rtk/issues/234)) ([5cfaecc](https://github.com/rtk-ai/rtk/commit/5cfaeccaba2fc6e1fe5284f57b7af7ec7c0a224d))
* **playwright:** fix JSON parser to match real Playwright output format ([#193](https://github.com/rtk-ai/rtk/issues/193)) ([4eb6cf4](https://github.com/rtk-ai/rtk/commit/4eb6cf4b1a2333cb710970e40a96f1004d4ab0fa))
* support additional git global options (--no-pager, --no-optional-locks, --bare, --literal-pathspecs) ([68ca712](https://github.com/rtk-ai/rtk/commit/68ca7126d45609a41dbff95e2770d58a11ebc0a3))
* support git global options (-C, -c, --git-dir, --work-tree, --no-pager, --no-optional-locks, --bare, --literal-pathspecs) ([a6ccefe](https://github.com/rtk-ai/rtk/commit/a6ccefe8e71372b61e6e556f0d36a944d1bcbd70))
* support git global options (-C, -c, --git-dir, --work-tree) ([982084e](https://github.com/rtk-ai/rtk/commit/982084ee34c17d2fe89ff9f4839374bf0caa2d19))
* update version refs to 0.23.0, module count to 51, fmt upstream files ([eed0188](https://github.com/rtk-ai/rtk/commit/eed018814b141ada8140f350adc26d9f104cf368))

## [0.23.0](https://github.com/rtk-ai/rtk/compare/v0.22.2...v0.23.0) (2026-02-28)


### Features

* add mypy command with grouped error output ([#109](https://github.com/rtk-ai/rtk/issues/109)) ([e8ef341](https://github.com/rtk-ai/rtk/commit/e8ef3418537247043808dc3c88bfd189b717a0a1))
* **gain:** add per-project token savings with -p flag ([#128](https://github.com/rtk-ai/rtk/issues/128)) ([2b550ee](https://github.com/rtk-ai/rtk/commit/2b550eebd6219a4844488d8fde1842ba3c6dec25))


### Bug Fixes

* eliminate duplicate output when grep-ing function names from git show ([#248](https://github.com/rtk-ai/rtk/issues/248)) ([a6f65f1](https://github.com/rtk-ai/rtk/commit/a6f65f11da71936d148a2562216ab45b4c4b04a0))
* filter docker compose hook rewrites to supported subcommands ([#245](https://github.com/rtk-ai/rtk/issues/245)) ([dbbf980](https://github.com/rtk-ai/rtk/commit/dbbf980f3ba9a51d0f7eb703e7b3c52fde2b784f)), closes [#244](https://github.com/rtk-ai/rtk/issues/244)
* **registry:** "fi" in IGNORED_PREFIXES shadows find commands ([#246](https://github.com/rtk-ai/rtk/issues/246)) ([48965c8](https://github.com/rtk-ai/rtk/commit/48965c85d2dd274bbdcf27b11850ccd38909e6f4))
* remove personal preferences from project CLAUDE.md ([3a8044e](https://github.com/rtk-ai/rtk/commit/3a8044ef6991b2208d904b7401975fcfcb165cdb))
* remove personal preferences from project CLAUDE.md ([d362ad0](https://github.com/rtk-ai/rtk/commit/d362ad0e4968cfc6aa93f9ef163512a692ca5d1b))
* remove remaining personal project reference from CLAUDE.md ([5b59700](https://github.com/rtk-ai/rtk/commit/5b597002dcd99029cb9c0da9b6d38b44021bdb3a))
* remove remaining personal project reference from CLAUDE.md ([dc09265](https://github.com/rtk-ai/rtk/commit/dc092655fb84a7c19a477e731eed87df5ad0b89f))
* surface build failures in go test summary ([#274](https://github.com/rtk-ai/rtk/issues/274)) ([b405e48](https://github.com/rtk-ai/rtk/commit/b405e48ca6c4be3ba702a5d9092fa4da4dff51dc))

## [0.22.2](https://github.com/rtk-ai/rtk/compare/v0.22.1...v0.22.2) (2026-02-20)


### Bug Fixes

* **grep:** accept -n flag for grep/rg compatibility ([7d561cc](https://github.com/rtk-ai/rtk/commit/7d561cca51e4e177d353e6514a618e5bb09eebc6))
* **playwright:** fix JSON parser and binary resolution ([#215](https://github.com/rtk-ai/rtk/issues/215)) ([461856c](https://github.com/rtk-ai/rtk/commit/461856c8fd78cce8e2d875ae878111d7cb3610cd))
* propagate rg exit code in rtk grep for CLI parity ([#227](https://github.com/rtk-ai/rtk/issues/227)) ([f1be885](https://github.com/rtk-ai/rtk/commit/f1be88565e602d3b6777f629d417e957a62daae2)), closes [#162](https://github.com/rtk-ai/rtk/issues/162)

## [0.22.1](https://github.com/rtk-ai/rtk/compare/v0.22.0...v0.22.1) (2026-02-19)


### Bug Fixes

* git branch creation silently swallowed by list mode ([#194](https://github.com/rtk-ai/rtk/issues/194)) ([88dc752](https://github.com/rtk-ai/rtk/commit/88dc752220dc79dfa09b871065b28ae6ef907231))
* **git:** support multiple -m flags in git commit ([292225f](https://github.com/rtk-ai/rtk/commit/292225f2dd09bfc5274cc8b4ed92d1a519929629))
* **git:** support multiple -m flags in git commit ([c18553a](https://github.com/rtk-ai/rtk/commit/c18553a55c1192610525a5341a183da46c59d50c))
* **grep:** translate BRE \| alternation and strip -r flag for rg ([#206](https://github.com/rtk-ai/rtk/issues/206)) ([70d1b04](https://github.com/rtk-ai/rtk/commit/70d1b04093a3dfcc99991502f1530cbb13bae872))
* propagate linter exit code in rtk lint ([#207](https://github.com/rtk-ai/rtk/issues/207)) ([8e826fc](https://github.com/rtk-ai/rtk/commit/8e826fc89fe7350df82ee2b1bae8104da609f2b2)), closes [#185](https://github.com/rtk-ai/rtk/issues/185)
* smart markdown body filter for gh issue/pr view ([#188](https://github.com/rtk-ai/rtk/issues/188)) ([#214](https://github.com/rtk-ai/rtk/issues/214)) ([4208015](https://github.com/rtk-ai/rtk/commit/4208015cce757654c150f3d71ddd004d22b4dd25))

## [0.22.0](https://github.com/rtk-ai/rtk/compare/v0.21.1...v0.22.0) (2026-02-18)


### Features

* add `rtk wc` command for compact word/line/byte counts ([#175](https://github.com/rtk-ai/rtk/issues/175)) ([393fa5b](https://github.com/rtk-ai/rtk/commit/393fa5ba2bda0eb1f8655a34084ea4c1e08070ae))

## [0.21.1](https://github.com/rtk-ai/rtk/compare/v0.21.0...v0.21.1) (2026-02-17)


### Bug Fixes

* gh run view drops --log-failed, --log, --json flags ([#159](https://github.com/rtk-ai/rtk/issues/159)) ([d196c2d](https://github.com/rtk-ai/rtk/commit/d196c2d2df9b7a807e02ace557a4eea45cfee77d))

## [0.21.0](https://github.com/rtk-ai/rtk/compare/v0.20.1...v0.21.0) (2026-02-17)


### Features

* **docker:** add docker compose support ([#110](https://github.com/rtk-ai/rtk/issues/110)) ([510c491](https://github.com/rtk-ai/rtk/commit/510c491238731b71b58923a0f20443ade6df5ae7))

## [0.20.1](https://github.com/rtk-ai/rtk/compare/v0.20.0...v0.20.1) (2026-02-17)


### Bug Fixes

* install to ~/.local/bin instead of /usr/local/bin (closes [#155](https://github.com/rtk-ai/rtk/issues/155)) ([#161](https://github.com/rtk-ai/rtk/issues/161)) ([0b34772](https://github.com/rtk-ai/rtk/commit/0b34772a679f3c6b5dd9609af2f6eec6d79e4a64))

## [0.20.0](https://github.com/rtk-ai/rtk/compare/v0.19.0...v0.20.0) (2026-02-16)


### Features

* add hook audit mode for verifiable rewrite metrics ([#151](https://github.com/rtk-ai/rtk/issues/151)) ([70c3786](https://github.com/rtk-ai/rtk/commit/70c37867e7282ee0ccf200022ecef8c6e4ab52f4))

## [0.19.0](https://github.com/rtk-ai/rtk/compare/v0.18.1...v0.19.0) (2026-02-16)


### Features

* tee raw output to file for LLM re-read without re-run ([#134](https://github.com/rtk-ai/rtk/issues/134)) ([a08a62b](https://github.com/rtk-ai/rtk/commit/a08a62b4e3b3c6a2ad933978b1143dcfc45cf891))

## [0.18.1](https://github.com/rtk-ai/rtk/compare/v0.18.0...v0.18.1) (2026-02-15)


### Bug Fixes

* update ARCHITECTURE.md version to 0.18.0 ([398cb08](https://github.com/rtk-ai/rtk/commit/398cb08125410a4de11162720cf3499d3c76f12d))
* update version references to 0.16.0 in README.md and CLAUDE.md ([ec54833](https://github.com/rtk-ai/rtk/commit/ec54833621c8ca666735e1a08ed5583624b250c1))
* update version references to 0.18.0 in docs ([c73ed47](https://github.com/rtk-ai/rtk/commit/c73ed470a79ab9e4771d2ad65394859e672b4123))

## [0.18.0](https://github.com/rtk-ai/rtk/compare/v0.17.0...v0.18.0) (2026-02-15)


### Features

* **gain:** colored dashboard with efficiency meter and impact bars ([#129](https://github.com/rtk-ai/rtk/issues/129)) ([606b86e](https://github.com/rtk-ai/rtk/commit/606b86ed43902dc894e6f1711f6fe7debedc2530))

## [0.17.0](https://github.com/rtk-ai/rtk/compare/v0.16.0...v0.17.0) (2026-02-15)


### Features

* **cargo:** add cargo nextest support with failures-only output ([#107](https://github.com/rtk-ai/rtk/issues/107)) ([68fd570](https://github.com/rtk-ai/rtk/commit/68fd570f2b7d5aaae7b37b07eb24eae21542595e))
* **hook:** handle global options before subcommands ([#99](https://github.com/rtk-ai/rtk/issues/99)) ([7401f10](https://github.com/rtk-ai/rtk/commit/7401f1099f3ef14598f11947262756e3f19fce8f))

## [0.16.0](https://github.com/rtk-ai/rtk/compare/v0.15.4...v0.16.0) (2026-02-14)


### Features

* **python:** add lint dispatcher + universal format command ([#100](https://github.com/rtk-ai/rtk/issues/100)) ([4cae6b6](https://github.com/rtk-ai/rtk/commit/4cae6b6c9a4fbc91c56a99f640d217478b92e6d9))

## [0.15.4](https://github.com/rtk-ai/rtk/compare/v0.15.3...v0.15.4) (2026-02-14)


### Bug Fixes

* **git:** fix for issue [#82](https://github.com/rtk-ai/rtk/issues/82) ([04e6bb0](https://github.com/rtk-ai/rtk/commit/04e6bb032ccd67b51fb69e326e27eff66c934043))
* **git:** Returns "Not a git repository" when git status is executed in a non-repo folder [#82](https://github.com/rtk-ai/rtk/issues/82) ([d4cb2c0](https://github.com/rtk-ai/rtk/commit/d4cb2c08100d04755fa776ec8000c0b9673e4370))

## [0.15.3](https://github.com/rtk-ai/rtk/compare/v0.15.2...v0.15.3) (2026-02-13)


### Bug Fixes

* prevent UTF-8 panics on multi-byte characters ([#93](https://github.com/rtk-ai/rtk/issues/93)) ([155e264](https://github.com/rtk-ai/rtk/commit/155e26423d1fe2acbaed3dc1aab8c365324d53e0))

## [0.15.2](https://github.com/rtk-ai/rtk/compare/v0.15.1...v0.15.2) (2026-02-13)


### Bug Fixes

* **hook:** use POSIX character classes for cross-platform grep compatibility ([#98](https://github.com/rtk-ai/rtk/issues/98)) ([4aafc83](https://github.com/rtk-ai/rtk/commit/4aafc832d4bdd438609358e2737a96bee4bb2467))

## [0.15.1](https://github.com/rtk-ai/rtk/compare/v0.15.0...v0.15.1) (2026-02-12)


### Bug Fixes

* improve CI reliability and hook coverage ([#95](https://github.com/rtk-ai/rtk/issues/95)) ([ac80bfa](https://github.com/rtk-ai/rtk/commit/ac80bfa88f91dfaf562cdd786ecd3048c554e4f7))
* **vitest:** robust JSON extraction for pnpm/dotenv prefixes ([#92](https://github.com/rtk-ai/rtk/issues/92)) ([e5adba8](https://github.com/rtk-ai/rtk/commit/e5adba8b214a6609cf1a2cda05f21bcf2a1adb94))

## [0.15.0](https://github.com/rtk-ai/rtk/compare/v0.14.0...v0.15.0) (2026-02-12)


### Features

* add Python and Go support ([#88](https://github.com/rtk-ai/rtk/issues/88)) ([a005bb1](https://github.com/rtk-ai/rtk/commit/a005bb15c030e16b7b87062317bddf50e12c6f32))
* **cargo:** aggregate test output into single line ([#83](https://github.com/rtk-ai/rtk/issues/83)) ([#85](https://github.com/rtk-ai/rtk/issues/85)) ([06b1049](https://github.com/rtk-ai/rtk/commit/06b10491f926f9eca4323c80d00530a1598ec649))
* make install-local.sh self-contained ([#89](https://github.com/rtk-ai/rtk/issues/89)) ([b82ad16](https://github.com/rtk-ai/rtk/commit/b82ad168533881757f45e28826cb0c4bd4cc6f97))

## [0.14.0](https://github.com/rtk-ai/rtk/compare/v0.13.1...v0.14.0) (2026-02-12)


### Features

* **ci:** automate Homebrew formula update on release ([#80](https://github.com/rtk-ai/rtk/issues/80)) ([a0d2184](https://github.com/rtk-ai/rtk/commit/a0d2184bfef4d0a05225df5a83eedba3c35865b3))


### Bug Fixes

* add website URL (rtk-ai.app) across project metadata ([#81](https://github.com/rtk-ai/rtk/issues/81)) ([c84fa3c](https://github.com/rtk-ai/rtk/commit/c84fa3c060c7acccaedb617852938c894f30f81e))
* update stale repo URLs from pszymkowiak/rtk to rtk-ai/rtk ([#78](https://github.com/rtk-ai/rtk/issues/78)) ([55d010a](https://github.com/rtk-ai/rtk/commit/55d010ad5eced14f525e659f9f35d051644a1246))

## [0.13.1](https://github.com/rtk-ai/rtk/compare/v0.13.0...v0.13.1) (2026-02-12)


### Bug Fixes

* **ci:** fix release artifacts not uploading ([#73](https://github.com/rtk-ai/rtk/issues/73)) ([bb20b1e](https://github.com/rtk-ai/rtk/commit/bb20b1e9e1619e0d824eb0e0b87109f30bf4f513))
* **ci:** fix release workflow not uploading artifacts to GitHub releases ([bd76b36](https://github.com/rtk-ai/rtk/commit/bd76b361908d10cce508aff6ac443340dcfbdd76))

## [0.13.0](https://github.com/rtk-ai/rtk/compare/v0.12.0...v0.13.0) (2026-02-12)


### Features

* **sqlite:** add custom sqlite db location ([6e181ae](https://github.com/rtk-ai/rtk/commit/6e181aec087edb50625e08b72fe7abdadbb6c72b))
* **sqlite:** add custom sqlite db location ([93364b5](https://github.com/rtk-ai/rtk/commit/93364b5457619201c656fc2423763fea77633f15))

## [0.12.0](https://github.com/rtk-ai/rtk/compare/v0.11.0...v0.12.0) (2026-02-09)


### Features

* **cargo:** add `cargo install` filtering with 80-90% token reduction ([645a773](https://github.com/rtk-ai/rtk/commit/645a773a65bb57dc2635aa405a6e2b87534491e3)), closes [#69](https://github.com/rtk-ai/rtk/issues/69)
* **cargo:** add cargo install filtering ([447002f](https://github.com/rtk-ai/rtk/commit/447002f8ba3bbd2b398f85db19b50982df817a02))

## [0.11.0](https://github.com/rtk-ai/rtk/compare/v0.10.0...v0.11.0) (2026-02-07)


### Features

* **init:** auto-patch settings.json for frictionless hook installation ([2db7197](https://github.com/rtk-ai/rtk/commit/2db7197e020857c02857c8ef836279c3fd660baf))

## [Unreleased]

### Added
- **settings.json auto-patch** for frictionless hook installation
  - Default `rtk init -g` now prompts to patch settings.json [y/N]
  - `--auto-patch`: Patch immediately without prompting (CI/CD workflows)
  - `--no-patch`: Skip patching, print manual instructions instead
  - Automatic backup: creates `settings.json.bak` before modification
  - Idempotent: detects existing hook, skips modification if present
  - `rtk init --show` now displays settings.json status
- **Uninstall command** for complete RTK removal
  - `rtk init -g --uninstall` removes hook, RTK.md, CLAUDE.md reference, and settings.json entry
  - Restores clean state for fresh installation or testing
- **Improved error handling** with detailed context messages
  - All error messages now include file paths and actionable hints
  - UTF-8 validation for hook paths
  - Disk space hints on write failures

### Changed
- Refactored `insert_hook_entry()` to use idiomatic Rust `entry()` API
- Simplified `hook_already_present()` logic with iterator chains
- Improved atomic write error messages for better debugging
## [0.10.0](https://github.com/rtk-ai/rtk/compare/v0.9.4...v0.10.0) (2026-02-07)


### Features

* Hook-first installation with 99.5% token reduction ([e7f80ad](https://github.com/rtk-ai/rtk/commit/e7f80ad29481393d16d19f55b3c2171a4b8b7915))
* **init:** refactor to hook-first with slim RTK.md ([9620f66](https://github.com/rtk-ai/rtk/commit/9620f66cd64c299426958d4d3d65bd8d1a9bc92d))

## [0.9.4](https://github.com/rtk-ai/rtk/compare/v0.9.3...v0.9.4) (2026-02-06)


### Bug Fixes

* **discover:** add cargo check support, wire RtkStatus::Passthrough, enhance rtk init ([d5f8a94](https://github.com/rtk-ai/rtk/commit/d5f8a9460421821861a32eedefc0800fb7720912))

## [0.9.3](https://github.com/rtk-ai/rtk/compare/v0.9.2...v0.9.3) (2026-02-06)


### Bug Fixes

* P0 crashes + cargo check + dedup utilities + discover status ([05078ff](https://github.com/rtk-ai/rtk/commit/05078ff2dab0c8745b9fb44b1d462c0d32ae8d77))
* P0 crashes + cargo check + dedup utilities + discover status ([60d2d25](https://github.com/rtk-ai/rtk/commit/60d2d252efbedaebae750b3122385b2377ab01eb))

## [0.9.2](https://github.com/rtk-ai/rtk/compare/v0.9.1...v0.9.2) (2026-02-05)


### Bug Fixes

* **git:** accept native git flags in add command (including -A) ([2ade8fe](https://github.com/rtk-ai/rtk/commit/2ade8fe030d8b1bc2fa294aa710ed1f5f877136f))
* **git:** accept native git flags in add command (including -A) ([40e7ead](https://github.com/rtk-ai/rtk/commit/40e7eadbaf0b89a54b63bea73014eac7cf9afb05))

## [0.9.1](https://github.com/rtk-ai/rtk/compare/v0.9.0...v0.9.1) (2026-02-04)


### Bug Fixes

* **tsc:** show every TypeScript error instead of collapsing by code ([3df8ce5](https://github.com/rtk-ai/rtk/commit/3df8ce552585d8d0a36f9c938d381ac0bc07b220))
* **tsc:** show every TypeScript error instead of collapsing by code ([67e8de8](https://github.com/rtk-ai/rtk/commit/67e8de8732363d111583e5b514d05e092355b97e))

## [0.9.0](https://github.com/rtk-ai/rtk/compare/v0.8.1...v0.9.0) (2026-02-03)


### Features

* add rtk tree + fix rtk ls + audit phase 1-2 ([278cc57](https://github.com/rtk-ai/rtk/commit/278cc5700bc39770841d157f9c53161f8d62df1e))
* audit phase 3 + tracking validation + rtk learn ([7975624](https://github.com/rtk-ai/rtk/commit/7975624d0a83c44dfeb073e17fd07dbc62dc8329))
* **git:** add fallback passthrough for unsupported subcommands ([32bbd02](https://github.com/rtk-ai/rtk/commit/32bbd025345872e46f67e8c999ecc6f71891856b))
* **grep:** add extra args passthrough (-i, -A/-B/-C, etc.) ([a240d1a](https://github.com/rtk-ai/rtk/commit/a240d1a1ee0d94c178d0c54b411eded6c7839599))
* **pnpm:** add fallback passthrough for unsupported subcommands ([614ff5c](https://github.com/rtk-ai/rtk/commit/614ff5c13f526f537231aaa9fa098763822b4ee0))
* **read:** add stdin support via "-" path ([060c38b](https://github.com/rtk-ai/rtk/commit/060c38b3c1ab29070c16c584ea29da3d5ca28f3d))
* rtk tree + fix rtk ls + full audit (phase 1-2-3) ([cb83da1](https://github.com/rtk-ai/rtk/commit/cb83da104f7beba3035225858d7f6eb2979d950c))


### Bug Fixes

* **docs:** escape HTML tags in rustdoc comments ([b13d92c](https://github.com/rtk-ai/rtk/commit/b13d92c9ea83e28e97847e0a6da696053364bbfc))
* **find:** rewrite with ignore crate + fix json stdin + benchmark pipeline ([fcc1462](https://github.com/rtk-ai/rtk/commit/fcc14624f89a7aa9742de4e7bc7b126d6d030871))
* **ls:** compact output (-72% tokens) + fix discover panic ([ea7cdb7](https://github.com/rtk-ai/rtk/commit/ea7cdb7a3b622f62e0a085144a637a22108ffdb7))

## [0.8.1](https://github.com/rtk-ai/rtk/compare/v0.8.0...v0.8.1) (2026-02-02)


### Bug Fixes

* allow git status to accept native flags ([a7ea143](https://github.com/rtk-ai/rtk/commit/a7ea1439fb99a9bd02292068625bed6237f6be0c))
* allow git status to accept native flags ([a27bce8](https://github.com/rtk-ai/rtk/commit/a27bce82f09701cb9df2ed958f682ab5ac8f954e))

## [0.8.0](https://github.com/rtk-ai/rtk/compare/v0.7.1...v0.8.0) (2026-02-02)


### Features

* add comprehensive security review workflow for PRs ([1ca6e81](https://github.com/rtk-ai/rtk/commit/1ca6e81bdf16a7eab503d52b342846c3519d89ff))
* add comprehensive security review workflow for PRs ([66101eb](https://github.com/rtk-ai/rtk/commit/66101ebb65076359a1530d8f19e11a17c268bce2))

## [0.7.1](https://github.com/pszymkowiak/rtk/compare/v0.7.0...v0.7.1) (2026-02-02)


### Features

* **execution time tracking**: Add command execution time metrics to `rtk gain` analytics
  - Total execution time and average time per command displayed in summary
  - Time column in "By Command" breakdown showing average execution duration
  - Daily breakdown (`--daily`) includes time metrics per day
  - JSON export includes `total_time_ms` and `avg_time_ms` fields
  - CSV export includes execution time columns
  - Backward compatible: historical data shows 0ms (pre-tracking)
  - Negligible overhead: <0.1ms per command
  - New SQLite column: `exec_time_ms` in commands table
* **parser infrastructure**: Three-tier fallback system for robust output parsing
  - Tier 1: Full JSON parsing with complete structured data
  - Tier 2: Degraded parsing with regex fallback and warnings
  - Tier 3: Passthrough with truncated raw output and error markers
  - Guarantees RTK never returns false data silently
* **migrate commands to OutputParser**: vitest, playwright, pnpm now use robust parsing
  - JSON parsing with safe fallbacks for all modern JS tooling
  - Improved error handling and debugging visibility
* **local LLM analysis**: Add economics analysis and comprehensive test scripts
  - `scripts/rtk-economics.sh` for token savings ROI analysis
  - `scripts/test-all.sh` with 69 assertions covering all commands
  - `scripts/test-aristote.sh` for T3 Stack project validation


### Bug Fixes

* convert rtk ls from reimplementation to native proxy for better reliability
* trigger release build after release-please creates tag


### Documentation

* add execution time tracking test guide (TEST_EXEC_TIME.md)
* comprehensive parser infrastructure documentation (src/parser/README.md)

## [0.7.0](https://github.com/pszymkowiak/rtk/compare/v0.6.0...v0.7.0) (2026-02-01)


### Features

* add discover command, auto-rewrite hook, and git show support ([ff1c759](https://github.com/pszymkowiak/rtk/commit/ff1c7598c240ca69ab51f507fe45d99d339152a0))
* discover command, auto-rewrite hook, git show ([c9c64cf](https://github.com/pszymkowiak/rtk/commit/c9c64cfd30e2c867ce1df4be508415635d20132d))


### Bug Fixes

* forward args in rtk git push/pull to support -u, remote, branch ([4bb0130](https://github.com/pszymkowiak/rtk/commit/4bb0130695ad2f5d91123afac2e3303e510b240c))

## [0.6.0](https://github.com/pszymkowiak/rtk/compare/v0.5.2...v0.6.0) (2026-02-01)


### Features

* cargo build/test/clippy with compact output ([bfd5646](https://github.com/pszymkowiak/rtk/commit/bfd5646f4eac32b46dbec05f923352a3e50c19ef))
* curl with auto-JSON detection ([314accb](https://github.com/pszymkowiak/rtk/commit/314accbfd9ac82cc050155c6c47dfb76acab14ce))
* gh pr create/merge/diff/comment/edit + gh api ([517a93d](https://github.com/pszymkowiak/rtk/commit/517a93d0e4497414efe7486410c72afdad5f8a26))
* git branch, fetch, stash, worktree commands ([bc31da8](https://github.com/pszymkowiak/rtk/commit/bc31da8ad9d9e91eee8af8020e5bd7008da95dd2))
* npm/npx routing, pnpm build/typecheck, --skip-env flag ([49b3cf2](https://github.com/pszymkowiak/rtk/commit/49b3cf293d856ff3001c46cff8fee9de9ef501c5))
* shared infrastructure for new commands ([6c60888](https://github.com/pszymkowiak/rtk/commit/6c608880e9ecbb2b3569f875e7fad37d1184d751))
* shared infrastructure for new commands ([9dbc117](https://github.com/pszymkowiak/rtk/commit/9dbc1178e7f7fab8a0695b624ed3744ab1a8bf02))

## [0.5.2](https://github.com/pszymkowiak/rtk/compare/v0.5.1...v0.5.2) (2026-01-30)


### Bug Fixes

* release pipeline trigger and version-agnostic package URLs ([108d0b5](https://github.com/pszymkowiak/rtk/commit/108d0b5ea316ab33c6998fb57b2caf8c65ebe3ef))
* release pipeline trigger and version-agnostic package URLs ([264539c](https://github.com/pszymkowiak/rtk/commit/264539cf20a29de0d9a1a39029c04cb8eb1b8f10))

## [0.5.1](https://github.com/pszymkowiak/rtk/compare/v0.5.0...v0.5.1) (2026-01-30)


### Bug Fixes

* 3 issues (latest tag, ccusage fallback, versioning) ([d773ec3](https://github.com/pszymkowiak/rtk/commit/d773ec3ea515441e6c62bbac829f45660cfaccde))
* patrick's 3 issues (latest tag, ccusage fallback, versioning) ([9e322e2](https://github.com/pszymkowiak/rtk/commit/9e322e2aee9f7239cf04ce1bf9971920035ac4bb))

## [0.5.0](https://github.com/pszymkowiak/rtk/compare/v0.4.0...v0.5.0) (2026-01-30)


### Features

* add comprehensive claude code economics analysis ([ec1cf9a](https://github.com/pszymkowiak/rtk/commit/ec1cf9a56dd52565516823f55f99a205cfc04558))
* comprehensive economics analysis and code quality improvements ([8e72e7a](https://github.com/pszymkowiak/rtk/commit/8e72e7a8b8ac7e94e9b13958d8b6b8e9bf630660))


### Bug Fixes

* comprehensive code quality improvements ([5b840cc](https://github.com/pszymkowiak/rtk/commit/5b840cca492ea32488d8c80fd50d3802a0c41c72))
* optimize HashMap merge and add safety checks ([3b847f8](https://github.com/pszymkowiak/rtk/commit/3b847f863a90b2e9a9b7eb570f700a376bce8b22))

## [0.4.0](https://github.com/pszymkowiak/rtk/compare/v0.3.1...v0.4.0) (2026-01-30)


### Features

* add comprehensive temporal audit system for token savings analytics ([76703ca](https://github.com/pszymkowiak/rtk/commit/76703ca3f5d73d3345c2ed26e4de86e6df815aff))
* Comprehensive Temporal Audit System for Token Savings Analytics ([862047e](https://github.com/pszymkowiak/rtk/commit/862047e387e95b137973983b4ebad810fe5b4431))

## [0.3.1](https://github.com/pszymkowiak/rtk/compare/v0.3.0...v0.3.1) (2026-01-29)


### Bug Fixes

* improve command robustness and flag support ([c2cd691](https://github.com/pszymkowiak/rtk/commit/c2cd691c823c8b1dd20d50d01486664f7fd7bd28))
* improve command robustness and flag support ([d7d8c65](https://github.com/pszymkowiak/rtk/commit/d7d8c65b86d44792e30ce3d0aff9d90af0dd49ed))

## [0.3.0](https://github.com/pszymkowiak/rtk/compare/v0.2.1...v0.3.0) (2026-01-29)


### Features

* add --quota flag to rtk gain with tier-based analysis ([26b314d](https://github.com/pszymkowiak/rtk/commit/26b314d45b8b0a0c5c39fb0c17001ecbde9d97aa))
* add CI/CD automation (release management and automated metrics) ([22c3017](https://github.com/pszymkowiak/rtk/commit/22c3017ed5d20e5fb6531cfd7aea5e12257e3da9))
* add GitHub CLI integration (depends on [#9](https://github.com/pszymkowiak/rtk/issues/9)) ([341c485](https://github.com/pszymkowiak/rtk/commit/341c48520792f81889543a5dc72e572976856bbb))
* add GitHub CLI integration with token optimizations ([0f7418e](https://github.com/pszymkowiak/rtk/commit/0f7418e958b23154cb9dcf52089a64013a666972))
* add modern JavaScript tooling support ([b82fa85](https://github.com/pszymkowiak/rtk/commit/b82fa85ae5fe0cc1f17d8acab8c6873f436a4d62))
* add modern JavaScript tooling support (lint, tsc, next, prettier, playwright, prisma) ([88c0174](https://github.com/pszymkowiak/rtk/commit/88c0174d32e0603f6c5dcc7f969fa8f988573ec6))
* add Modern JS Stack commands to benchmark script ([b868987](https://github.com/pszymkowiak/rtk/commit/b868987f6f48876bb2ce9a11c9cad12725401916))
* add quota analysis with multi-tier support ([64c0b03](https://github.com/pszymkowiak/rtk/commit/64c0b03d4e4e75a7051eac95be2d562797f1a48a))
* add shared utils module for JS stack commands ([0fc06f9](https://github.com/pszymkowiak/rtk/commit/0fc06f95098e00addf06fe71665638ab2beb1aac))
* CI/CD automation (versioning, benchmarks, README auto-update) ([b8bbfb8](https://github.com/pszymkowiak/rtk/commit/b8bbfb87b4dc2b664f64ee3b0231e346a2244055))


### Bug Fixes

* **ci:** correct rust-toolchain action name ([9526471](https://github.com/pszymkowiak/rtk/commit/9526471530b7d272f32aca38ace7548fd221547e))

## [Unreleased]

### Added
- `prettier` command for format checking with package manager auto-detection (pnpm/yarn/npx)
  - Shows only files needing formatting (~70% token reduction)
  - Exit code preservation for CI/CD compatibility
- `playwright` command for E2E test output filtering (~94% token reduction)
  - Shows only test failures and slow tests
  - Summary with pass/fail counts and timing
- `lint` command with ESLint/Biome support and pnpm detection
  - Groups violations by rule and file (~84% token reduction)
  - Shows top violators for quick navigation
- `tsc` command for TypeScript compiler output filtering
  - Groups errors by file and error code (~83% token reduction)
  - Shows top 10 affected files
- `next` command for Next.js build/dev output filtering (87% token reduction)
  - Extracts route count and bundle sizes
  - Highlights warnings and oversized bundles
- `prisma` command for Prisma CLI output filtering
  - Removes ASCII art and verbose logs (~88% token reduction)
  - Supports generate, migrate (dev/status/deploy), and db push
- `utils` module with common utilities (truncate, strip_ansi, execute_command)
  - Shared functionality for consistent output formatting
  - ANSI escape code stripping for clean parsing

### Changed
- Refactored duplicated code patterns into `utils.rs` module
- Improved package manager detection across all modern JS commands

## [0.2.1] - 2026-01-29

See upstream: https://github.com/pszymkowiak/rtk

## Links

- **Repository**: https://github.com/rtk-ai/rtk (maintained by pszymkowiak)
- **Issues**: https://github.com/rtk-ai/rtk/issues
