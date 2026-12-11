# TODO 推奨実行順序サマリー (続き 2、順位 400 以降)

> **本ファイルの位置付け**: [docs/todo-summary2.md](todo-summary2.md) の推奨実行順序 table を docs 50KB 超過解消のため 2026-09-03 に再分割した後半 (順位 400 以降を収容)。**新規行の追加先は本ファイル**。part 1 は [docs/todo-summary.md](todo-summary.md) (順位 219 以前)、part 2 は [docs/todo-summary2.md](todo-summary2.md) (順位 220-399)。
>
> **分割位置の根拠**: 新規順位は常に最後の part に入るため part 3 だけが伸び、part 2 は完了削除で縮む。順位 400 で切ると part 2 = 43.5KB / part 3 = 32.4KB となり、伸びる側に約 17KB (約 45 順位分) の余裕が残る (2026-09-03 実測)。
>
> **新規順位の採番は、保留ファイルの順位も含めた最大 + 1 にする** (2026-11-01)。夜間ループの改善タスク 16 行と、新設の順位 589 は [docs/on-hold/nightly-loop.md](on-hold/nightly-loop.md) へ移した。本 table の最大だけを見て採番すると、保留ファイルの順位と重複する。
>
> **順位 500 以降の新規行は、タスク列の冒頭に起票由来のマーカーを付ける** ([ADR-079](adr/adr-079-defect-origin-tagging.md))。`[defect:G1]` (テストを書く場が無かった) / `[defect:G2]` (テストの場はあったが入力空間を覆っていなかった) / `[improvement]` (不具合ではない改善) の 3 択で、迷う defect は G1 に倒す。`[defect:*]` は**詳細エントリに実観測の証拠** (`#123` / `run 32589642740` / `発火: 4 回` のいずれか) が要る — 無ければ `[improvement]` としてしか登録できない。`pnpm lint:docs` が fail-closed で検査する。**順位 499 以前の既存行は対象外**。
>
> **Tier 列はタスクの種類を表す** ([ADR-090](adr/adr-090-todo-tier-as-kind.md)、2026-11-12)。Tier 1 = 決定論的に止める仕組み (hook / lint / gate)、Tier 2 = テスト / 自動化、Tier 3 = ドキュメント / ルール。優先度は書かない。post-merge feedback / 週次レビュー由来の行は、元レポートの分類をそのまま写す。既存の行も 2026-11-13 に種類で付け直した (ADR-090 決定 8)。

## 推奨実行順序サマリー (続き 2、順位 400 以降)

| 順位 | Tier | タスク | ファイル | 工数 | 依存 |
|---|---|---|---|---|---|
| 403 | Tier 3 | **AI レビューの数値・外部仕様の主張は仮説として扱い実測で二重検証 (系統 A-2)** | todo21.md | S | なし (2026-08-10 採用。組合せ数の指摘は観察は正しいが提示値も誤り (実測 384)、gh のオプション併用提案は実行時エラー、jq 正規表現案はパースエラー。観察と修正手段の確信度は別) |
| 404 | Tier 1 | **外部依存の非同期応答待ちに timeout / retry を明記する convention (系統 A-3)** | todo21.md | S | なし (2026-08-10 採用。cli-stale-branch-scan の初版が timeout 無しで、同期実行経路の無診断ハング要因だった) |
| 405 | Tier 3 | **新規 crate 実装時に既存同種コンポーネントとの重複を確認 (系統 B-1)** | todo21.md | S | なし (2026-08-10 採用。default_branch 解決ロジックの複製が CodeRabbit 指摘後に同一 PR 内で再発。34 crate 規模では記憶に頼れない) |
| 407 | Tier 1 | **旧語彙が live code に出現したら reject するカスタムリントルール (系統 B-3)** | todo21.md | S | なし (2026-08-10 採用。132 箇所の改名で CodeRabbit が同一 PR 内だけで 4 箇所の取りこぼしを指摘。ADR-007 の既存 regex 基盤で足り docs は extensions で自然に除外) |
| 408 | Tier 3 | **safety-critical な config 比較に shell glob を禁止し exact-match を必須化 (系統 C-1)** | todo21.md | S | なし (2026-08-10 採用。kill-switch 判定の部分一致で fail-closed を謳う step 自身が fail-open だった。該当コメントが無かったため症状が出ず潜伏していた) |
| 409 | Tier 1 | **shell の部分一致比較を検出するカスタムリントルール (系統 C-2)** | todo21.md | S-M | 順位 408 (規約側)。検出対象を安全装置の判定に絞れるかが採否の分かれ目。絞れなければ却下も正規の出口 (ADR-042 の mechanizable 判定) |
| 414 | Tier 3 | **「各出力面は新しい perimeter」原則と screening 関数の出口別分離を明文化 (系統 A-1)** | todo27.md | S | なし (2026-08-11 採用。#389 で PR タイトルが 3 つ目の公開面になり本文用 screening を流用できないと判明。3 ソースが独立に同一原則を指摘。ADR-054 へ output surface × wrapping context の対応表を追記) |
| 415 | Tier 3 | **PR 検出源を広げる変更の信頼スコープ検査チェックリスト (系統 A-2)** | todo22.md | XS | なし (2026-08-11 採用。#385 の security review が「origin push 権限と同等の信頼度のソースまで検出を拡張する」点を指摘。検出源追加時の確認項目を明文化) |
| 419 | Tier 3 | **takt run の解決規約 (PR 束縛 / status 判定) を全コンポーネント共通 convention 化 (系統 C-1)** | todo22.md | S | なし (2026-08-11 採用。同ロジックが merge-pipeline / orphan reaper / 将来の pr-monitor の 3 箇所以上で必要。ADR-024 と同じ DRY 昇格パターン。ADR-030 へ thread safety の保証範囲も補足) |
| 420 | Tier 2 | **run binding が並行起動下で破れないことの integration test (系統 C-2)** | todo22.md | M | なし (2026-08-11 採用。WP-18 dogfood で run 解決のインシデント 2 件が実発生。既存テストは単一セッション想定。並行バグは計装して実測すること = memory verify-concurrency-by-observation) |
| 421 | Tier 3 | **marker の命名・状態遷移・recovery ポリシーを統一規約にする (系統 C-3)** | todo22.md | XS | なし (2026-08-11 採用。marker 生成が Rust と takt workflow に分散し post-pr-review / post-merge-feedback の 2 系統で形式が揺れている) |
| 422 | Tier 3 | **cross-system parity テストの設計原則 (境界最小化の罠 / 方向性の非対称) を文書化 (系統 D-1)** | todo22.md | S | なし (2026-08-11 採用。workflow_awk_parity.rs の実装に 8 反復を要した根本原因。判定そのものを原本に実行させるところまでが要件だと明記) |
| 424 | Tier 2 | **UNC パス復元ロジックを Windows 実機で検証する (系統 E-1)** | todo22.md | M | なし (2026-08-11 採用。Linux では検証不可。本プロジェクトは Windows 固有 gotcha を反復して踏んでいる。実機再現が困難なら見送り判断を根拠つきで記録する) |
| 425 | Tier 2 | **jj の `git.auto-local-bookmark` 既定値への依存を CI で固定する (系統 E-2)** | todo22.md | M | なし (2026-08-11 採用。順位 397 の対処はこの既定値に依存しており、変わると前提が崩れるが気づく仕組みが無い) |
| 427 | Tier 1 | **`BookmarkSearch::RemoteOnly` への変異操作を検出する (系統 F-1)** | todo22.md | M | なし (2026-08-11 採用。ADR-013 の設計契約では読み取り専用だが呼び出し側の誤用は防げない。lint より型 (newtype) で不可能にする案と比較すること) |
| 428 | Tier 1 | **PR 番号を取る CLI の不正値 (`--pr 0` 等) を PreToolUse で検出する (系統 F-2)** | todo22.md | S | なし (2026-08-11 採用。#385 で exe 側は契約を得たが同型 CLI 追加時の漏れは防げない。exe の拒否で足りるなら不採用も正規の出口) |
| 432 | Tier 2 | **`check_concurrent_run_guard` の `.takt/runs` 全走査コストと保持ポリシー** | todo27.md | S-M | なし (2026-08-11 実測: run 538 件 / 174MB / 最古 46 日前 / クリーンアップ機構なし。現時点で実害は無いが単調増加。案 1 = 名前フィルタで走査を絞る、案 2 = 保持ポリシー) |
| 434 | Tier 3 | **telemetry 時間語義・不変条件・degraded 運用の文書補強 (ADR-062 / CLAUDE.md)** | todo14.md | XS | なし (2026-08-12 採番 — 孤児エントリの回復) |
| 435 | Tier 2 | **jj workspace/bookmark semantics の文書化 + pr-monitor 回帰テスト** | todo14.md | S-M | なし (2026-08-12 採番 — 孤児エントリの回復) |
| 437 | Tier 3 | **旧グローバル rules (.claude_old) の採否判断と再配置** | todo22.md | M | なし (2026-08-12 起票。マシン移行で ~/.claude/rules が消失し、ADR 9 本 + Rust ソース + hook メッセージ計 25 箇所超が dead pointer、グローバル文書対象タスク約 16 件の実施先が未定。採否はユーザー判断) |
| 438 | Tier 2 | **孤立ブランチの回収と後始末 (nightly 未マージクローズ 3 本 + 実装孤立 2 本)** | todo22.md | M | なし (2026-08-12 scan + gh 突合。⚠ nightly ブランチの先行削除は夜間ループの再選択事故を誘発するため回収 PR マージ後にのみ削除) |
| 439 | Tier 2 | **決定論 gate 結果の telemetry 統合 (観測不能の再発防止)** | todo22.md | M | なし (2026-08-12 起票。B1-loop NO-GO 判定が「観測手段の欠落」で立証不能に終わった再発防止。ADR-043 § Amendment 2026-08-12 参照) |
| 440 | Tier 2 | **weekly-review 成果物の保存問題 (dead pointer + cloud 移行後の保存先)** | todo22.md | S-M | なし (2026-08-12 起票。last-run の指す 2026-07-27.md が不在、ADR-070 移行後の保存先未確認。jj-robustness facet の bounded-lifetime 判定 = todo13.md の blocker) |
| 442 | Tier 3 | **security facet に「新規 fail-closed 検査の抜けを敵対的に探す」観点を追加** | todo22.md | S | なし (2026-08-12 起票。ADR-056 確定判定の二重 miss 分析で最も再現性の高い失敗パターン = PR #313 Critical 3 件) |
| 443 | Tier 2 | **fix 検証縮小 × re-gate 全 group 再実行の flaky 当たり面の縮小検討** | todo22.md | S-M | なし (2026-08-12 起票。ADR-058 確定判定で唯一の changed_block が flaky 誤 block と判明。negative result の永続化も正規の出口) |
| 450 | Tier 2 | **push-runner の bookmark 不在を早期検出し fallback のノイズを除去 (PR #400 T2-3)** | todo23.md | S | なし (2026-08-14 実測。削除済み bookmark への fallback がパースエラーを出してから中断し、対処法が読み取りにくい) |
| 452 | Tier 3 | **本リポ instruction とスキルリポ SKILL.md の同時反映チェックリスト (PR #400 T3-2)** | todo23.md | XS | なし (2026-08-14 採用。ADR-051 の具体化。スキルリポ側に約 110 行のコミット漏れが滞留していた検出も含める) |
| 453 | Tier 3 | **post-merge-feedback 分析 agent の書き込み先制約 (read-only facet の一時ファイル生成)** | todo23.md | S | なし (2026-08-14 起票。analyze_transcript.py の実観測。weekly の workspace-hygiene-scan が backstop、本タスクは上流修正で緊急度低) |
| 458 | Tier 2 | **`cli-ledger-cleanup` の統合テスト suite (提案 10 件を統合)** | todo23.md | M | なし (2026-08-15 採用。手動実測した安全側 3 ケースの自動化が起点。削除は取り返しがつかないため安全側こそ回り続ける必要がある) |
| 459 | Tier 2 | **weekly-review 周辺の決定論層テスト (提案 4 件を統合)** | todo23.md | S-M | なし (2026-08-15 採用。scan 失敗テストは検証対象が未確定 = shell のままか exe 化か。順位 448 と同じ構図) |
| 460 | Tier 3 | **外部入力の信頼境界と fail-closed の徒定形を ADR 化 (提案 4 件を統合)** | todo23.md | S | なし (2026-08-15 採用。本チェーンの Critical 2 件の根本にある原則。ADR-043 の具体化として位置づける) |
| 465 | Tier 1 | **docs 整合性と output-contract の drift を機械検証する (#409-#414 feedback 系統 A+B を統合)** | todo24.md | S-M | なし (旧依存だった順位 441 は 2026-08-26 に `cli-docs-lint` の `entry_pairing` として実装済み。実装先が同じなので、同 module へ相乗りするか独立 validator にするかを着手時に判断) |
| 468 | Tier 2 | **post-merge-feedback の takt run が起動直後に死ぬ経路 — 終了理由が記録されない** | todo24.md | S | なし (2026-08-18 起票。PR #417 の調査で判明。142 run 中 2 件が analyze 起動 34 秒以内に成果物ゼロで死亡。順位 444 は回復層の修正で死因には触れていない。まず終了コード / シグナルの観測を足す) |
| 471 | Tier 2 | **cross-crate 定数 pin と reaper 回帰テストの残片を埋める (#417+#420 feedback 採用、系統 B 実装 + C)** | todo24.md | XS-S | なし (元 3 提案のうち 1 件は起票時点で実装済みと判明。着手時に再確認する) |
| 472 | Tier 3 | **語彙・テスト作法・判断規律の convention 8 項目の行き先を決める (移設先 ADR or 却下、#418 / #419 / #420 / #421 / #423 feedback 採用、系統 B 規約 + D + E + F 規約)** | todo24.md | S-M | なし (docs のみ。分量次第で 3 セクションに PR 分割可) |
| 475 | Tier 2 | **`resolve_project_dir` の case-sensitive FS 複数一致が無言で 1 件に縮退する (不具合修正計画の退役準備中に発見、2026-08-19)** | todo24.md | S | なし (WSL Ubuntu-24.04 / ext4 で 5 回試行し毎回 1 件のみ返ることを確認。発現経路は未確認だが 不具合修正計画の削除後も記録を残すため起票) |
| 479 | Tier 1 | **手書きの「公開 API 一覧」doc が re-export とずれる — 決定論的な一致検査を入れる** | todo24.md | S | なし (実測で 22 件中 7 件が未記載。うち 3 件は PR #431 以前からの漏れで、単発ではなく継続的にずれる構造。doc を手で直す案は方針 (決定論的で積み上げる) に反するため lint 化で採用。Severity Low + Frequency Medium + Effort S + Risk None) |
| 480 | Tier 2 | **`owns()` が false を返す原因 (Owned / TakenOver / Unreadable) をログで区別する** | todo24.md | S | なし (lock 競合 (#364 型) の調査時にログから経路を再構成できない。判定は pure function に切り出せ unit test で固定可能。Severity Medium + Frequency Medium + Effort S + Risk None) |
| 483 | Tier 1 | **エラーメッセージの無制限 debug 補間を lint で検出する (PR #437 T1-1 採用)** | todo25.md | S | なし (`clip_for_message` を導入したのに順位セル `{raw:?}` だけ経由せず切り詰め保証が崩れていた。検出範囲の絞り込み方が設計の肝で、全 `{:?}` を禁じると誤検知だらけになる) |
| 495 | Tier 3 | **`lib-*` crate の責務分類基準が ADR-012 に無い** | todo25.md | S | なし (週次レビュー WR-2026-08-22-A04、severity=medium、facet=architecture、category=module-boundary) |
| 496 | Tier 3 | **docs の 50KB 超過 3 ファイルを物理分割する** | todo25.md | M | なし (2026-08-22 週次レビューの決定論 scan 由来。`todo-summary2.md` は表 1 枚のため節ではなく順位で切る必要がある) |
| 497 | Tier 1 | **PostToolUse で docs ファイルの 50KB 超過を即時ブロックする** | todo25.md | S | なし (2026-08-22 週次レビューの決定論 scan 由来。現在 file-length の検査は週次レビューの報告のみで、超過しても何も止まらない。順位 496 と対) |
| 503 | Tier 1 | **[improvement] doc と実装の同期を検査する (exit code 一覧 / 依存者リスト)** | todo26.md | M | なし (PR #456 / #464 feedback。実際に壊れた観測はまだ無く、予防のための検査) |
| 511 | Tier 2 | **[improvement] `todo-summary2.md` を 3 分割し明示列挙の呼び出し元を追随させる** | todo26.md | M | なし (79KB。機構は F1 で 3 分割対応済みだが `--repo` ならぬ `--summary-file` の明示列挙が package.json と nightly-todo.yml に残る。workflow を触るため auto lane 不可。着手時判断: どの順位で切るか) |
| 512 | Tier 3 | **[improvement] 50KB 超の詳細エントリファイル (`todo14.md` / `todo22.md`) を分割する** | todo26.md | M | なし (61KB / 59KB。移動したエントリの順位 table「ファイル」列の追随が必須で entry_pairing が強制する。着手時判断: 分割か孤児削除かを先に測る) |
| 513 | Tier 3 | **[improvement] 50KB 超の恒久ドキュメント (ADR-072 / 台帳 / workflow 2 件) の扱いを決める** | todo26.md | L | なし (126KB / 60KB / 67KB / 64KB。watchlist の走査範囲が `docs/todo*.md` に限られ構造的に見逃していた。着手時判断: 分割の可否をファイルごとに決め、走査範囲の拡張方針も併せて決める) |
| 514 | Tier 1 | **[improvement] パーサ堅牢化を仕組みで担保できるか調べる** | todo26.md | S | なし (#479 / #313 の 2 件が同型。規約でなく型の網羅性 / fixture 契約 / 計測の 3 案を比較してから決める) |
| 518 | Tier 1 | **[improvement] 順位 516・517 の再評価 (実害が観測されたときだけ着手する見送り follow-up)** | todo26.md | S | なし (ADR-042 § 改訂 2026-09-12 で見送り。再評価トリガー: `jj new` 忘れによる混入が再度観測されたら 516 の案、分割 refactor でテストが消えたまま merge された事例が観測されたら 517 の案。観測が無い限り着手しない) |
| 521 | Tier 3 | **[improvement] `scope_guard` の bounded-lifetime 判定に必要な実績が 48 日集まっていない** | todo26.md | S | なし (週次レビュー WR-2026-09-18-C01、severity=medium、facet=security。enforce mode 開始 2026-08-01 から観測時点 2026-09-18 まで 48 日 (両端を含めない日付差) で fix step 実行実績 0 件で、ADR-054 の決定トリガー「enforce mode で 3〜5 PR」が満たせず期限が無期限に延びている。着手時判断: telemetry 記録 (ADR-055) の追加を先に入れるか期限の再設定だけで済ませるかは着手時に決める) |
| 523 | Tier 2 | **[improvement] defect 流入の週次集計と退出基準の判定 (機4b)** | todo26.md | M | なし (2026-09-28 に不具合収束計画の退役で移送。判定の定義は ADR-079 § 退出基準。保留 feedback の一括採否は 2026-10-12 に本項を待たず実施済み) |
| 524 | Tier 1 | **[improvement] `-u` 無しの `jj squash` を PreToolUse で止める** | todo26.md | S | なし (2026-09-28 移送。headless で結合 editor が開いて止まる。ADR-042 § 撤廃の型 A) |
| 525 | Tier 2 | **[improvement] `pnpm create-pr` の `--body` 引数を物理削除する** | todo26.md | S | なし (2026-09-28 移送。複数行本文の切り捨て事故の入口を消す。ADR-042 § 撤廃の型 B) |
| 526 | Tier 2 | **[improvement] docs-only PR では post-merge feedback を起動しない** | todo26.md | S | なし (2026-09-28 移送。lib-docs-policy の判定を merge-pipeline の起動判定へ繋ぐ。ADR-042 § 撤廃の型 C) |
| 527 | Tier 3 | **[improvement] 永続文書から揮発性の成果物への参照を棚卸しする** | todo26.md | M | 順位 358 (規律と検査) (2026-09-28 に Claude Code Insights フォローアップの退役で移送。docs/ から揮発パスへの参照 247 件) |
| 528 | Tier 3 | **[improvement] security-review / supervisor-validation の output-contract を用意する** | todo26.md | S | なし (2026-09-28 移送。format 名だけ宣言され契約ファイルが無い) |
| 529 | Tier 3 | **[improvement] 蓄積した feedback レポートを横断して反復する指摘を抽出する (承認付き)** | todo26.md | M | なし (2026-09-28 移送。提案レポートまでを自動化し、登録はユーザー承認を経る) |
| 530 | Tier 2 | **[improvement] テストのリポジトリルート解決をコンパイル時の値から実行時の探索へ移す** | todo28.md | S | なし (2026-09-28 に順位なしエントリの仕分けから採番。週次レビュー WR-2026-08-15-J01 / J02、WR-2026-09-18-J02 で再検出。範囲は lib-ledger と post-tool-linter coverage.rs の 2 ファイル。着手前に発症を実測し、しなければ負の結果として閉じる) |
| 531 | Tier 3 | **[improvement] Stop hook と push gate の二重検査を意図した二層として明文化する** | todo28.md | S | なし (2026-09-28 採番。WR-2026-07-01-A01 を「両方残す」で決着 = ユーザー判断。ADR-004 への役割追記と push-runner-config の古いコメント修正。これに依存していた順位 522 は前提誤りで取り下げ。Stop の Rust は clippy だけで全体約 2 秒 (ADR-004 WP-05 の実測) のため、docs-only で飛ばしても 1 秒未満しか縮まない) |
| 532 | Tier 3 | **[improvement] analyze-coderabbit facet の「Windows only」前提を Linux 対応後の実態に合わせる** | todo28.md | S | なし (2026-09-28 の仕分け中に発見。ADR-063 / 065 の後も cross-platform 指摘を Info へ落とす規則が残る。正当な指摘が落とされた事例はまず探す) |
| 533 | Tier 1 | **[improvement] allow-without-reason を属性単位の判定 (構文ベース) へ移す再評価 (トリガー付きの見送り follow-up)** | todo28.md | S | なし (2026-10-08、PR #548 CodeRabbit 指摘への判断で見送り。同じ行の 2 つ目以降 / 他のコードの後ろの allow 属性は rule㉕ の意図的な対象外。再評価トリガー: 対象外の形が rg で 1 件以上見つかる / 1 行に複数 allow を認める方針になる / 同種の属性 rule で同じ限界が問題になる) |
| 538 | Tier 1 | **[improvement] 空の基準コミットに `jj new -m` するのを PreToolUse で止める (段 3)** | todo28.md | M | なし (依存先の順位 537 は完了。基準コミットを機械的に識別する手段と、jj を起動する検査の副作用テストが要る) |
| 539 | Tier 2 | **[improvement] post_steps 残骸検知を空の基準コミットから切り離せるか調べる (段 4)** | todo28.md | M | なし (調査。依存先の順位 537 は回帰テストとともに完了) |
| 544 | Tier 2 | **[improvement] 範囲で書いた退役を範囲全体の退役と読み、表駆動テストで固定する** | todo28.md | S | なし (2026-10-12、#500 feedback。範囲全体を退役と読むのはユーザー判断。auto lane) |
| 545 | Tier 3 | **[improvement] 試験運用 ADR の再評価期限を索引タグに記入する** | todo28.md | M | なし (2026-10-12、#549 feedback。42 件中 34 件は期限の日付が無く、期限切れが 3 件ある。ユーザーと二人三脚) |
| 546 | Tier 1 | **[improvement] 試験運用 ADR の期限切れと `(仮)` の外し忘れを lint:docs で検出する** | todo28.md | S | 順位 545 (索引タグに期限が入ってから auto lane へ) |
| 548 | Tier 2 | **[improvement] lane マーカーを絵文字から文字列へ置き換える (絵文字の全面禁止 段 2)** | todo28.md | M | なし (2026-10-12 ユーザー決定。段 1 = 台帳の Tier 表記は同日実施済み。Guard 禁止パスの改修なので human lane) |
| 549 | Tier 1 | **[improvement] ドキュメントの絵文字を一掃し、検出したら即時エラーにする (段 3)** | todo28.md | M | 順位 548 (docs の絵文字は 43 ファイル 263 個。facet の出力契約の置き換えを含む) |
| 550 | Tier 3 | **[improvement] post-merge feedback の判断基準を ADR へ追記する** | todo28.md | S | なし (2026-10-12。ADR-044 / 049 / 041 / 025 / 043 / 064 の 6 項目。機械化できず置き場が ADR しか無いもの) |
| 551 | Tier 2 | **[improvement] analyze-session facet のスキーマ例と縮約の実装のずれを検査する** | todo29.md | S | なし (2026-10-12、#518 feedback。auto lane) |
| 557 | Tier 1 | **[improvement] `--no-install` の無い `npx` を検査で止める** | todo29.md | S | なし (前提の順位 556 は 2026-10-29 完了、既存 3 件は解消済み) |
| 558 | Tier 1 | **[improvement] post_tool_linter の対象拡張子に `.mjs` を加える** | todo29.md | XS | なし (前提の順位 556 は 2026-10-29 完了。変更先が `.claude/` なので human lane) |
| 559 | Tier 2 | **[improvement] テンプレートで既定 preset を言語ごとに意図して外せるようにする** | todo29.md | M | なし (2026-10-12、#522 feedback。templates は既定 preset 9 個のうち 5 個を黙って欠いている。config スキーマの変更) |
| 564 | Tier 2 | **[improvement] deploy scripts のテストの残りを埋める** | todo29.md | S | なし (#515 / #516 feedback。auto lane に載せるなら保留中の順位 589 が前提) |
| 569 | Tier 2 | **[improvement] lib-telemetry のテストの残りを埋める** | todo29.md | XS | なし (2026-10-12、#543 / #511 feedback。auto lane) |
| 570 | Tier 2 | **[improvement] telemetry-report の preset 登録と `custom-block` 正規化のずれを直す** | todo29.md | S | なし (2026-10-12 の調査で判明。集計仕様の判断を含むので human lane) |
| 579 | Tier 2 | **[defect:G1] `pnpm push` の後に手元でビルドした exe が nightly 版へ戻る (takt のサブセッションの SessionStart が原因と推定)** | todo29.md | S-M | なし (2026-10-14 に mtime の巻き戻りで観測。原因は時刻の一致からの推定。対処の選択は着手時判断) |
| 587 | Tier 2 | **[improvement] 手元の deploy と cloud の配置が同時に走っても、手元の exe を nightly 版で上書きしない** | todo29.md | M | なし (2026-10-31、#600 の post-merge feedback。排他の方式を決める判断があるので human lane) |
| 588 | Tier 2 | **[improvement] サンプル由来の `src/sample.*` と `py-lint` / `py-typecheck` の要否を調べて撤去する** | todo29.md | S | なし (2026-10-31、#602 の post-merge feedback。lint の fixture かを着手時に調べる) |
| 592 | Tier 1 | **[improvement] entry_pairing の検査を `docs/on-hold/` にも広げる** | todo29.md | M | なし (2026-11-04、#604 の post-merge feedback) |
| 595 | Tier 2 | **[improvement] lint-workflows の jq 略記検査とコメント接頭辞のテストを足す** | todo29.md | S | なし (2026-11-04、#607 の post-merge feedback) |
| 598 | Tier 2 | **[improvement] post-merge feedback の transcript から takt の子セッションを除き、merge-pr が `--` を受けるようにする** | todo29.md | M | なし (2026-11-06、#616〜#619 の post-merge feedback。子セッションの見分け方は着手前に決める) |
| 599 | Tier 2 | **[improvement] jj-op-verify の分類を実際の jj で固定し、後ろのヘルプフラグを照合しない** | todo29.md | M | なし (2026-11-06、#619 の post-merge feedback) |
| 604 | Tier 2 | **[improvement] ISO8601 と暦日の変換を中立の crate に 1 本化する** | todo29.md | M | なし (2026-11-10、WR-2026-11-10-M01) |
| 606 | Tier 2 | **[improvement] `docs_files` を `lib-ledger` へ移し、`cli-*` crate 間の依存をなくす** | todo29.md | S | 順位 592 と同じ関数を変更するため順序に注意 (2026-11-10、WR-2026-11-10-A01) |
| 609 | Tier 2 | **[improvement] pr-monitor の analyze で Claude が即時に失敗したら、認証の失効を疑う理由を示して落とす** | todo29.md | S | なし (2026-11-13、#635 / #636 の post-merge feedback。Guard 禁止パスのため human lane) |
| 612 | Tier 1 | **[improvement] custom lint rule がコメントと raw string の中の違反例で発火しないようにする** | todo29.md | M | なし (2026-11-16、順位 591 の点検で判明。14 rule ともブロックコメント内で発火。実害の観測を待ってから対処を選ぶ) |
| 616 | Tier 1 | **[improvement] `pnpm threads fixed` / `rejected` の要約を、標準入力からも受け取る** | todo29.md | M | なし (2026-11-23、#661 の post-merge feedback。#660 の候補も同じ事象) |
| 617 | Tier 2 | **[improvement] post-merge feedback が読む会話記録から、無関係な記録を除く** | todo29.md | M | なし (2026-11-23、#658 / #661 の post-merge feedback。別 session の記録を混ぜるのが仕様かを着手時に確かめる) |
| 618 | Tier 2 | **[improvement] Outside diff の節のパーサのテストに、CommonMark 仕様書の fence の例を入れる** | todo29.md | M | なし (2026-11-23、#657 の post-merge feedback) |
| 619 | Tier 2 | **[improvement] guard と preset の案内文に書いたコマンドが、有効な preset に止められないことを検査する** | todo29.md | S | なし (2026-11-23、#660 の post-merge feedback) |
| 624 | Tier 3 | **[improvement] ファイル長と関数長の閾値を、hook の定数を持ち主にして揃える** | todo30.md | S | なし (2026-11-23、WR-2026-11-23-A02。builtin knowledge の shadow 方法は着手時判断) |
| 625 | Tier 3 | **[improvement] 台帳の棚卸し手順の検査範囲を `docs/todo-summary*.md` に広げる** | todo30.md | XS | なし (2026-11-23、WR-2026-11-23-T01) |
| 627 | Tier 3 | **[improvement] 順位 6 (Branch Protection の整備) の要否と完了状況を確かめる** | todo30.md | XS | なし (2026-11-23、WR-2026-11-23-T02) |
| 628 | Tier 1 | **[improvement] scope guard の allowlist を、finding のファイルと PR の diff の対象ファイルの積集合にする** | todo30.md | M | なし (2026-11-24、順位 622 の設計決定 (b) を切り出し。過去の post-pr fix の実績確認が先) |
| 630 | Tier 2 | **[improvement] PR 検出の「push 先は本家」という前提を、仕様としてコードとテストに書く** | todo30.md | S | なし (2026-11-25、#665 の post-merge feedback) |
| 636 | Tier 2 | **[improvement] weekly-review の finding を、集約の前にソースと突き合わせて確かめる step を足す** | todo30.md | M | なし (2026-12-04、insights 2026-12-02 の On the Horizon。誤検知の割合を ADR-031 の閾値と比べる) |
| 637 | Tier 2 | **[defect:G2] hooks-stop-report-language の e2e が、config を exe の隣の共有ファイルに書かない** | todo30.md | S | なし (2026-12-08、#681 / #682 の post-merge feedback。#681 の push を flaky で止めた) |
| 638 | Tier 2 | **[improvement] config の `blocked_patterns` に書かれた preset 名が、exe の知っている名前であることをテストで確かめる** | todo30.md | S | なし (2026-12-08、#679 の post-merge feedback。templates も対象) |
| 639 | Tier 3 | **[improvement] ADR-006 § 改訂 (2026-12-05) の「守りは弱くならない」に、派生プロジェクトの fail-open を書く** | todo30.md | XS | なし (2026-12-08、#679 の post-merge feedback) |
| 640 | Tier 3 | **[improvement] ADR-031 の workflow 構成を、決定論 scan 3 つの現状に合わせる** | todo30.md | XS | なし (2026-12-09、WR-2026-12-09-A01) |
| 642 | Tier 2 | **[improvement] push_jj_bookmark の jj I/O 関数の複製を、lib-jj-helpers に寄せる** | todo30.md | M | なし (2026-12-09、WR-2026-12-09-S01。wait variant の揃え方は着手時判断) |
| 643 | Tier 2 | **[improvement] deletion_guard のレビュー回数名のテストを、挙動名のテストに分ける** | todo30.md | S | なし (2026-12-09、WR-2026-12-09-S02。7 関数が対象) |
| 644 | Tier 1 | **[improvement] 許可リストの引数ワイルドカードを、実行できる範囲に合わせて絞る** | todo30.md | S | なし (2026-12-09、WR-2026-12-09-C02。対象は cli-pr-monitor / mutate / wsl-run。wsl-run は nextest の `--archive-file` が検査を通る (PR #684 のレビュー)) |
| 645 | Tier 3 | **[improvement] hooks-post-tool-comment-lint-rust の 4 つの役割を、ADR-012 と照らして整理する** | todo30.md | S | なし (2026-12-09、WR-2026-12-09-A04。分割か ADR の例外追記かは着手時判断) |
| 646 | Tier 2 | **[improvement] nightly release の exe に artifact attestation を付け、置く前に検証する** | todo31.md | M | なし (2026-12-11、exe の出どころの整理。今の検証は同じ release の sha256 だけで、取れなければ飛ばす。クラウドで `gh` が使えるかは着手時に確かめる) |
| 647 | Tier 1 | **[improvement] `target/` のビルド成果物を、エージェントが直接起動するのを止める** | todo31.md | S | なし (2026-12-11、Claude がテストバイナリを直接起動しかけた件) |
| 648 | Tier 2 | **[improvement] Rust の依存の出どころと既知の脆弱性を、CI で検査する** | todo31.md | S-M | なし (2026-12-11、exe の出どころの整理。cargo-deny の sources と advisories から始める) |

**着手順**: 本 table は着手の順番を持たない。何から着手するかは、着手するときにその時点の状況で決める ([ADR-090](adr/adr-090-todo-tier-as-kind.md) 決定 4)。2026-11-12 まであった「戦略」の行 (Tier 1 → 2 → 3 の順に片付ける) は、Tier を優先度として扱っていたため削除した。
