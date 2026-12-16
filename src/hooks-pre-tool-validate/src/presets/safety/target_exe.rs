//! target-exe-block プリセット (opt-in)。

use super::script_runtime::{
    command_head, direct_command_head, program_end, quoted_program_name, unquoted_program_name,
};
use crate::blocked_patterns::BlockedPattern;
use regex::Regex;

pub(crate) const TARGET_EXE_MSG: &str = r#"**`target/` のビルド成果物の直接実行がブロックされました**

`target/` の exe は cargo が作る使い捨ての成果物で、手元のビルドか外から来たものかをファイルからは
確かめられません。エージェントが直接起動する理由は無く、テストは cargo 経由で走らせれば足ります。

**代わりに使うもの:**
| 目的 | 使うもの |
|------|---------|
| テストを走らせる | `cargo test -p <crate>` |
| 1 つのテストだけ走らせる | `cargo test -p <crate> <テスト名>` |
| nextest で走らせる | `cargo nextest run -p <crate>` |
| hook や CLI の exe を使う | `pnpm build:all` で `.claude/` に置き、`package.json` の script から起動する |

**テストバイナリが起動できないとき (`os error 5` など):** exe を直接起動して原因を探らず、エラーの出力を
ユーザーに見せて判断を仰いでください。

**誤検知の場合:** 行頭や `;` `|` の直後に `target/...` と書いた文字列 (heredoc やコミットメッセージの本文) も
止まります。長い本文は Write でファイルに書いて渡してください。"#;

/// `target/` の下のファイルを、実行している位置で止める (opt-in、順位 647)。
///
/// # なぜブロックするか
///
/// 2026-12-11、nextest が起動できなかったテストバイナリ (`target/debug/deps/*.exe`) を、Claude が原因を
/// 調べるために直接起動しかけた。`target/` の exe は cargo が作る使い捨ての成果物で、出どころを
/// ファイルから確かめられない。エージェントが直接起動する正規の理由は無く、テストは cargo / nextest
/// 経由で走らせれば足りる。
///
/// # 対象
///
/// コマンドの位置 (`script-runtime-block` と同じ読み方。[`command_head`]) にある、`target` という名前の
/// ディレクトリを含むパス。区切りは `/` と `\` の両方、大文字小文字は区別しない (Windows ではどちらも
/// 実行できる)。相対パス・`./`・絶対パス・引用符付き (`& "...\target\debug\x.exe"`)・前置き
/// (`env` / `Start-Process` / `bash -c` など) の形を止める。Bash と PowerShell の両方で止める。
///
/// パスの文字と後ろの境界は、`script-runtime-block` / `wsl-direct-block` と共有する部品
/// ([`unquoted_program_name`] / [`quoted_program_name`] / [`program_end`]) が持つ。境界にだけ引用符を
/// 足す。シェル文字列の中の起動 (`bash -c 'target/x'`、`pwsh -Command "& 'C:\...\target\x.exe'"`) は、
/// パスの後ろに外側の閉じの引用符が来るため。
///
/// # 対象にしないもの
///
/// - 引数に `target/` が現れるだけのコマンド (`cargo test --target-dir target/x`、`ls target/debug`)
/// - `.claude/*.exe` の直接起動 (`cli-pr-monitor --monitor-only` などの正規の使い方がある)
/// - `cd target/debug` の後に `./x.exe` と起動する形、名前を変数に入れて呼ぶ形などの間接的な起動
///
/// # 既定で無効にする理由
///
/// 派生プロジェクトでは、自分の CLI を `target/release/` から動かして確かめるのが正規の使い方になる。
/// 本リポジトリは exe を `.claude/` に置いて使うので、`.claude/hooks-config.toml` でだけ有効にする。
///
/// # 限界
///
/// `-m` の値と heredoc の本文は外さずに照合する (外すのは jj 系の preset だけ、ADR-093 § 2)。本文の
/// 行頭や `;` の直後に `target/...` と書くと止まる (止めすぎの側で、メッセージで書き方の変更を案内する)。
///
/// # 照合を 2 つに分ける理由
///
/// [`command_head`] はシェル文字列 (`bash -c '...'`) の開始の引用符を読み飛ばしてもよい作りなので、
/// そこへ引用符付きのパスの照合を続けると、`bash -c 'cargo test --target-dir target/x'` の文字列全体を
/// 1 つのパスとして読んで止める (PR #688 のレビュー)。そこで次の 2 つに分ける。
///
/// - 引用符の無いパス: シェル文字列の中も含めて見る。パスの後ろの境界に引用符を足す
///   (`bash -c 'target/debug/x'` の閉じの引用符)
/// - 引用符付きのパス (空白を含む `& "C:\My Repo\target\x.exe"`): シェル文字列の中へ入らない
///   [`direct_command_head`] の位置でだけ見る。シェル文字列の中の `& '...'` は、`&` が起動位置になるので
///   こちらで見る
pub(crate) fn preset_target_exe() -> Vec<BlockedPattern> {
    let path_in = |path_char: &str| format!(r"(?i:(?:{path_char}*[\\/])?target[\\/]{path_char}+)");
    let end = program_end(r#""'"#);
    let unquoted = format!("(?m){}{}{end}", command_head(), unquoted_program_name(path_in));
    let quoted = format!("(?m){}{}{end}", direct_command_head(), quoted_program_name(path_in));
    [unquoted, quoted]
        .iter()
        .map(|pattern| BlockedPattern {
            pattern: Regex::new(pattern).unwrap(),
            exception: None,
            message: TARGET_EXE_MSG,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocked_patterns::{tag_source, validate_command};

    /// jj 系でない preset は、Bash でも PowerShell でも元の文字列のまま照合する
    /// (`validate_shell_command`)。PowerShell の形は文字列の側で並べる。
    fn blocks(command: &str) -> bool {
        let patterns = tag_source("target-exe-block", preset_target_exe());
        validate_command(command, &patterns).is_some()
    }

    /// 2026-12-11 に起動しかけた形。
    #[test]
    fn blocks_the_test_binary_run_on_2026_12_11() {
        assert!(blocks("target/debug/deps/cli_stale_branch_scan-0123abcd.exe"));
    }

    #[test]
    fn blocks_relative_absolute_and_dot_paths() {
        for command in [
            "target/debug/hooks-pre-tool-validate.exe",
            "target/release/cli-push-runner --dry-run",
            "./target/debug/cli-merge-pipeline",
            r".\target\debug\cli-merge-pipeline.exe",
            r"target\debug\deps\x-1234.exe --nocapture",
            r"C:\Users\owner\work\repo\target\debug\x.exe",
            "/c/Users/owner/work/repo/target/debug/x.exe",
            "src/cli-foo/target/debug/cli-foo",
            "Target/Debug/x.exe",
            "target/debug/x.exe>out.txt",
        ] {
            assert!(blocks(command), "{command}");
        }
    }

    #[test]
    fn blocks_the_powershell_call_operator_and_quoted_paths() {
        for command in [
            r#"& "C:\My Repo\target\debug\x.exe" --list"#,
            r"& '.\target\debug\x.exe'",
            r"& .\target\debug\x.exe",
            r"Start-Process .\target\release\x.exe -ArgumentList '-v'",
        ] {
            assert!(blocks(command), "{command}");
        }
    }

    #[test]
    fn blocks_behind_chains_wrappers_and_shell_strings() {
        for command in [
            "cargo build && target/debug/x.exe",
            "echo a; ./target/debug/x",
            "x | target/debug/x",
            "env RUST_LOG=debug target/debug/x",
            "RUST_BACKTRACE=1 ./target/debug/x",
            "bash -c \"target/debug/x\"",
            "pwsh -Command \"& .\\target\\debug\\x.exe\"",
            "find target/debug -name '*.exe' -exec target/debug/x {} \\;",
        ] {
            assert!(blocks(command), "{command}");
        }
    }

    #[test]
    fn allows_cargo_and_commands_that_only_mention_target() {
        for command in [
            "cargo test -p hooks-pre-tool-validate",
            "cargo nextest run -p cli-stale-branch-scan",
            "cargo build --target-dir target/wsl",
            "ls target/debug/deps",
            "Get-ChildItem target\\debug\\deps",
            "cat target/debug/x.d",
            "cd target/debug",
            "grep -rn target/debug docs/",
            "rg 'target/' scripts",
            "pnpm build:all",
            ".claude/cli-pr-monitor.exe --monitor-only",
            "mytarget/debug/x.exe",
            "target",
            "targets/x.exe",
        ] {
            assert!(!blocks(command), "{command}");
        }
    }

    /// PR #688 のレビュー: シェル文字列の引数に `target/` が出るだけのコマンドは止めない。
    /// 引用符の有無と、シェル文字列の中の起動は引き続き止める。
    #[test]
    fn allows_target_in_a_shell_string_argument_but_blocks_a_launch_in_it() {
        for command in [
            "bash -c 'cargo test --target-dir ./target/x'",
            "bash -c \"cargo test --target-dir ./target/x\"",
            "bash -c 'ls ./target/debug'",
            "sh -c 'ls target/debug/deps'",
            "pwsh -Command 'Get-ChildItem .\\target\\debug'",
            "pwsh -Command \"cargo build --target-dir C:\\My Repo\\target\\x\"",
            "cmd /c dir target\\debug",
        ] {
            assert!(!blocks(command), "{command}");
        }
        for command in [
            "bash -c 'target/debug/x'",
            "bash -c \"target/debug/x\"",
            "bash -c 'cd /c/repo && ./target/debug/x --list'",
            "pwsh -Command \"& 'C:\\My Repo\\target\\debug\\x.exe'\"",
            "cmd /c target\\debug\\x.exe",
        ] {
            assert!(blocks(command), "{command}");
        }
    }

    /// 実行されない文字列の中でも、行頭やコマンドの区切りの直後でなければ止めない。
    #[test]
    fn allows_target_paths_inside_a_message_or_heredoc_body() {
        for command in [
            "jj describe -m \"fix: target/debug/x.exe を直接起動しない\"",
            "jj new -m 'test: target/debug の exe を使わない'",
            "cat > /tmp/x.md <<'EOF'\n本文で target/debug/x.exe に触れる\nEOF",
        ] {
            assert!(!blocks(command), "{command}");
        }
    }

    /// 限界: 本文の行頭に `target/...` を書くと止まる (`-m` の値と heredoc の本文を外すのは jj 系だけ)。
    #[test]
    fn blocks_a_body_line_that_starts_with_a_target_path_as_a_known_limit() {
        assert!(blocks("cat > /tmp/x.md <<'EOF'\ntarget/debug/x.exe を消す\nEOF"));
    }
}
