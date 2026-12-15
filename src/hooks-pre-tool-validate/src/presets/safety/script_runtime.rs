//! script-runtime-block プリセット (opt-in)。

use crate::blocked_patterns::BlockedPattern;
use regex::Regex;

pub(crate) const SCRIPT_RUNTIME_MSG: &str = r#"**このプロジェクトで使わない言語ランタイムの実行がブロックされました**

このプロジェクトが使う言語は Rust と TypeScript (node) だけです。python / perl / ruby / go / java / php / lua / R /
deno / bun と、Windows のスクリプトホスト (cscript / wscript / mshta) は実行しません。その場で書いたスクリプトは
中身を確かめないまま走り、ファイルの破壊や外部への送信を起こし得るためです。

**代わりに使うもの:**
| 目的 | 使うもの |
|------|---------|
| ファイルの書き換え | Edit / Write ツール |
| ファイルの検索・読み取り | Grep / Glob / Read ツール |
| JSON / JSONL の抽出・集計 | `pnpm -s tool:json-query <file> --where k=v --select a,b --count --group-by k` |
| Markdown の節の取り出し | `pnpm -s tool:md-section <file> <見出し>` (`--list` で見出し一覧) |
| 上で足りない処理 | TypeScript のファイルを scratchpad に書いて `node <file>.ts` で実行する |

よく使う調査なら、`scripts/tools/` に読み取り専用のツールとして足し、許可リストに登録してください。

**誤検知の場合:** 次の 2 つはコマンドとして扱われます。書き方を変えてください。
- heredoc やコミットメッセージの本文で、行頭がこれらの名前 (`python` など) で始まる行
  (例: `Python` と書く、前に語を置く。長い本文は Write でファイルに書いて渡す)
- 引用符の中で `(` や `;` の直後にこれらの名前がある文字列 (例: `echo "(python3 -V)"`)"#;

/// このプロジェクトで使わない言語ランタイムを、実行している位置で止める (opt-in)。
///
/// # なぜブロックするか
///
/// ユーザー判断 (2026-11-03): 「突然良からぬスクリプトを実行されて、ローカル環境や PC が壊されたり、
/// 情報を外部に送信されたりすること」が一番の懸念。このリポジトリが使う言語は Rust と TypeScript
/// だけなので、他のランタイムは止めても困らない。止めた後の手段として、調査用の読み取り専用
/// ツール (`scripts/tools/`、PR #613) を許可リストに入れてある。許可の確認ではなく hook で止めるのは、
/// 確認が出る前に agent が別の手段へ切り替えられるようにするため (確認を待たずに済む)。
///
/// # 対象
///
/// - python 系: `python` / `python3` / `python3.12` / `pythonw` / `py` / `pip` / `pip3` / `pipx` / `uv` / `uvx`
/// - `perl` / `ruby` / `gem` / `irb` / `go` / `java` / `javac` / `jshell` / `php` / `lua` / `R` /
///   `Rscript` / `deno` / `bun` / `bunx`
/// - Windows のスクリプトホスト: `cscript` / `wscript` / `mshta`
/// - スクリプトファイルの直接実行: `./x.py` / `tools\x.pl` など (拡張子 `.py` `.pyw` `.pl` `.rb` `.php`
///   `.vbs` `.vbe` `.wsf` `.hta` `.jar`。Windows ではファイルの関連付けでランタイムが起動する)
///
/// 実行ファイルはパス付き (`.venv/bin/python`)・`.exe` 付き・引用符付き (`& "C:\Python312\python.exe"`) でもよい。
///
/// # 大文字小文字
///
/// 素の名前は小文字だけを止める。英文の行頭の `Go to ...` / `Python is ...` をコマンドと取り違えないため。
/// パスか `.exe` が付けば大文字小文字を区別しない (`PYTHON.EXE` / `C:\Python312\Python.exe`。
/// Windows ではどちらも実行できる)。拡張子も区別しない (`run.PY`)。素の `Python a.py` は止めない
/// (2026-11-04 ユーザー判断、PR #614 のレビュー)。
///
/// # 実行している位置だけを見る
///
/// 名前が**コマンドの位置**にあるときだけ止める。`grep -rn python docs/` や `which python` は止めない。
/// コマンドの位置は次のとおり:
///
/// - 行頭、`;` `&` `|` `(` (`$(` を含む) バッククォートの直後
/// - コマンドの位置にある、シェルに渡す文字列の先頭: `bash -c "..."` / `sh -lc '...'` /
///   `pwsh -Command "..."` / `cmd /c ...`。`echo "bash -c python3"` のような表示は止めない
/// - コマンドの位置にある `find ... -exec` / `-execdir` / `-ok` の直後
///
/// その位置と名前の間には、環境変数の代入、`env` / `command -p` / `exec` / `time` / `nohup` / `sudo` /
/// `nice` / `xargs`、PowerShell の `&` と `Start-Process` を置ける。
///
/// - 前置きごとに、値を取るオプションを列挙して値ごと読み飛ばす (`sudo -u root` / `nice -n 5` /
///   `env -u NAME` / `xargs -a list.txt`)。値を取らないフラグは後ろの語を消費しない。値の有無を
///   一般化すると `xargs -0 grep -l python` の `grep` を値として読み飛ばし、検索の `python` を
///   実行とみなしてしまう
/// - `command -v` / `-V` は名前を引くだけで実行しないので、`command` には実行する `-p` と、
///   オプションの終わりを示す `--` だけを許す。`--` の後ろはオプションではないので、`command -- -p python3`
///   の `-p` は実行するコマンドの名前として読む (PR #616 のレビュー)
/// - `Start-Process` は値を取らない switch (NoNewWindow / PassThru / Wait / LoadUserProfile /
///   UseNewEnvironment と、共通パラメータの Verbose / Debug / WhatIf / Confirm) を読み飛ばし、値を取る
///   パラメータ (ArgumentList / Credential / WorkingDirectory / WindowStyle / RedirectStandard* / Verb /
///   Environment と、共通パラメータの ErrorAction / WarningAction / InformationAction / *Variable /
///   OutBuffer / ProgressAction) は値ごと読み飛ばす。PowerShell は一意な省略形も受け付けるので、
///   区別できるところまで先頭の文字を見る (`-W` は `wai` / `wh` / `wo` / `win` / `war`、`-P` は
///   `pas` / `pi` / `pv` / `pr` と、FilePath の別名の `ps` / `pat`)。省略形にならない別名は完全一致で
///   見る (switch の `-vb` / `-wi` / `-cf`、値を取る `-wa` / `-wv`)。`-Verb` は値を取り `-Verbose` は
///   取らないので、switch 側は `verbo` まで見る (`v` だけで値を取る側に入れると `-Verbose python` の
///   `python` を値として読み飛ばす。#614 の穴)
/// - 省略形が共通パラメータとも一致するときは、PowerShell は Start-Process 自身のパラメータを選ぶ。
///   このため `-c` は Credential、`-v` / `-ve` / `-ver` は Verb として値を取る (順位 601、pwsh 7.6 で実測)
/// - 実行するファイルは `-FilePath python` と `-FilePath:python` の両方の形で読む。
///   `-ArgumentList python -FilePath node` の `python` は値なので止めない
/// - パラメータの読み方は、全パラメータ・全省略形の表駆動テスト (`tests.rs` の `start_process_table`) が
///   PowerShell の解決規則と突き合わせている。パラメータを足し引きしたら、そちらの表も直す
/// - switch と値を取るパラメータの読み方は、どちらか一方で後ろの名前に届けば止まる。区別が効くのは、
///   値を取るパラメータの値にある名前を、switch の後ろの名前と読み違えない側である
///
/// 名前の後ろは空白・行末・`;`・`&`・`<`・`>` のどれかでなければならない (`python3>out.txt` /
/// `python3<in.txt` も止める。PR #649 のレビュー)。`|` と `)` を境界にしないのは、
/// `grep -E "(ruby|perl)"` / `rg "a|perl|b"` のような検索の正規表現を止めないため。`(` と `|` の直後は
/// コマンドの位置とみなすので、境界に足すと選択肢を並べた検索が止まる。代わりに、空白も引数も無い
/// `python3|cat` / `(python3)` は止まらない (2026-11-18 ユーザー判断)。
///
/// 境界にした `<` `>` は、引用符の無いパスの文字にも含めない。含めると `cat<scripts/tool.py>copy.txt`
/// の `cat<scripts/tool.py` 全体をパスとして読み、読むだけのコマンドを止める (PR #650 のレビュー)。
///
/// # 限界
///
/// - 行頭を位置とみなすので、heredoc やメッセージの本文で行頭が `python ` などで始まると止まる
///   (メッセージで書き出しの変更を案内する)
/// - 引用符の内外を区別しないので、`echo "(python3 -V)"` のように引用符の中の `(` `;` の直後に名前が
///   あると止まる (止めすぎの側で、書き方を変えれば済む。正規表現では引用の状態を追えない。
///   2026-11-04 ユーザー判断、PR #614 のレビュー)
/// - 列挙していない前置きのオプション、名前を変数に入れて呼ぶ (`$P a.py`)、別のスクリプトの中から
///   呼ぶ、といった間接的な起動は見ない
pub(crate) fn preset_script_runtime() -> Vec<BlockedPattern> {
    const BASE: &str = r"(?:python(?:w|[23](?:\.\d+)?)?|py|pip(?:[23](?:\.\d+)?)?|pipx|uvx?|perl|ruby|gem|irb|go|java|javac|jshell|php|lua|Rscript|R|deno|bun|bunx|cscript|wscript|mshta)";
    const EXTENSIONS: &str = r"(?i:\.(?:py|pyw|pl|rb|php|vbs|vbe|wsf|hta|jar))";
    let runtime_in = |path_char: &str| {
        format!(
            r"(?:(?i:{path_char}*[\\/]{BASE}(?:\.exe)?)|(?i:{BASE}\.exe)|{BASE}|{path_char}*{EXTENSIONS})"
        )
    };
    let pattern = format!(r"(?m){}{}", command_head(), program_name(runtime_in));
    vec![BlockedPattern {
        pattern: Regex::new(&pattern).unwrap(),
        exception: None,
        message: SCRIPT_RUNTIME_MSG,
    }]
}

/// 実行するプログラムの名前 (引用符なし・`"` 付き・`'` 付き) と、その後ろの境界に一致する正規表現。
///
/// `name_in` は、パスに使える文字の文字クラスを受け取り、名前の選択肢を返す。引用符の種類ごとに
/// 文字クラスを変えて呼ぶ。境界と文字クラスの決め方は [`preset_script_runtime`] の doc のとおり
/// (`<` `>` を境界にし、引用符の無いパスの文字には含めない)。`wsl-direct-block` も同じ境界で `wsl` を
/// 見るので、ここを共有する (#649 / #650 で 2 ファイルへ手で同じ変更を入れ、片方の更新漏れで退行した)。
///
/// `target-exe-block` は、引用符の有無で照合する位置を分けるので、部品 ([`unquoted_program_name`] /
/// [`quoted_program_name`] / [`program_end`]) を直接組み合わせる。
pub(crate) fn program_name(name_in: impl Fn(&str) -> String) -> String {
    format!(
        "(?:{}|{}){}",
        quoted_program_name(&name_in),
        unquoted_program_name(&name_in),
        program_end("")
    )
}

/// 引用符の無い名前。パスの文字に引用符と境界の文字 (`<` `>` を含む) を含めない。
pub(crate) fn unquoted_program_name(name_in: impl Fn(&str) -> String) -> String {
    name_in(r#"[^\s"';&|<>]"#)
}

/// `"` 付きか `'` 付きの名前。引用符の中では空白もパスの文字に含める。
pub(crate) fn quoted_program_name(name_in: impl Fn(&str) -> String) -> String {
    format!(r#"(?:"{}"|'{}')"#, name_in(r#"[^"\n]"#), name_in(r"[^'\n]"))
}

/// 名前の後ろの境界 (空白・行末・`;`・`&`・`<`・`>`)。`extra` は境界に足す文字で、文字クラスの中に置く。
pub(crate) fn program_end(extra: &str) -> String {
    format!(r"(?:\s|$|[;&<>{extra}])")
}

/// コマンドの位置から、実行するプログラムの名前の直前までに一致する正規表現 (`(?m)` は呼び手が付ける)。
///
/// 位置と前置きの読み方は [`preset_script_runtime`] の doc のとおり。`wsl-direct-block` も同じ読み方で
/// `wsl` を見るので、ここを共有する。
pub(crate) fn command_head() -> String {
    command_head_with(true)
}

/// [`command_head`] から、シェルに渡す文字列 (`bash -c '...'` など) の中へ入る読み方を除いたもの。
///
/// `target-exe-block` が、引用符付きのパスを直接の起動位置でだけ照合するために使う。シェル文字列の
/// 開始の引用符は [`command_head`] が読み飛ばしてもよい作りなので、そこへ引用符付きのパスの照合を
/// 続けると、シェル文字列全体 (`'cargo test --target-dir target/x'`) を 1 つのパスとして読む (PR #688 の
/// レビュー)。
pub(crate) fn direct_command_head() -> String {
    command_head_with(false)
}

fn command_head_with(shell_string: bool) -> String {
    const COMMAND_POSITION: &str = r"(?:^|[;&|(\n`])\s*(?:&\s*)?";
    const ENV: &str = r"env(?:\s+(?:(?:-[uC]|--unset|--chdir)\s+\S+|-\S+))*";
    const SUDO: &str = r"sudo(?:\s+(?:(?:-[ugCDhprtTU]|--(?:user|group|host|prompt|chdir|role|type|other-user|close-from|command-timeout))\s+\S+|-\S+))*";
    const NICE: &str = r"nice(?:\s+(?:(?:-n|--adjustment)\s+\S+|-\S+))*";
    const XARGS: &str = r"xargs(?:\s+(?:(?:-[adEILnPs]|--(?:arg-file|delimiter|eof|replace|max-lines|max-args|max-procs|max-chars|process-slot-var))\s+\S+|-\S+))*";
    const TIME: &str = r"time(?:\s+(?:-[fo]\s+\S+|-\S+))*";
    const EXEC: &str = r"exec(?:\s+(?:-a\s+\S+|-\S+))*";
    const COMMAND: &str = r"command(?:\s+-p)*(?:\s+--)?";
    const START_PROCESS_SWITCH: &str = r"-(?i:(?:n|pas|wai|l|u|verbo|d|wh|co)\w*|vb|wi|cf)(?::\S+)?";
    const START_PROCESS_VALUED: &str =
        r"-(?i:(?:a|cr|wo|win|war|r|e|i|o|p[iv]|pr)\w*|c|v(?:e(?:rb?)?)?|wa|wv)(?::\S+|\s+\S+)";
    let start_process = format!(
        r"(?i:start-process)(?:\s+(?:{START_PROCESS_SWITCH}|{START_PROCESS_VALUED}))*(?:\s+-(?i:f|ps|pat)\w*(?:\s+|:)|\s+)"
    );
    let wrappers = format!(
        r"(?:(?:[A-Za-z_][A-Za-z0-9_]*=\S*|{ENV}|{SUDO}|{NICE}|{XARGS}|{TIME}|{EXEC}|{COMMAND}|nohup)\s+|{start_process})*"
    );
    const SHELL_STRING: &str = r#"(?:[^\s"';&|]*[\\/])?(?:(?:bash|sh|zsh|dash)(?:\.exe)?\s+-[A-Za-z]*c[A-Za-z]*|(?:pwsh|powershell)(?:\.exe)?\s+(?:-\S+\s+)*?-(?i:c|command)|cmd(?:\.exe)?\s+/[cCkK])\s+["']?\s*"#;
    const FIND_EXEC: &str = r"(?:[^\s;&|]*[\\/])?find(?:\.exe)?\s+(?:[^;&|\n]*?\s)?-(?:exec|execdir|ok|okdir)\s+";
    if shell_string {
        format!(r"{COMMAND_POSITION}{wrappers}(?:(?:{SHELL_STRING}|{FIND_EXEC}){wrappers})?")
    } else {
        format!(r"{COMMAND_POSITION}{wrappers}(?:{FIND_EXEC}{wrappers})?")
    }
}

#[cfg(test)]
#[path = "script_runtime/tests.rs"]
mod tests;
