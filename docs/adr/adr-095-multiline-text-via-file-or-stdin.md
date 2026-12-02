# ADR-095: 複数行のテキストは、ファイルか stdin で渡す

## ステータス

採用 (2026-12-03)

> commit メッセージ、PR 本文、スクリプトなどの複数行のテキストは、scratchpad のファイルに書いてそのパスを渡すか、stdin で流す。Windows では、Volta の shim (`node` / `npm` / `npx` / `pnpm` / `yarn`) に複数行の引数を渡すと、改行より後ろが黙って捨てられる。この形は preset `volta-multiline-arg-block` が止める。

## コンテキスト

複数行のテキストをコマンドの引数に直接書くと、Windows で壊れることが繰り返し起きていた。

- `pnpm create-pr -- --body "$(cat body.md)"` で PR 本文が 1 行目だけになった (PR #134 / #181 / #393)。[ADR-028](adr-028-pnpm-create-pr-gate.md) 原則 6 で `--body-file` に決めた
- `node -e` の複数行のスクリプトが 1 行目だけ実行された。preset `node-eval-cmd-meta-block` が止める (順位 477)
- insights (2026-12-02) は「PowerShell の here-string が stdin として渡らず、ファイル経由に切り替えるまで試行が続いた」と集計した

どれも memory か個別の ADR に書かれているだけで、共通の原因と方針を書いた場所が無かった。insights の提案は「Bash ツールは cmd.exe を通る」を前提にしていたので、着手前に経路ごとに実測した ([ADR-075](adr-075-verify-premises-before-acting.md))。

### 実測 (2026-12-03、Windows 11)

引数と stdin をそのまま JSON で出すスクリプトに、`line1` と `line2` の 2 行を渡した。引数では、後ろに別の引数 `x` も続けた。

| 経路 | 複数行を引数で渡す | stdin で流す |
|---|---|---|
| Volta の shim の `node`、Bash ツールから | `["line1"]`。2 行目と後ろの `x` が消え、終了コード 0 | 壊れない |
| Volta の shim の `node`、PowerShell ツールから (here-string を引数に) | 同上 | 壊れない (`$s \| node x.mjs`) |
| 本物の `node.exe` をパスで直接呼ぶ (Bash / PowerShell) | `["line1\nline2", "x"]`。壊れない | — |

原因は Volta の shim で、引数が cmd.exe を経由する。Bash ツールは Git Bash で、cmd.exe を通らない。`jj` / `gh` / `git` はネイティブの exe なので、複数行の引数を壊さない (このリポジトリの `jj describe -m` の複数行メッセージは問題なく記録されている)。PowerShell の here-string は stdin に流せば壊れず、壊れたのは引数として shim に渡したときだった。

## 決定

### 1. 複数行のテキストは、ファイルか stdin で渡す

- 受け取るコマンドがファイルを受け付けるなら、scratchpad のファイルに Write ツールで書き、そのパスを渡す。PR 本文は [ADR-028](adr-028-pnpm-create-pr-gate.md) 原則 6 の `--body-file` を使う
- ファイルを受け付けないなら stdin で流す (`node x.mjs < <path>`、heredoc、PowerShell の `$s | node x.mjs`)
- スクリプトは `node -e` に書かず、ファイルに書いて `node <file>` で実行する

ネイティブの exe (`jj describe -m` など) には複数行の引数を渡してよい。壊れるのは shim だけで、同じ方針を全部のコマンドに強いると、普段の `jj describe -m` まで書き換えることになる。

### 2. 機構で止める範囲

| 形 | 止める機構 |
|---|---|
| `node -e` / `--eval` / `-p` / `--print` のスクリプトの改行と cmd.exe のメタ文字 | preset `node-eval-cmd-meta-block` (順位 477) |
| shim のコマンドに渡す、改行を含む引用符付きの引数 | preset `volta-multiline-arg-block` (本 ADR) |
| shim のコマンドに渡す `"$(cat file)"` / `"$(<file)"` (PR #393 の形。改行は実行時に入る) | 同上 |
| shim のコマンドに PowerShell の here-string を直接書いた引数 (`@'` で行が終わる) | 同上 |
| shim のコマンドに渡す、実行時に改行になるエスケープ (bash の `$'a\nb'`、PowerShell の `` "a`nb" ``) | 同上 |

引用の前に文字が付いた引数 (`--body="$(cat f)"`) も同じに止める。`\` と `` ` `` は sh と PowerShell でエスケープかただの文字かが入れ替わるので、両方の読み方で探し、どちらかで見つかれば止める ([ADR-043](adr-043-security-gates-fail-closed.md))。この 2 点は PR #676 のレビューで見つかった抜け道で、[ADR-093](adr-093-inert-text-stripping-for-jj-presets.md) 決定 6 の手順で同じ系統の変種をまとめて塞いだ。

`volta-multiline-arg-block` は既定で有効にし、Windows でだけ効かせる ([ADR-042](adr-042-rule-vs-mechanism-boundary.md): 形が決まっていて機械で判定できる)。壊れ方が終了コード 0 で、実行結果からは気づけないので、規約に置かずに止める。判定の詳細は `src/hooks-pre-tool-validate/src/presets/safety/volta_multiline.rs` の doc にある。

### 3. 止めないもの

- 変数を展開する引数 (`"$body"`、PowerShell の `$s`)。中身が複数行かを、実行前の文字列からは知れない
- `"$(cat file)"` 以外のコマンド置換 (`"$(pwd)"`、`"$(jj log ...)"`)。1 行を返すものがほとんどで、止めると普段のコマンドを妨げる

## 結果

- shim に複数行の引数を渡すと、実行前に止まり、ファイルか stdin へ誘導される
- 変数経由で渡すと止まらない。`--body-file` などの経路を使う規約 (決定 1) が残る
- 受け入れた誤検知: heredoc の本文の行頭に shim のコマンドと複数行の引用符付きの引数を書くと、実行されない本文でも止まる。preset はコマンド全体に当てるためで、[ADR-093](adr-093-inert-text-stripping-for-jj-presets.md) の本文を外す処理は jj 系の preset に限っており、ここには広げない。止まったら本文をファイルに書く

## 関連

- [ADR-028](adr-028-pnpm-create-pr-gate.md) 原則 6: PR 本文の `--body-file`
- [ADR-042](adr-042-rule-vs-mechanism-boundary.md): 規約と機構の境界
- [ADR-075](adr-075-verify-premises-before-acting.md): 着手前の前提の実測
- 順位 477: `node-eval-cmd-meta-block`
