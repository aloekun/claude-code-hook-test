# TODO (Part 30)

> **運用ルール** ([docs/todo.md](todo.md) と同一): 各タスクには **やろうとしたこと / 現在地 / 詰まっている箇所** を必ず書く。完了タスクは ADR か仕組みに反映後、このファイルから削除する。過去の経緯は git log で追跡可能。
>
> **本ファイルの位置付け**: **新規タスクの追加先** (2026-11-23 から)。[docs/todo29.md](todo29.md) が 50,897 B (閾値 51,200 B まで残り約 300 B) に達し、週次レビュー (2026-11-23) の採用分を収める余地が無かったため新設した (WR-2026-11-23-T04)。50KB に到達するまでは本ファイルへ追加する。
>
> **推奨実行順序**: 全タスク横断のサマリーは [docs/todo-summary.md](todo-summary.md#recommended-order-summary) を参照。

---

## 週次レビュー採用 (2026-11-23)

### 順位 621: pr-monitor の bookmark 前進にスタック安全策を入れ、push-runner と同じ関数を通す

> **動機**: jj bookmark 前進のロジックが `cli-push-runner` と `cli-pr-monitor` に複製されている。順位 597 のスタック安全策 (target の祖先にある bookmark が 1 つだけで、子孫に別の bookmark が無い場合だけ前進する) は push-runner 側 (`push_jj_bookmark/fallback.rs`) にしか無い。pr-monitor の `advance_bookmarks_via_list` には子孫の確認もスタックの検査も無いので、pr1 ← pr2 のスタックで pr2 の bookmark が置き去りになると、pr1 を pr2 の tip まで動かす恐れがある。順位 376 / #620 と同じ形の事故になる。pr-monitor 側のテストにはスタック系のケースが無い。
>
> **本タスクの位置づけ**: 週次レビュー WR-2026-11-23-S01 で採用 (severity=high, facet=simplicity, category=harness-duplication)。**順位 607 (todo29.md) の拡張**として扱う。607 は主経路を push-runner に揃える作業で、本タスクは fallback の安全策と共通化を足す。todo29.md が閾値の間際なので本ファイルに書いた
>
> **参照**: `.claude/weekly-reviews/2026-11-23.md`、`src/cli-pr-monitor/src/stages/push_jj_bookmark.rs` (`advance_bookmarks_via_list` L76、`get_bookmarks_in_range` L164)、`src/cli-push-runner/src/stages/push_jj_bookmark/fallback.rs`

#### 背景

2026-11-23 に確認した。push-runner の `fallback.rs` は冒頭の doc と回帰テスト (`push_jj_bookmark.rs:463`) で順位 597 を参照している。pr-monitor の `push_jj_bookmark.rs` には 597 への言及も子孫の検査も無い。

#### 設計決定

- 順位 607 と同じ関数を変えるので、607 と同時に着手するか、607 の後に着手する
- 先に 597 の安全策を pr-monitor 側へ入れ、そのあと `advance_bookmarks_via_list` / `dispatch_bookmark_advance` / `get_bookmarks_in_range` を `lib-jj-helpers` へ移す。subprocess の呼び出しは注入にし、crate ごとのログの prefix はそこで保つ

- [ ] pr-monitor 側に、スタック (pr1 ← pr2) で pr1 を動かさないことを示す実 jj の回帰テストを足す (先に落ちることを確かめる)
- [ ] 597 の安全策を pr-monitor 側へ入れる
- [ ] 着手時判断: `lib-jj-helpers` へ移す範囲 (3 関数すべてか、fallback だけか) を 607 の着地後の形を見て決める

#### 完了基準

- スタック構成の回帰テストが両 crate で通る
- bookmark 前進の判定が 1 か所にあり、両経路がそれを通ることがテストで固定されている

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

#### 完了基準

- takt のレビューが 300 行超のファイルを、ファイル長だけを理由に REJECT しない
- 閾値の正が hook の定数にあり、ほかの箇所は数値を持たないか、持つ場合は hook の定数への相互参照が付いている (facet knowledge の shadow は数値を持たない)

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
> - 順位 634: どの report にも提案として出ていない。4 本の report (#673〜#676) が、実在しない `.failed` マーカーに触れていたことから拾った。
> - 順位 635: #676 Tier 1 #1 (merge の処理に `deploy:hooks` を入れる) の代わり。誤ブロックはマージより前 (bookmark 作成時) に起きたので、マージ後に配っても防げない。原因の「知らない preset 名を正規表現として扱う」に直接手を入れる。
>
> 却下したのは次のとおり。#674 の 2 件 (復旧時の PR 番号の照合、`merge-pr` の位置引数のテスト) は、#674 が docs-only の PR なので採否判断ごと行わない。#675 Tier 2 #1 (skill_drift の配線テスト) は、配線がほかの 3 つの通知と同じ形で、偽リポジトリでの実走で確かめたため。#676 Tier 2 #2 (受け入れた誤検知を名前付きのテストで固定する) は、heredoc 本文の形はテスト済みで、[ADR-095](adr/adr-095-multiline-text-via-file-or-stdin.md) § 結果で受け入れを決めており、実害が無いため。#676 の Tier 3 (受け入れた誤検知の一覧を ADR-095 に書く) は § 結果に書いてあり、Tier 3 でしか拾えないものではない。起票の前に、各項目の前提をコードで確かめた ([ADR-075](adr/adr-075-verify-premises-before-acting.md))。

### 順位 634: feedback の復旧 hook が、takt の子セッションで実行中のマーカーを失敗として伝えない

> **動機**: #673〜#676 の 4 本すべてで、post-merge feedback の report が「`<pr>.md.failed` マーカーが残っている」と書き、復旧手順まで載せた。どれもマーカーは実在せず、feedback は成功していた。そのたびに人がマーカーの有無を確かめた。
>
> **由来**: `[defect:G2]`。hook にはテストの場があったが、takt の子セッションという入力を覆っていなかった。
>
> **種類**: Tier 1 — hook の発火条件の修正。工数 S。
>
> **参照**: #676、`src/hooks-user-prompt-feedback-recovery/src/main.rs` (`main` L127)、`src/cli-merge-pipeline/src/feedback/markers.rs` (`write_pending_marker` L73)、`src/lib-takt-runs/src/lib.rs` (`takt_subsession_active` L52)、[ADR-030](adr/adr-030-deterministic-post-merge-feedback.md)

#### 背景

2026-12-03 にコードで確かめた。`pnpm merge-pr` は、異常終了でも復旧できるよう、feedback の takt を起動する前に仮の `.failed` マーカーを書き、成功したときに消す (`markers.rs` の `write_pending_marker` / `cleanup_failed_marker`)。takt が起動する claude の子セッションでも UserPromptSubmit hook が発火する。`hooks-user-prompt-feedback-recovery` は子セッションを区別しないので、実行中の仮マーカーを失敗として additionalContext に出す。分析役のモデルがそれを読んで report に書く。hooks-session-start と hooks-stop-quality は `lib_takt_runs::takt_subsession_active` で子セッションを除いているが、この hook には無い。

#### 設計決定

- 子セッションの判定は `lib_takt_runs` を使い、新しい判定を作らない
- 着手時判断: `takt_subsession_active` は「running の takt run がある」ことしか見ないので、`pnpm push` の takt が走っている間は、メインのセッションでも本物の失敗マーカーの通知が遅れる。遅れを受け入れるか、仮マーカーの理由 (pending) と並行起動 guard の lock で「実行中」を見分けるかを決める。受け入れる場合は、running の takt run が無くなった後の最初の入力で通知されることを doc に書く (次の入力の時点でまだ takt が走っていれば、その入力でも通知されない)

- [ ] feedback の takt が実行中で、仮マーカー (理由が pending) だけがあるとき、hook がそれを伝えないことを示すテストを足す (先に落ちることを確かめる)。本物の失敗マーカーを takt の実行中に伝えるかどうかは上の着手時判断で決め、このテストでは固定しない
- [ ] hook に子セッションの判定を入れる
- [ ] merge-pr を 1 回実走し、report にマーカーへの言及が出ないことを確かめる

#### 完了基準

- takt の子セッションで、hook が実行中の仮マーカーを伝えないことがテストで固定されている
- 実走の feedback report に、実在しないマーカーの記述が無い

### 順位 635: hooks-pre-tool-validate が、知らない preset 名を正規表現として扱わない

> **動機**: 順位 633 の作業中に、`.claude/hooks-config.toml` の `blocked_patterns` に新しい preset 名 `volta-multiline-arg-block` を足した。deploy 済みの古い exe はその名前を知らず、正規表現として解釈したため、その文字列を含むコマンド (bookmark 名) を止めた。bookmark 名を変えて回避した。
>
> **由来**: `[defect:G1]`。config と exe の版のずれは、単体テストの場で再現できない。
>
> **種類**: Tier 1 — preset 解決の挙動変更。工数 S。
>
> **参照**: #676、`src/hooks-pre-tool-validate/src/presets/mod.rs` (`resolve_preset_or_custom` L117、`custom_regex_pattern` L145)、[ADR-082](adr/adr-082-exe-freshness-fingerprint.md)、[ADR-043](adr/adr-043-security-gates-fail-closed.md)

#### 背景

`resolve_preset_or_custom` は、`KNOWN_PRESET_NAMES` に無い名前をすべてカスタムの正規表現として扱う。新しい preset を足す PR では、config の変更が exe の deploy より先にリポジトリへ入るので、その PR の作業中は古い exe が preset 名の文字列そのものに当たるコマンドを止める。正規表現として解釈しても、新しい preset の保護は効かない。誤ブロックを生むだけである。#676 の feedback は merge の処理に `deploy:hooks` を入れる案を出したが、誤ブロックはマージ前に起きるので防げない。

#### 設計決定

- preset 名の形 (英小文字と数字をハイフンでつないだもの) をしていて `KNOWN_PRESET_NAMES` に無い名前は、正規表現として扱わず、stderr に警告を出して読み飛ばす
- 守りは弱くならない。古い exe で読み飛ばしても、正規表現として当てても、新しい preset の保護が効かないのは同じだからである ([ADR-043](adr/adr-043-security-gates-fail-closed.md) の fail-closed は、効く守りを外さないことを求めている)
- preset 名の形をしたカスタム正規表現 (例: `rm-rf`) は書けなくなる。既存の config に該当が無いことを着手時に確かめ、doc に書く

- [ ] 知らない preset 名の形の名前がパターンを生まず、それを含むコマンドを止めないことを示すテストを足す (先に落ちることを確かめる)
- [ ] 正規表現の記号を含むカスタムパターンは、従来どおり正規表現として効くことをテストで固定する
- [ ] `resolve_preset_or_custom` を変える。telemetry の source tag は従来どおり `custom-block` に正規化されることを確かめる

#### 完了基準

- 知らない preset 名を含むコマンドが止まらず、警告が出ることがテストで固定されている
- 既存のカスタム正規表現の挙動が変わっていない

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
