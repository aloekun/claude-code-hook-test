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
>
> 順位 647 (エージェントによる `target/` の exe の直接起動) は 2026-12-14 に完了した。preset `target-exe-block` を足し、本リポジトリの config でだけ有効にした (派生プロジェクトでは `target/` から自分の CLI を動かすのが正規の使い方なので既定にしない)。
>
> 順位 648 (依存の出どころと既知の脆弱性の検査) は 2026-12-18 に完了した。CI に `deps` job を足し、Rust は cargo-deny の sources と advisories (`deny.toml`)、npm は lockfile の resolution と `.npmrc` の検査 (`scripts/check-npm-sources.mjs`) と `pnpm audit` で見る。npm 側は着手時判断で同じ PR に含めた。着手時に出ていた advisory (Rust 11 件、npm 97 件) は依存の更新で解消し、npm の katex (low) の 1 件だけを理由付きで ignore した (`pnpm-workspace.yaml`)。`vite` は vitest の peer 依存として自動で入っていたが、`pnpm update` では advisory の範囲 (8.3.0) から上がらなかったので、直接の devDependency として 8.4.4 に固定した。vitest を上げるときは、vite も peer の範囲に合わせて揃える。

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

---

## push gate の PR サイズ検査 (2026-12-18)

### 順位 649: PR サイズの検査で、lockfile の差分を数えない

> **動機**: 2026-12-18、順位 648 の push が `pr_size_check` で止まった (2408 行、block_threshold 1500)。うち約 2100 行は依存の更新で出た `Cargo.lock` (786 行) と `pnpm-lock.yaml` (1319 行) の差分で、手で書いた変更は約 300 行だった。lockfile の差分は依存を更新すれば機械的に出るもので、レビューの負担を表さない。PR を分けても依存を更新する側の PR が単独で上限を超えるので、分割では解けない。今は `PR_SIZE_CHECK_OVERRIDE=1` で検査ごと外すしかなく、手で書いた変更の大きさも見なくなる。
>
> **由来**: `[improvement]`。
>
> **種類**: Tier 2 — push gate の検査の調整。工数 S。
>
> **参照**: `src/cli-push-runner/src/stages/pr_size_check.rs` (`run_pr_size_check` が `jj diff --stat` の合計行を数える)、`push-runner-config.toml` の `[pr_size_check]`

#### 設計決定

- `Cargo.lock` と `pnpm-lock.yaml` の差分を合計から除く。除いた行数はログに出す (何を数えなかったかを見えるようにする)
- 着手時判断: 除くファイルを固定の一覧にするか、`[pr_size_check]` の設定で列挙するか。派生プロジェクトの lockfile (`package-lock.json` など) も扱うかで決める

- [ ] lockfile の差分を除いて数える
- [ ] lockfile だけが大きい差分で止まらず、手で書いた変更が大きい差分では今までどおり止まることをテストで固定する

#### 完了基準

- 依存の更新で lockfile の差分が大きくなっても、手で書いた変更が上限内なら `PR_SIZE_CHECK_OVERRIDE=1` なしで push できる
