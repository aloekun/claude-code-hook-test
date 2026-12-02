//! volta-multiline-arg-block プリセット (Windows 専用、順位 633 / ADR-095)。

use crate::blocked_patterns::BlockedPattern;
use regex::Regex;

pub(crate) const VOLTA_MULTILINE_ARG_MSG: &str = r#"**Volta の shim に複数行の引数を渡すコマンドがブロックされました**

この環境の `node` / `npm` / `npx` / `pnpm` / `yarn` は Volta の shim で、引数が **cmd.exe を経由して**本物の実行ファイルに渡ります。
引数に改行があると、**改行より後ろが黙って捨てられます**。後ろに続く別の引数も消え、終了コードは 0 です (2026-12-03 実測)。
Bash ツールからでも PowerShell ツールからでも同じです。

過去の例: `pnpm create-pr -- --body "$(cat body.md)"` で PR 本文が 1 行目だけになった (PR #393)。

**代替方法 (ADR-095):**
- テキストを scratchpad のファイルに Write で書き、そのパスを渡す (`pnpm create-pr -- --title "..." --body-file <path>`)
- ファイルを受け付けないコマンドには stdin で流す (`node x.mjs < <path>`、heredoc、PowerShell の `$s | node x.mjs`)。stdin は shim を通しても壊れない"#;

/// Volta の shim のコマンドに、改行を含みうる引数を渡す形に一致する。
///
/// # なぜブロックするか (順位 633)
///
/// 2026-12-03 に Windows で実測した。Volta の shim (`node` / `pnpm` など) に複数行の引数を
/// 渡すと、改行より後ろが捨てられ、続く引数も消えて終了コード 0 で終わる。本物の
/// `node.exe` に直接渡すと壊れず、stdin で流すと shim を通しても壊れない。`node -e` の
/// スクリプトは [`super::node_eval`] が別に止めている。
///
/// # 一致させるもの
///
/// コマンドの位置 (行頭、または `;` `&` `|` `(` 改行の直後) にある shim のコマンドの、同じ行の
/// 引数のうち次のどれか:
///
/// - 改行を含む引用符付きの引数 (`'a\nb'` / `"a\nb"`)
/// - ファイルの中身を展開する二重引用符の引数 (`"$(cat body.md)"` / `"$(<body.md)"`)。PR #393 の形
/// - 行末の PowerShell の here-string の開始 (`@'` / `@"`)
///
/// 引数の区切りは空白と `\` の行継続だけを認め、改行は区切りにしない。次の行の別の
/// コマンドの引数を、前の行の shim のコマンドのものと取り違えないため。
///
/// # 一致させないもの
///
/// - stdin で渡す形 (`node x.mjs <<'EOF'`、`$s | node x.mjs`、`cat f | pnpm ...`)
/// - 1 行の引数、変数の展開 (`"$body"`。中身を静的に知れない)
/// - shim ではないコマンド (`jj describe -m "a\nb"`、`gh`、`git`)。ネイティブの exe は壊れない
/// - 引数の中に文字列として現れる `pnpm` (`grep "pnpm x" docs/`)
///
/// 実行ファイルのパスは問わない (`C:\Program Files\Volta\node.exe` も shim)。本物の
/// `node.exe` をパスで直接呼ぶ形も止まるが、ファイルか stdin へ切り替えるコストは小さい。
///
/// Windows でだけ有効にする ([`crate::presets::WINDOWS_ONLY_PRESET_NAMES`])。
pub(crate) fn preset_volta_multiline_arg() -> Vec<BlockedPattern> {
    const COMMAND_POSITION: &str = r"(?:^|[;&|(\n])[ \t]*(?:&[ \t]*)?";
    const WRAPPERS: &str = r"(?:(?:[A-Za-z_][A-Za-z0-9_]*=\S*|env|time|exec)[ \t]+)*";
    const NAME: &str = r"(?:node|npm|npx|pnpm|yarn)(?:\.exe|\.cmd)?";
    const SEP: &str = r"(?:[ \t]|\\\r?\n)+";
    const PLAIN_ARG: &str = r#"(?:[^\s"';&|]+|"(?:[^"\\\n]|\\[^\n])*"|'[^'\n]*')"#;
    const MULTILINE_ARG: &str = r#"(?:"(?:[^"\\]|\\[\s\S])*\n(?:[^"\\]|\\[\s\S])*"|'[^']*\n[^']*'|"\$\((?:cat[ \t]|<)[^"]*"|@['"][ \t]*\r?\n)"#;
    let executable = format!(
        r#"(?:"(?:[^"\n]*[\\/])?{NAME}"|'(?:[^'\n]*[\\/])?{NAME}'|(?:[^\s"';&|]*[\\/])?{NAME})"#
    );
    let pattern = format!(
        "(?i){COMMAND_POSITION}{WRAPPERS}{executable}(?:{SEP}{PLAIN_ARG})*?{SEP}{MULTILINE_ARG}"
    );
    vec![BlockedPattern {
        pattern: Regex::new(&pattern).unwrap(),
        exception: None,
        message: VOLTA_MULTILINE_ARG_MSG,
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocked_patterns::{tag_source, validate_command};

    /// OS による有効/無効の切り替えを通さず、パターンそのものを両 OS で検査する。
    fn blocks(command: &str) -> bool {
        let patterns = tag_source("volta-multiline-arg-block", preset_volta_multiline_arg());
        validate_command(command, &patterns).is_some()
    }

    #[test]
    fn blocks_a_multi_line_quoted_argument_to_each_shim() {
        for name in ["node x.mjs", "npm run x --", "npx tool", "pnpm -s threads fixed 1", "yarn x"] {
            for quoted in ["'line1\nline2'", "\"line1\nline2\""] {
                let command = format!("{name} {quoted}");
                assert!(blocks(&command), "{command}");
            }
        }
    }

    /// PR #393 の形。改行は実行時に入るので、ファイルの中身を展開する形で止める。
    #[test]
    fn blocks_a_file_content_substitution_passed_as_an_argument() {
        assert!(blocks(r#"pnpm create-pr -- --title "t" --body "$(cat body.md)""#));
        assert!(blocks(r#"pnpm create-pr -- --body "$(<body.md)""#));
    }

    #[test]
    fn blocks_a_powershell_here_string_passed_as_an_argument() {
        assert!(blocks("node x.mjs @'\nline1\nline2\n'@"));
        assert!(blocks("pnpm x @\"\nline1\n\"@"));
    }

    #[test]
    fn blocks_a_multi_line_argument_after_a_line_continuation() {
        assert!(blocks("pnpm create-pr -- --title \"t\" \\\n  --body \"a\nb\""));
    }

    #[test]
    fn blocks_a_shim_after_a_separator_a_wrapper_or_with_a_path() {
        for command in [
            "cd work && pnpm x \"a\nb\"",
            "echo hi; node x.mjs 'a\nb'",
            "(pnpm x 'a\nb')",
            "X=1 pnpm x 'a\nb'",
            "env X=1 node x.mjs 'a\nb'",
            "& \"C:\\Program Files\\Volta\\node.exe\" x.mjs 'a\nb'",
            "pnpm.cmd x 'a\nb'",
        ] {
            assert!(blocks(command), "{command}");
        }
    }

    #[test]
    fn allows_single_line_arguments_and_file_paths() {
        assert!(!blocks(r#"pnpm create-pr -- --title "t" --body-file C:/tmp/body.md"#));
        assert!(!blocks(r#"pnpm -s threads fixed 1 "1 行の要約""#));
        assert!(!blocks(r#"node x.mjs "$body""#));
        assert!(!blocks(r#"node x.mjs "$(pwd)""#));
    }

    /// stdin は shim を通しても壊れない。
    #[test]
    fn allows_passing_text_through_stdin() {
        assert!(!blocks("node x.mjs <<'EOF'\nline1\nline2\nEOF"));
        assert!(!blocks("$s = @'\nline1\n'@\n$s | node x.mjs"));
        assert!(!blocks("cat body.md | pnpm x"));
    }

    /// ネイティブの exe は複数行の引数を壊さない。
    #[test]
    fn allows_multi_line_arguments_to_native_executables() {
        assert!(!blocks("jj describe -m \"line1\nline2\""));
        assert!(!blocks("gh pr edit 1 --body 'a\nb'"));
    }

    /// 次の行の別のコマンドの引数を、前の行の shim のものと取り違えない。
    #[test]
    fn does_not_carry_arguments_across_lines() {
        assert!(!blocks("pnpm build\njj describe -m \"a\nb\""));
    }

    /// ADR-095 § 結果で受け入れた誤検知。本文を外す処理 (ADR-093) は jj 系の preset に限る。
    #[test]
    fn blocks_a_shim_command_written_inside_a_heredoc_body() {
        assert!(blocks("cat > note.md <<'EOF'\npnpm x \"a\nb\"\nEOF"));
    }

    #[test]
    fn allows_the_shim_name_as_text_inside_an_argument() {
        assert!(!blocks("grep -rn \"pnpm x\" docs/"));
        assert!(!blocks("echo 'run pnpm push later'"));
    }
}
