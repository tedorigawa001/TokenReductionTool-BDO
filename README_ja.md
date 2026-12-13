<p align="center">
  <img src="logo.svg" alt="BDO (Bushido) Logo" width="600">
</p>

<p align="center">
  <strong>LLM トークン消費を 60-90% 削減する高性能 CLI プロキシ</strong>
</p>

<p align="center">
  <a href="https://github.com/tedorigawa001/TokenReductionTool-BDO/actions"><img src="https://github.com/tedorigawa001/TokenReductionTool-BDO/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/tedorigawa001/TokenReductionTool-BDO/releases"><img src="https://img.shields.io/github/v/release/tedorigawa001/TokenReductionTool-BDO" alt="Release"></a>
  <a href="https://opensource.org/licenses/Apache-2.0"><img src="https://img.shields.io/badge/License-Apache_2.0-blue.svg" alt="License: Apache 2.0"></a>
</p>

<p align="center">
  <a href="https://github.com/tedorigawa001/TokenReductionTool-BDO">ウェブサイト</a> &bull;
  <a href="#インストール">インストール</a> &bull;
  <a href="docs/guide/resources/troubleshooting.md">トラブルシューティング</a> &bull;
  <a href="docs/contributing/ARCHITECTURE.md">アーキテクチャ</a>
</p>

<p align="center">
  <a href="README.md">English</a> &bull;
  <a href="README_ja.md">日本語</a>
</p>

---

bdo はコマンド出力を LLM コンテキストに届く前にフィルタリング・圧縮します。単一の Rust バイナリ、依存関係ゼロ、オーバーヘッド 10ms 未満。

## トークン節約（30分の Claude Code セッション）

| 操作 | 頻度 | 標準 | bdo | 節約 |
|------|------|------|-----|------|
| `ls` / `tree` | 10x | 2,000 | 400 | -80% |
| `cat` / `read` | 20x | 40,000 | 12,000 | -70% |
| `grep` / `rg` | 8x | 16,000 | 3,200 | -80% |
| `git status` | 10x | 3,000 | 600 | -80% |
| `cargo test` / `npm test` | 5x | 25,000 | 2,500 | -90% |
| **合計** | | **~118,000** | **~23,900** | **-80%** |

## インストール

### Homebrew

```bash
brew tap tedorigawa001/tap
brew trust --formula tedorigawa001/tap/bushido
brew install bushido
```

formula 名はクレート名の `bushido` です(インストールされるコマンドは `bdo`)。

> **`brew upgrade` でバージョンが上がらない場合**: 最近の Homebrew は信頼されていない
> サードパーティのタップを `brew update` の対象から**エラーを出さずに**外します。
> 上の `brew trust` を一度実行してから `brew update && brew upgrade bushido` してください。

### クイックインストール（Linux/macOS）

```bash
curl -fsSL https://raw.githubusercontent.com/tedorigawa001/TokenReductionTool-BDO/refs/heads/main/install.sh | sh
```

インストーラは常にアーカイブの SHA-256 を確認します。認証済みの GitHub CLI（`gh auth login`）があれば、
さらにビルド出所（このリポジトリのリリースワークフローがそのタグからビルドしたこと）を検証し、
一致しなければインストールを拒否します。`gh` がない場合は警告してチェックサムのみで続行します。
`BDO_VERIFY_ATTESTATION=require` で出所検証を必須に、`BDO_VERIFY_ATTESTATION=0` で省略できます。

### Cargo

```bash
cargo install --git https://github.com/tedorigawa001/TokenReductionTool-BDO
```

### 確認

```bash
bdo --version   # "bdo 0.51.11" と表示されるはず
bdo gain        # トークン節約統計が表示されるはず
```

## クイックスタート

```bash
# 1. Claude Code 用フックをインストール（推奨）
bdo init --global

# 2. Claude Code を再起動してテスト
git status  # 許可ルール（例: Bash(git status:*)）があれば bdo git status に書き換え
```

## 仕組み

```
  bdo なし：                                       bdo あり：

  Claude  --git status-->  shell  -->  git          Claude  --git status-->  Bushido  -->  git
    ^                                   |             ^                      |          |
    |        ~2,000 tokens（生出力）     |             |   ~200 tokens        | フィルタ |
    +-----------------------------------+             +------- （圧縮済）----+----------+
```

4つの戦略：

1. **スマートフィルタリング** - ノイズを除去（コメント、空白、ボイラープレート）
2. **グルーピング** - 類似項目を集約（ディレクトリ別ファイル、タイプ別エラー）
3. **トランケーション** - 関連コンテキストを保持、冗長性をカット
4. **重複排除** - 繰り返しログ行をカウント付きで統合

## コマンド

### ファイル
```bash
bdo ls .                        # 最適化されたディレクトリツリー
bdo read file.rs                # auto: 軽い整理と大きいソースのスマート短縮
bdo read file.rs -l none        # 正確な全文が必要なとき
bdo read file.rs -l aggressive  # 強めの整理（boilerplate をより多く除去）
bdo read file.rs -l outline     # シグネチャのみ — 全 fn/struct/trait、本体は省略
bdo map src/                    # リポジトリ地図: ディレクトリ配下全ファイルのトップレベル署名
bdo smart file.rs               # 2行の技術要約
bdo find "*.rs" .               # コンパクトな検索結果
bdo grep "pattern" .            # ファイル別グループ化検索
```

`find`/`grep` は常に総数を表示し、表示が打ち切られた場合は `+N more — use --all …` 行を出すため、マッチが無言で落ちることはありません。`--all` で全上限（件数および grep の per-file 上限）を解除します。

#### コードマップ（`bdo map`）

ディレクトリ全体の API 全体像を一発で取得します。各ファイルのトップレベル宣言だけを示し、関数本体は省略。全ファイルを読む（=トークンを払う）ことなく、エージェントに新しいコードベースを把握させるのに最適です。

```console
$ bdo map src/core
runner.rs
  pub fn run(cmd: Command, tool_name: &str, args_display: &str, mode: RunMode<'_>, opts: RunOptions<'_>) -> Result<i32> { … }
  pub struct RunOptions<'a> { … }
  pub enum RunMode<'a> { … }
stream.rs
  pub trait StreamFilter { … }
  pub fn run_streaming(cmd: &mut Command, stdin_mode: StdinMode, stdout_mode: FilterMode<'_>) -> Result<StreamResult> { … }
…
— 16 files, 245 signatures (full source: 9,188 lines)
```

このリポジトリでは **約74,000トークンのソースを約3,500トークンで表現**（約95%削減）し、トップレベル API は完全に保持します。Rust / Go / JS・TS / C / C++ / Java / Python に対応、`.gitignore` を尊重します。

`bdo map --changed` は git の変更セットだけにマップを絞ります（`--against origin/main` でブランチ全体の差分）。触った API 面だけを見られ、`bdo review` と併用すると便利です。

`bdo map --grep <PATTERN>` は正規表現に一致する署名だけを残します。「`Tracker` はどこで定義され、何が受け取り・返すか」が1コマンドで分かります（`(?i)` で大文字小文字を無視、`^pub` で公開 API のみ）。見つけたファイルは `bdo map <file>` や `bdo read <file> -l outline` で掘り下げられます。

Python では関数本体を `…` マーカーで省略（`{ … }` に相当）、`async def` も `def` と同様に処理、複数行シグネチャは1行に折りたたみます:

```python
async def run(task: Task, retries: int = 3) -> Result: …
class Config: …
```

#### 変更レビュー（`bdo review`）

変更セットを人間 + エージェント向けに一発要約します。`git status`・`rg`・`cargo test` を手で組み合わせていた作業を1コマンドに:

```console
$ bdo review                 # 作業ツリーの変更（既定）
$ bdo review --against origin/main   # ref に対するブランチ全体の差分

bdo review — 3 changed file(s) (uncommitted)

CHANGED
  M  src/core/filter.rs
  ?? src/cmds/system/review.rs

⚠ ARTIFACTS (0)
  ✓ none
⚠ STALE MARKERS (1) — verify before commit
  scripts/x.sh:27  broken install URL (blob serves HTML)

🧪 SUGGESTED TESTS
  cargo test -- filter review
```

紛れ込んだ生成物（`__pycache__`・`target/`・`.bak` 等）、高シグナルな stale マーカー（旧名・壊れた install URL）、変更 Rust ファイルに対応する inline テストモジュールを検出します。

#### 残骸監査（`bdo stale`）

`bdo review` が変更セットを見るのに対し、`bdo stale` は **tracked tree 全体**の残骸（git に紛れ込んだ生成物・旧名・壊れた install URL 等）を監査し、見つかれば**非ゼロ終了**します（CI ゲートに利用可）。`bdo stale <path>` でスコープ可。**docs↔impl のズレ**も検出します — markdown 中の `` `bdo <cmd>` `` 参照が `bdo --help` に実在しないコマンドを指していれば検出（clap の実定義と突合するため、このチェック自体がドリフトすることはありません)。残骸を*記録している*ファイル（CHANGELOG や rename 台帳など）は `.bdostaleignore`（gitignore 風 glob）で除外できます。1 行だけ除外したい場合は、その行のどこかに `bdo-stale-ignore` を含めてください（`#`/`//`/`<!-- -->` などコメント構文は問いません）。

#### プリマージ・ゲート（`bdo ci`）

`bdo ci` は上記3つを1コマンドのゲートにまとめ、**単一の終了コード**を返します — `bdo review`（変更サマリ・情報のみ）＋ `bdo stale`（tree 全体の残骸）＋ `bdo test --changed`（変更セットのテスト）。軽い検査を先に、遅いテストを最後に実行しますが、**先の失敗に関わらず全ステージを走らせる**ので、1回で全ブロッカーが見えます（`bdo ci --against origin/main` でブランチ全体の差分に対して実行）。ゲートはいずれかのゲーティング段が失敗すれば非ゼロ終了し、テストの実終了コード（例: cargo の `101`）を残骸ゲートの `1` より優先して保持します。

### Git
```bash
bdo git status                  # コンパクトなステータス
bdo git log -n 10               # 1行コミット
bdo git diff                    # 圧縮された diff
bdo git push                    # -> "ok main"
```

### テスト
```bash
bdo jest                        # Jest コンパクト
bdo vitest                      # Vitest コンパクト
bdo pytest                      # Python テスト（-90%）
bdo go test                     # Go テスト（-90%）
bdo test <cmd>                  # 失敗のみ表示（-90%）
bdo test --changed              # 変更した Rust ファイルのテストだけ実行（+ --against <ref>）
```

`bdo test --changed` は git の変更セットから `cargo test -- <stems>`（ファイル stem = inline テストモジュール。例: `src/core/outline.rs` → `outline`）を導出し、対象だけを失敗のみ表示で実行します。`bdo review` / `bdo map --changed` と併用すると便利です。

### ビルド & リント
```bash
bdo lint                        # ESLint ルール別グループ化
bdo tsc                         # TypeScript エラーグループ化
bdo cargo build                 # Cargo ビルド（-80%）
bdo ruff check                  # Python リント（-80%）
```

### 分析
```bash
bdo gain                        # 節約統計
bdo gain --graph                # ASCII グラフ（30日間）
bdo discover                    # 見逃した節約機会を発見
```

### 生出力（`--raw` / `BDO_RAW=1`）

チェックサムや正確な件数など、削減されていない出力そのものが必要な時は、全コマンド共通の
スイッチ1つで取れます。

```bash
bdo --raw git log            # `git log` とバイト単位で同一、終了コードも同じ
bdo --raw read src/main.rs   # ファイル全文
BDO_RAW=1 bdo cargo test     # 環境変数版（セッション全体に効かせる時など）
```

同名の実コマンドがあるもの（`git`・`ls`・`cargo`・`grep` など）は引数を変えずにそのコマンドを
実行し（`grep` が PATH に無い Windows のネイティブシェルでは、`bdo --raw grep` は同じ検索を
ripgrep で行い、全一致を省略せず `file:line:content` で出します）、`err`/`test`/`summary` は
包んでいるコマンドを、`read` は全文を出します。`gain`・`map`
など bdo 固有のコマンドは通常どおり動きます。`--raw` は**サブコマンドの前**に置いてください
（後ろに置くと、包まれたコマンド自身の引数になります）。`BDO_RAW=1` は位置を問わず、hook の
書き換えにも影響しません。従来の `bdo read -l none`・`BDO_NO_TOML=1`・`bdo proxy` も引き続き
使えます。

### 静音モード（`BDO_QUIET=1`）

`BDO_QUIET=1` で、bdo 自身が stderr に出す補助メッセージを止められます。対象は `bdo read`
後の「reduced view — full raw content: …」ヒント、1日1回の「hook 未インストール / 古い」
リマインダー、「--raw has no effect」の注記です。コマンドの出力・エラー・包んだコマンド自身の
stderr・bdo の異常を知らせる警告（フィルタの panic、hook の整合性チェック失敗）・
`[full output: …]` の案内は止まりません。

## ドキュメント

- **[troubleshooting.md](docs/guide/resources/troubleshooting.md)** - よくある問題の解決
- **[INSTALL.md](INSTALL.md)** - 詳細インストールガイド
- **[ARCHITECTURE.md](docs/contributing/ARCHITECTURE.md)** - 技術アーキテクチャ

## ライセンス

Apache 2.0 ライセンス - 詳細は [LICENSE](LICENSE) を参照。

## 免責事項

詳細は [DISCLAIMER.md](DISCLAIMER.md) を参照。
