# TODO (Part 30)

> **運用ルール** ([docs/todo.md](todo.md) と同一): 各タスクには **やろうとしたこと / 現在地 / 詰まっている箇所** を必ず書く。完了タスクは ADR か仕組みに反映後、このファイルから削除する。過去の経緯は git log で追跡可能。
>
> **本ファイルの位置付け**: **新規タスクの追加先** (2026-11-23 から)。[docs/todo29.md](todo29.md) が 50,897 B (閾値 51,200 B まで残り約 300 B) に達し、週次レビュー (2026-11-23) の採用分を収める余地が無かったため新設した (WR-2026-11-23-T04)。50KB に到達するまでは本ファイルへ追加する。
>
> **推奨実行順序**: 全タスク横断のサマリーは [docs/todo-summary.md](todo-summary.md#recommended-order-summary) を参照。

---

## 週次レビュー採用 (2026-11-23)

### 順位 628: scope guard の allowlist を、finding のファイルと PR の diff の対象ファイルの積集合にする

> **動機**: scope guard の allowlist は CodeRabbit コメント本文の `file` 列から作られ、その本文は PR 作成者が文言を注入できる。順位 622 でハーネス設定と CI 定義は拒否リストで守ったが、それ以外の場所 (たとえば PR と無関係な `src/` のファイル) は、finding が指せば fix が書き換えても通る。PR の diff に無いファイルを allowlist から外せば、注入で広げられる範囲を PR 自身の変更に閉じ込められる。
>
> **本タスクの位置づけ**: 順位 622 の設計決定 (b) を切り出した (2026-11-24、622 の着手時のヒアリング)。拒否リスト (a) で主な攻撃経路は塞いだので、(b) は実績の確認を済ませてから入れる
>
> **参照**: `src/lib-scope-guard/src/lib.rs` (`find_out_of_scope`)、`src/cli-pr-monitor/src/stages/scope_guard.rs` (`allowlist_from_findings`)、`src/cli-fix-push-gate/src/inputs.rs`、[ADR-054](adr/adr-054-prompt-injection-trust-boundary-defense.md) § 追記 (2026-11-24)

#### 背景

ADR-054 の「欠点 / 留意点」は、正当な修正が別ファイルの連動修正を要する場合の過剰 block を挙げ、緩和として PR diff のファイルを allowlist に**足す**案を書いている。本タスクは逆向きに**絞る**案なので、過剰 block が増える側に働く。

#### 設計決定

- PR の diff の対象ファイルは post-pr 経路なら `jj diff -r <base>..<pre_takt_cid> --summary`、CI 経路なら git diff から取る。どちらも `lib_scope_guard` に積集合の関数を置いて共有する

- [ ] 着手時判断: `.takt/runs/` の過去の post-pr fix を調べ、PR の diff に無いファイル (テストの追加など) を直した例があるかを確かめる。あれば、テストファイルなどを例外にするか、(b) を見送るかを決める
- [ ] 積集合を両経路に入れ、PR の diff に無いファイルを指す finding に従った fix が scope 外になるテストを足す

#### 完了基準

- PR の diff に無いファイルへの fix が、finding が指していても enforce mode で block される
- post-pr 経路と CI 経路が同じ積集合の関数を通る

### 順位 624: ファイル長と関数長の閾値を、hook の定数を持ち主にして揃える

> **動機**: ファイル長と関数長の閾値が層によって違う。hook (`hooks-post-tool-comment-lint-rust` の `file_length.rs`) は 800 行まで通し、メッセージには「200-400 行が目安」と書く。takt builtin の knowledge `architecture.md` は「1 ファイル 300 行超で REJECT」「30 行を超える関数は分割を検討」と書く。同じ push で 2 つの判定が食い違う。
>
> **本タスクの位置づけ**: 週次レビュー WR-2026-11-23-A02 で採用 (severity=medium, facet=architecture, category=harness-duplication)
>
> **参照**: `.claude/weekly-reviews/2026-11-23.md`、`src/hooks-post-tool-comment-lint-rust/src/file_length.rs:13,71`、`node_modules/takt/builtins/en/facets/knowledge/architecture.md:10,44`、`scripts/weekly-scan.mjs:19` (`RS_LINE_THRESHOLD = 800`)、`.takt/workflows/weekly-review.yaml:111`、[ADR-056](adr/adr-056-review-policy-anomaly-shadow.md)、[ADR-081](adr/adr-081-single-fact-dispersion.md)

#### 背景

2026-11-23 に確認した。300 行 / 30 行はリポジトリの facet ではなく、takt builtin の knowledge (`node_modules` 配下) にある。`knowledge: architecture` は `post-pr-review.yaml` / `post-merge-feedback.yaml` / `weekly-review.yaml` が参照している。2026-08-15 の週次レビューで取り下げた「800 行閾値の SSOT 化」(todo28.md) は Rust 側の 800 の重複を扱ったもので、builtin knowledge との食い違いは対象外だった。

#### 設計決定

- 持ち主は hook の `MAX_FILE_LINES` (と関数長の定数) にする
- builtin knowledge の数値は直接編集できないので、ADR-056 の policy と同じく、リポジトリ側で knowledge を shadow して数値を除く (または hook の定数を参照と書く)
- `weekly-scan.mjs` は JavaScript なので Rust の定数を直接読めない。800 は値として残し、hook の定数への相互参照のコメントを付ける (ADR-081 の手順。数値の重複は、相互参照のある箇所に限って許す)

- [ ] 着手時判断: knowledge を丸ごと shadow するか、数値の行だけを上書きする手段が takt にあるかを確かめて決める
- [ ] shadow を入れ、3 つの workflow がそれを読むことを確かめる
- [ ] `file_length.rs` のメッセージの「200-400 行が目安」を残すかどうかを決める
- [ ] [ADR-080](adr/adr-080-rust-module-split-invariants.md) に、閾値の正がどこにあり、ほかの層 (Stop の `[file_length_gate]`・週次の `file-length-watchlist`) はそれを参照する、と書く (週次レビュー WR-2026-12-09-A06 で追記、`.claude/weekly-reviews/2026-12-09.md`。facet は `.claude/hooks-config.toml` の L257-261・L367-369・L409-410 を挙げた)

#### 完了基準

- takt のレビューが 300 行超のファイルを、ファイル長だけを理由に REJECT しない
- 閾値の正が hook の定数にあり、ほかの箇所は数値を持たないか、持つ場合は hook の定数への相互参照が付いている (facet knowledge の shadow は数値を持たない)
- ADR-080 を読めば、閾値の正がどこにあるかが分かる

### 順位 625: 台帳の棚卸し手順の検査範囲を `docs/todo-summary*.md` に広げる

> **動機**: 台帳 `docs/claude-code-web-tasks.md` の棚卸し手順 (§ 自律実行可否の手順 1・2) と着手フローは、検査範囲を `docs/todo-summary.md` / `todo-summary2.md` と書き、`todo-summary3.md` を含まない。有効な台帳行 17 件のうち 8 件 (428, 542, 544, 546, 551, 557, 564, 569) は summary3 にしか載っていないので、手順どおりに適用すると 8 件すべてが land 済みと誤判定される。
>
> **本タスクの位置づけ**: 週次レビュー WR-2026-11-23-T01 で採用 (severity=medium, facet=todo, category=todo-preamble-drift)
>
> **参照**: `.claude/weekly-reviews/2026-11-23.md`、`docs/claude-code-web-tasks.md:80,140,482,483`

#### 背景

2026-11-23 に確認した。facet (`review-todo-whole.md`) は既に `docs/todo-summary*.md` を glob しているので、facet の指示文は直す必要が無い。直すのは台帳の文面だけである。`docs/todo.md` の preamble と cli-docs-lint は全 part を glob で統合検査している。

#### 設計決定

- 台帳の該当箇所 (80 / 140 / 482 / 483 行目付近) を `docs/todo-summary*.md` (全 part) に書き換える。part 名を列挙しない (part が増えるたびに同じずれが起きるため)
- §棚卸し履歴の過去の記録 (277 / 286 / 350 行目付近) は当時の事実なので直さない

- [ ] 台帳の手順と着手フローの文面を直す
- [ ] `pnpm lint:docs` が通ることを確かめる

#### 完了基準

- 台帳の現行の手順に、part 名を決め打ちした検査範囲が残っていない

### 順位 627: 順位 6 (Branch Protection の整備) の要否と完了状況を確かめる

> **動機**: 順位 6 (GitHub Branch Protection の整備、todo22.md) が 3 か月以上動いていない。最後の Status update は 2026-08-12 で、作業計画の 4 項目はどれも未チェックである。完了基準は `gh api` での確認を求めているが、実際の branch protection の設定は確かめていないので、既に完了している可能性もある。
>
> **本タスクの位置づけ**: 週次レビュー WR-2026-11-23-T02 で採用 (severity=low, facet=todo, category=todo-dead-entry)
>
> **参照**: `.claude/weekly-reviews/2026-11-23.md`、`docs/todo22.md` (### 順位 6)

#### 背景

順位 6 は旧 docs-only 高速パス計画の Phase pre から独立させたタスクで、ブロックを Required status checks へ集めることを目的にしている。docs-only の高速パスは ADR-057 が別の設計で実現した。

#### 設計決定

- 実際の設定を `gh api repos/{owner}/{repo}/branches/master/protection` で確かめてから、残すか、直すか、削除するかを決める

- [ ] branch protection の現状を確かめ、順位 6 の完了基準と突き合わせる
- [ ] 着手時判断: 満たしていれば順位 6 を削除する。満たしていなければ、ADR-057 の後でも必要かを判断し、作業計画を今の CI 構成 (ADR-065 の matrix) に合わせて書き直す

#### 完了基準

- 順位 6 が削除されているか、今の CI 構成に合った作業計画に書き直されている

---

## post-merge feedback (#664〜#667) の一括採否から起票 (2026-11-25)

> 対象は #664〜#667 の feedback report (候補 15 件) である。Tier 1 / 2 の採用候補を作業内容で 3 件にまとめ、ユーザーが 3 件とも採用した。#667 Tier 1 #1 と Tier 2 #1 は同じ作業なので順位 629 にまとめた。#665 Tier 2 #1 は順位 630 にした。#664 Tier 2 #1 (ask ルールの変異確認) は一度きりの手順なので起票せず、2026-11-25 に実施した: `pnpm -s mutate` は `.claude/` を書き換えないので、テストと同じ照合を scratchpad のスクリプトで再現し、14 本の ask ルールすべてに、そのルールにしか当たらない起動の形が 1〜5 件あることを確かめた (どのルールを外してもテストが落ちる)。#665 Tier 2 #2 (会話記録を `sessionId` で絞る) は順位 617 と同じ作業なので、617 に観測を足した。
>
> 却下したのは次のとおり。#666 Tier 2 #1 (fix.md / fix-supervisor.md の read-only 一覧と、`lib_scope_guard` の拒否リストの食い違いを検査する) は、前提が合わない。read-only 一覧は pre-push と post-pr の両方の fix に効く規則で、`docs/adr/**` を含み `.github/` を含まない。post-pr 経路だけの拒否リストとは別の方針で、同じ事実の分散 (ADR-081) ではない。拒否リストの中身は、facet からコードの定義を指す形になっている。#666 Tier 2 #2 (`run_takt_stage` の配線テスト) は、判定が純関数としてテスト済みで、配線のテストには state のパスの注入が要り、後段に決定論の scope guard が控えるため。#664 Tier 2 #2 (`pnpm merge-pr 664` の位置引数)、#665 Tier 1 #1 (git preset が引用符の中の語に反応する。順位 620 で「解決しない誤検知」として受け入れた形)、#665 Tier 1 #2 (変更行だけの整形検査)、#666 Tier 1 #1 (merge-pr 中の feedback の途中終了。原因が未確認) は、観測が 1 回だけのため。Tier 3 は、Tier 3 でしか拾えないものが無いので全件を却下した (#667 の一過性のレビュー ID は crate の慣習に合わせて残す、#666 の analyze-session の読み取りの目安は順位 617 で記録が減れば軽くなる、表形式のテストは過剰な一般化、テストの文字列への lint の除外は対象のルールを特定できていない)。起票の前に、各項目の前提をコードと実行で確かめた ([ADR-075](adr/adr-075-verify-premises-before-acting.md))。

### 順位 630: PR 検出の「push 先は本家」という前提を、仕様としてコードとテストに書く

> **動機**: #665 で、`detect_pr_number` (`src/cli-merge-pipeline/src/github.rs`) と `find_pr_number_with` (`src/cli-pr-monitor/src/util.rs`) は、`gh pr list --head <bookmark>` の結果から fork の PR (`isCrossRepository == true`) を除き、同じリポジトリの最初の PR を採るようにした。CodeRabbit は、`isCrossRepository == false` が「bookmark の push 先と同じリポジトリ」を保証しないと指摘し、対応済みとしなかった。push 先が fork で、本家にも同名ブランチの PR があると、本家の PR を選びうる。この repo では `pnpm push` が常に origin (本家) へ push し、PR も同じリポジトリのブランチから作るので前提は成り立つが、コードにもテストにも書かれていない (#665 の feedback、Tier 2 #1)。
>
> **由来**: `[improvement]`。
>
> **種類**: Tier 2 — 前提の明記とテストの追加。工数 S。
>
> **参照**: PR #665、[ADR-045](adr/adr-045-jj-workspace-parallel-sessions.md)

#### 作業計画

- [ ] 両関数の doc に「bookmark は本家 (origin) に push されている前提で、fork への push は対象外」と書く。前提を確かめる処理を足すか (bookmark の追跡先の remote が origin か) は、着手時に決める
- [ ] 前提を固定するテストを足す。足さない側にした場合は、その理由を doc に書く

#### 完了基準

- PR 検出の前提が両関数の doc にあり、確かめる処理を足した場合はその挙動がテストで固定されている

## insights (2026-12-02) の採否から起票 (2026-12-02)

> 対象は `/insights` のレポート (2026-10-13〜12-01 の 56 セッションを分析) の「Suggested CLAUDE.md Additions」6 件、「Existing CC Features to Try」3 件、「New Ways to Use Claude Code」3 件である。CLAUDE.md は新規の convention を持たない ([ADR-042](adr/adr-042-rule-vs-mechanism-boundary.md)) ので、採用した提案は ADR の更新か機構に置き換えた。ユーザーが採用したのは次の 3 件で、重なる提案は 1 件にまとめた。
>
> - 順位 631: CLAUDE.md 案 #1 (Security fixes)、New Ways「最初の修正の前に攻撃面を列挙する」、CLAUDE.md 案 #6 (Analysis / report) のうち loop-monitor の判定。2026-12-02 に完了し、[ADR-093](adr/adr-093-inert-text-stripping-for-jj-presets.md) 決定 6 に記録した
> - 順位 632: CLAUDE.md 案 #4 (Skills)、Features「Hooks」のうちスキルの同期。2026-12-02 に完了し、[ADR-094](adr/adr-094-skill-drift-session-start-reminder.md) に記録した
> - 順位 633: CLAUDE.md 案 #2 (Shell environment)。2026-12-03 に完了し、[ADR-095](adr/adr-095-multiline-text-via-file-or-stdin.md) と preset `volta-multiline-arg-block` にした
>
> 起票しなかったものと理由は次のとおり。
>
> - CLAUDE.md 案 #3 (jj workflow): bookmark が無いとき、push-runner の `bookmark_check` は push の前に 1 秒未満で止まり、`jj bookmark create <name> -r @` を案内する (2026-12-02 に本 PR の push で確認)。失うのは再実行 1 回だけで、規約にするほどの損失はない。`gh pr view` に PR 番号を渡す件は #672 でテストに固定した。
> - CLAUDE.md 案 #5 (Story repos): このリポジトリの対象外。
> - CLAUDE.md 案 #6 の transcript の部分と、New Ways「レポートを 1 回で出す」: 同じ依頼が 2 回来るのは takt の Phase 2 (レポート生成) の仕様で、プロンプトの重複ではない ([ADR-048](adr/adr-048-facet-findings-handoff-markdown-contract.md))。巨大な行は `src/cli-merge-pipeline/src/feedback/transcript_compact.rs` が既に縮約しており、2026-12-02 の実測で filter 済み transcript は 197 行・260 KB・1 行最大 13.7 KB だった。記録の量は順位 617 が扱う。日本語の報告は [ADR-091](adr/adr-091-stop-report-language.md) と `pnpm lint:takt-facets` が強制している。
> - Features「Hooks」のうち `.rs` の編集ごとの `cargo test`: 編集後の lint は PostToolUse に、Rust のテストは push の品質ゲート (`push-runner-config.toml` の `rust-lint-test` group、`cargo nextest`) にある。Stop の品質ゲート ([ADR-004](adr/adr-004-stop-hook-quality-gate.md)) は Rust のテストを回さない。編集ごとに回すと遅くなるだけで、捕まえられるものは増えない。
> - Features「Custom Skills」(bypass-sweep): 抜け道の連鎖は takt の pre-push fix step で起きており、そこではスキルが呼ばれない。順位 631 で facet に入れた。
> - Features「Headless Mode」: takt が既に claude を headless で起動している。置き換えると [ADR-015](adr/adr-015-push-runner-takt-migration.md) / [ADR-030](adr/adr-030-deterministic-post-merge-feedback.md) に逆行する。
> - New Ways「仕様が曖昧なら最初にヒアリングする」: memory、`grill-me` / `dig` スキル、[ADR-073](adr/adr-073-work-package-completion-boundary.md) 決定 5 で足りる。レポートが挙げた事例 (eslint 設定のコピー、シーンの言い換え) は別のリポジトリで起きた。
>
> 起票の前に、各項目の前提をコードと実測で確かめた ([ADR-075](adr/adr-075-verify-premises-before-acting.md))。

## post-merge feedback (#674〜#676) の採否から起票 (2026-12-03)

> 対象は #674〜#676 の feedback report (候補 6 件) と、同じセッションの作業中に繰り返し起きた問題である。ユーザーが採用したのは次の 2 件。
>
> - 順位 634: どの report にも提案として出ていない。4 本の report (#673〜#676) が、実在しない `.failed` マーカーに触れていたことから拾った。2026-12-05 に完了し、復旧 hook が仮マーカーを takt の実行中は伝えない形にした ([ADR-030](adr/adr-030-deterministic-post-merge-feedback.md) § L2 recovery は、takt の実行中は仮マーカーを伝えない)
> - 順位 635: #676 Tier 1 #1 (merge の処理に `deploy:hooks` を入れる) の代わり。誤ブロックはマージより前 (bookmark 作成時) に起きたので、マージ後に配っても防げない。原因の「知らない preset 名を正規表現として扱う」に直接手を入れる。2026-12-05 に #679 で完了した ([ADR-006](adr/adr-006-config-driven-hooks.md) § 改訂 2026-12-05)
>
> 却下したのは次のとおり。#674 の 2 件 (復旧時の PR 番号の照合、`merge-pr` の位置引数のテスト) は、#674 が docs-only の PR なので採否判断ごと行わない。#675 Tier 2 #1 (skill_drift の配線テスト) は、配線がほかの 3 つの通知と同じ形で、偽リポジトリでの実走で確かめたため。#676 Tier 2 #2 (受け入れた誤検知を名前付きのテストで固定する) は、heredoc 本文の形はテスト済みで、[ADR-095](adr/adr-095-multiline-text-via-file-or-stdin.md) § 結果で受け入れを決めており、実害が無いため。#676 の Tier 3 (受け入れた誤検知の一覧を ADR-095 に書く) は § 結果に書いてあり、Tier 3 でしか拾えないものではない。起票の前に、各項目の前提をコードで確かめた ([ADR-075](adr/adr-075-verify-premises-before-acting.md))。

## insights (2026-12-02) の「On the Horizon」の採否から起票 (2026-12-04)

> 対象は、順位 631〜633 を起票したのと同じ `/insights` レポートの「On the Horizon」3 件である。2026-12-02 の採否の対象外だった。ユーザーが採用したのは次の 1 件。
>
> - 順位 636: 「Parallel Whole-Tree Audits With Auto-Triage」。並列実行と `findings.json` への集約は weekly-review に既にあるので、足りない検証役の step だけを起票した。
>
> 却下したのは次のとおり。「Adversarial Agents That Harden Security Guards」(攻撃側と防御側のエージェントを交互に回す) は、同じ抜け道の連鎖に順位 631 で facet の変種列挙を入れたばかりで、効果をまだ観測していない。次に連鎖が起きたら検討し直す。「Retrospectives That Turn Into Merged Fixes」(振り返りから修正 PR を自動で作る) は、PR 作成の関門 ([ADR-028](adr/adr-028-pnpm-create-pr-gate.md) / [ADR-052](adr/adr-052-autonomy-execution-boundary-classes.md))、bot 名義の PR を CodeRabbit がレビューしないこと ([ADR-085](adr/adr-085-third-party-review-means.md))、夜間ループの休止と衝突する。post-merge feedback は承認した項目だけを実装する形を保つ。起票の前に、各項目の前提をコードで確かめた ([ADR-075](adr/adr-075-verify-premises-before-acting.md))。

### 順位 636: weekly-review の finding を、集約の前にソースと突き合わせて確かめる step を足す

> **動機**: weekly-review の reviewer が出した finding は、ソースに当たって確かめられないまま `aggregate-weekly` で `findings.json` にまとめられる。insights (2026-12-02) は、すでに直っていた High の finding を人が確かめて外した回があったと集計した。採否を決める人が、誤検知と対応済みのものを毎回自分で見分けている。[ADR-031](adr/adr-031-weekly-review-pipeline.md) は false positive を 5% 以下に保つ閾値を置いているが、本採用の後はこの割合を測る仕組みが無い。
>
> **由来**: `[improvement]`。
>
> **種類**: Tier 2 — takt workflow への step の追加。工数 M。
>
> **参照**: `.takt/workflows/weekly-review.yaml` (`reviewers` / `aggregate-weekly`)、`.takt/facets/instructions/aggregate-weekly.md`、[ADR-031](adr/adr-031-weekly-review-pipeline.md)、[ADR-048](adr/adr-048-facet-findings-handoff-markdown-contract.md)、[ADR-070](adr/adr-070-weekly-review-cloud-routine.md)、[ADR-083](adr/adr-083-takt-readonly-permission-mode.md)

#### 背景

2026-12-04 にコードで確かめた。`weekly-review.yaml` は、5 つの review facet と決定論の scan 3 つを `reviewers` で並列に走らせ、`aggregate-weekly` (sonnet、Read / Glob / Grep のみ) が Report Directory の 8 本の report を読んで `weekly-review.md` と `findings.json` にまとめる。`aggregate-weekly` の instruction には、finding をソースと突き合わせる手順が無い。

#### 設計決定

- `reviewers` と `aggregate-weekly` の間に、読み取り専用の検証役の step を 1 つ足す。各 finding の引用箇所を開き直し、`confirmed` / `false_positive` (理由つき。例: ADR で意図した形) / `already_fixed` のどれかに分ける
- 外した finding も消さず、`weekly-review.md` に理由と一緒に載せる。採否は従来どおりユーザーが決める ([ADR-031](adr/adr-031-weekly-review-pipeline.md))
- facet ごとの誤検知の割合を `findings.json` に残し、ADR-031 の閾値と比べられるようにする
- 検証役から集約役への受け渡しは markdown の output-contract にする ([ADR-048](adr/adr-048-facet-findings-handoff-markdown-contract.md))。permission mode で読み取り専用を強制する ([ADR-083](adr/adr-083-takt-readonly-permission-mode.md))
- 検証の対象は、`aggregate-weekly` が findings に集約するものすべてとする。5 つの review facet の finding に加え、workspace-hygiene-scan の検出部分 (root 直下の想定外ファイル、scratch pattern への合致) も含める。これらは `.takt/facets/instructions/aggregate-weekly.md` の Input 節で findings に入り、検証から外すと判定が付かず、`confirmed` だけを並べる採用候補からも落ちる。workspace-hygiene の finding は、該当ファイルがまだあるかを確かめる。finding に入らない機械的観測 (file-length-watchlist、ignored 資産のサイズ、ledger-candidates) は検証しない
- 着手時判断: cloud routine ([ADR-070](adr/adr-070-weekly-review-cloud-routine.md)) で走らせたときの所要時間が、ADR-031 の wall-clock 10 分以内に収まるか

- [ ] 検証役の instruction facet と output-contract を書き、`weekly-review.yaml` に step を足す
- [ ] `aggregate-weekly` の instruction を、検証の結果を読んで `confirmed` だけを採用候補に並べる形に直す
- [ ] `pnpm lint:takt-facets` を通す
- [ ] weekly-review を 1 回実走し、判定の結果と所要時間を記録する ([ADR-067](adr/adr-067-phase-b-unattended-fix-push.md) § LLM を含む自動化経路は実走でしか検証できない)

#### 完了基準

- weekly-review の report で、各 finding に検証の判定が付き、外したものに理由が書かれている
- `findings.json` に facet ごとの誤検知の割合が出ている
- 実走の所要時間が記録され、ADR-031 の wall-clock 閾値との比較が書かれている

## post-merge feedback (#679〜#682) の採否から起票 (2026-12-08)

> 対象は #679〜#682 の feedback report (#680 は提案 0 件) である。Tier 1 と Tier 2 から選び、Tier 3 は Tier 3 でしか拾えないものだけを選んだ。ユーザーが採用したのは次の 3 件。
>
> - 順位 637: #681 Tier 2 #1 と #682 Tier 2 #1 (同じ提案)。#681 の 1 回目の push が、無関係なこのテストの flaky で止まった。
> - 順位 638: #679 Tier 2 #1。config と exe のずれが #676 と #679 で続けて起きた。
> - 順位 639: #679 Tier 3 #1。派生プロジェクトの config の fail-open は、順位 638 のテストが見る範囲 (本リポジトリと templates) の外にあり、ADR にしか書けない。
>
> 却下したのは次のとおり。#679 Tier 1 #1 (未知の preset の警告を systemMessage でも出す) は、Bash の実行ごとに警告が出るうえ、stderr が画面に出るかを確かめていない。#679 Tier 1 #2 (push 出力の `Bypassed rule violations` 行を要約に載せる) は原因の切り分けが先で、再発防止策の形になっていない。#679 Tier 3 #2 (memory の `threads show` の引数) は memory を直し済み。#679 Tier 3 #3 / #4 は既存の ADR と重なるか、実害が無い。#681 Tier 1 #1 (`unnecessary_wraps`) は、対象の `get_bookmarks_in_range` が #682 で消えた。#681 Tier 2 #2 (マージ祖先の fixture) は #682 で足した (`two_bookmarks_merged_without_a_bookmark_stay`)。#681 Tier 2 #3 (テスト名の変更) は doc comment で誤読を防げている。#681 Tier 3 #1 (照会の差の記録) は、#682 で判定を lib に 1 つにして差が無くなった。#682 Tier 3 #1 (ADR-024 への追記) は [ADR-081](adr/adr-081-single-fact-dispersion.md) と重なり、[ADR-042](adr/adr-042-rule-vs-mechanism-boundary.md) の方針で convention を増やさない。#682 Tier 3 #2 (`off_trunk` の doc) は、次に `fallback.rs` を触るときに足せば足りる。起票の前に、各項目の前提をコードで確かめた ([ADR-075](adr/adr-075-verify-premises-before-acting.md))。

### 順位 637: hooks-stop-report-language の e2e が、config を exe の隣の共有ファイルに書かない

> **動機**: #681 の 1 回目の push が、変更と無関係な `hooks-stop-report-language` の e2e (`malformed_stdin_fails_open`) の失敗で止まった。再実行で通った。
>
> **由来**: `[defect:G2]`。テストの場はあったが、nextest がテストを別プロセスで走らせる場合を覆っていなかった。
>
> **種類**: Tier 2 — テストの隔離の修正。工数 S。
>
> **参照**: #681、`src/hooks-stop-report-language/tests/e2e.rs` (`ensure_config_beside_exe` L43、`WRITE_CONFIG_ONCE` L27)、`src/hooks-pre-tool-validate/tests/smoke.rs` (L216-222、exe を tempdir にコピーする形)、[ADR-041](adr/adr-041-test-isolation-patterns.md)

#### 背景

2026-12-08 にコードで確かめた。exe は自分の隣の `hooks-config.toml` を読む。e2e は `target/debug/` の exe の隣に config を書き、並列の書き込みを `std::sync::Once` で 1 回に絞っている。nextest はテストごとに別プロセスで走るので `Once` は効かず、あるテストが書いている途中の config を別のテストの exe が読み得る。同じ形で config を使う e2e (`hooks-pre-tool-validate` の smoke / telemetry_e2e、`hooks-stop-quality` の t7) は、どれも exe と config を tempdir に置いており、exe の隣の共有ファイルに書いているのはこの crate だけである。flaky の原因は session の観測からの推定で、再現はまだしていない。

#### 設計決定

- 他の crate の e2e と同じく、テストごとに exe を tempdir へコピーし、その隣に config を書く。`Once` は消す
- 着手時判断: 先に競合を再現できるか (nextest で該当テストを繰り返し走らせる) を試す。再現できなければ、推定の原因で直したことを PR に書く

- [ ] テストごとに tempdir の exe と config を使う形に直す
- [ ] `WRITE_CONFIG_ONCE` と、exe の隣に書く処理を消す
- [ ] repo の config に `[stop_report_language]` が無いと失敗する検査 (false-green guard) が残っていることを確かめる

#### 完了基準

- e2e が `target/debug/` の exe の隣にファイルを書かない
- nextest で e2e を繰り返し走らせて失敗しない

### 順位 638: config の `blocked_patterns` に書かれた preset 名が、exe の知っている名前であることをテストで確かめる

> **動機**: 順位 635 (#679) で、exe の知らない preset 名の形をした名前は読み飛ばすようにした。綴りを間違えた preset 名も同じく読み飛ばされ、その保護は知らせなく外れる。config と exe のずれは #676 と #679 で続けて起きている。
>
> **由来**: `[improvement]`。
>
> **種類**: Tier 2 — テストの追加。工数 S。
>
> **参照**: #679、`src/hooks-pre-tool-validate/src/blocked_patterns.rs` (`the_repository_config_lists_every_default_preset` L300)、`src/hooks-pre-tool-validate/src/presets/mod.rs` (`KNOWN_PRESET_NAMES` L34、`resolve_preset_or_custom` L118)、`.claude/hooks-config.toml`、`templates/hooks-config-python.toml`、`templates/hooks-config-typescript.toml`

#### 背景

2026-12-08 にコードで確かめた。`the_repository_config_lists_every_default_preset` は「既定で有効な preset が `.claude/hooks-config.toml` に載っているか」だけを見る。逆向きの「config に書かれた preset 名の形の名前が `KNOWN_PRESET_NAMES` に入っているか」を見るテストは無い。templates の 2 本 (`hooks-config-python.toml` / `hooks-config-typescript.toml`) も `blocked_patterns` を持つが、読むテストが無い。

#### 設計決定

- 対象は `.claude/hooks-config.toml` と、`blocked_patterns` を持つ templates の全ファイル
- 判定は exe と同じ関数で行う。preset 名の形 (`has_preset_name_shape`、ハイフンでつないだ 2 語以上) をしていて `KNOWN_PRESET_NAMES` に無い名前があれば失敗させる。preset 名の形でない名前 (カスタム正規表現) は対象外
- 検査の限界: 1 語の名前は preset 名の形にならず、カスタム正規表現として扱われる。`git` の綴りを間違えた `gti` のような 1 語の誤りは、このテストでは検出できない。この限界はテストの doc に書く
- 既定の preset が config に載っているかの既存の検査 (`the_repository_config_lists_every_default_preset`) は `.claude/hooks-config.toml` だけを読み、templates は読まない。この PR では広げない
- 新しい preset を足す PR では config と exe が同じ PR で変わるので、このテストはその PR の中では通る

- [ ] テストを足し、綴りを間違えた 2 語以上の名前 (例: `jj-push-gaurd`) を config に入れると落ちることを確かめる (変異確認)
- [ ] templates に `blocked_patterns` を持つファイルが増えても対象から漏れないよう、ファイルの列挙を固定名にしない

#### 完了基準

- 本リポジトリと templates の config にある preset 名の形の名前が、すべて exe の知っている名前であることがテストで固定されている
- 1 語の名前を検査しないことが、テストの doc に書かれている

### 順位 639: ADR-006 § 改訂 (2026-12-05) の「守りは弱くならない」に、派生プロジェクトの fail-open を書く

> **動機**: #679 の feedback report の指摘。ADR-006 は「守りは弱くならない」と無条件に書いている。派生プロジェクトの config に preset 名の形をしたカスタム正規表現 (例: `rm-rf`) があると、exe の更新後に読み飛ばされ、その保護は知らせなく外れる。
>
> **由来**: `[improvement]`。
>
> **種類**: Tier 3 — ADR の記述の修正。工数 XS。
>
> **参照**: #679、[ADR-006](adr/adr-006-config-driven-hooks.md) § 改訂 (2026-12-05) の決定 (L126-129)、[ADR-043](adr/adr-043-security-gates-fail-closed.md)

#### 背景

2026-12-08 に ADR を確かめた。決定の 2 項目目は「守りは弱くならない」と書き、3 項目目は「本リポジトリと templates の config に該当は無い」と書く。派生プロジェクトの config は確かめていない。順位 638 のテストも本リポジトリと templates しか見ないので、派生プロジェクトのこの場合は ADR に書くしかない。

#### 設計決定

- 「守りは弱くならない」を、本リポジトリと templates の config に限った主張に直す
- 派生プロジェクトの config にある preset 名の形のカスタム正規表現は、exe の更新後に読み飛ばされて保護が外れる (fail-open) ことを書く
- 気付く手段も書く。`pnpm deploy:hooks` (`scripts/deploy-hooks.ts`) は exe をコピーするだけで `blocked_patterns` を検査しないので、更新の時点では何も出ない。警告は、更新後に hook が空でない Bash / PowerShell の呼び出しを検査したときに stderr へ出る
- 着手時判断: 派生プロジェクトの config を実際に確かめ、該当があるかを書くか

- [ ] ADR-006 § 改訂 (2026-12-05) の決定を書き直す

#### 完了基準

- ADR-006 が、派生プロジェクトでの fail-open を条件付きで書いている

## 週次レビュー採用 (2026-12-09)

> 採否の記録は `.claude/weekly-reviews/2026-12-09.md` にある。採用 9 件のうち 3 件は既存の順位への追記で済ませた (C01 → 順位 364 (todo27.md)、T01 → 順位 428 (todo22.md)、A06 → 順位 624 (本ファイル))。以下は新規に起票した 6 件。

### 順位 640: ADR-031 の workflow 構成を、決定論 scan 3 つの現状に合わせる

> **動機**: ADR-031 は weekly-review の構成を「5 review facets + 1 file-size scan」「6 facet」と書いたままである。`.takt/workflows/weekly-review.yaml` には 2026-08-14 に `workspace-hygiene-scan`、2026-08-17 に `ledger-candidates` が入っており、ADR と実装がずれている。
>
> **本タスクの位置づけ**: 週次レビュー WR-2026-12-09-A01 で採用 (severity=medium, facet=architecture, category=adr-alignment)
>
> **参照**: `.claude/weekly-reviews/2026-12-09.md`、[ADR-031](adr/adr-031-weekly-review-pipeline.md) L131・L149・L151・L182・L193-204・L234、`.takt/workflows/weekly-review.yaml`

#### 背景

2026-12-09 に確認した。L193 の見出しは「5 review facets + 1 file-size scan + 1 aggregate」で、L204 の表には `file-length-watchlist` しか無い。L149 と L151 の「6 facet」は、ネットワーク隔離の範囲を数で書いている。

#### 設計決定

- [ ] L193 の見出し、L195 の説明、L204 の表、L234 の並列構成に、`workspace-hygiene-scan` と `ledger-candidates` を足す
- [ ] L131・L149・L151・L182 の「6 facet」「file-size scan」を「5 review facet + 決定論 scan 3 つ」に直す

#### 完了基準

- ADR-031 の構成の記述が、`weekly-review.yaml` の parallel step と同じものを挙げている

### 順位 641: ledger 系 CLI 2 つの `cli-docs-lint` への依存を、lib crate へ移す

> **動機**: `cli-ledger-cleanup` と `cli-ledger-removal-check` が、別の CLI crate である `cli-docs-lint` に依存し、その `docs_files` モジュールを import している。共有ロジックが exe の crate にあり、ADR-012 (`cli-` はスクリプトから呼ぶ CLI) と ADR-024 (共通処理は lib に置く) に合わない。
>
> **本タスクの位置づけ**: 週次レビュー WR-2026-12-09-A02 で採用 (severity=medium, facet=architecture, category=layer-violation)
>
> **参照**: `.claude/weekly-reviews/2026-12-09.md`、`src/cli-ledger-cleanup/Cargo.toml:17`、`src/cli-ledger-cleanup/src/apply.rs:16`、`src/cli-ledger-removal-check/Cargo.toml:14`、`src/cli-ledger-removal-check/src/main.rs:29`、`src/cli-docs-lint/src/docs_files.rs`、[ADR-012](adr/adr-012-src-naming-convention.md)、[ADR-024](adr/adr-024-shared-jj-helpers-library.md)

#### 背景

2026-12-09 に確認した。2 つの crate は `is_summary_file_name` / `is_todo_file_name` / `list_docs_files` / `SUMMARY_FILE_PREFIX` を使う。どのファイルが順位 table かの定義を 1 か所に置くため、Phase F の F1 で `cli-docs-lint` 側に集約した経緯がある (両 Cargo.toml のコメント)。移し先の候補 `lib-docs-policy` は既にある。

#### 設計決定

- [ ] 着手時判断: `docs_files` を `lib-docs-policy` へ移すか、別の lib crate を作るかを、`lib-docs-policy` の責務と照らして決める
- [ ] 移した先を 3 crate (`cli-docs-lint` / `cli-ledger-cleanup` / `cli-ledger-removal-check`) から参照し、依存の循環が無いことを Cargo.toml で確かめる
- [ ] 振る舞いを変えない移設なので、ADR-080 の不変条件 (behavior 不変 / `pub(crate)`) に従う

#### 完了基準

- `cli-` で始まる crate が、ほかの `cli-` crate に依存していない
- 順位 table のファイル判定の定義が 1 か所にある

### 順位 642: push_jj_bookmark の jj I/O 関数の複製を、lib-jj-helpers に寄せる

> **動機**: `cli-push-runner` と `cli-pr-monitor` の `stages/push_jj_bookmark.rs` が、jj を呼ぶ I/O 層 (`CrateJj` / `run_jj` / `set_bookmark` / `run_jj_log` / `apply_bookmarks` / `determine_target_revision`) を複製しており、中身が分かれ始めている。push-runner は `wait_with_timeout_basic`、pr-monitor は `wait_with_timeout_safe` を使い、timeout したときの kill / reap の挙動が違う可能性がある。
>
> **本タスクの位置づけ**: 週次レビュー WR-2026-12-09-S01 で採用 (severity=medium, facet=simplicity, category=harness-duplication)
>
> **参照**: `.claude/weekly-reviews/2026-12-09.md`、`src/cli-push-runner/src/stages/push_jj_bookmark.rs:26-143`、`src/cli-pr-monitor/src/stages/push_jj_bookmark.rs:40-144`、`src/lib-subprocess/`、[ADR-024](adr/adr-024-shared-jj-helpers-library.md)、[ADR-044](adr/adr-044-subprocess-utility-extraction-boundary.md)

#### 背景

2026-12-09 に確認した。6 つの関数は両ファイルにあり、`run_jj` の wait は L119 (`_basic`) と L120 (`_safe`) で違う。bookmark 前進の判定は順位 621 (#682) で lib に 1 つにしたが、jj を呼ぶ I/O 層は両 crate に残った。

#### 設計決定

- [ ] 着手時判断: `wait_with_timeout_basic` と `_safe` の違いを読み、どちらに揃えるかと、その理由を決める。timeout したときの挙動の違いが実際に問題になるかも、ここで確かめる
- [ ] `run_jj` / `run_jj_log` / `set_bookmark` / `determine_target_revision` / `apply_bookmarks` を `lib-jj-helpers` へ移し、両 crate から呼ぶ
- [ ] 揃えた wait の選択理由を doc comment に残す

#### 完了基準

- 2 つの crate の `push_jj_bookmark.rs` に、jj を呼ぶ I/O 関数の複製が無い
- jj の timeout 時の挙動が、push 前と PR 作成後で同じである

### 順位 643: deletion_guard のレビュー回数名のテストを、挙動名のテストに分ける

> **動機**: `tests_allowlist.rs` の `coderabbit_*_review_findings` という関数が、レビューの回数で名付けられ、1 関数に無関係な挙動 (cd の追跡・PowerShell の here-string・cmd の `^` エスケープ) を束ねている。最初の assert が落ちると後続が検査されず、失敗の原因を特定しにくい。
>
> **本タスクの位置づけ**: 週次レビュー WR-2026-12-09-S02 で採用 (severity=medium, facet=simplicity, category=test-anti-pattern)
>
> **参照**: `.claude/weekly-reviews/2026-12-09.md`、`src/hooks-pre-tool-validate/src/deletion_guard/tests_allowlist.rs` L227 (third)・L282 (fourth)・L323 (fifth)・L340 (sixth)・L417 (seventh)・L588 (eleventh)・L618 (twelfth)

#### 背景

facet は third〜seventh の 5 関数を挙げたが、2026-12-09 に確認すると eleventh と twelfth もあり、計 7 関数だった。保護そのものは効いているので、緊急性は低い。

#### 設計決定

- [ ] 7 関数の assert を、挙動ごとのテスト (例: `cd_tracking_reaches_if_and_case_blocks`) に分ける。由来の PR 番号と指摘元は doc comment に残す
- [ ] 着手時判断: 分けたテストを `tests.rs` と `tests_allowlist.rs` のどちらに置くかを、両ファイルの分割基準を読んで決める

#### 完了基準

- `tests_allowlist.rs` に、レビューの回数で名付けたテスト関数が無い
- 分割の前後でテストが検査する入力の集合が変わっていない (assert の数が減っていない)

### 順位 644: 許可リストの引数ワイルドカードを、実行できる範囲に合わせて絞る

> **動機**: `.claude/settings.json` の allow に、引数を無制限に許すワイルドカードがある。`Bash(*cli-pr-monitor.exe* --monitor-only)` の先頭の `*` は前方を広く吸い、コマンド連結で意図しない実行が通るかは harness の判定次第になる。`Bash(pnpm -s mutate *)` も同じ形である。
>
> **本タスクの位置づけ**: 週次レビュー WR-2026-12-09-C02 で採用 (severity=medium, facet=security, category=injection)
>
> **参照**: `.claude/weekly-reviews/2026-12-09.md`、`.claude/settings.json` L4-13、`scripts/wsl-run/wsl-run.ts` (冒頭の「確認なしで走るための制限」)、`scripts/mutate/mutate.ts`

#### 背景

facet は `wsl-run` の引数処理を読んでいなかった。2026-12-09 に確認すると、`wsl-run` は cargo の特定のサブコマンドしか走らせず、`--config` / `-Z` / `RUSTFLAGS` などのプログラムを指定できる引数も拒否する。任意のスクリプトは許可リストに無い `wsl-script` に分けてある。したがって残る対象は `cli-pr-monitor` と `mutate` の 2 つである。

#### 設計決定

- [ ] `cli-pr-monitor` の allow を、exe のパスを固定した形 (`{{CLAUDE_DIR}}` 相当の実パス) に置き換える。複合コマンドに対する harness の判定を実測してから形を決める
- [ ] `mutate` が spec の中身として何を実行しうるかを読み、`cargo test` 以外を起動できるなら引数を絞る
- [ ] 変更後に `pnpm lint:permissions` が通ることを確かめる

#### 完了基準

- 許可リストの各ワイルドカードについて、確認なしで走りうるコマンドの範囲が説明できる (説明できないものは絞るか外す)

### 順位 645: hooks-post-tool-comment-lint-rust の 4 つの役割を、ADR-012 と照らして整理する

> **動機**: `hooks-post-tool-comment-lint-rust` は 1 つの exe で、PostToolUse のコメント lint、ファイルサイズの検査、Stop の file-length gate (`--check-modified-files`)、takt の fix step の `--fix-metrics-check` の 4 役割を持つ。ADR-012 の `hooks-` の定義 (Claude Code が自動で呼ぶ hook) を超えている。
>
> **本タスクの位置づけ**: 週次レビュー WR-2026-12-09-A04 で採用 (severity=medium, facet=architecture, category=adr-naming)
>
> **参照**: `.claude/weekly-reviews/2026-12-09.md`、`src/hooks-post-tool-comment-lint-rust/src/` (`comment_lint.rs` / `file_length.rs` / `fix_metrics_check.rs` / `modified_files_check.rs` / `main.rs`)、`.claude/hooks-config.toml` L369・L409、[ADR-012](adr/adr-012-src-naming-convention.md)

#### 背景

exe の分割は deploy・テンプレート・config の参照先の更新を伴い、費用が大きい。ADR-012 に例外として追記するだけなら安く済む。実害は観測されていない。

#### 設計決定

- [ ] 着手時判断: Stop の gate と `--fix-metrics-check` を `cli-` の exe に切り出すか、ADR-012 に例外として理由を追記するかを決める
- [ ] どちらの場合も、`--fix-metrics-check` を呼ぶ takt facet と exe の対応を ADR に書く

#### 完了基準

- exe の役割と名前の対応が、ADR-012 の定義か、その例外の記述で説明できる
