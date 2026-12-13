# Bushido Maintenance Plan

この文書は、Bushido を武士道チームで保守・改造していくための開始台帳です。
上流の設計思想を尊重しつつ、武士道環境で安全に使い続けられる状態を目指します。

## 現状

- プロジェクト本体は Rust 製 CLI です。
- 中核は `src/main.rs`, `src/cmds/`, `src/core/`, `src/hooks/` です。
- 現在の作業ディレクトリには `.git` ディレクトリがなく、Git履歴は確認できません。
- 現在のシェルでは `cargo`, `rustc`, `rustup` が見つからないため、Rustのビルド検証は未実行です。

## 保守方針

1. まずは武士道版の目的を「LLM作業時の出力圧縮・自動フック・利用状況分析」に絞ります。
2. 上流 rtk の原則である correctness, transparency, never block, zero overhead は維持します。
3. 変更は小さく分け、各変更ごとにテストまたは手動確認コマンドを残します。
4. ブランド変更、デフォルト設定変更、フック挙動変更は、コード修正より先に影響範囲を記録します。
5. ローカル運用で必要な機能を優先し、上流追従しやすい形で差分を抑えます。

## 最初に固めること

### 1. ビルド環境

Rust toolchain を入れて、最低限この3つが通る状態にします。

```bash
cargo check
cargo test
cargo fmt --all --check
```

その後、変更前ベースラインとして以下を記録します。

```bash
cargo test --all
cargo clippy --all-targets
bash scripts/check-test-presence.sh
```

### 2. Git 管理

このコピーには `.git` がないため、武士道版として保守するなら最初にGit管理を開始します。
上流追従を考える場合は、上流URLと取得元のバージョンをこの文書に追記します。

記録する項目:

- 上流リポジトリ
- 取得日
- 取得バージョン
- 武士道版の初期タグ
- 上流追従方針

### 3. 武士道版の差分

初期改造候補:

- README / install 文言を武士道運用向けに調整する
- デフォルトのフック対象エージェントを武士道で使うものに寄せる
- `bdo gain` など分析出力に、武士道向けの簡易サマリを追加する
- プロジェクトローカルの推奨設定 `.rtk/` を整える
- 日本語ドキュメントを最新構成に合わせて修正する

## 優先ロードマップ

### Phase 0: 検証できる状態にする

- Rust toolchain を導入する
- `cargo check` を通す
- `cargo test` の失敗有無を確認する
- `.git` 管理を開始するか、上流からcloneし直すかを決める

### Phase 1: 保守しやすい武士道版にする

- READMEのリンク切れや古い説明を直す
- `docs/bushido/` に運用メモを集約する
- よく使う確認コマンドを `scripts/bushido-check.sh` として用意する

### Phase 2: 使うエージェントに寄せる

- Codex / Claude / Cursor / Copilot のうち、実際に使うフックだけ重点検証する
- `bdo rewrite` の対象コマンドを武士道の作業パターンに合わせて調整する
- 除外コマンドや危険コマンドの扱いを明文化する

### Phase 3: 武士道独自機能を足す

- 日本語ログや日本語エラーの圧縮品質を上げる
- よく使うツール向けの TOML フィルタを追加する
- 分析コマンドに日次・週次の武士道運用サマリを追加する

## 変更時のチェックリスト

- 変更範囲は1テーマに絞ったか
- 既存の `cmds/`, `core/`, `hooks/` の境界を崩していないか
- 失敗時に元コマンドの実行を妨げないか
- verbose指定時に必要な詳細を見られるか
- トークン削減より正しさを優先しているか
- テストまたは手動確認コマンドを記録したか

## 変更の取り込みとリリース手順（2026-09-14〜、ブランチ保護後）

`main` はブランチ保護下にある: PR 必須（approvals 0 — ソロで自己マージ可）、
CI の全7ジョブが必須チェック、管理者にも適用、force push・削除禁止。
**`main` への直接 push は拒否される**ので、以下の流れで進める。

1. ブランチを切って作業し、コミットする
2. ブランチを push して PR を作る（`gh pr create`）
3. 7チェック（fmt / clippy×2 / tests×2 / audit-check / release-hardening）が
   通るのを待ってマージする
4. **リリースする場合はマージ後に**: `git checkout main && git pull` してから
   `main` 上の実コミットに `git tag vX.Y.Z` → `git push origin vX.Y.Z`

### 4. の順序を守る理由

マージ方式によって `main` 上のコミット SHA はローカルのものと変わる。マージ前に
ローカルで打ったタグは `main` に存在しないコミットを指し、dist の plan が
「nothing to Release」で即死する（v0.44.5 で踏んだのと同じ症状）。タグは必ず
pull 後の `main` に対して打つ。タグ push 自体はブランチ保護の対象外。

### バージョン bump の置き場所

bump コミット（`Cargo.toml` / `Cargo.lock` / CHANGELOG / README のバージョン例）
も PR に含めてマージし、そのマージ結果にタグを打つ。タグと `Cargo.toml` の
`version` が一致していないと plan が落ちるのは従来どおり。

## 実施記録

### 2026-06-13 — fail-safe 修正 + bdo リネーム（フェーズ1: コマンド層）

ブランチ: `bushido/rebrand-and-failsafe`。検証: `cargo build` / `cargo test`（2154 passed, 0 failed, 8 ignored）+ 実バイナリのスモークテスト。

**A. fail-safe 修正（設計原則 #4 の実効化）**
- `Cargo.toml`: release profile を `panic = "abort"` → `panic = "unwind"`。abort 下では `catch_unwind` が無効で、フィルタの panic がプロセスごと出力を巻き込んでいた。
- `src/core/runner.rs`: 捕捉フィルタ呼び出しを `catch_unwind` で包み、panic 時は raw 出力にフォールバック（50/54 のコマンドが該当）。
- `src/core/stream.rs`: ストリーミングフィルタ（cargo/tsc/gradlew 等の重いパーサ4種）の `feed_line` / `flush` / `on_exit` を `catch_unwind` で保護。panic 後は raw パススルーへ degrade し、exit code を保持。
- 回帰テスト `test_run_streaming_filter_panic_falls_back_to_raw` を追加。

**B. コマンド名リネーム（crate `bushido` / バイナリ `bdo` / 表示名 Bushido）**
- `Cargo.toml`: `name = "bushido"`、`[[bin]] name = "bdo"`、deb/rpm のアセットパスを `bdo` に。
- clap の `name`/`about`/`long_about` を Bushido に（上流帰属「fork of rtk (Rust Token Killer)」は保持）。
- コマンド生成・検出（`discover/rules.rs` の `rtk_cmd`、`registry.rs` の検出/生成）、tracking ラベル、`[rtk]`→`[bdo]` ログ接頭辞を更新。
- バイナリに同梱（`include_str!`）されるエージェント連携テンプレートのコマンド/バイナリ呼び出しを `bdo` に（pi/opencode の `exec("bdo", ...)`、hermes の `which("bdo")` / `["bdo","rewrite",...]` 等）。

### 2026-06-13 — フェーズ2: 完全リネーム（RTK 残さない方針）

検証: `cargo build` / `cargo test`（2154 passed, 0 failed, 8 ignored）。RTK_ 互換は残さない（保守工数削減）。

- **env 変数**: `RTK_*` → `BDO_*` を全面置換（実 env 読取り12箇所 + 子プロセス用マーカー + `BDO_DISABLED=` 接頭辞検出 + `option_env!("BDO_TELEMETRY_URL/TOKEN")`）。互換フォールバックなし。
- **データ/設定ディレクトリ**: `~/.local/share/rtk` → `~/.local/share/bdo`（`BDO_DATA_DIR` 定数値 + ハードコードの `.join("rtk")` を統一）。プロジェクトローカル設定 `.rtk/` → `.bdo/`。旧データはクリーン切替で非参照（移行フォールバックなし）。
- **フックのファイル名・マーカー**: `rtk.ts`→`bdo.ts`、`rtk-awareness.md`→`bdo-awareness.md`、hermes プラグイン `bdo-rewrite`→`bdo-rewrite`、copilot `bdo-rewrite.json`→`bdo-rewrite.json`、`rtk-hook-gemini.sh`→`bdo-hook-gemini.sh`、`rtk-rules.md`→`bdo-rules.md`、CLAUDE.md/AGENTS.md の `rtk-instructions` マーカー→`bdo-instructions`。同梱ファイル実体も `mv` 済み・`include_str!` パス更新済み。
- **非 src 資材**: `Formula/rtk.rb`→`bdo.rb`（class `Bdo`、`bin.install "bdo"`）、`install.sh`（`BINARY_NAME=bdo`、`BDO_*` env）、`scripts/rtk-economics.sh`→`bdo-economics.sh`、docs/README/各 README のコマンド・env・製品名（`RTK`→`Bushido`）を一括変換。

### 2026-06-13 — リポジトリURL差し替え

フォークの GitHub を `https://github.com/tedorigawa001/TokenReductionTool` に確定。`github.com/rtk-ai/rtk` / `rtk-ai/tap/rtk` / star-history 等の**機能的URL**を全面差し替え（Cargo.toml の homepage/repository、`install.sh` の REPO、`Formula/bdo.rb` の url/homepage/tap=`tedorigawa001/tap`、README×2・INSTALL・docs・openclaw・src 内 issues リンク）。Homebrew tap は `tedorigawa001/homebrew-tap` を前提（Formula にコメント）。

**意図的に残した rtk（レガシー処理 / 上流帰属 / 連絡先）**
- 旧フック `bdo-rewrite.sh` の**アンインストール/検出コード**（`REWRITE_HOOK_FILE` 定数等）— 上流由来の実在ファイルを掃除する処理のため。
- 連絡先メール `contact@rtk-ai.app` / `security@rtk-ai.app`（docs/TELEMETRY, SECURITY, INSTALL）— フォークの連絡先未確定のため保持（テレメトリは既定 off）。
- `LICENSE` の著作権表記、`CONTRIBUTING.md` の CLA（rtk-ai への権利付与）— 法務。フォークの方針が決まれば見直し。
- src 内の小文字内部識別子（`rtk_cmd`, `rtk_disabled_count`, `RtkStatus` 等）— 出力・env に出ないため churn 回避。
- `tests/fixtures/`・`CHANGELOG.md` の `rtk` — テスト入力データ / 上流履歴のため不変更。

### 2026-06-13 — 残課題対応（メール削除 / CLA / LICENSE / 名称衝突）

- **連絡先メール削除**: `contact@rtk-ai.app` / `security@rtk-ai.app` を全廃し、GitHub issues / security advisory URL に置換（src のテレメトリ consent/erasure 表示 `telemetry_cmd.rs`・`init.rs` 含む）。連絡は GitHub で行う方針。
- **CLA 削除**: `CONTRIBUTING.md` の CLA セクション（rtk-ai 社への権利付与・`bdo Pro`・CLA Assistant・存在しない `CLA.md` リンク）をセクションごと削除。
- **LICENSE**: 上流 `Copyright 2024 rtk-ai and rtk-ai Labs` を保持し、`Copyright 2026 tedorigawa001 (Bushido fork)` を追記（Apache-2.0 準拠）。
- **名称衝突警告の撤去**: バイナリが `rtk`→`bdo` になり reachingforthejack/rtk（Rust Type Kit, binary `rtk`）との衝突が解消したため、陳腐化した「2つの bdo がある / Type Kit と間違えるな」記述を8ファイル（README, INSTALL, CLAUDE, docs/troubleshooting, docs/installation, 同梱 bdo-awareness.md, copilot awareness, check-installation.sh）から削除/簡素化。stale バイナリパス `target/release/rtk`→`bdo`、`cargo install bdo`→`bushido`、リリース成果物名 `rtk-*`→`bdo-*` も修正。

**意図的に残した rtk**
- 旧フック `bdo-rewrite.sh` の**アンインストール/検出コード**（`REWRITE_HOOK_FILE` 定数等）。
- src 内の小文字内部識別子（`rtk_cmd`, `rtk_disabled_count`, `RtkStatus` 等）。
- `tests/fixtures/`・`CHANGELOG.md`・src のテスト入力データ（`install_method_from_path` のサンプルパス、cargo 置換フィクスチャ等）。
- `LICENSE` の上流著作権行（Apache-2.0 が保持を要求）。

### 2026-06-13 — scripts 監査（バイナリ名バグ修正 + dir/ラベル整合）

レビュー指摘を機に scripts/ を横断監査:
- **バグ修正①** `scripts/install-local.sh`: `bdo` をビルドして `${INSTALL_DIR}/rtk` に install していた（PATH 上のコマンド名が rtk になる実害）→ `${INSTALL_DIR}/bdo` に修正。
- **バグ修正②** `scripts/test-install.sh`: 偽バイナリを `safe_src/rtk` で作成後に `tar ... bdo`（不在ファイル）→ tar 失敗。`safe_src/bdo` に修正。
- **データ/出力ラベル整合**: `bushido-token-benchmark.sh`・`bushido-check.sh` の `$TEST_HOME/rtk/*`（DB/tee/data dir）→ `/bdo/`、temp dir `rtk-test-home`/`rtk-target-new` → `bdo-*`、`benchmark.sh` の出力サブディレクトリ `$BENCH_DIR/rtk` → `/bdo`、出力文言「install rtk」「data from rtk」→ bdo、ベンチVM の clone dir `/home/ubuntu/rtk` → `/home/ubuntu/bushido`・VM名 `rtk-test`→`bushido-test` 等。`bushido-token-benchmark.sh:9` の `debug/rtk`→`debug/bdo` は既修正を確認。
- **据え置き（出力/ディレクトリではない）**: 内部シェル/TS変数（`rtk_cmd`, `rtk_out`, `TOTAL_RTK`, `rtkMean`, `rtk_db` 等）、サンプル/フィクスチャ（`rtk-bench` crate、`test@rtk.dev`、path-traversal テストの `rtk/..`）、レガシー `bdo-rewrite.sh` 検出（`validate-docs.sh`, `check-installation.sh`）。
- `benchmark-sessions/lib/runner.py` が参照する `setup-rtk.sh` は非同梱（既存 dangling 参照）。

**残課題**
- GitHub に `bdo-<target>.tar.gz` リリース成果物と Homebrew tap (`tedorigawa001/homebrew-tap`) を用意。
- 上流追従が不要なら、レガシー `bdo-rewrite.sh` 掃除コードの削除を検討。
- `check-installation.sh` のフック検出が legacy `bdo-rewrite.sh` のみ＝ネイティブ `bdo hook` 方式を検出しない点の要否判断。
- 標準 python/bash プラグインテストの実行確認（`hooks/hermes/tests/`, `hooks/*/test-*.sh`）。

### 2026-06-14 — 機能追加 + レビュー駆動の修正（main 集約後）

作業は `main` に集約済み（fast-forward）。以降 `main` で開発。追加・修正:
- `feat(read)`: `-l outline`（シグネチャのみ・本体省略）、`feat(map)`: `bdo map`（リポジトリ地図、`outline::signatures` 再利用、`.gitignore` 尊重、多言語）。`feat(curl)`: JSON minify（**端末時のみ**、pipe/redirect は byte 完全 passthrough=#1282 維持）。
- レビュー修正: `map` を `RUST_HANDLED_COMMANDS` 登録、複数行シグネチャの1行正規化（`code_part` で行末コメント誤合体も修正）。
- README / README_ja: 事実誤り一掃（旧 `rtk` パス・データディレクトリ `~/.config/rtk`→`bdo`・`rtk-rules.md`→`bdo-rules.md`・hermes `bdo-rewrite/`→`bdo-rewrite/`・成果物名 `rtk-*`→`bdo-*`・version `0.2x`→`0.42.2`・壊れた `/guide/` リンク→相対 docs・ロゴ `assets/logo.svg`→root `logo.svg`・Homebrew バッジ削除）。`-l outline` と `bdo map`(専用セクション)を追記。

**リリースは現在ペンディング**（未実施）。以下のリリース依存タスクは保留:
- GitHub リリース成果物 `bdo-<target>.tar.gz` / Homebrew tap (`tedorigawa001/homebrew-tap`) の整備。
- README/install.sh/Formula の install 手順（Homebrew tap・releases・install.sh URL）はリリース後に有効。
- push / PR もリリース方針確定まで保留。

### 2026-06-17 — ドッグフーディング駆動の修正（grep / Python outline / 診断 / リネーム）

`main` で作業。`cargo test` 全 2191 passed / 0 failed / 8 ignored。release バイナリも `cargo install --path .` で再ビルド・反映済み。

- `fix(grep)`: `bdo grep -h` がフックで `--help` 化していた衝突を解消。clap の auto `-h` を無効化し `-h`/`--no-filename` を `no_filename` フラグに束縛 → bdo の再帰検索（rg/grep）へ転送。`--help`（long のみ・`ArgAction::Help`）は維持。`-l`/`-m` の short を外し grep/rg へ passthrough。→ [94f0fcf]
- `feat(outline)`: Python に本体省略マーカー `def foo(): …` を導入（Rust の `{ … }` に相当）。あわせて **`async def` を関数として認識**（未対応で本体が素通しだった）、**複数行シグネチャを 1 行に折りたたみ**（`scan_header_colon`）、ワンライナー本体/行末コメントを除去。実測 `runner.py` は outline が実質 0% → 約 84% 削減に改善。→ [fffa057]
- `fix(outline)`: map（`collapse_all`）モードで Python decorator を抑制（`@deco` が "signature" として水増しカウントされていた問題）。→ [d644cfb]
- `fix(check-installation)`: Check 6 をネイティブフック（settings.json の `bdo hook claude`）検出に修正。レガシー script 検出のみだった誤診断を解消。→ [834f753]
- `refactor(hooks)`: `rtk-rewrite.sh` → `bdo-rewrite.sh` に全面リネーム（`REWRITE_HOOK_FILE`・`.rtk-hook.sha256`→`.bdo-hook.sha256`・テストスクリプト `test-rtk-rewrite.sh`→`test-bdo-rewrite.sh`・コード/docs/フィクスチャ）。リポジトリ全体で `rtk-rewrite` 文字列ゼロ。**メンテナ判断: 上流 rtk からの移行検知は廃止**（`rtk-rewrite.sh` の検出/掃除はしない）。→ [72df662]
- `fix(check-installation)`: stale 箇所を修正。壊れた install URL（`blob`=HTML / 存在しない `master` ブランチ）と SUMMARY の旧フォーク手順（`cargo uninstall` / `git checkout feat/all-features`）を、今確実に動くソースビルド（`git clone` + `cargo install --path .`）に統一。※ `install.sh` は GitHub releases 依存のため、リリース・ペンディング中は `curl|sh` が失敗する点も考慮。→ [499c7ea]
- プラグインテストの実行確認: **Python hermes は 18/18 PASS**（維持対象）。シェル統合テスト2本は CI 未組込かつ旧契約（audit が native `bdo hook` へ移行 / Copilot の deny→自動 rewrite）を検証しており drift → **廃止**。
- `fix(hook)`: audit writer（`audit_log_inner`）が固定パスで `BDO_AUDIT_DIR` を無視していた writer/reader 不整合を解消。リーダーの `default_log_path()`（`pub(crate)` 化）を再利用。→ [17e960d]
- `refactor(hooks)`: リネーム漏れの完了 + 廃止。`hooks/{claude,cursor}/rtk-rewrite.sh`→`bdo-rewrite.sh`（`# rtk-hook-version:`→`# bdo-hook-version:` を `hook_check.rs` パーサ・テストと協調修正、`rtk-hook-version` 文字列ゼロ）。停滞シェルテスト `hooks/{claude,copilot}/test-bdo-rewrite.sh` を削除し、参照していた README の Testing 節も除去（stale `rtk-awareness.md`→`bdo-awareness.md` も修正）。→ [cc98821]

- `feat(read)` + `fix(read)`: `cat`/`head` の raw 取得性を改善。明示的 line window（`head -N`/`tail -N`/`--max-lines`）は **生 content に window**（フィルタをバイパス）して native head/tail 互換に。`filter::plain_head` で正確な先頭N行、`--max-lines 0` は空出力。縮約ビュー時は stdout flush 後に stderr へ raw 回復ヒント（`bdo read <file> -l none`）。→ [fc463b2] [6c29ace]
- `docs`: `hooks/copilot/README.md` の Copilot CLI 挙動を実態（`modifiedArgs` 透過 rewrite）に修正。README/README_ja に Python outline/map の機能例（`async def … : …`・`class …: …`）を追記。→ [f02ced5]
- `refactor(init)`: レガシー hook-script 移行サブシステムを撤去。`migrate_old_hook_script` / `remove_legacy_settings_entries` / `remove_legacy_hook_entries_from_json`（migrate からのみ到達）+ 専用テスト4件 + 呼び出し元2箇所（約246行）を削除。**script フックのライフサイクル（同梱 `bdo-rewrite.sh` / `integrity.rs` / `hook_check.rs` / install・uninstall 検知 `contains(REWRITE_HOOK_FILE)`）は手動インストール用に保持**（`hook_already_present` が script エントリを認識し二重登録を防止）。ついでに stale な `~/.config/rtk`→`bdo` コメントとステップ番号を修正。→ [b9e516c]

**実態メモ**: push は随時運用（同期状況は固定ハッシュを書かず `git rev-list --count origin/main..HEAD` で確認。この台帳更新コミット自体は push 前のため直後は local が 1 ahead）。git から導けない情報のみ記録 → **release バイナリ（installed `bdo`）は `6c29ace` までを `cargo install --path .` で反映済み**（`head`/`tail` 忠実化・`--max-lines 0`・audit `BDO_AUDIT_DIR`・`bdo-rewrite` リネーム等を実機確認）。`b9e516c`（init 移行サブシステム撤去）以降は init フロー refactor でランタイムのトークン挙動に影響しないが installed バイナリ未反映。Qiita 改善記事の下書きは `docs/bushido/qiita-improvements.md`（`.git/info/exclude` でローカル除外・非コミット）。

**残課題（リリースと独立）**
- （将来）`cat f | shasum` などパイプ時の raw passthrough（選択肢C）: エージェントは常にパイプ実行のためフィルタが広範に無効化される副作用があり、要設計判断。
- （任意）`b9e516c` を反映する release バイナリ再ビルド。

### 2026-11-07 — リリースのランナー

- **`macos-14` の廃止**: `dist` が Apple Silicon 向けに選ぶ `macos-14` を GitHub が廃止し、v0.50.5 の
  ワークフローが公開前に `cancelled` になった。`dist-workspace.toml` で `macos-15` を指定し、タグを
  付け直した。対応する最小の macOS は 11.0 のまま。

### 2026-11-07 — `cc-economics` の週の集計

- **週が合わない**: bdo の記録は月曜日始まりの週なのに、土曜日始まりとみなして2日ずらしていたので、
  週のラベルが水曜日になった。ccusage は既定で日曜日始まり。両者が合わず、同じ週が2行に分かれ、
  節約額が出なかった。ずらすのをやめ、ccusage に `--start-of-week monday` を渡す。
- **サマリーの桁**: 「Bushido commands:」の値だけ4桁右にずれていた。
- **ドキュメント**: 週を日曜日始まりと書いていた箇所を直した（`tracking.rs`、`gain.md`、`AUDIT_GUIDE.md`）。
- **未対応**: ccusage の実物では動かしていない（偽の `ccusage` で確認）。ccusage の週別 JSON の `week` が
  `YYYY-MM-DD` ではなく `YYYY-Wxx` 形式なら、週は合わないまま。`--format csv --all` は日・週・月の行を
  区別する列を持たない。サマリーの枠線は数値の幅によってずれる。

### 2026-11-07 — `glab` の引数と出力

- **`view` の引数の入れ替え**: `mr view -P 5 42` を `mr view 5 -F json -P 42` にして、別の MR（!5）を
  開いていた。`issue view` も同じ。値を取るフラグを一覧で判断していたため。渡された順のまま渡す。
- **出力形式の指定**: `--output=json` と `-Fjson` を見落とし、自分の `-F json` を足して要約していた。
  `gh` も `--json=number` で同じだった。どちらも認識する。`view` の `-w` と `-c` も見落としていた。
- **確認メッセージ**: `mr update --title "New title" 42` が `ok updated !New title` になった。数字、`!N`、
  MR の URL のときだけ番号を出す。
- **`mr merge`**: glab の出力を捨てて `ok merged` とだけ表示していた。自動マージの予約だけでも
  マージしたように見える。`gh pr merge` と同じく glab の出力をそのまま見せる。
- **CI のログ**: `Running on ` や `Cleaning up` で始まるジョブ自身の出力も消していた。Runner の行の
  形のときだけ捨てる。
- **未対応**: glab の実物では動かしていない（偽の `glab` で確認）。`mr merge` の実際の出力は未確認。
  `mr note -m 42 7` のように数字だけのメッセージが先にあると、確認メッセージの番号を取り違える。

### 2026-11-07 — `gh` の引数の順序

- **`view` と `checks` の引数の入れ替え**: `glab` と同じ作りで、最初の位置引数を前に出していた。
  `run view -j 111 222` がラン 111 を、`pr checks -i 5 42` が PR 5 を開いた。`-j`、`-a`、`-i` が
  一覧になかったため。渡された順のまま渡し、番号は表示にだけ使う。
- **短い形の指定**: `pr view` と `issue view` が `-w`、`-c`、`-q`、`-t`、`--jq=`、`--template=` を
  見落とし、自分の `--json` を足していた。gh の出力をそのまま返す。
- **`--` の後ろ**: bdo の `--json`（`glab` は `-F json`）を引数の後ろに付けていたので、`--` の後では
  位置引数になった。前に置く。
- **未対応**: 一覧にないフラグがあると、番号を表示しない（推測しない）。gh の実物では動かしていない
  （偽の `gh` で確認、フラグは gh 2.103.3 の `--help` で確認）。

### 2026-11-10 — スクリプトの実行とツールの実行

- **`lint` の実行ファイル**（ユーザーのコミット `0de3d86`）: `eslint sh` が `bdo lint sh` になり `sh` を
  実行していた。`npx eslint src` も `src` を実行しようとした。ESLint を明示して渡し、対応するリンター名
  だけを実行ファイルとみなす。
- **`npm run lint` がスクリプトを実行しない**: `npm run X`、`npm run-script X`、`npm rum X`、
  `npm urn X`、`pnpm run X`、`pnpm X` を、X というツールの直接実行に書き換えていた。tsc、eslint、biome、
  lint、prettier、next build、jest、vitest、playwright、prisma の 10 ルール。package.json の `lint` が
  `biome check .` でも `eslint -f json .` が動いた。`run` 系は `bdo npm run …` と `bdo pnpm run …`
  に回し、`pnpm X` と `npm X` は書き換えない。`lint` のルールは、`lint` が ESLint そのものではないので
  削除した。
- **未対応**: pnpm がスクリプトを先に探すことは pnpm の実物では確かめていない（この環境にない）。
  `bdo pnpm typecheck` は、スクリプトではなく tsc を直接実行する（書き換えでは作られない）。

### 2026-11-18 — `chrono` の保守終了（RUSTSEC-2026-0543）

- **CI の `audit-check` が止まる**: CI は `cargo audit --deny warnings` で、保守終了（unmaintained）の
  注意でも失敗する。脆弱性ではなく修正版もないため、`.cargo/audit.toml` でこの ID だけを一時的に除外した。
- **後始末**: `chrono` を `jiff` に置き換える PR で、この除外を削除する。

### 2026-11-18 — `hook-audit --since` の時差

- **期間の区切りが時差の分ずれる**: フックは監査ログにローカル時刻をオフセットなしで書き、
  `hook-audit --since N` はそれを UTC の区切りと文字列で比べていた。UTC+9 では 30 時間前の記録が
  1 日以内に数えられ、UTC より遅い地域では 20 時間前の記録が落ちた。フックは `Z` 付きの UTC で書き、
  読む側は時刻に直して比べる。0.50.8 までのオフセットなしの記録は、ローカル時刻として読む。
- **未対応**: 夏時間の切り替わりで重なる 1 時間の旧形式の記録は、早い方の時刻として扱う。
  時刻の書き方が分からない行は、期間を指定したときは数えない（`--since 0` では数える）。

### 2026-11-18 — 時刻の書き方をテストで固定（`jiff` への移行の準備）

- **固定したもの**: DB の `commands` と `parse_failures` に書く時刻（`to_rfc3339()` の形、`+00:00`）。
  24 時間と 30 日の集計、記録の削除、`gain --history` のローカル時刻での表示（UTC+9 と UTC−5）。
  `trust` が書く `trusted_at` と一覧の日付。`.trx` で `Z` と `+01:00` が混ざったときの所要時間。
- **`first_seen_days` が常に 0**: 一番古い記録の時刻を、小数秒とオフセットのない形でしか読めなかった。
  `record()` が書く形は読めず、今の時刻に置き換わっていた。使っているのはテレメトリー（同意した
  場合だけ送る）の利用日数。RFC 3339 として先に読む。
- **未対応**: `consent_date` は実際の設定ファイルに書くので、テストしていない。`jiff` への移行では、
  `trusted_at` と同じ書き出しを使う。`ecosystem_mix` の 90 日の区切りは SQLite の `datetime()`
  （空白区切り）と比べるので、ちょうど 90 日前の日の記録は時刻によらず含まれる。

### 2026-11-19 — `bdo npm` の別名

- **`run` の別名**（ユーザーのコミット `5d7d3e9`）: `bdo npm run-script`、`rum`、`urn` に `run` を足し、
  一覧を出すはずが同名のスクリプトを実行していた。`x`（`exec`）も同じ。
- **ほかのコマンドと別名**: 一覧にない名前はスクリプト名として `run` が付く。`bdo npm add express`
  が `npm run add express`、`bdo npm stage approve` が `npm run stage approve` になっていた。npm 11.19.1
  の `lib/utils/cmd-list.js` のコマンド 72 個と別名 57 個をすべて一覧に入れ、テストで全部を確かめる。
  フックの書き換えが作るのは `run` と `exec` の形だけなので、直接打ったときにだけ起きていた。
- **未対応**: npm の新しい版でコマンドが増えたら、一覧を手で更新する。`golangci-lint` の一覧は実物と
  比べていない（この環境にない）。

### 2026-11-19 — リポジトリのファイルの読み方（リンク、FIFO、大きさ）

- **ユーザーのコミット**: `learn --write-rules` と `init` のプロジェクト内の書き込み・削除がリンクを
  たどらない。`stale` と `review` は、リンク、FIFO、1 MiB を超えるファイルを読まない（`read_repo_text`）。
- **同じ種類の残り**: フックは、コマンドのたびにプロジェクトの `.claude/settings.json` と
  `settings.local.json`（Gemini の設定も）を上限なしで読んでいた。FIFO で止まったままになることを確認
  した。`/dev/zero` へのリンクなら git で配れる。`deps`、`map --changed`、`test-changed` の
  `package.json`、`format` の `pyproject.toml` も同じで、リンクの先の外のファイルも読んでいた。
- **直し方**: `src/core/bounded_read.rs` に読み方をまとめた。開くときに待たず、通常のファイルで
  1 MiB 以下だけを読む。フックの設定はリンクをたどる（設定をリンクで置くのは普通の使い方）。
  リポジトリのファイルはリンクをたどらない。`read_repo_text` もこれを使う。
- **未対応**: 1 MiB を超えるフックの設定は、壊れた設定と同じく読み飛ばす（その中の deny も効かない）。
  `bdo read` や `bdo json` など、人がファイルを指定するコマンドは対象外。

### 2026-11-20 — フックの許可の判定を Claude Code と揃える

コードの脆弱性の点検（3 つの範囲に分けて調べ、指摘は本物の bdo で再現）で見つかった 4 件。
- **確認ルールが書き換えで消える**: ask に当たっても判定を付けずに `bdo …` に書き換えていたため、
  ホストは書き換え後の文字列に自分のルールを当てていた（`allow: Bash(*)` なら確認なしで実行）。
  ask に当たったときは Claude Code に `"ask"` を明示する。`ask` の値がない Gemini と Copilot CLI
  では書き換えずにホストの確認に任せる。どのルールにも当たらないとき（Default）は従来どおり
  判定なしで書き換えていたが、現在のネイティブフックでは元の入力をホストに渡す。
  Copilot CLI / VS Code も、許可ルールを取得できないため自動書き換えを行わない。
- **括弧なしの `Bash` を読んでいなかった**: `deny: ["Bash"]` でも `git status` を allow にしていた。
  全コマンドに当たる `*` として読む。
- **`Bash(git push)` を前方一致にしていた**: Claude Code では完全一致なので、Claude の allow だけ
  完全一致にする。deny/ask は前方一致のまま（広く読んでも確認が増えるだけ）。Cursor と Gemini
  の規則は元々前方一致。
- **一番近い `.claude/` を読んでいた**: 下のフォルダー（vendored パッケージなど）の `.claude/` の
  allow が効き、プロジェクトの ask が効かなかった。Claude Code がフックに渡す
  `CLAUDE_PROJECT_DIR` を使う（ない場合は従来どおり上へたどる）。
- **未確認**: Claude Code が判定なしの `updatedInput` に自分のルールを当てるか、フックの allow と
  settings の deny がぶつかったときの扱い。どちらの扱いでも安全な側に倒した。
- テスト: `tests/hook_permission_parity.rs`（修正前は 5 件失敗）。

### 2026-11-20 — 頼まれたものを、渡された引数のまま実行する

コードの脆弱性の点検で見つかった実行まわりの 3 件（本物の bdo で再現）。
- **`summary` と `run` が引数をシェルで読み直していた**: 引数を空白でつないで `sh -c` に渡していたため、
  引用符で守った `'a$(touch x).txt'` が再びシェルの構文になった（リポジトリのファイル名からコマンド実行）。
  引数が 2 つ以上なら、そのまま渡す。1 つならこれまでどおりシェルのコマンド文字列（`bdo summary "a | b"`）。
- **mypy がないときの `python3 -m mypy` がリポジトリの `mypy.py` を実行した**: `-m` は作業ディレクトリを
  モジュールの探索先の先頭に置く。`-P` は Python 3.11 以降なので、`-c` で探索先の先頭を消してから
  `runpy` で起動する（引数と終了コードは `-m` と同じ）。pytest の `python -m pytest` は変えていない
  （テストの実行はもともとリポジトリのコード（conftest.py など）を動かす）。
- **tsc・next・prisma がないときの `npx` がパッケージをダウンロードし得た**: 端末につながっていない npx は
  確認なしでインストールし、レジストリはリポジトリの `.npmrc` で変えられる。`npx --no-install --` にして
  インストール済みのものだけを動かす（lint・prettier・playwright と同じ）。`bdo test --changed` の
  vitest・jest も同じ。`bdo npx …` は打たれた npx をそのまま動かすので変えていない。
- テスト: `tests/exec_argument_identity.rs`（修正前は 4 件失敗）。

### 2026-11-20 — `bdo trust` のリスクの要約、dotnet の一時ファイル

コードの脆弱性の点検の残り 2 件。
- **`bdo trust` の要約が文字列の照合だった**: `[filters.` と `replace` と `match_output` の文字列を探していたため、
  TOML のキーを `"\u0072eplace"`、見出しを `[ filters . x ]` と書くと「Filters: 0」「No high-risk patterns
  detected.」と出たまま、出力を書き換えるフィルターが信頼された（本物の bdo で再現）。読み込みと同じ解釈で
  フィルターごとに、replace・match_output・keep/strip_lines_matching・head/tail/max_lines・on_empty を
  列挙する。読めないファイルは「適用されない」と出す。ファイルの中身はこれまでどおり全文を表示する。
  元のファイルの表示と、TOML の解析結果・エラーを表示する際は制御文字を可視化する。
  行の末尾を削る truncate_lines_at と、標準エラーも処理する filter_stderr も要約に出す。
- **dotnet の一時ファイルの名前が予測できた**: 共有の一時ディレクトリに、時刻・PID・連番の名前で binlog・
  テスト結果のディレクトリ・format のレポートを作っていた。ほかのローカルユーザーが先に作れば、偽の `.trx`
  が要約に混ざり、置かれた binlog のファイルに MSBuild のログ（環境変数を含む）が書かれる。実行ごとに
  0700 のディレクトリ（`tempfile`）を作り、その中に置く。終わると消える。`tempfile` の既定は umask に
  従う 0755 なので、権限は明示した。dotnet がないので実機では試していない。
- **未対応**: `bdo trust` は確認なしで信頼を記録する。プロンプトの注入でエージェントが `bdo trust` を
  打てば、そのまま信頼される（ホストの許可の確認は受ける）。

### 2026-11-18 — `chrono` から `jiff` 1.0 へ

- **置き換え**: 時刻の取得、書き出し、読み取り、ローカル時刻の表示を `src/core/time.rs` にまとめ、
  `chrono` を依存から外した（Cargo.lock からも消えた）。保存する時刻は `chrono` の `to_rfc3339()` と
  同じ形（`+00:00`、小数 0/3/6/9 桁）を手で書き出す。#76 で固定したテストは、`chrono` の呼び出しを
  置き換えただけで、確かめる内容は変えていない。
- **`.cargo/audit.toml` を削除**: RUSTSEC-2026-0543 の除外が不要になった。`cargo audit --deny warnings`
  は除外なしで通る。
- **速さと大きさ**（リリースビルド、60 回の中央値）: `hook claude`（監査ログあり）9.5 → 7.4 ms、
  `gain --history` 5.7 → 3.8 ms。バイナリは 7.86 → 8.16 MB（+3.8%）。
- **マージ**: `jiff` 1.0.0 は 2026-11-15、1.0.1 は 11-18 公開。2 週間待ち、2026-12-02 に 1.0.3
  （11-24 公開）へ上げた。同じ日に出た 1.1.0 は、出たばかりなので見送った。

## 次の作業候補（リリースはペンディング）

1. レビュー・ドッグフーディング継続、必要な改善の実装。
2. 上記「残課題」の対応。
3. リリース方針が決まり次第: GitHub リリース成果物 / Homebrew tap 整備 → push / PR。

## 将来機能候補（バックログ）

ドッグフーディング観察（assistant）と外部 AI レビューの提案を統合。

### ✅ 実装済み（0.43.0 で消化）
`bdo review` / `bdo map --changed` / `bdo test --changed` / `bdo stale`（`.bdostaleignore` 対応）/ 検索系の欠落可視化（`find`/`grep` の `+N more`・`--all`）/ head・tail の raw 忠実化（`bdo read --raw-window` 相当）。

### ✅ 追加実装済み（0.43.0 で消化・第2弾）
- **変更系コマンドが `.bdostaleignore` を尊重**: `bdo review` の ARTIFACTS / STALE MARKERS 走査に `stale` と同じ ignore を適用。`load_stale_ignore` を `core::residue::load_ignore` に集約して共有。CHANGED 一覧は従来どおり全変更ファイルを表示（ignore は flag 抑制のみ）。テスト追加（`residue::load_ignore`）。
- **`bdo map` の一行空ボディ署名化**: `pub fn f() {}` / `impl T {}` など同一行で開閉する block（net brace delta 0）を `outline_braces` の collapse_all 経路で署名化。`pub fn f() { … }` として map に出るよう修正。テスト追加（`test_signatures_one_line_body_kept`）。

### ✅ 追加実装済み（0.44.0）
- **`bdo test --changed` の多言語化**: 変更セットを言語別にプランニングする `core::testplan` を新設。Rust→`cargo test -- <stems>`、Go→`go test <./pkg dirs>`（変更 `.go` の親パッケージ）、Python→`pytest <test files> [-k "<stems>"]`（テストは直接・ソースは `-k` 連動）、JS/TS→`package.json` から runner を判定し `vitest related --run` / `jest --findRelatedTests`。複数言語が混在すれば各々を順に実行し、最初の非ゼロ exit を返す。シェルに渡るパス/識別子は `shell_quote`/`quote_join` で個別クォートし、スペース入りパスでも引数が割れない。テスト追加（`testplan` ユニット9件 + 統合 `tests/test_changed_multilang.rs` 2件）。

### ✅ 追加実装済み（bdo ci）
- **`bdo ci`（統合ゲート）**: `bdo review`（変更サマリ・情報のみ）+ `bdo stale`（tree 全体の残骸ゲート）+ `bdo test --changed`（変更セットのテストゲート）を 1 コマンドで実行し**単一 exit code** を返す pre-merge ゲート。軽い検査（review, stale）を先に・遅いテストを最後に実行するが、**全ステージを常に走らせて**1 パスで全ブロッカーを提示（fail-fast しない）。exit code は「テスト失敗の実コード（例: cargo の 101）を残骸ゲートの 1 より優先」。`--against <ref>` は change-set 系（review / test --changed）に伝播、stale は常に tree 全体。実装は `cmds/system/ci.rs`（`automod` 自動登録）。`test --changed` のロジックを `ci::run_changed_tests` に切り出して main.rs の Test アームと共有（重複排除）。`is_operational_command` には非追加（review/stale と同じくフックパイプライン外のユーザー/CI 直実行）。純関数 `gate_exit_code` にユニット4件 + scratch git で 4 ケース（clean / 変更のみ / テスト失敗 101 / 残骸 1）を E2E 検証。全 2250 テスト green。

### ✅ セキュリティ修正（2026-07-07、ローカルデータ保護）
- **tee / tracking DB のパーミッション強化**（発見・初版は Codex、レビュー+補強は Claude）: tee ファイル（生コマンド出力=秘密を含み得る）と tracking DB（全コマンド文字列）がデフォルト umask で他ユーザー可読だった問題。デフォルトのデータディレクトリを 0700、ファイルを 0600 に。ディレクトリを先に絞ってからファイルを作るため chmod 前の露出窓なし（SQLite が後から作る WAL/SHM もディレクトリで保護）。
- **override パスでは dir chmod をスキップ**（レビュー指摘の反映）: `BDO_DB_PATH`/`BDO_TEE_DIR`/config の override は共有ディレクトリを指し得るため、その親 dir の mode 変更は行わない。`core::utils::PathSource`（Default/Override）を導入し、`resolve_db_path`（純関数）と `get_tee_dir` が出所を返す。ファイル自体は所有物なので両ケースで保護 — tee は `OpenOptionsExt::mode(0o600)` で**生成時から owner-only**、DB は chmod best-effort（非 POSIX fs で tracking を殺さない）。
- **telemetry の引数リーク除去**: `low_savings_commands` が rtk_cmd の先頭3語（URL 内トークン等を含み得る）を返していた → ツール名のみ（`nth(1)`）に。全 rtk_cmd 形（`bdo <tool>` / `bdo:toml <tool>`）で安全、`bdo fallback:` 行は input_tokens=0 で SQL 段階から除外済みを確認。telemetry は RGPD consent 必須（既定 off）のため defense-in-depth。

### ✅ セキュリティ修正（2026-07-15、保存前シークレットリダクション）
- **`core::redact` 新設**: パーミッション対策（外周）の残余だった「DB/tee の中身は平文フルコマンド」への対応。高確度パターンのみマスク — GitHub（ghp_/gho_/ghu_/ghs_/ghr_/github_pat_）、GitLab（glpat-）、npm、AWS（AKIA/ASIA）、Slack（xox?-）、OpenAI/Anthropic（sk-）、Stripe（sk_live/sk_test）、Google（AIza）、JWT、`Authorization: Bearer/Basic/Token`（スキームは残す）、`password=`/`api_key:` 等の代入形、PRIVATE KEY ブロック。fail-safe 哲学どおり**誤検知しない側に倒す**（取り逃しは 0600/0700 層が受ける）。トリガー文字列の事前スキャンで非該当コマンドは regex パスをスキップ（フック hot path はほぼゼロコスト、マッチなしは `Cow::Borrowed` で無アロケーション）。
- **適用点は保存直前の3箇所**: `Tracker::record`（original_cmd/rtk_cmd）、`record_parse_failure`（raw_command/error_message — パーサエラーは入力をエコーし得る）、`tee::write_tee_file`（**切り詰め前**の raw に適用 — 境界カットでトークンが分断されパターン不一致になるのを防ぐ）。表示系は保存済みデータが既にマスク済みのため変更不要。
- **保持期間は既存実装を確認**: `cleanup_old()` が insert 毎に 90 日超のレコードを削除（commands/parse_failures 両方）、tee は max_files ローテーション — 新規実装不要と判明。
- テスト: redact ユニット8件 + tracking round-trip（in-memory DB で `original_cmd` が `[REDACTED]` 化）+ tee 書き込み（トークン消滅・非秘密行残存）。全 2268 テスト green、clippy clean。
- **残余（継続認識）**: Windows の ACL 未対応（chmod は cfg(unix) のみ）、override パス配下の既存ファイル遡及なし、パターン外の秘密は平文のまま（パーミッション層のみ）。

### ✅ 追加実装済み（2026-07-21、docs↔impl ドリフト検出 + 行内サプレッション）
- **`bdo stale` に「⚠ DOC↔IMPL DRIFT」セクション新設**: markdown ファイル中の `` `bdo <word>` `` 参照（single-backtick スパンのみ、fenced block は対象外 — prose の誤検知を避けるため）を、clap の実定義から取得した実サブコマンド一覧と突合。一致しなければ「リネーム/削除されたコマンドを指す古い例」として検出。実装は `core::residue::scan_doc_command_drift`(純関数、`valid_commands: &[String]` を受け取るのでテスト時にハードコード不要)。**一覧はハードコードでなく `main.rs::known_command_names()` が `Cli::command().get_subcommands()` から都度取得** — チェック自体が実装からドリフトし得ない設計。`stale::run` のシグネチャに `valid_commands: &[String]` を追加（呼び出し元は main.rs と `bdo ci`(`ci.rs`)の2箇所、両方 `known_command_names()` を渡すよう更新）。
- **`.bdostaleignore` の行内サプレッション**: `core::residue::INLINE_IGNORE_MARKER`(`"bdo-stale-ignore"`)をファイル内の行に含めると、コメント構文を問わず（`#`/`//`/`<!-- -->` 等）その行の stale マーカー検出・doc drift 検出の両方から除外。`scan_stale`/`scan_doc_command_drift` 双方が同じマーカーを尊重。
- **実運用で即座に効果確認**: 実装後に自リポジトリへ実行したところ4件検出 — 2件は意図的な「誤った形との対比」例（`docs/contributing/ARCHITECTURE.md`「`bdo go test` not `bdo gotest`」、`hooks/README.md`「no `bdo bdo git`」）→ `<!-- bdo-stale-ignore -->` で抑制、1件は未実装の将来コマンド TODO（`src/parser/README.md`「`bdo parse-health` command」）→ 同様に抑制、**1件は実際のドキュメントバグ**（`docs/usage/AUDIT_GUIDE.md` の savings 表が存在しない `bdo eslint` を記載 → 実装は `bdo lint`、修正済み）。機能導入初回で実バグを1件発見・修正できたことを確認。
- テスト: residue ユニット6件追加（drift 検出/未知コマンド許容/フラグ・プレースホルダ除外/prose 除外/行内サプレッション）。全 2274 テスト green、clippy clean。
- **フォロー: Codex レビューで `scan_doc_command_drift` の非効率を指摘** — 表示上限(100件)の前に全マッチ分の `String` を確保していた（病的な巨大 markdown で 23MB/50万マッチ時 約11.8秒）。`cap: usize` を関数に渡し `(捕捉件数分の Vec, 真の総数)` を返す設計に修正 — 総数は全件カウントするが `format!` アロケーションは cap 件まで。`stale.rs` は「その時点までの残り表示枠」を各ファイルに渡すためツリー全体で cap が守られる。テスト1件追加、全2275テスト green。

### ✅ npm パッケージの shrinkwrap 生成を無効化（2026-07-21）
- **背景**: `bdo-cli`(v0.44.4〜)がセキュリティスキャナーから「shrinkwrap ファイルを含む」警告を受けた。実際に tarball を取得して検証したところ、中身は `package.json` の依存(`detect-libc`/devDependency `prettier`)と完全に整合しており実害なし — cargo-dist の npm インストーラテンプレートが自動生成する定型ファイル。
- **対応**: 実害はなかったが、この警告を毎回説明し直すコストの方が高いため `dist-workspace.toml` に `npm-shrinkwrap = false` を追加(`dist` バイナリの strings 解析で設定キーの存在を確認済み)。`dist generate` 実行済み(release.yml に変更なし — この設定は CI ワークフロー生成ではなく `publish-npm` ジョブ内の `dist` 自体のインストーラ生成ロジックに効く)。次回リリース(v0.44.10 以降)から npm パッケージに `npm-shrinkwrap.json` が同梱されなくなる想定 — リリース後に `npm pack bdo-cli@<version>` で tarball の中身を確認して検証すること。

### 新規候補（assistant の欲しい機能・残）

### 地味だが効く
- ✅ ~~**共通 raw バイパスの統一**~~（2026-10-04 実装、方針 (a) 旧フラグと共存）:
  `--raw` / `BDO_RAW=1` = 「bdo がいなかったらこう動く」。`core::raw` が **clap より前に**
  argv で振り分ける。runner でフィルタを止めるだけの案は不採用 — 9モジュールが
  `--format json` 等の機械可読フラグをコマンドに注入しており、フィルタだけ止めると
  生の JSON が出て「生出力」にならないため。
  - 同名の実コマンドがある（`git`/`ls`/`cargo`/`grep` …）→ 引数を変えず実行（= `bdo proxy`、
    バイト単位で一致・exit code も一致を統合テストで確認）
  - ラッパー（`err`/`test`/`summary`）→ 中身を実行。`test --changed` は対象外
  - `read` → `-l none` 相当（`-m`/`--tail-lines` は残す — `head -5` の書き換え先なので）
  - bdo 固有（`gain`/`map` …、`BDO_META_COMMANDS`）→ 通常実行。`--raw` 明示時のみ
    「効果なし」を注記（`BDO_RAW=1` はグローバル設定され得るので、hook 毎回に出ないよう黙る）
  - 上記以外でモジュールに来るもの → core runner 経由なら runner が Passthrough に切り替える。
    **自前で実行するモジュール（`exec_capture`）は runner を通らない**ので、各自が
    `raw::is_active()` を見て `runner::run_raw` を呼ぶ必要がある。
  - **初版のバグ（2026-10-04 報告・修正）**: 上の「runner が素通しにする」を、**まさに lint を
    例に挙げて**書いていたが、lint は `exec_capture` で自前実行していた。`bdo --raw lint ruff
    check .` でも `--output-format=json` を注入して圧縮し、削減トークンも計上していた。
    runner を通らないモジュールは19個あり、raw 時に到達する（同名プログラムが PATH に無い）
    ものを洗い出して修正: **lint / format / vitest・jest / prisma / playwright / pip（uv のみ環境）**。
    原則は「**同じ仕事をして、出力は整形しない**」— 出力形式フラグ（`--reporter=json` 等）は
    外し、意味を持つ引数（vitest の `run`、jest の `--no-watch`、black の `--check`、ruff の
    `check`、既定の `.`）は残す。外すと watch モードで止まる・ファイルを書き換える等の実害。
    playwright はユーザー指定の `--reporter` を raw 時に消していたのも修正。
  - **Windows の `format.com`**: 「同名プログラムが PATH にあれば実行」の規則で、`bdo --raw
    format` がディスクフォーマッタに振り向けられ得た。`lint`/`format` は bdo が付けた名前
    （`BDO_NAMED_COMMANDS`）として PATH 判定の対象外にした。
  - 偽ツール（引数を echo する `ruff`/`black`/`npx`/`uv`）を PATH 先頭に置く統合テストで固定。
    4件とも修正前のソースで失敗することを確認済み。
  - ✅ ~~**残余**: `grep` が PATH に無い環境で `bdo --raw grep` が圧縮される~~（2026-10-25
    対応）: 4経路の引数翻訳はそのまま使い（同じ検索）、raw 時は `build_rg_args` の
    NUL 区切り（`-nH0`、パーサ用）だけ外して `-nH` にし、`runner::run_raw` で rg の出力と
    exit code をそのまま流す。bdo 独自の削減オプション（`--max`/`--max-len`/
    `--context-only`/`--all`）は無視。偽 `rg` だけを PATH に置く統合テストで固定
    （修正前のソースで失敗を確認）。
  - TOML フォールバックも `BDO_NO_TOML` 同様にバイパス
  - `--raw` はサブコマンドの**前**に置く（後ろは trailing_var_arg で包んだコマンドの引数になる。
    `git log --raw` は git 自身の正規オプション）。`BDO_RAW=1` は位置不問で、hook の書き換えは不変
  - `bdo read` の reduced-view ヒントを `bdo --raw read <file>` に変更。エージェント向け
    ガイダンスの `bdo proxy <cmd>` は今も正しいのでそのまま
  - 副産物: `bdo --raw` / `bdo -v` 単独（サブコマンド無し）がフォールバックで「`--raw` という
    コマンド」を実行し exit 127 になっていた（`-v` は元から）。`-` 始まりは clap の usage エラーに
  - テスト: `core::raw` ユニット7件 + `tests/raw_mode.rs` 統合7件
- ✅ ~~**`BDO_QUIET=1`**~~（2026-10-17 実装）: `core::quiet::{is_quiet, note}`。対象は
  「別の場所を指す案内」だけ — `read` の reduced-view ヒント、hook 未導入/古いの日次
  リマインダー（抑制時は rate-limit マーカーを書かず、次の非 quiet 実行で出る）、
  `--raw has no effect`。エラー・bdo 異常の警告（filter panic、hook integrity）・
  包んだコマンドの stderr・`[full output: …]`（stdout、エージェントの復旧経路）は対象外。
  新しい補助メッセージは `eprintln!` ではなく `core::quiet::note` で出すこと。
- ✅ ~~**`bdo map` シンボルフィルタ / ドリルダウン**~~（2026-10-17 実装）: `--grep <PATTERN>`
  （regex。一致する署名だけ残し、一致のないファイルは出さない。フッターに「N of M
  signatures match」、0 件は「No signatures match … (M searched)」、不正 regex はエラー）。
  ドリルダウンは既存の `bdo map <file>` / `bdo read <file> -l outline` で足りるため新設せず、
  ついでに単一ファイル指定時にヘッダー行が空になるバグを修正（`display_path`）。

### 要切り分け
- ✅ ~~**複合コマンド/パイプ堅牢性**~~（2026-09-19 調査・修正）: **bdo 側の問題だった**。
  ハーネスは無関係。`bdo proxy`（素通し）を正解に exit code を総当たりで比較して特定。
  - **根本原因①** `bdo err` / `bdo test` が引数を `join(" ")` → `sh -c` で再実行していた
    （`runner.rs` の `build_shell_command`）。`'a b'` が2引数に分割され、引数内の
    `;` `$()` がシェルに解釈される — **コマンドインジェクション**（`touch` の実行を実証）。
    別のコマンドが走るので出力も exit code も変わる。これが台帳の症状の正体。
    同じファイルに argv 実行の `build_argv_command` が既にあり（`3214d05` で
    `test --changed` だけ移行済み）、素の `err`/`test` が取り残されていた。
    → 両方を argv 実行に切り替え、`build_shell_command` を削除。空コマンドは
    `sh -c ""` で exit 0 していたのを明示エラーに。シェル構文が要るなら
    `bdo test sh -c '...'` と書けば1引数として正しく届く。
  - **根本原因②** `bdo find` は自前走査のため存在しないパスで exit 0（native は 1）。
    さらに hook が `find <dir>` を `bdo find <dir>` に書き換えると、`<dir>` を
    **glob パターンとして cwd を検索**していた（native の「`<dir>` 配下を列挙」と
    意味が違う）。→ 区切り文字を含み glob 文字を含まない単独引数はパス扱いに、
    パス不在は native と同じメッセージで exit 1 に。
  - 統合テスト `tests/wrapped_command_argv.rs`（7件、実バイナリ）で固定。
  - **スコープ外として残す**: `bdo find <path> <pattern>`（パス→パターン順）は
    元から未対応で今回も未対応。ドキュメント上の順序は `<pattern> <path>`。
- ✅ ~~**`cat f | shasum` 等パイプ時の raw passthrough**~~（2026-09-20 設計判断・実装）:
  **「パイプに流すセグメントは hook が書き換えない」で決着。**
  - **判断の核**: エージェントが見るのはパイプの**最終出力だけ**。左側を `bdo` に
    書き換えても節約は 0 トークンで、下流プログラムが受け取るデータだけが変わる。
    実測: `cat src/main.rs | wc -l` が 3614 → **400**、`git log --oneline | wc -l` が
    105 → **50**。「フィルタ出力は本物の短縮版と見分けがつかないこと」（CONTRIBUTING）
    に反し、しかも得るものが無い。
  - 「非 TTY なら raw」（stdout の isatty 判定）は不採用 — エージェント経由では
    stdout が常にパイプなので全フィルタが死ぬ。パイプの有無を知っているのは hook
    だけなので、判断は hook 側で行う。
  - コードには `find`/`fd` だけの例外（#439）が既にあり、問題が部分的に認識されて
    いた。それを全コマンドに一般化しただけ（`registry.rs` の `rewrite_compound`
    Pipe 分岐）。`a && b | c` では `a` は書き換え、`b` は据え置き。
  - 既存テスト10件の期待値を反転。`tests/pipe_passthrough.rs`（3件、実バイナリ）で
    「hook 通過後のコマンドを実行しても元と同じ結果」という不変条件を固定。
  - **副産物**: `cargo test` をローカルで通す過程で `test --changed` の欠陥を発見 —
    ランナー不在（`go` 未インストール）が Err で伝播しループ全体を中断していた。
    他言語のテストまで走らなくなるので修正（`ci.rs`）。CI ランナーには go が
    プリインストールされているため CI では見えなかった。
  - **将来の上位案（未着手）**: 書き換えを止める代わりに `bdo proxy` や統一 raw
    フラグ（バックログ「raw バイパスの統一」）で包めば、素通し+tracking を両立
    できる。パイプ左側は今のところ `bdo gain` に載らない。

### セキュリティ残余（認識済み・意図的に未対応、2026-09-19 時点）
v0.44.7〜v0.45.0 のローカルデータ保護で塞がなかった範囲。実害の可能性が低い、
または対応コストが見合わないと判断して据え置いているもの。状況が変わったら再評価する。
- **Windows の ACL 未対応**: パーミッション系は全て `#[cfg(unix)]`。Windows では
  tracking DB / tee / 監査ログが OS デフォルト権限のまま。対応するなら `icacls`
  相当か ACL クレートが必要。Windows でのマルチユーザー運用が現実になったら着手。
- **override パス配下の既存ファイル遡及なし**: `BDO_DB_PATH` / `BDO_TEE_DIR` /
  config で指定したディレクトリでは、修正前に作られたファイルの権限に手を入れない
  （共有ディレクトリを壊さないため、意図的）。新規作成分は保護される。
- ✅ ~~**`ci.yml` のアクション未 pin**~~（2026-10-07 対応）: `actions/checkout` と
  `dtolnay/rust-toolchain` を SHA pin。後者は ref がツールチェーン名を兼ねるため
  `with: toolchain:` 入力に移した（`"1.91"` は YAML で数値化されないよう引用）。全
  checkout に `persist-credentials: false`。`release-hardening` ジョブが
  `check-release-hardening.sh .github/workflows/ci.yml` も実行するので、未 pin の
  再混入は PR で落ちる。**pin の更新**: `gh api repos/<owner>/<repo>/git/ref/tags/<tag>`
  （rust-toolchain は `commits/master`）で SHA を取り、コメントのバージョン表記も揃える。
- **パターン外の秘密は平文**: `core::redact` は高確度パターンのみ。取り逃しは
  0600/0700 のパーミッション層が受ける設計（fail-safe で誤検知しない側に倒した結果）。
  **2026-10-29 に大幅拡充**: よくある 23 形式を試したところ伏せ字は 2 件のみ。最大の穴は
  `GITHUB_TOKEN=…` 等の env 形式（既存ルールは `\btoken` で、`_TOKEN` に単語境界が無い）。
  追加: 名前が秘密語で**終わる**大文字 env 代入（値が `$` 参照なら残す）、URL userinfo の
  パスワード（`scheme://u:PASS@`、`@` が `/` より前に必須）、`--password X` 等の空白区切り
  フラグ値（`-`/`$` 始まりは除外）、mysql 系 `-pPASS`（大文字小文字区別 — `-P3306` は
  ポート）、`curl -u user:PASS`、Cookie ヘッダ、Slack/Discord webhook、署名付き URL
  （X-Amz-*・sig）、hf_/dckr_pat_/do[po]_v1_/pypi-/SG./ya29./glptt-/gldt-/glrt-。
  23 形式すべて伏せ字化、似て非なる 21 形式（`MAX_TOKENS=4096`・`--password-stdin`・
  `ssh://git@host:22`・`docker run -p` 等）は無変更をテストで固定。
  **性能**: bdo はコマンド毎に別プロセスなので regex は毎回コンパイルされる。全ルール一括
  コンパイルのままだと 2.8ms → 4.8ms に増えたため、ルール毎に trigger（いずれか）と
  `requires`（すべて）を持たせ、該当ルールだけ遅延コンパイルする方式に変更。release で
  初回: 秘密語なし 0.04ms、`GITHUB_TOKEN=…` 0.28ms、URL userinfo 0.11ms、
  `curl https://api…` 0.75ms（`api` で汎用代入ルールが起きる分）— いずれも旧 2.8ms 未満。
  **レビュー指摘で追加修正**: Cookie 値中の `"` で止まり `Cookie: [REDACTED]"secret"` と
  漏れていた → 引用されたシェル引数内は閉じ引用符まで、それ以外は行末まで伏せる 3 ルールに。
  空白を含む値（`PASSWORD="my secret pass"`・`--password ' x'`・`-p'a b'`・`curl -u 'a:b c'`・
  `my\ pass`）が途中まで／全く伏せられなかった → 値を「単一引用・二重引用（`\"` 対応）・
  エスケープ込み非引用」の 1 つの alternation（`shell_value!`）にし、開き引用符は捕捉して
  残し閉じ引用符は一致外に置く（JSON・シェル構文を保つ）。3 ルールに分けると compile が
  3 倍（`curl https://api…` 3.6ms）になったため 1 alternation にまとめ、2 回目以降の初回呼び
  出しで 秘密語なし 0.005ms / env 0.21ms / userinfo 0.08ms / curl+api 0.50ms。
  **2 回目のレビュー指摘で再修正**（2026-10-29）: (1) 非引用の値から先頭 `-` を一律除外して
  いたため `DATABASE_PASSWORD=-x`・`curl -u a:-x`・`-p-x`・`password=-x` が平文 → 除外は
  `--flag <値>` だけ（次のフラグと区別するため）。(2) 値を「1 引用片」で切っていたため
  `"abc"defgh` の後半や `abc"d e"f` 全体が漏れた → 値を**シェルの 1 語**（引用片・非引用片の
  連結、閉じ忘れ引用も可、`;|&<>()` で終わる、引用片の後は `,}]:` で終わる＝JSON 保護）として
  捕捉し、`mask_shell_word` で判定: 参照（`$X`・`"$X"`）・フラグ・4 文字未満・空引用は残し、
  ちょうど 1 引用片なら引用符を残して中身だけ、それ以外は語全体を伏せる。regex は小さく保ち
  判定はクロージャ側に寄せたので compile コストは前版と同等。
  **3 回目の指摘**: `curl -u 'alice:abc'defgh` の `defgh` が残った（引数全体を引用した形の専用
  ルールが閉じ引用符で止まっていた）→ curl の 3 ルールを 1 つに統合し、`-u`/`--user`/
  `-uUSER`/`--user=` の引数を**シェル 1 語**（JSON 用の `,}]:` 停止なし版 `shell_word!`。
  `"alice":pw` の `:` で切れないように）として捕捉、`mask_curl_user` が最初の `:` で分けて
  ユーザーを残し残り全体を伏せる（`:` が引用中なら閉じ引用符を補う、パスワードがちょうど
  1 引用片なら引用符を残す）。`:` 無し・`$` 参照・`--user-agent` は不変。
  **4 回目の指摘**: (1) `curl -u 'alice:$literalSecret9'` が平文 — 単引用符内の `$` は文字列
  なのに参照扱いしていた → 参照判定を引用状態で分岐（非引用・`"…"` 内の `$` だけ展開扱い）。
  (2) `--user-agent=client:1.0` が伏せられた — `--user` の直後を任意にしていた → `--user` は
  `=` か空白が続く場合のみ（`-u` は従来どおり直結 `-uUSER` も可）。**残り**: 依然として高確度パターンのみ — 任意の
  文字列の秘密（`--header "X-Custom: secret"` 等）はパーミッション層頼み。
- **リリース成果物は完全性のみで真正性がない**（2026-09-24 記録）: `install.sh` は
  `.sha256` サイドカーを検証するが、サイドカーはバイナリと**同じリリースから**取得
  する。転送中の破損・途中切れは検出できるが、リリース自体（またはリポジトリの
  書き込み権限）が侵害された場合は両方差し替えられるので防げない。Homebrew / npm も
  同じリリースを参照するため同条件。強化策は cargo-dist の `github-attestations`
  （リリース成果物に GitHub 署名付きの build provenance を付け、利用者は
  `gh attestation verify` で「このリポジトリの CI がこのコミットから作った」ことを
  検証できる）。`release.yml` に `id-token: write` / `attestations: write` 権限の
  追加が必要で、`allow-dirty = ["ci"]` 下の手動 hardening と両立させる作業になる。
  利用者側の検証手順も伴うため、配布先が増えるか外部からの利用が増えたら着手。
  **npm は 2026-10-17 に部分対応**: Trusted Publishing 移行で npm パッケージには
  provenance が自動付与される（下記）。
  **バイナリも 2026-10-17 に対応**: `dist-workspace.toml` の `github-attestations = true`
  を `dist generate` で出したテンプレートどおり手で移植 — `build-local-artifacts` に
  `attestations: write` / `id-token: write` と `actions/attest`（v4.2.2、SHA pin）で
  `target/distrib/*<target>*` を attest。ハードニングチェック 5 項目目が欠落を検出。
  利用者は `gh attestation verify <file> --repo tedorigawa001/TokenReductionTool-BDO`
  （README に記載）。**`install.sh` は 2026-10-25 に自動検証へ対応**: SHA-256 の後に、
  認証済み `gh` があれば `gh attestation verify --repo … --signer-workflow …/release.yml
  --source-ref refs/tags/<ver>` を実行し、不一致ならインストール中止。`gh` なし / 未認証は
  警告してチェックサムのみ（`curl | sh` 利用者の多くは gh を持たないため既定は auto）。
  `BDO_VERIFY_ATTESTATION=require` で必須化、`=0` で省略。v0.47.1 未満は attestation が
  無いのでチェックサムのみ。テストは `scripts/test-install.sh`（偽 gh、PATH は偽のみ —
  CI の Ubuntu には本物の gh があるため）。同時に x86_64 Linux が存在しない musl
  アーカイブを取りに行くバグを修正し、選ぶ target を `dist-workspace.toml` と突合する
  テストを追加。
  **Homebrew は 2026-10-25 に監視で対応**: formula 内で `gh attestation verify` する案は
  不採用 — tap 改ざん（`HOMEBREW_TAP_TOKEN` 漏洩）なら攻撃者が検証部分ごと消せる、
  brew は install 時に HOME/env を差し替えるため gh 認証がほぼ使えない、dist が毎回
  formula を再生成する。代わりに `scripts/check-homebrew-tap.sh` を CI の
  `homebrew-tap` ジョブ（schedule でも実行）で毎日走らせ、live formula の全 url が
  本リポジトリの当該 version のリリース資産であること・sha256 一致・`release.yml` @
  タグの provenance・最新リリース追従を検証（改ざんは 1 日以内に CI 失敗で検知）。
  `scripts/test-check-homebrew-tap.sh` が改ざん 4 種（別ホスト・fork・sha 不一致・
  未 attest 版へのロールバック）の拒否を確認。リリース直後〜formula 公開までの数分は
  「最新に追従していない」で失敗し得る（必須チェックにはしていない）。利用者向けには
  `gh attestation verify "$(brew --cache bushido)" …` を README に記載。グローバル成果物（`bushido-installer.sh`・
  npm tarball・source tarball）は dist テンプレートどおり対象外。
- **npm Trusted Publishing**（2026-10-17 移行）: v0.46.1 の `publish-npm` が `EOTP`
  で失敗（10/4 に作り直した `NPM_TOKEN` が 2FA bypass なし）。bypass 付きトークンは
  npm 自身が非推奨と警告するため、OIDC の Trusted Publishing に移行した。
  `publish-npm` ジョブに `id-token: write`、Node 24 + npm 11.21.1 固定（11.5.1 以上が
  必須）、`NODE_AUTH_TOKEN` 削除。npmjs.com 側の登録は `bdo-cli` → Settings →
  Trusted Publisher（`tedorigawa001` / `TokenReductionTool-BDO` / `release.yml` /
  environment なし）。`check-release-hardening.sh` の 4 項目目が
  `secrets.NPM_TOKEN` / `NODE_AUTH_TOKEN` の再混入（`dist generate` で戻る）と
  `id-token: write` の欠落を検出する。v0.46.1 の npm 版は Release 成果物の
  `bushido-npm-package.tar.gz` を手元から OTP 付きで公開した。v0.47.1 で CI からの
  公開を確認後、**2026-10-17 に `NPM_TOKEN` シークレット削除・npm 側トークン Revoke
  済み**（npm 用の長期シークレットはもう存在しない）。workflow ファイル名を変えると
  公開できなくなる点に注意。
- **npm 段階的公開**（2026-10-17、v0.47.0 で `OIDC permission denied` を受けて決定）:
  Trusted Publisher の Allowed actions は既定で `npm stage publish` のみ。npm 推奨に
  従い「Allow npm publish」は付けず、`release.yml` を `npm stage publish` に変更。
  CI は公開待ちにするだけで、**リリースごとにメンテナが 2FA で承認**する:
  `npm stage list bdo-cli` → `npm stage approve <stage-id>`（npmjs.com からも可）。
  CI が侵害されても npm に単独では出せない。ハードニングチェックが直接の
  `npm publish` を検出する。v0.47.0 はタグ時点の workflow が `npm publish` のため
  0.46.1 と同様に手元から OTP 付きで公開。
- **v0.47.1 でサプライチェーン対策を実地確認**（2026-10-17）: 全ジョブ成功。
  `gh attestation verify` がアーカイブ（darwin arm64 / windows）で成功し、署名には
  `release.yml@refs/tags/v0.47.1` とタグのコミットが記録、1 バイト改ざんしたファイルは
  検証失敗。npm は `staged with id …` → メンテナ承認で公開され、registry 上の
  `_npmUser` が `GitHub Actions`（trustedPublisher）+ `approver`、provenance 付き。
  **リリース手順の最後に「npm stage approve」が加わった**:
  タグ push → Release 完了 → `npm stage list bdo-cli` → `npm stage approve <id>`。
- **リリース用トークンの期限**: `HOMEBREW_TAP_TOKEN`（homebrew-tap への
  fine-grained PAT、Contents R/W）は期限付き。2026-12-04 更新、60日で失効するので
  次の更新は 2027-02-02 より前（リリース前に確認）。失効すると
  `publish-homebrew-formula` が `Bad credentials` で落ちる → 再発行して
  `gh secret set HOMEBREW_TAP_TOKEN`、`gh run rerun <run-id> --failed`。

### 2026-10-31 — grep→rg 変換経由のコマンド実行、read の無制限読み込み
- **発端**: samuraidash の MCP ラッパー（`scripts/bdo-mcp-server.mjs`）の監査で、`bdo_exec` が
  引数を検査しない点を調べる中、bdo 本体の問題を発見。
- **grep（重大）**: bdo は grep を rg に変換し余分な引数を素通ししていた。rg の `--pre <cmd>` は
  検索対象ファイル毎に `<cmd>` を実行する。実証: `bdo grep needle . --pre /bin/rm` で対象ファイルが
  削除された。hook は `grep -rn x . --pre rm` を `bdo grep …` に書き換え、`grep` の許可ルールで自動
  承認されるため、ネイティブ grep なら無害に失敗するコマンドが削除コマンドに化けていた。
  対策: path・`-t` 値・追加引数で `--pre`/`--pre-glob`/`--hostname-bin`（`=値` 形も）を拒否
  （`--raw` 経路でも）、パターンは `-e` で渡す。clap が解析できない形はフォールバックでネイティブ
  grep に行き、そちらは未知オプションで失敗するので安全。`tests/grep_exec_flags.rs`（実 rg のみの
  PATH、`rm` を仕掛け、カナリアファイルの生存で判定）が修正前のソースで失敗することを確認。
- **read**: `fs::read_to_string` で全量読み込みしていたため `/dev/zero` で無限にメモリ増、FIFO は
  EOF まで無出力、巨大ログを丸ごと保持。通常ファイル以外と 16 MiB 超は無加工でストリーム
  （`-m` はチャンク単位で改行を数え 1 行を溜めない、`--tail-lines` は末尾 N 行のみ保持）。
  200MB の `/dev/zero` で RSS 約 8MB。`tests/read_streaming.rs`（17 MiB+非 UTF-8、FIFO の先行出力）。
  **レビュー指摘で追加修正**: 初版の `--tail-lines` は `read_until` で 1 行全体を溜めており、
  改行の無い巨大ファイル・`/dev/zero` でメモリ枯渇が残っていた → 通常ファイルは末尾から 64KiB
  ずつ逆走査して最後の N 行の開始位置を求めてストリーム（300MB 1 行で RSS 約 10MB）、
  シーク不可の入力は直近 16 MiB の窓だけ保持（`/dev/zero` で RSS 約 38MB で頭打ち、9 分実行で確認）。
  要求行が窓に収まらなければ窓の末尾 16 MiB を出し stderr で警告。
  **残り**: `bdo read -`（stdin）は従来どおり全量読み込み。
- ✅ **MCP 側（samuraidash）**: パス制限・フラグ許可リスト・`env --show-all` や危険な git オプションの
  拒否は samuraidash#22 で対応済み（`..` セグメント拒否、`realpathSync.native`、`summary`/`env` 削除）。

### 2026-11-03 — 許可判定の修正（0.49.3）
コメント内の引用符が次行を隠す、リダイレクト後の引数が拒否判定から抜ける、行継続が拒否対象の引数を
分割する、の 3 件（#47）。`split_for_permissions` はリダイレクトで打ち切らず除去して後続語を残す。
テストの ETXTBSY（rg のコピー実行）は Unix でシンボリックリンクに変更。

### 2026-11-04 — 許可判定の総点検（差分テスト）
**方針**: 抜け道はすべて「bash の解釈と bdo の判定のずれ」なので、人が思いつく例ではなくシェルに
聞く。`src/hooks/gate_differential.rs` がシェル構文の部品から決定的に（LCG）コマンドを生成し、
Allow と判定したものを記録用の偽 `git`/`canary` だけの PATH で本物のシェルで実行して突き合わせる:
`git status` 許可で他が動く・ファイルが作られる、`git push --force*` 拒否下で Allow なのに
`--force` が動く、書き換え後に判定外のものが動く。CI では 3000 件。手元の監査は
`GATE_AUDIT_SHELL=zsh GATE_AUDIT_ITERS=100000 cargo test --release --bin bdo gate_agrees_with_the_shell`。
`GATE_AUDIT_REWRITE=1` で（無害なものも含む）書き換え前後の差を列挙する。
**見つかったもの**:
- 空白の定義: NBSP・CR・VT・FF を空白扱いしていた。0.49.3 のコメント修正と組み合わさり
  `git status<NBSP># x; cmd` がコメント扱いで Allow、実際は `cmd` が動く（本物の bash で再現）。
  空白はスペース・タブ・改行のみ（`is_shell_blank`）、コメント終端は改行のみ。`trim()` は
  Unicode 空白を落とすので判定経路では使わない。
- 書き換えが判定内容を変える: `trim()` と行継続→空白の置換で `--force\<NL>x` → `--force x`。
  語が変わり得るコマンドは書き換えない（`rewrite_preserves_words`、削減が効かないだけ）。
- `2>&1x` は fd 複製ではなくファイル `1x` への書き込み。
- 拒否/確認ルールが字面照合: 引用符・エスケープ・連続空白ですり抜け → シェルが読んだ形
  （`canonicalize_segment`）でも照合。許可ルールは字面のまま（一致しなければ確認に回るだけ）。
- 展開（`$`・glob・brace）は値が不明 → 同じプログラムに拒否/確認ルールがあれば Ask。
**残り（既知の限界）**: ラッパー経由（`/bin/rm`・`command rm`・`env rm`・`xargs`）は拒否ルールの字面に
一致しない。許可ルールが `*` でない限り Default で確認に回るので自動実行はされない。
`Allow` はルールが許す範囲の引数を許す設計（`git *` なら `git -c …` も通る）。

### 既知の不具合（軽微・未修正）
- ✅ ~~README のバッジが 404~~（0.45.3 で修正）: CI バッジを
  `actions/workflows/ci.yml/badge.svg` に、`README.md` / `README_ja.md` 内の
  GitHub / shields.io / starmapper のリポジトリ名を `TokenReductionTool-BDO` に、
  `tree/master` を `tree/main` に統一。
- ✅ ~~ドキュメントの Homebrew / Cargo コマンドが失敗する~~（2026-09-26 修正）:
  README ×2・installation.md・INSTALL.md・openclaw の計10箇所が、パッケージ名
  ではなく**バイナリ名 `bdo`** を使っていた。`brew install bdo` は
  `No available formula with the name "bdo"` で失敗（formula は `bushido.rb` のみ）、
  `cargo uninstall bdo` もパッケージ名を取るので失敗。Homebrew・Cargo・deb・rpm
  いずれもクレート名 `bushido` に統一。install.sh（`bdo-*.tar.gz` を要求していた、
  v0.45.1 で修正）と同じ「バイナリ名とクレート名の取り違え」パターン。
- **Homebrew の Tap Trust で `brew upgrade` が黙って止まる**（2026-09-26 記録）:
  最近の Homebrew は信頼されていないサードパーティのタップを `brew update` の対象
  から**エラーなしで**外す。ローカルの formula が古いままなので `brew upgrade` は
  「最新」と判断し、`bdo --version` は上がらない。v0.45.6 で実際に踏んだ。
  対処は `brew trust --formula tedorigawa001/tap/bushido` を一度実行してから
  `brew update && brew upgrade bushido`。README ×2・installation.md・openclaw の
  インストール手順に trust の行と注意書きを追加済み。**症状は PATH shadowing
  （別の場所の古い bdo が優先される）と同じ「バージョンが上がらない」なので、
  まず `brew list --versions bushido` とタップ側 formula の version を比べて切り分ける。**

### チップ（Claude Code 上で1クリック着手可）
- ✅ ~~**`task_0bbc6dfb`**: tracking の flaky テスト~~（2026-10-17 対応）: 原因は
  (1) `test_db_path_env_and_default` がプロセス共有の `BDO_DB_PATH` を書き換え、並列の
  `Tracker::new()` が別 DB に書いて読む競合、(2) 単体テストが実ユーザーの
  `history.db` に書き込み（`bdo test` 等のゴミ行が `bdo gain` に混入）。`cfg(test)`
  の `get_db_path_with_source` をスレッドローカルな一時 DB（スレッド終了で削除）に
  差し替え、env を書き換えるテストは削除（優先順位は `resolve_db_path` の純関数
  テストが担保）。macOS の `/var` symlink は `validate_database_path` に弾かれるため
  一時ディレクトリの基点を canonicalize。30 回連続実行で失敗 0、実 DB の行数不変を確認。
  統合テスト（`tests/*.rs`）はバイナリを起動するため対象外 — 各テストが自前で
  `BDO_DB_PATH` を設定済み。

### 2026-11-04 — read のコード欠落、grep の出力形式、削減量の集計

`bdo gain` の read / grep の Avg% が低い件の調査で判明。

- **read がコードを消していた**: `/*` を含む行をコメント開始と誤認し、次の `*/`
  （無ければ EOF）まで削除。`"src/*.ts"` や `x /* c */ + y`、Python の
  `SQL = """` が該当。`core/comments.rs` に置換: 文字列・生文字列・ヒアドキュメント
  を追跡し、文字列の外で行全体がコメントのときだけ削る。空行の圧縮も文字列の外だけ。
  未知の拡張子はコメント構文が不明なので削らない。
- **検証は本物のパーサーとの差分**: コメントだけを消したなら解析結果は不変のはず。
  Python ast / TypeScript AST / Go scanner / proc-macro2 / clang raw tokens で比較
  （スクリプトは使い捨て、リポジトリには未収録）。

  | 言語 | ファイル | 0.49.4 で不一致 | 修正後 |
  |---|---:|---:|---:|
  | Python | 1498 | 267 | 0 |
  | JS/TS | 3060 | 130（1500 件中）| 0 |
  | Go | 2500 | 199 | 0 |
  | Rust | 3000 | 40 | 0 |
  | C | 600 | 417 | 0 |
  | C++ | 300 | 3 | 0 |

  | Ruby（Ripper）| 1006 | 未測定 | 2（CRLF のみ）|

  Shell は弱い検査のみ（消えた行がコメントか空白で、`bash -n` が通る）。Java は
  パーサー比較なし（単体テストのみ）。CRLF は従来から LF に正規化される。
- **文字列のテスト**: `core/comments/string_tests.rs`。各構文の前後に本物のコメントを
  置き、中身が全部残ることと、閉じた後のコメントが消えることの両方を確認する。この
  テストと Ruby 比較で判明し修正: JS/Ruby の正規表現内の引用符、閉じない引用符の後の
  解析打ち切り、`${a ? "`" : ""}`、Shell の `$'…'`、Ruby の `__END__`・複数行正規表現・
  文字列内ヒアドキュメント。極端に長い1行で2乗にならないことも確認している。
- **grep**: 記録の 1,019 / 1,897 回で元の出力より増えていた。先頭の集計行を廃止し、
  パスはファイルごとに1回。`a/.../b/c` への短縮も廃止（開けないパスになるため）。
  パイプ・リダイレクト付きは書き換え対象外、`--raw` は従来の `file:line:content`。
- **集計**: `head -N` / `tail -N` をファイル全体と比べて計上していた（`.csv` と
  `.log` だけで約1,145万トークンの見かけの削減）。削減ゼロとして記録する。コマンド別の
  率は実行ごとの単純平均をやめ、総量ベース（列名も `Saved%`）に。
  過去の記録は行数指定か判別できず修正不可、90日の保持期間で自然に消える。

### 2026-11-04 — テスト網羅の点検（カバレッジ計測）

`cargo test` を `-C instrument-coverage` で計測。本番コードのみ（`#[cfg(test)] mod tests`
を除く）で 59.6% → 65.7%、未実行の実行入口（`run` 系）は 141 中 123 → 100。テストの
穴を実際に試すと、バグが出た。

- **修正**: `cat -n` の行番号ずれ、`git log` の省略に告知なし、`git log -p` の差分消失、
  `git stash pop` の衝突理由の消失、`git commit`（変更なし）の終了コード 0、日本語
  ファイル名の文字化け、`bdo env` の URL 内パスワード平文、`read -l aggressive` の行落ち、
  Gemini の `tools.exclude` 未読み込み（Gemini CLI 実機では未確認）。
- **追加**: `tests/hook_agents.rs`、`trust_and_integrity.rs`、`git_commands.rs`、
  `gh_commands.rs`（偽の gh）、`git_log_notice.rs`、`env_masking.rs`。安全装置を本体側で
  わざと壊す10通りは、すべてこれらのテストが検出した（手動で実施、CI には未収録）。
- **CI**: `scripts/test-all.sh` は 11 件古くなっていたので修正し、`Smoke tests` ジョブで
  実行。外部サイトが要る確認は `BDO_SMOKE_OFFLINE` で飛ばす。
- **環境を空にするテストと計測**: `env_clear` は `LLVM_PROFILE_FILE` も消すので、集計から
  漏れて作業ディレクトリに profraw を残す。テスト側で引き継いでいる。
- **未解決**: 計測ビルドで1度だけ5件失敗し、再現しなかった（ログを消しており原因不明）。
  通常実行では6回連続で全件成功。
- **残り**: `gh_cmd.rs` 67.5%、`main.rs` 44.5%。`ls`、`wget`、`stale`、`deps`、`summary`、
  `gain` は未着手。Windows は計測対象外で、`HOME` を差し替えるテストは Unix のみ。

### 2026-11-04 — テストの残り（ls / deps / summary / gain / wget / gh / 全ラッパー）

残りを実際に動かすと、前回より重いバグが出た。

- **失敗が成功に見える（全ツール共通）**: フィルタは想定した出力しか読まないので、想定外の
  失敗（フラグ誤り、設定エラー、クラッシュ）では `tsc` が "No errors found"、`cargo clippy`
  や `go vet` が "No issues found"、`prettier` が "All files formatted" と表示し、エラーが
  消えた。未導入の `cargo nextest` は無表示で exit 101。`runner::failure_evidence` を共通の
  安全策として追加。失敗時にツールの言葉が表示に1行もなければ末尾 10 行を添える。JSON を
  読めたフィルタは対象外。stdout を読めたフィルタには stderr のエラーらしい行だけ添える。
- **`gh run view`**: 失敗ジョブの印は `X` なのに `[x]` と `fail` を探しており、失敗したジョブも
  結果も消えていた。実際の `gh` の出力で確認して作り直した。
- **`gh pr checks`**: 行全体から `pass` を探していたので、名前や URL に `pass` を含む失敗が
  成功に数えられた。状態列だけを読む。
- **`ls`**: 末尾が `.` のファイルが消えた。`build` や `env` という名前のファイルが隠れた。
  `ls a b` と `-R` でどのディレクトリか分からなかった。`-i` `-s` でディレクトリがファイル扱い
  された。隠した項目は `[hidden: … — use -a to show]` と出す。
- **`deps`**: `pyproject.toml` を正規表現で読み、以降の全行を依存扱いしていた。`toml` で読む。
  Cargo の path / git / workspace / target 依存が数えられず、requirements は extras や `.` を
  含む名前が消えた。`--index-url` の資格情報は出さない。
- **`summary`**: `cargo test` の合計を上書きしていたので失敗数が消えた。失敗したビルドに
  "Build successful"。ログのエラー行を出していなかった。
- **`gain --history`**: 日本語のパスでパニック（バイト位置で切っていた）。
- **`wget`**: URL 内の `500` を HTTP 500 と誤認。`-O -` の失敗が常に "Unknown error"。
- **終了コード**: `pnpm outdated` は常に 0、`golangci-lint` は 1 を 0 に変えていた。どちらも
  そのまま返す。`next build` は `next build build` を実行していた。
- **テスト**: `tests/wrapped_tool_failures.rs` は 56 のコマンドを代役で失敗させ、引数、終了コード、
  エラー表示を確認する。実機の `wget` はこの時点ではマシンになく、次の項で実機に切り替えた。
- **未対応**: `bdo ls -- -file` は clap が `--` を消すので、`-` で始まる名前をフラグと誤認する。
  `bdo gain` は `check_rtk_disabled_bypass` が直近 7 日の履歴を読むため 2.3 秒かかる
  （履歴 1.6GB、release ビルド）。

### 2026-11-05 — wget を実機で確認

GNU Wget 1.25 とローカルサーバーで 46 + 13 パターンを実物と比べると、代役では出なかったバグが
見つかった。代役は「こう出力するはず」を自分で書くので、書かなかった形は検出できない。

- **ページが消える**: `URL -O-`、`URL -qO-`、`URL -o log -O -` は `-O` が `args` に入るので
  stdout モードにならず、捕捉したページを捨てて `ok | - | ?` と報告していた。綴りを問わず
  `option_value` で読む。
- **時刻が混ざる**: `FAILED: 2026-11-05 08:14:22 ERROR 503: …`。代役のエラー行に時刻を入れて
  いなかった。サーバーの言葉をそのまま使い、対応表（`500 Server Error` など）は廃止。
- **リダイレクト後の失敗**: 最初の `302` を読んでいた。400 以上の全ステータスを出す。
- **複数 URL**: 成功した URL を `FAILED` と表示し、失敗は最後の 1 件だけ、順序も逆だった。
  `-r` は 4 ファイル中 1 ファイルだけ報告。
- **報告の誤り**: `--spider` が保存していないファイルを `ok` と報告。`-q -P` / `-nv -P` はパスと
  サイズを誤る。空ファイルが `?`。
- **失敗理由**: `-q` / `-o` では `Unknown error`。wget の終了コードの意味を出す。60 文字で切ると
  typo したオプション名が消えるので 200 文字に。
- **バイナリ**: `-O -` で制御文字をそのまま出していた。NUL を含むなら案内だけ出す。
- **影響なし**: フックはパイプやリダイレクト付きの wget を書き換えないので `| sh` は壊れない。
- **未対応**: `bdo wget --tries=1 URL` のようにフラグが URL より前だと clap が失敗し、素通しに
  なる（動作は正しく、圧縮されないだけ）。`-q` で同名ファイルがあると wget が名前を出さないので
  元のファイルを報告する。1 行が巨大なページは短縮しない。

### 2026-11-05 — container.rs（docker / kubectl / compose）とログの要約

実機の docker と、実物の kubectl + 偽 API サーバーで確認した。

- **ログの本文が消える（`docker logs`、`kubectl logs`、`compose logs`、`bdo log`、`bdo pipe`）**:
  `analyze_logs` はエラー、警告、info に分類できない行を捨てていた。サーバーの通常の出力も
  スタックトレースもクラッシュ直前の行も消え、1 行だけのログでも要約しか出なかった。20 行以下で
  重複がなければそのまま出し、長いログは要約に `[other] N lines` と末尾 10 行を添える。
- **`--tail 100` を黙って適用**: 100 行に達したら読んだ範囲と全部を見る方法を出す。
- **Pod の異常が見えない**: `CrashLoopBackOff` は phase が `Running`、`ImagePullBackOff` は
  `Pending` のままなので、phase だけでは正常に見える。コンテナの状態を読み、理由を出す。
  init コンテナ、`OOMKilled`、not ready、Terminating、Completed も区別し、合計が必ず合う。
- **`get pods web` が `No pods found`**: 名前を指定すると応答が List でなく単体だった。services も同じ。
- **`-L`、`--no-headers`、`--sort-by`、`--template`** は表が目的なので素通し。
- **`docker ps -a`**: paused を stopped に分類していた。
- **ポート**: IPv4 と IPv6 で同じポートを 2 回数えていた。
- **`docker images`**: kB を合計に入れておらず、kB だけなら `0MB` だった。docker の単位は 1000 基準。
- **services**: 名前付き targetPort を隠し、nodePort と外部アドレスも出していなかった。
- **`compose build`**: `[+] Building` も `=> ` もパイプ経由の出力には出ないので `Steps` が出ず、
  ステップの出力の `[INFO]` をサービス名と誤認していた。実物の出力で作り直した。
- **`-o json` の失敗**: bdo が足したフラグのせいで空の List の JSON が出ていた。stderr があれば隠す。
- **テスト**: `tests/container_commands.rs` は実物の `docker` と `kubectl` を `DOCKER_HOST` /
  `KUBECONFIG` で偽 API に接続する。compose は実機の出力を記録した代役。実機の daemon には
  触らない。偽 API の JSON は手書きで、実クラスタの応答ではない。
- **未対応**: 実クラスタでは未確認（kind などは入れていない）。ログの途中のスタックトレースは
  エラー行以外が要約に入らない。`no errors found` のような行はエラーに数えられる。`docker ps` は
  表示用に docker を 2 回実行する。`bdo docker ps --filter ...` は素通しで圧縮されない。

### 2026-11-05 — hooks/init.rs（全エージェントのインストールとアンインストール）

利用者が手で管理するファイルを書き換える処理なので、機能ごとではなく全エージェント共通の性質
（新規環境で動く、2 回実行しても変わらない、dry-run は書かない、利用者の行を失わない、アンインストールで
戻る）を一時 `HOME` で確認した。

- **データ消失**: `--gemini` が `~/.gemini/GEMINI.md` を丸ごと置換し、アンインストールで削除
  （`--hook-only` でも）。壊れた Gemini の `settings.json` を `{}` 扱いで置換。読めない
  `.clinerules` などを空扱いで上書き（Shift_JIS など）。
- **別の設定を消す**: `-g --agent windsurf|cline|kilocode|antigravity --uninstall` と
  `-g --opencode --uninstall` が Claude の設定を消していた。専用のアンインストールを追加。
- **利用者のフックを消す**: 同じエントリにある他のフックも一緒に消えた。Gemini は `bdo` を含む
  コマンドすべてを自分のものと誤認し、`/opt/bdo-audit/check.sh` があるとインストールもしなかった。
- **新規環境で失敗**: `~/.claude` がないと `bdo init -g` が失敗。`CLAUDE_CONFIG_DIR` も同様。
- **途中で失敗**: 壊れた `settings.json` でも CLAUDE.md を変更してから失敗し、`hook registered`
  と出していた。先に検証する。リストの `settings.json` は黙って `{}` に置換していた。
- **dry-run が書く**: Codex のアンインストール。
- **残骸**: Gemini の `.bdo-hook.sha256`、bdo だけが書いた空の AGENTS.md や copilot-instructions.md、
  空のディレクトリ。
- **行末**: CRLF のファイルが LF に変わり、末尾の改行が消えた。
- **誤判定**: `abdomen` を含む `.clinerules` を「設定済み」と判定。
- **テスト**: `tests/init_commands.rs`。全エージェントの性質を表で回す。
- **`--agent cursor`**: Claude Code も設定していたのをやめ、Cursor だけにした。過去に入った Claude の
  設定は残し、アンインストール時に案内する。
- **未対応**: `settings.json` のインデントは 2 スペースに変わる（内容は同じ）。JSONC（コメント付き）は
  読めず拒否する。ローカルの `bdo init` と `--codex` のアンインストールは未対応で、手順を案内する。
  ホストの実物（Claude Code、Gemini CLI など）では動かしていない。

### 2026-11-07 — カバレッジの訂正と Cursor の旧スクリプトからの移行

- **計測の訂正**: 以前の記録の数値は実際より低い。`target/debug/deps` の実行ファイルをすべて
  `llvm-cov` に渡していたので、バージョンを上げるたびに残る古いテストバイナリの行まで数えていた
  （101 個中、今回のビルド分は 25 個）。`cargo test --no-run --message-format=json` が示すものだけを
  渡すと、0.50.4 で全体 79.6%、`hooks/init.rs` 82.8%。過去の数値とは比較できない。
  `functions have mismatched data` の警告は 15 件残り、原因は未調査。
- **`hooks.json` が読めないのにスクリプトを削除**: 参照先のないエントリが残った。ファイルの変更が
  成功してからスクリプトを消す。
- **動かない hook を設定済みと報告**: スクリプトがなく古いエントリだけあると `already present` と
  出していた。置き換える。
- **`.bak` に元のファイルがない**: 移行で書き換えた後のものを保存していた。書き込みを 1 回にまとめた。
- **dry-run の表示不足**: 実際には行う `hooks.json` の変更を表示しなかった。
- **リストの `hooks.json`**: 黙って置き換えていた。拒否する。
- **似た名前のフック**: `not-bdo-rewrite.sh` や `audit.sh --after /opt/bdo-rewrite.sh` を自分のものと
  誤認し、Cursor と Claude Code でアンインストール時に消し、インストールもしなかった。スクリプトを
  直接実行する単純なコマンドだけを自分のものとする。
- **使用中のスクリプトを削除**: 残るフックが参照していても消していた（`bash -e …` や `preToolUse`
  以外のイベント。Cursor のインストールと、Cursor・Claude Code のアンインストール）。残して警告する。
- **アンインストール**: 壊れた `hooks.json` でも何も言わずスクリプトだけ消していた。何も変えずに警告する。
  Claude Code は壊れた `settings.json` で `Bushido.md` などを消してから失敗していた。先に検証する。
- **未対応**: Cursor の実物では動かしていない。`/opt/x/bdo-rewrite.sh` のように同じファイル名の
  利用者のスクリプトは区別できない。`not-bdo-rewrite.sh` だけが残っていても、念のためスクリプトを残して
  警告する。

### 2026-11-07 — Gemini のフック判定

- **似た名前のフック**: `not-bdo-hook-gemini.sh` や `audit.sh --after /opt/bdo-hook-gemini.sh` を自分の
  ものと誤認し、アンインストールで消し、インストールもしなかった。Cursor や Claude Code と同じ判定にした。
  bdo が書くパスはクォートされないので、そのパスとの完全一致も自分のものとする。
- **使用中のスクリプトを削除**: 残るフックが参照していても、スクリプトとハッシュを消していた。残して警告する。
- **壊れた `settings.json`**: インストールは `GEMINI.md` を変更してから失敗し、アンインストールは何も言わず
  スクリプトと `GEMINI.md` のブロックを消して、参照先のないエントリを残していた。どちらも何も変えない。
- **未対応**: Gemini CLI の実物では動かしていない。`HOME` に空白があると、bdo が書くパスはクォートされない
  ので、シェル経由で実行されるなら動かない可能性がある（未確認）。インストール時の `settings.json` の
  `.bak` は作らない。


### 2026-11-20 — 前置きでの deny のすり抜け、git の失敗の取りこぼし

0.51.0 のあとのコード点検で見つかった問題のうち、フックとコマンド実行のもの。
- **前置きで deny・ask ルールをすり抜けた**: `FOO=1 git push --force`・`env …`・`sudo …` は、書き換えでは前置きを
  外して `git push --force` として扱うのに、deny と ask の照合では外していなかった。`deny: Bash(git push --force:*)`
  があっても `FOO=1 bdo git push --force` に書き換えて `allow` を返していた（本物の bdo で再現）。照合でも同じ
  前置きを外した形を見る。
- **`bdo git add` を引数なしで実行すると全部ステージした**: 本物の git は何も追加しないのに `.` を足していたため、
  `.env` のような未追跡のファイルまで追加された。引数はそのまま渡す。
- **git の失敗が空の結果に見えた**: `git status` は「not a git repository」以外の失敗（壊れた index など）で
  「Clean working tree」と出して 0 で終わっていた。`git stash list`・`git stash show`・`git worktree list` も同じ。
  git のエラーと終了コードをそのまま返す。`git worktree repair` や `list --porcelain` は、何も知らせずに
  素の `list` になっていたので、`list` 以外はそのまま実行する。
- **`bdo test --changed` でファイル名がオプションになった**: `--deselect=a_test.py` や `--config=evil.ts` という
  名前のファイルが pytest・vitest・jest にオプションとして渡っていた。`-` で始まるパスには `./` を付ける。

### 2026-11-20 — ローカルのファイル、記録、表示

同じ点検で見つかった、ファイルと出力まわりの問題。
- **tee のローテーションがユーザーの `.log` を消した**: tee のディレクトリにある `*.log` を、名前順に古いものから
  消していた。`BDO_TEE_DIR` が自分のログのディレクトリを指していると `001-build.log` などが消えた（再現）。
  bdo が付ける名前（`<epoch>_<slug>[_<nonce>].log`）のファイルだけをローテーションする。
- **`bdo learn --write-rules` が記録のコマンドをそのまま書いた**: 改行を含むコマンドで、以後のセッションが毎回
  読み込む `.claude/rules/cli-corrections.md` に行を足せた。制御文字を含むルールは書かず、コマンドは中の
  バッククォートより長い囲みで書く。
- **前置きのない秘密の変数名がマスクされなかった**: `SECRET_KEY=`・`TOKEN=`・`PASSWORD=` などが履歴と tee に
  そのまま残った。
- **`bdo gain --history` がエスケープシーケンスを表示した**: `bdo trust` と同じ方法でエスケープする
  （`display_helpers::terminal_text` に移した）。
- **テレメトリーに passthrough のフルパスが入った**: ユーザー名を含むことがあるので、ファイル名だけを送る。
- **信頼チェックとフィルターの読み込みでファイルを 2 回読んでいた**: ハッシュを計算したのと同じ中身を読み込む。
- **`bdo go tool golangci-lint`**: `run` が二重になり、`fmt` が lint になっていた。終了コード 1（指摘あり）を
  0 にしていたので、`bdo golangci-lint` と同じくそのまま返す。

### 2026-11-20 — リリースのワークフロー

同じ点検で見つかった、CI と配布まわりの問題。
- **build ジョブが cargo-dist のインストーラーを確認なしで実行していた**: dist の matrix の install コマンドは
  インストーラーをネットワークからシェルに流し込む。attestation に署名できるジョブなので、差し替えられると
  正規の証明付きの改ざんバイナリができる。`plan` と同じく `cargo install cargo-dist --locked` にした。
- **全ジョブに `contents: write`**: 既定を読み取りにし、リリースを作る `host` だけ write にした。
- **tap のトークンが `brew` の実行中もディスクに残った**: `persist-credentials: false` にし、最後の `git push` にだけ渡す。
- **タグ名を `run:` に埋め込んでいた**: `env:` 経由で渡す。
- `check-release-hardening.sh` が上の 4 つを検出する。Dependabot で actions の SHA の更新を月 1 回提案させる。
- 古いリポジトリ名の URL を `-BDO` に置き換えた。
- 次のリリースで初めて試されるもの: `plan` が読み取りの権限で `dist host --steps=create` を実行できるか、
  tap への push の新しい認証。

### 2026-11-22 — `command`・`exec` や git のオプションでの deny のすり抜け、tee の名前の判定

#84〜#86 の修正を見直す点検で見つかったもの。
- **`command` や `exec` を前に付けると deny・ask ルールをすり抜けた**: #84 では `VAR=value`・`env`・`sudo` だけを
  外して照合していたが、書き換えは `command`・`exec`・`builtin`・`noglob`・`nocorrect` と、設定の
  `transparent_prefixes` も外してから書き換える。git のグローバルオプション（`git -C . push --force`、
  `--no-pager`）も同じ。`Bash(*)` を許可し `Bash(git push --force:*)` を deny にしても `allow` で書き換えていた
  （本物の bdo で再現）。書き換えが見るのと同じコマンド（`routed_command`）を deny・ask ルールでも照合する。
- **tee の名前の判定がゆるかった**: `1234567890_app.log` のようなユーザーのファイルも bdo のものとして消えた。
  bdo が付ける 16 桁の乱数の接尾辞があるものだけをローテーションする。接尾辞を付ける前の古い形式の tee
  ファイルは消えずに残る。

### 2026-11-22 — テスト結果とフィルターの表示

パーサーと組み込みフィルターの点検で見つかったもの。どれも、失敗した実行を bdo の表示が成功のように見せていた。
- **vitest・jest が非 ASCII の結果で panic した**: JSON の前に文字があり、JSON に多バイト文字（`café.test.ts`、`€`）が
  あると、文字数をバイト位置として使っていたため panic して出力が消えた（終了コード 101）。バイト位置で探す。
- **テストが出力した JSON が要約になった**: 最初の `"numTotalTests"` を使っていたので、テストが先に出した JSON が
  本物の結果より優先された。テストランナーの結果は最後に出るので、最後のものを使う。
- **テキストでの読み取りが、テストが出力した ` Tests N passed` 行を拾った**: 最後の行を使う。終了コードが失敗なのに
  結果に失敗が 1 件もないときは要約を出さず、その旨と出力を表示する。
- **TOML フィルターが失敗した実行に「ok」と出した**: `on_empty` と `match_output` の決まった文言（`gcc: ok`、
  "already installed"）は成功した実行にだけ使う。表示が空になるときは、ツール自身のエラーを出す。

### 2026-11-22 — ハードニングのチェックの見逃し

#86 で足した `check-release-hardening.sh` のチェックの抜け。
- **1 行の `run:` に埋め込まれた式を見逃した**: `- run: echo "${{ github.ref_name }}"` を普通の `KEY: 値` の行として
  扱っていた。またタグ名とイベントの値しか見ていなかった。
- **`permissions: write-all` や `{ contents: write }` を見逃した**。
- 行の見た目で判定するのをやめ、`scripts/check-workflow-policy.rb` で YAML として読む。`run:` の値に `${{ }}` が
  あれば書き方によらず失敗、全体の権限は読み取りだけと明示されていること（`read-all`・`{}`・`read`/`none` だけ）
  を求める。重複キー・マージ・タグ・エイリアス・壊れた YAML も失敗にする。`test-check-release-hardening.sh` で
  チェック自体を CI でテストする。チェックの実行には Ruby が要る。
- release.yml の `${{ matrix.dist_args }}` は env 経由にし、何も実行していなかった「Install dependencies」の
  ステップは削った。`DIST_ARGS` の受け渡しは次のリリースで初めて試される。

### 2026-11-28 — Grok Build では書き換えない

Grok Build（xAI の CLI、1.0.92 で確認）は `~/.claude/settings.json` と `~/.cursor/hooks.json` のフックも実行する。
`bdo init -g` で入れた `bdo hook claude` が Grok から呼ばれ、`git status` を `bdo git status` に書き換えていた
（Grok のログ `hook allowed … updated_input=true` で確認）。Grok は自分の権限ルール（`~/.grok/config.toml`、
`--deny`）を書き換えたあとのコマンドに当てはめるので、`--deny "Bash(git status:*)"` が `bdo git status` に当たらず、
拒否ではなく承認待ちになった。`--deny` はフックから見えないので、Grok からの呼び出し（`GROK_HOOK_EVENT`、または
`hookEventName` が `pre_tool_use`）では Claude・Cursor のフックとも書き換えない。Grok の対応は指示ファイルだけになる。
モデルが自分で `bdo …` と書いた場合も Grok の deny ルールは当たらないので、ドキュメントに両方の形で書くよう記した。

### 2026-12-06 — 先頭の `--` が落ちる（コード監査 1/8）

4 領域に分けたコード監査（hooks、core、cmds 2 つ）で見つけた問題を、重大な順に 8 つの PR で直す。これが 1 つ目。

- **問題**: clap は、末尾の引数の前に来た `--` を自分の区切りとして捨てる。`trailing_var_arg` の
  サブコマンドは約 80 あり、戻していたのは `git diff` と cargo だけだった。`bdo git log -- --output=x` は
  `git log --output=x` になってファイルを書き、`bdo git add -- -A` は `.env` までステージし、
  `bdo git push -- --force origin main` は強制 push した。フックは書かれたままのコマンドで判定するので、
  `Bash(git push --force:*)` の deny にも当たらなかった。pytest（`-- -p x`）や go test も同じ。
- **修正**: clap に渡す前に、その `--` を 2 つにする（`args_utils::keep_leading_double_dash`）。clap は 1 つ目を
  捨て、2 つ目を末尾の引数の先頭として残す。`--` を含むときだけ解析を 1 回増やす。
  `bdo git stash -- <pathspec>` は `stash push -- <pathspec>` にする（`stash` は最初の値をサブコマンドとして
  読むため、`git stash -- -p` が `git stash push -p` になっていた）。
- **そのままにしたもの**: `proxy`・`run`・`err`・`test`・`summary`・`hook check` は、後ろが bdo が実行する
  コマンドなので `--` は bdo の区切り。フックが書き換えた `--bdo-executable X --` の `--` も bdo の区切り。
- **テスト**: `tests/leading_double_dash.rs`（実 git で log・show・add・push、引数を記録する偽の pytest と go）。
  6 件とも修正前のコードで失敗することを確認。`main.rs` のテストは、末尾の引数を持つサブコマンドを全部たどり、
  `-- -x` が届くことを確かめる（73 件。grep・wget・gh・glab・aws は `--` の後の値が最初の引数に入るので対象外）。
- **ついでに**: 「リリース用トークンの期限」を更新した（2026-12-04 更新、60 日）。

### 2026-12-06 — rg の設定ファイルからの `--pre`（コード監査 2/8）

- **問題**: rg は `RIPGREP_CONFIG_PATH` が指すファイルからもオプションを読む。grep はこの変数を読まない。
  `export RIPGREP_CONFIG_PATH=./rgcfg && grep -rn x .` をフックが `… && bdo grep …` に書き換えると、
  リポジトリに置いた設定ファイルの `--pre=<program>` を rg が実行した（2026-10-31 の修正は argv だけを見ていた）。
  自分でこの変数を設定している利用者にも、その設定（`--hidden`、`--max-columns` など）が grep の結果に効いていた。
- **修正**: rg には必ず `--no-config` を付ける（通常、`--raw` とも `build_rg_args` を通る）。
  フックが `RIPGREP_CONFIG_PATH` を検出した場合、利用者の設定を維持するため `rg` は書き換えない。
- **テスト**: `tests/grep_exec_flags.rs` に、`--pre=/bin/rm` を書いた設定ファイルで rm が走らないことを追加
  （修正前のコードで失敗を確認）。Windows CI でも実行される `tests/raw_grep.rs` では、
  検索件数を変える設定を置いても、通常・raw の `bdo grep` の結果が変わらないことを確認する。

### 2026-12-06 — 複合コマンドの allow、git のオプション、bdo 経由の実行（コード監査 3/8）

- **問題**: `Bash(*)` の allow があると、どれか 1 つのセグメントが書き換わるだけで、フックは複合コマンド全体を
  `allow` にしていた。deny の判定は前置きを外して見るが、`time`、`!`、`if … then`、`{ }`、`( )`、`timeout 5`、
  `nice`、`nohup`、`/usr/bin/git`、`bdo proxy`、`bdo git` は外せず、`git status; time git push --force` の
  deny が当たらなかった。オプション付きの `env -i`・`sudo -u`・`command -p`・`exec -a`、`eval`、`sh -c`、`xargs`、
  `find -exec` の中身は見えない。git の `-C.`・`-P`・`--paginate`・`--exec-path=`・`--namespace`・`--config-env`、
  `-c alias.p=push p` も外せず、`Bash(git:*)` の allow で通った。
- **修正**:
  - 判定用の解釈（`registry::route_for_rules`）が上の前置きを外し、パスはプログラム名にする。git のグローバル
    オプションは 1 語ずつ読む。書き換え用の `strip_git_global_opts` は変えていない。
  - 権限ルールが設定されていて実行内容を判定できない場合、Claude Code は書き換えずに確認を求める。
    Cursor の `preToolUse` と Gemini CLI では確認を強制できないため、理由を示してその呼び出しを止める。
    「判定できない」のは、文字列でコマンドを渡すシェル（`sh -c`、`bash -lc`）、後ろにコマンドが続く
    `eval`・`xargs`・`sudo` などの実行ラッパー、外せなかったオプション（`env -i`、`sudo -u`）、`find -exec`、
    知らない git のオプションと alias。スクリプトファイルの実行（`bash build.sh`、`source …`、`. …`）と、
    後ろに何もない `env`・`time` は含めない（最初はこれも含めていて、`Bash(*)` だけの設定でも `env` や
    `bash build.sh` に確認を求め、Gemini では止めていた）。
  - Git のグローバルオプションは、引用符やエスケープを含む値も 1 引数として読み取る。
  - deny が前置きを外した形にだけ当たるときは、ホストは書かれたままのコマンドで判定するので当てられない。
    Claude Code と Cursor には、フックから明示的に deny を返す（`permissions::deny_hidden_from_host`）。
    そのまま当たる形なら、これまでどおりホストに任せる。
- **テスト**: `tests/hook_permission_parity.rs` に 3 件（上の書き方 32 通りが allow にならない、見えない deny は
  deny を返す、ふつうの形は今までどおり書き換わる）。2 件は修正前のコードで失敗を確認。差分テスト
  （`gate_differential.rs`）に `Bash(*)` の場合と `time `・`! ` を足した（修正前のコードでも 3000 回では
  見つけられなかったので、上のテストが本体）。
- **未対応**: managed settings、Claude の `--disallowedTools`、Gemini のポリシーは読んでいない（監査の残り）。

### 2026-12-06 — 不正な UTF-8 で読み取りが止まる（コード監査 4/8）

- **問題 1**: 子プロセスの出力を `BufRead::lines().map_while(Result::ok)` で読んでいた。`lines()` は UTF-8 で
  ない行でエラーを返すので、最初のバイナリ行で読むのをやめていた。その後の出力は失われ（バイナリ行の後の
  pytest の失敗が出ない）、書き続ける子はパイプが詰まって SIGPIPE で死に、成功した実行が exit 141 になった。
- **修正 1**: `stream::lossy_lines` でバイト単位に読み、UTF-8 でない行は置換文字に変えて最後まで読む。
  1 行は `RAW_CAP`（10 MiB）までで、超えた分は読み捨てる（改行のない巨大な行でメモリが増えない）。
  `run_streaming` の stdout・stderr・stdin の読み取りをすべて置き換えた。
- **問題 2**: TOML フィルタの経路（`run_fallback`）は `.output()` で出力を丸ごとメモリに持っていた。監査では
  300 MB の出力で RSS が約 1.2 GB に達した。
- **修正 2**: `stream::capture_or_forward` で `RAW_CAP` まで保持し、超えたらそれまでの分を書き出して残りを
  そのまま流す。その場合フィルタはかけず、`[bdo] output exceeds 10 MiB — passed through unfiltered` を
  stderr に出す。終了コードは子のもの。出力先が閉じても子の出力は最後まで読む。
- **テスト**: `tests/invalid_utf8_output.rs`（偽の pytest・go・make）。4 件とも修正前のコードで失敗することを
  確認。`stream.rs` に `lossy_lines`（不正 UTF-8、CRLF、空行、改行なしの末尾、長い行）と
  `capture_or_forward`（上限内、上限超え、出力先が閉じた場合）の単体テスト。

### 2026-12-06 — `git diff`・`git show` が git の報告を隠す（コード監査 5/8）

- **問題**: どちらも git を複数回実行する（stat の実行と diff の実行）。
  - diff の実行の失敗（外部 diff ツールの失敗など）を見ずに exit 0 を返していた。
  - 失敗時は stderr しか出さなかった。`git diff --check` の空白エラーや `--exit-code` の差分は stdout に
    出るので消えていた（何も表示せず exit 1 や 2）。
  - `git show` は `--no-patch` を足した実行もするので、`--check`・`--name-only`・`--name-status` は git に
    拒否され（fatal、exit 128）、何も表示できなかった。
  - `git show --output=FILE` は実行のたびにファイルを書くので、最後の補助実行の stat が残っていた。
- **修正**: `--check`・`--name-only`・`--name-status`・`--raw`・`--exit-code`・`--quiet`・`--output` は
  1 回の git 実行でそのまま通す（`git_output_mode`）。素通しの経路は、失敗時も stdout を出し、git の終了コードを
  返す。diff の実行が失敗したら、git の stderr と終了コードを返す。
- **テスト**: `tests/git_show_diff_evidence.rs`（実 git）。7 件とも修正前のコードで失敗することを確認。
- **追加修正**: `diff --no-index` と `diff/show -z` は Git を 1 回だけ実行してバイト列をそのまま転送する。
  パッチ生成に失敗した場合は統計などを混ぜず、Git の標準出力・標準エラー・終了コードを返す。
  同じ回帰テストで、未登録ファイルの比較・途中出力を伴う失敗・NUL 区切りを実 Git と比較する。

### 2026-12-06 — 表示でのパニックと制御文字（コード監査 6/8）

- **問題**: レポートは bdo が書いたのではない文字列（履歴のコマンド、ファイル名、セッション ID）を表示する。
  - バイト位置で切っていたので、マルチバイト文字の途中で panic した。`gain --failures`（コマンド名を 47 /
    37 バイトで切る）、`find`（長いディレクトリ名の末尾 47 バイト）、`session`（ID の先頭 8 バイト）。
  - そのまま表示していたので、コマンドに含まれた ESC や BEL が端末を操作できた（画面消去、タイトル変更など）。
    `gain --failures`、`learn`、`discover`、`hook-audit`。
- **修正**: 切るのは文字単位にした。表示前に `utils::display_safe` で制御文字を `\u{1b}` のように見える形に
  置き換える（マルチバイト文字はそのまま）。
- **テスト**: `tests/display_safety.rs`（4 件とも修正前のコードで失敗することを確認）。`display_safe`、
  `learn`、`discover` の単体テスト。

### 2026-12-06 — 秘密情報のマスク漏れ（コード監査 7/8）

- **問題**: 追跡 DB・tee ファイル・フックのログに保存する前のマスク（`core/redact.rs`）に漏れがあった。
  - `Authorization` は Bearer・Basic・Token だけ。Digest、AWS4-HMAC-SHA256、ApiKey、スキームなし、
    `Proxy-Authorization` は残った。`X-Access-Key`・`X-Secret-Key`・`X-Session-Key` などの独自ヘッダーも。
  - URL は `user:password@` だけ。`https://<token>@host` と `?auth=`・`?apikey=` は残った。
  - 環境変数は `API_KEY`・`ACCESS_KEY`・`SECRET_KEY`・`PRIVATE_KEY` だけ。`STRIPE_KEY`・`DB_PASS`・
    `MYSQL_PWD` などは残った。
  - `sshpass -p`、`redis-cli -a`、curl の `--oauth2-bearer`・`-U`/`--proxy-user` は残った。
- **修正**: 上をすべてマスクする。`Authorization` は Cookie と同じく、スキーム名を残してヘッダーの残りを
  （引用符の中なら閉じ引用符まで、それ以外は行末まで）マスク。URL のユーザー情報だけのトークンは、英数字と
  `_` が 20 文字以上のときだけ（`git@`・`alice@` は残す）。`-p` はほとんどのツールでポートかフラグなので、
  `sshpass` と `redis-cli` に限る。
- **テスト**: `redact.rs` の単体テスト 6 件（すべて修正前のコードで失敗することを確認）。マスクしない例
  （`ssh://git@`、`?author=`、`MAX_TOKENS=4096`、`git log -p`、`ssh -p 2222` など）も確認する。
- **既知**: `PWD=/path` は以前から `pwd=` の代入ルールでマスクされる（今回は変えていない）。

### 2026-12-06 — 出力の偽装と上限なしの読み込み（コード監査 8/8 の前半）

- **問題**:
  - `bdo rspec` のテキスト出力は、行の途中にある `N examples, M failures` も要約とみなし、最初の 1 つで読むのを
    やめていた。テストが `0 examples, 0 failures` と表示すれば、本当の失敗と要約が消えた。
  - `bdo git log` はコミットの区切りに `---END---` を差し込んでいた。コミット本文にこの文字列と偽のヘッダー
    （任意のハッシュ・件名・作者）を書くと、別のコミットとして表示された。
  - `bdo dotnet test` は `*.csproj`・`Directory.Build.props`・`global.json` を、`bdo trust` とプロジェクトの
    フィルタ読み込みは `.bdo/filters.toml` を上限なしで読んでいた。FIFO なら書き手を待ち続けて止まった。
- **修正**:
  - rspec の要約は行頭の `N examples, M failures` だけ。要約で読むのをやめず、最後の要約を使う。
  - git log の区切りは NUL（`%x00`）。コミットメッセージには NUL を書けない。
  - これらのファイルは `bounded_read::read_text`（通常ファイルのみ、1 MiB まで、FIFO を待たない）で読む。
- **テスト**: `tests/forged_output_and_bounds.rs`（実 git のコミット本文、FIFO の csproj・global.json・
  filters.toml）と rspec の単体テスト 2 件。5 件とも修正前のコードで失敗することを確認。
- **追加修正**: `git log -z` の空の区切りを件数に数えない。RSpec のテキスト要約は標準の終了時刻行に
  続く候補が 1 件の場合だけ採用する。プロジェクトのフィルタはプレビュー・適用ともリンクを拒否し、
  プロジェクト内の通常ファイルだけを読む。

### 2026-12-07 — ツールのフォールバックと引数の受け渡し（コード監査 8/8 の後半）

- **問題**:
  - vitest・jest・prettier・biome・JS の lint・playwright は、ツールが PATH にないとき、ロックファイルを見て
    `yarn exec` か `pnpm exec` で実行していた。yarn はリポジトリの `yarnPath` のスクリプトを実行し、pnpm 10 は
    `packageManager` が指定する pnpm をダウンロードしうる。playwright は PATH に関係なく常にこの経路だった。
  - `bdo pip` は pip がなく uv があると `uv pip` を実行していた。uv はリポジトリの `uv.toml` や
    `[tool.uv]` を読むため、リポジトリがパッケージの取得元を決められた。
  - `bdo vitest` / `bdo jest` は位置に関係なくすべての `run` を落とし、`-t run a.test.ts` の意味が変わった。
    ユーザーの `--reporter`・`--reporters`・`--json` も捨てたため、CI の成果物が書かれなかった。
  - `bdo gh repo view` は bdo の `--json` をユーザーの引数の後ろに付けた。`--` の後ろでは位置引数になる。
    `--web`・`--jq`・`--template`・`--json`・`--branch` も bdo の要約に置き換えていた。
- **修正**:
  - ツールが PATH にないときは `npx --no-install` だけを使う（`node_modules/.bin` のものを実行し、取得しない）。
    `detect_package_manager` は不要になったので削除。
  - uv へのフォールバックは `UV_NO_CONFIG=1` で実行する。
  - vitest の `run` は先頭のものだけを落とす。ユーザーが出力形式（`--reporter*`・`--outputFile*`・`--json`）を
    指定したら bdo の JSON 出力を付けず、出力をそのまま表示する。
  - `gh repo view` は `--json` をユーザーの引数の前に置く。gh 自身の出力を求めるフラグはそのまま gh に渡す。
- **テスト**: `tests/tool_fallbacks_and_args.rs`（PATH の先頭に argv を記録する偽ツール）。6 件とも修正前の
  コードで失敗することを確認。`tests/gh_commands.rs` の引数順の期待値を更新。
- **追加修正**: `npx --no-install` も npm のプロジェクト設定を読むため、自動実行の対象は PATH 上の
  ツールに限定し、見つからなければ明示的に失敗する。`test --changed` の JS ランナーも同様。
  Vitest・Jest の `--` 以降は加工せずそのまま渡す。
- **追加修正 2**: hook は `npx vitest` などを `bdo vitest` に書き換えるため、PATH にないツールが失敗すると
  `node_modules/.bin` にだけあるツール（通常の構成）が動かなくなっていた。PATH の次に、現在のディレクトリから
  リポジトリのルート（`.git` のあるディレクトリ）までの `node_modules/.bin` を直接探す。npm は起動しないので
  `.npmrc` は読まない。

### 2026-12-07 — コマンド引数の無視と上書き（コード監査・低）

- **問題**:
  - `bdo find` は `-name`・`-iname`・`-type`・`-maxdepth` 以外の述語やオプション（`-user`、`-L`、`-xdev` など）を
    無視し、全ファイルを返していた。`-newer` や `-not` はエラーで止まっていた。
  - `bdo grep … -z` は rg に `-z` を渡していた。grep では NUL 区切りの入力、rg では圧縮ファイルの検索になる。
  - `bdo curl` は常に `-s` を付けるため、curl 自身のエラーメッセージも消えていた。
  - `bdo aws` は `--output=text` を認識せず `--output json` を足していた。専用ハンドラーはユーザーの
    `--output` を外して JSON にしていた（`--query Account --output text` が JSON になる）。
- **修正**:
  - find は自前の走査で答えられない引数なら本物の find を実行する。`-exec`・`-delete`・`-fprint` などの
    アクションは従来どおり拒否。
  - grep の `-z` は rg の `--null-data` に変換し、出力はそのまま表示。
  - curl はユーザーが `-s` を指定していなければ `-S` を足す。
  - aws はユーザーの `--output`・`--query` があれば汎用経路で実行し、そのまま渡す。
- **テスト**: `tests/low_command_args.rs`（PATH は argv を記録する偽ツールだけ）。5 件のうち 4 件が修正前の
  コードで失敗。残る 1 件は find のアクション拒否と自前走査の回帰テスト。
- **追加修正**: AWS は `--output`・`--query` を明示されたときに整形せず、標準出力・標準エラー・終了コードを
  そのまま返す。find は複数起点や同じ種類の述語の組み合わせをネイティブに任せる。grep は短いオプションの
  組み合わせにある `-z` だけを変換し、curl は値や `--` 以降の `-s` をサイレント指定として扱わない。
  同じ統合テストに回帰ケースを追加した。
- **追加修正 2**: grep の `-r` は再帰（値を取らない）だが、rg では `--replace <text>`。まとめ書きの `-rn` が
  rg に渡り、マッチ部分が `n` に置換されていた。まとめ書きの `r` は取り除き、`R`（リンクをたどる再帰）は
  rg の `--follow` にする。

### 2026-12-07 — 共有ディレクトリへの書き込みと集計（コード監査・低）

- **問題**:
  - データディレクトリがないとき、テレメトリのソルトと最終送信時刻を `/tmp/bdo/` に、HOME がないとき hook の
    監査ログを `/tmp/.local/share/bdo/` に書いていた。共有ディレクトリなので、他のユーザーが途中の
    ディレクトリやリンクを先に作れる。`telemetry forget` は同じ場合に `./bdo/history.db` を削除しようとした。
  - `bdo hook-audit` は監査ログを上限なしで読み、そこが FIFO なら止まった。
  - プロジェクト別の集計は、パスの `*`・`?`・`[` をエスケープせずに GLOB に入れていた。
  - テレメトリ用の `top_commands`・`low_savings_commands` は、プロキシしたプログラムのフルパス（ユーザー名を
    含む）を返しえた（送信先が組み込まれていないので実害はない）。
- **修正**: 共有ディレクトリへのフォールバックをやめ、書かない・送らない・消さない。監査ログは通常ファイル
  だけを、末尾 16 MiB まで読む。GLOB の特殊文字は 1 文字のクラスに入れる。コマンド名はディレクトリを除く。
- **テスト**: `tests/audit_log_bounds.rs`（FIFO と 17 MiB のログ。2 件とも修正前に失敗）、`tracking.rs` の
  単体テスト 2 件。

### 2026-12-07 — head/tail の改行、読めない設定ファイル（コード監査・低）

- **問題**:
  - フックの head/tail の書き換えの正規表現が `\s+` で、改行も区切りとして受け付けていた。シェルでは改行で
    コマンドが終わるので、`tail -n<改行>5 x` は `tail -n` と `5` という名前のプログラムの 2 つの実行になる。
    それが `bdo read x` 1 つに書き換えられ、許可されていた。
  - 存在するのに読めない設定ファイル（壊れた JSON、FIFO、1 MiB 超）は、無いものとして扱われていた。
    そのファイルの deny や ask が見えないまま、ほかのファイルの allow で許可していた。Gemini のプロジェクトの
    `.gemini/settings.json` も同じ。
- **修正**: head/tail の正規表現は `[ \t]+` にした。読めない設定ファイルが 1 つでもあれば allow を数えず、
  判定はホストに任せる（deny と ask はこれまでどおり効く）。警告を標準エラーに出す。
- **追加の修正**: 存在しないと確かめられたときだけ設定ファイルを無視する。リンク切れのファイルや
  `.claude`・`.gemini` ディレクトリのリンク切れ、リンクのループは「読めない」として扱う。Gemini のグローバル
  設定が読めないときも allow を数えない（フォルダーの信頼が分からないため）。Gemini のプロジェクト設定は
  `.claude` に頼らず、作業ディレクトリから git のルートまたはホームまでたどって探す。作業ディレクトリでも
  リポジトリのルートでもない祖先の設定は、制限には使うが allow には使わない。ホームとの比較は実パスで行う
  （HOME がリンク経由だと、グローバル設定をプロジェクトの設定と取り違えて allow が効かなかった）。
- **依存**: `cargo audit` が serde_json 1.0.149 の RUSTSEC-2026-0650（信頼できない入力の解析でスタック
  あふれ）と RUSTSEC-2026-0649（Map からの RawValue で検証が抜ける）を報告した（2026-12-06 公開）。
  1.0.157 に上げた。
- **テスト**: `tests/hook_newline_and_settings.rs`（改行 5 例、Claude の設定 3 例、Gemini のプロジェクト
  設定。3 件とも修正前に失敗）。追加の修正のテスト 5 件（リンク切れとループ、ディレクトリのリンク、
  Gemini のグローバル設定の破損、`.claude` のないワークスペース、リンク経由の HOME）も修正前に失敗。

### 2026-12-07 — 管理者の設定とホストのポリシー（コード監査・低）

- **問題**: フックが読むのはユーザーとプロジェクトの設定ファイルだけだった。Claude Code の managed settings、
  Gemini のシステム設定やポリシーの TOML にある deny は見えず、ユーザーの allow（例: `Bash(git:*)`）で
  `git push` を `bdo git push` に書き換えて許可していた。書き換えたあとのコマンドには、ホストの deny が
  一致しない。`allowManagedPermissionRulesOnly` でホストが無視するユーザーの allow も、bdo は数えていた。
- **修正**:
  - Claude: `managed-settings.json` と `managed-settings.d/*.json`（名前順、隠しファイルを除く）の deny・ask・
    allow を取り込む。`allowManagedPermissionRulesOnly` が false 以外なら、managed 以外の allow を数えない。
    サーバー管理設定のキャッシュ（`~/.claude/remote-settings.json`）と macOS の構成プロファイルは中身を
    読まず、あれば allow も ask も数えない（書き換えずにホストに任せる）。
  - WSL では、Claude Code が Windows 側の managed settings（`/mnt/c/Program Files/ClaudeCode`）を
    `/etc/claude-code` より先に使うことがある（`wslInheritsWindowsSettings`。本体 2.1.191 のコードで確認、
    文書にはない）。そこに設定ファイルがあれば書き換えない。macOS のユーザーごとのプロファイルは、
    ユーザー名（本体はパスワードデータベースから取る）に頼らず、`/Library/Managed Preferences` の
    すべてのサブディレクトリで探す。
  - ユーザーの設定とサーバー管理設定のキャッシュは `CLAUDE_CONFIG_DIR`（既定は `~/.claude`）の下を見る
    （本体と同じ）。`allowManagedPermissionRulesOnly` のときは managed 以外の deny と ask も数えない。
    書き換えないときは、展開（`"$X"`）から出る Ask も Default にする。
  - 読めない設定ファイルがあるときも、allow に加えて ask を数えない（ask の書き換えでも、見えない deny を
    すり抜けるため）。
  - Gemini: システム設定とシステムの既定値（`GEMINI_CLI_SYSTEM_SETTINGS_PATH`・`..._DEFAULTS_PATH` を含む）の
    deny と ask を取り込む。配列のマージの仕方が文書にないので、どちらかがあれば allow は数えない。ユーザーと
    管理者のポリシーの TOML、設定の `policyPaths`・`adminPolicyPaths` があるときも同じ。ワークスペースの
    ポリシーは Gemini 側で無効なので見ない。
  - コマンドラインのルール（`--disallowedTools`・`--settings`・`--admin-policy`）と Windows のレジストリは
    見えない。README に書いた。
- **テスト**: `permissions.rs` の単体テスト 10 件、`tests/hook_managed_settings.rs`（6 件）。

### 2026-12-13 — `node --test` の TAP 出力（履歴の分析から）

- **きっかけ**: 履歴の DB を集計すると、`npm test` が proxy 経由で 1,550 万、フィルター経由でも 680 万トークン
  （削減 1.4%）で、最大の取りこぼしだった。中身は Node 標準のテストランナー（`node --test`）。
- **原因**: Node 22 以前は、出力先が端末でないとき TAP 形式（`ok 1 - 名前`、`# Subtest:`、YAML ブロック）で
  出す。#96 のフィルターは spec 形式（`✔`、`ℹ tests`）しか見ていなかった。加えて npm のフィルターが、
  10 文字未満で `...` を含む行を進捗表示として捨てており、TAP の YAML ブロックの終端（`  ...`）も消していた
  （失敗の詳細のブロックも終端を失っていた）。
- **修正**: `node_test_filter.rs` に TAP を追加。通ったテストは、`ok` の行、その `# Subtest:` の行、所要時間
  だけの YAML ブロック、中身がすべて通ったグループの計画行（`    1..N`）を隠す。失敗、SKIP・TODO、ログの
  コメント行、集計は残す。`TAP version 13` と `# tests N` の両方がある出力だけが対象。npm のフィルターは
  `...` だけの行を残す。
- **実測**: samuraidash の `npm test`（Node 20.19、1,068 件）で 249,908 → 6,130 バイト（97.5% 減）。
  修正前のフィルターでは 243,532 バイト（2.5% 減）だった。
- **残り**: `bdo proxy` は設計上フィルターしないので、Codex が `bdo proxy npm test` と打つ限り効かない
  （次の PR で Codex 向けの指示を直す）。`node --test` を直接打った場合（`bdo node` はない）も対象外。

### 2026-12-13 — Codex が `bdo proxy` を常用する（履歴の分析から）

- **きっかけ**: 履歴の入力トークン 1 億 3,500 万のうち 63%（9,110 万）が `bdo proxy` 経由で、削減はゼロ。
  その 8 割（7,530 万）が Codex。12 月は Codex の入力 4,900 万に対して削減 340 万（約 7%）。同じ月の
  Claude は約 69%。`rg`（フィルターなら 90.9% 減）、`cat`・`head`・`tail`（69.5% 減）、`npm test` まで
  proxy で実行していた。
- **原因**: Codex にはフックがなく、`AGENTS.md` の指示だけで動く。指示は「常に `bdo` を付ける」と、
  メタコマンドとしての `bdo proxy <cmd>`（フィルターなしで実行）を並べていただけだった。
- **修正**: `hooks/codex/bdo-awareness.md` を書き直した。素の `bdo` はどのコマンドにも使えること（知らない
  コマンドはそのまま実行する）、`cat`・`head`・`tail` の代わりに `bdo read`、検索は `bdo rg` を例に挙げ、
  `bdo proxy` は「フィルター後の出力に必要なものが欠けていた 1 回の再実行」に限ると書いた。メタコマンドの
  一覧から proxy を外した。
- **ほかのエージェント**: 同じ `bdo proxy <cmd>` の行が Claude（`bdo-awareness.md` と `init.rs` の
  `BDO_INSTRUCTIONS`）、Copilot（`bdo-awareness.md` と `COPILOT_INSTRUCTIONS`）、Cline・Kilo Code・
  Windsurf・Antigravity（`rules.md`）にもあった。Claude も履歴では proxy を 12,469 回（1,550 万トークン）
  使っている。メタコマンドの一覧から外し、「フィルターを切るので削減はゼロ。欠けていたものがあった 1 回の
  再実行だけに使う」という 2 行に替えた。ルール型の 4 つには「素の `bdo` はどのコマンドにも使える」も足した。
- **反映**: 既存の利用者は `bdo init -g --codex` を再実行すると `AGENTS.md` のブロックが置き換わる。ほかの
  エージェントも、それぞれの `bdo init` を再実行すると、内容の違いを見て置き換わる。
- **残り**: proxy 経由で削減できないもの（`ps -axo` 810 万、`curl` の HTML 590 万、`git show REV:file`
  1,380 万）は別途。効果は次の履歴で確かめる。

### 2026-12-13 — `node --test` の直接実行、`bdo init -g` の表示（履歴の分析から）

- **`node --test` の直接実行**: 履歴では proxy 経由で 480 万トークン。bdo に `node` コマンドはなく、
  `bdo node --test …` は「知らないコマンド」としてそのまま実行されていた。フォールバックの中で、プログラムが
  `node` で、Node 自身のオプション（最初の非オプションまたは `--` の手前）に `--test` があり `--watch` がない
  場合だけ、`npm test` と同じフィルター（`node_test_filter`）に通す。スクリプトの引数の `--test` や、ほかの
  `node` の使い方は今までどおり。値を別の語で取るオプション（`--require x`）の後ろの `--test` は拾わないが、
  その場合はフィルターしないだけ。利用者の TOML フィルターが一致すればそちらが先。
- **フック**: `^node\s+--test(\s|$)` を `bdo node` に書き換えるルールを追加。
- **`bdo init -g` の表示**: 「Bushido.md (10 lines)」は固定の文字列で、実際は 29 行だった。「@Bushido.md
  reference added」は、参照がすでにあっても出ていた。実際の行数と、追加したか・すでにあったかを出す。
- **テスト**: `tests/node_test_direct.rs`（偽の node。4 件のうち、隠す動作の 1 件が修正前に失敗）、
  `node_cmd.rs` と `init.rs` の単体テスト。実機では Node 24.22 の spec 形式と `--test-reporter=tap` で確認。
