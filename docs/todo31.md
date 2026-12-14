# TODO (Part 31)

> **運用ルール** ([docs/todo.md](todo.md) と同一): 各タスクには **やろうとしたこと / 現在地 / 詰まっている箇所** を必ず書く。完了タスクは ADR か仕組みに反映後、このファイルから削除する。過去の経緯は git log で追跡可能。
>
> **本ファイルの位置付け**: **新規タスクの追加先** (2026-12-11 から)。[docs/todo30.md](todo30.md) が 42.8KB で、順位 646〜648 を起票すると閾値 51,200 B を超えるため新設した。50KB に到達するまでは本ファイルへ追加する。
>
> **推奨実行順序**: 全タスク横断のサマリーは [docs/todo-summary.md](todo-summary.md#recommended-order-summary) を参照。

---

## exe の出どころと実行の安全性 (2026-12-11)

> 2026-12-11、順位 637 の push で、nextest が `target/debug/deps/cli_stale_branch_scan-*.exe` を起動できず (`os error 5`) 止まった。Windows の「保護の履歴」に記録は無く、原因は未特定。調べる途中で Claude がその exe を直接起動しかけ、ユーザーが止めた。exe が自前のビルドか外から来たものか、ファイルからは区別できないことが問題になった。
>
> ユーザーが想定する脅威は、外から取得した exe・エージェントによる実行・依存の汚染の 3 つである。PC そのものの乗っ取りは対象外とした (手元の署名では防げず、PC の外での検証と検出に頼るしかない)。手元での署名は、鍵が PC 上にあり、署名する前の材料もすり替えられるので採らない。`.claude/` の exe に出どころとハッシュを記録する案は、この PC の `.claude/` は手元のビルドだけで、出どころの印は ADR-082 の `.fingerprint` (手元の deploy) と `BUILD_INFO` (nightly) が既に持つため起票しない。

### 順位 646: nightly release の exe に artifact attestation を付け、置く前に検証する

> **動機**: クラウドの環境は nightly release の exe を取ってきて `.claude/` に置く (`scripts/cloud-setup.sh`、`scripts/place-release-binaries.mjs`)。検証は同じ release に上げた `.sha256` だけで、確かめられるのは「ダウンロードが壊れていないか」までである。「このリポジトリの CI が作ったか」は確かめられない。しかも `.sha256` が取れなければ検証を飛ばして先へ進む (fail-open)。
>
> **由来**: `[improvement]`。
>
> **種類**: Tier 2 — release workflow と配置の検証の追加。工数 M。
>
> **参照**: `.github/workflows/release-binaries.yml` (`permissions` L51、`sha256sum` L141、`gh release upload` L159)、`scripts/cloud-setup.sh` (checksum の検証 L137-150)、[ADR-063](adr/adr-063-linux-portability-release-binaries.md)、[ADR-043](adr/adr-043-security-gates-fail-closed.md)

#### 設計決定

- 署名の鍵を手元の PC に置かない。GitHub の artifact attestation (`actions/attest-build-provenance`) を使い、鍵は GitHub 側が持つ
- 検証できなければ置かない (fail-closed)。`.sha256` が取れないときに先へ進む今の経路も、同じ判断で見直す
- 着手時判断: クラウドの環境で `gh` が使えて認証されているかを確かめる。使えなければ、attestation の bundle を release に一緒に上げて別の手段で検証するかを決める

- [ ] release workflow で、tar に attestation を付ける (`id-token: write` と `attestations: write` の権限を足す)
- [ ] cloud-setup で、置く前に `gh attestation verify --repo <本リポジトリ> --signer-workflow <本リポジトリ>/.github/workflows/release-binaries.yml` を通す。通らなければ置かずに失敗させる。`--repo` だけでは、同じリポジトリの別の workflow が付けた attestation も通ってしまう
- [ ] 改ざんした tar で検証が落ちることを確かめる
- [ ] release workflow 以外の workflow が付けた attestation で検証が落ちることを確かめる
- [ ] ADR-063 に、検証の方式と fail-closed の判断を書く

#### 完了基準

- このリポジトリの release workflow が作った tar でなければ、クラウドの環境の `.claude/` に置かれない。同じリポジトリでも、別の workflow が attestation を付けた tar は置かれない

### 順位 647: `target/` のビルド成果物を、エージェントが直接起動するのを止める

> **動機**: 2026-12-11、nextest が起動できなかったテストバイナリを、Claude が原因を調べるために Bash から直接起動しかけた。`target/` の exe は cargo が作る使い捨ての成果物で、ファイルからは出どころを確かめられない。エージェントがそれを直接起動する正規の理由は無く、テストは cargo / nextest 経由で走らせれば足りる。
>
> **由来**: `[improvement]`。
>
> **種類**: Tier 1 — preset の追加。工数 S。
>
> **参照**: `src/hooks-pre-tool-validate/src/presets/safety/` (`polling_exe.rs` など既存の preset)、`src/hooks-pre-tool-validate/src/presets/mod.rs` (`KNOWN_PRESET_NAMES`)、`.claude/hooks-config.toml`、[ADR-093](adr/adr-093-inert-text-stripping-for-jj-presets.md)

#### 背景

2026-12-11 に確かめた。takt の facet、ADR の手順、`package.json` に、`target/` の exe を Bash から直接起動させるものは無い。CI の workflow は `master-ref/target/release/` の exe を直接起動するが、hook の対象外である。`.claude/*.exe` を直接起動する使い方 (`cli-pr-monitor --monitor-only` など) は対象にしない。

#### 設計決定

- Bash と PowerShell の両方で、コマンドとして起動するパスが `target/` (区切りは `/` と `\` の両方) の下にあれば止める。`cargo` / `cargo nextest` などの引数にパスが出てくるだけの場合は止めない
- 止めたときの案内文は、cargo / nextest 経由の走らせ方を示す。案内文のコマンドが他の preset に止められないことは、`src/hooks-pre-tool-validate/src/presets/message_commands_tests.rs` の `SUGGESTED` に行を足して確かめる (足さないと `every_message_has_a_row` が落ちる)
- 着手時判断: 既定で有効にするか (templates にも入れるか) を決める

- [ ] preset を足し、`KNOWN_PRESET_NAMES` と `.claude/hooks-config.toml` に載せる
- [ ] 止める形 (相対パス・絶対パス・`./`・`&` による PowerShell の起動) と、止めない形 (cargo の引数、`-m` の値や heredoc の本文の中の文字列) をテストで固定する

#### 完了基準

- エージェントが `target/` の exe を Bash / PowerShell から直接起動すると、cargo 経由を案内して止まる

### 順位 648: Rust の依存の出どころと既知の脆弱性を、CI で検査する

> **動機**: `build.rs` や proc macro はビルドの時に任意のコードを実行できるので、依存が汚れていればビルドした exe の出どころを保証しても意味が無い。本リポジトリには依存の検査が無い (`deny.toml` も、CI の audit も無い)。2026-12-11 時点の `Cargo.lock` は 216 パッケージで、workspace 内の path 依存を除いてすべて crates.io から来ている。
>
> **由来**: `[improvement]`。
>
> **種類**: Tier 2 — CI の検査の追加。工数 S-M。
>
> **参照**: `Cargo.lock`、`.github/workflows/ci.yml`、[ADR-065](adr/adr-065-ci-matrix-cross-os-regression.md)

#### 設計決定

- `cargo-deny` を使う。検査は `sources` (crates.io 以外の registry と git 依存を拒否) と `advisories` (RustSec の既知の脆弱性) から始める。`licenses` と `bans` は範囲外
- 実行場所は CI とする。push gate に入れると、advisory の DB を取りに行くぶん push が遅くなる (ADR-092 の CI 時間の SLI も見る)
- 着手時判断: npm 側の依存 (`pnpm-lock.yaml`) の検査を同じタスクで扱うか、別に起票するかを決める

- [ ] `deny.toml` を置き、CI に job を足す
- [ ] git 依存を足すと検査が落ちることを確かめる
- [ ] 既存の advisory が出たら、個別に対処するか理由を付けて ignore する

#### 完了基準

- crates.io 以外から来る依存と、既知の脆弱性を持つ依存が、CI で検出される
