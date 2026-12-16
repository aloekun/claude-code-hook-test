//! preset と guard の案内文が勧めるコマンドを、本リポジトリで有効な preset が止めないことを確かめる (順位 619)。
//!
//! #660 では、guard の案内文が `-m` の無い `jj new` を勧めていて、案内どおりに打つと
//! jj-message-required preset に止められた。案内文は、勧めるコマンドと止めた例 (`# NG:` の行や、
//! ブロックした形の引用) を同じ書式 (インラインコード・コードブロック・表) で混ぜて書いているので、
//! 文面から機械的には区別できない。そこで勧めるコマンドを案内文ごとに [`SUGGESTED`] へ書き出し、
//! 次の 3 つを検査する。
//!
//! 1. その案内文に一字一句そのまま載っている。案内文を止められる形に戻すと、ここに書いたコマンドが
//!    案内文から消えるので落ちる。preset の案内文をつないで探すと、案内文が 2 つある preset
//!    (jj-main-guard など) で片方だけ戻したのを見逃すので、案内文 1 つずつ照合する
//! 2. 本リポジトリで有効な preset (`.claude/hooks-config.toml`) に、Bash でも PowerShell でも止められない
//! 3. `pnpm <script>` の script が `package.json` にある (案内どおりに打つと失敗する、を防ぐ)
//!
//! preset か案内文を足したら [`SUGGESTED`] にも行を足す。勧めるコマンドが無い案内文は空の行を置く
//! (足し忘れは `every_message_has_a_row` が落とす)。push 済みのコミットの guard の案内文は
//! `pushed_commit_guard.rs` の `the_commands_in_the_message_pass_the_jj_presets` が検査する。
//! テスト専用のコードは他の module と共有しない ([ADR-084](../../../../docs/adr/adr-084-test-helper-no-sharing.md))。

use crate::blocked_patterns::{build_blocked_patterns, validate_shell_command, SourcedPattern};
use crate::config::Config;
use crate::deletion_guard::Dialect;
use crate::presets::{resolve_preset_or_custom, KNOWN_PRESET_NAMES};
use std::path::{Path, PathBuf};

/// 案内文ごとの、勧めるコマンド。(preset 名, 案内文の 1 行目, 勧めるコマンド)。
///
/// 1 つの preset の行は、その preset の案内文の順 (pattern の順に重複を除いたもの) に並べる。
/// 勧めるコマンドは、案内文に書いてある文字列をそのまま写す。
const SUGGESTED: &[(&str, &str, &[&str])] = &[
    (
        "default",
        "**cd /d コマンドがブロックされました**",
        &["cd <path>", "cd /e/work/project && npm run lint", "npm run lint --prefix /e/work/project"],
    ),
    ("git", "**git コマンドがブロックされました（シェルラッパー経由）**", &[]),
    (
        "git",
        "**git コマンドがブロックされました**",
        &[
            "jj status",
            "jj log",
            "jj diff",
            "jj describe -m \"message\" && jj new -m \"WIP: <next>\"",
            "pnpm push",
            "jj git fetch",
        ],
    ),
    ("jj-immutable", "**jj --ignore-immutable がブロックされました**", &[]),
    (
        "jj-main-guard",
        "**jj new main がブロックされました**",
        &["jj git fetch", "jj new main@origin -m \"WIP: <description>\""],
    ),
    (
        "jj-main-guard",
        "**jj edit main がブロックされました**",
        &["jj git fetch", "jj new main@origin -m \"WIP: <description>\""],
    ),
    ("jj-push-guard", "**jj git push がブロックされました**", &["pnpm push"]),
    ("jj-push-guard", "**jj push がブロックされました**", &["pnpm push"]),
    (
        "gh-pr-create-guard",
        "**gh pr create がブロックされました**",
        &["pnpm create-pr -- --title \"タイトル\" --body-file <path>"],
    ),
    ("gh-pr-merge-guard", "**gh pr merge がブロックされました**", &["pnpm merge-pr"]),
    (
        "gh-repo-env-guard",
        "**GH_REPO 環境変数の使用がブロックされました**",
        &["GIT_DIR=\"$HOME/work/claude-code-hook-test/.git\" gh ...", "gh --repo <owner>/<repo> ..."],
    ),
    (
        "jj-message-required",
        "**jj new / jj split に -m 引数なしがブロックされました**",
        &[
            "jj new -m \"WIP: <description>\"",
            "jj new master -m \"WIP: <description>\"",
            "jj split -m \"<message>\" <files>",
        ],
    ),
    ("secret-detection", "**機密情報 (secret) が検出されました**", &[]),
    ("polling-anti-pattern", "**Polling ループがブロックされました**", &["gh pr view --json"]),
    (
        "exe-help-block",
        "**exe + --help がブロックされました**",
        &["grep -r \"<exe-name>\" docs/", "grep -r cli-merge-pipeline docs/"],
    ),
    (
        "electron",
        "**Electron GUI 実行がブロックされました**",
        &["npm run jenkins:e2e", "npm run jenkins:sync-log", "npm run build", "npm run dev"],
    ),
    (
        "electron",
        "**Electron GUI 実行がブロックされました**",
        &["npm run jenkins:e2e", "npm run jenkins:sync-log"],
    ),
    (
        "powershell-destructive-write-block",
        "**PowerShell からの破壊的ファイル書込がブロックされました**",
        &["sed -i 's/PATTERN/REPL/' file", "jj describe"],
    ),
    ("node-eval-cmd-meta-block", "**cmd.exe に壊される `node -e` がブロックされました**", &["node <file>"]),
    ("cargo-fmt-block", "**cargo fmt / rustfmt がブロックされました**", &[]),
    (
        "script-runtime-block",
        "**このプロジェクトで使わない言語ランタイムの実行がブロックされました**",
        &[
            "pnpm -s tool:json-query <file> --where k=v --select a,b --count --group-by k",
            "pnpm -s tool:md-section <file> <見出し>",
            "node <file>.ts",
        ],
    ),
    (
        "variable-write-target-block",
        "**書き込み先がシェル変数のコマンドがブロックされました**",
        &["pnpm -s mutate <spec.json> -- cargo test <args...>", "jj restore <file>", "sed -i 's/a/b/' src/x.rs"],
    ),
    (
        "wsl-direct-block",
        "**WSL の直接実行がブロックされました**",
        &[
            "pnpm -s wsl-run --env CARGO_INCREMENTAL=0 cargo test ...",
            "pnpm -s wsl-run sync",
            "pnpm -s wsl-script <file.sh>",
        ],
    ),
    (
        "volta-multiline-arg-block",
        "**Volta の shim に複数行の引数を渡すコマンドがブロックされました**",
        &["pnpm create-pr -- --title \"...\" --body-file <path>", "node x.mjs < <path>", "$s | node x.mjs"],
    ),
    (
        "target-exe-block",
        "**`target/` のビルド成果物の直接実行がブロックされました**",
        &[
            "cargo test -p <crate>",
            "cargo test -p <crate> <テスト名>",
            "cargo nextest run -p <crate>",
            "pnpm build:all",
        ],
    ),
];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// 本リポジトリの config で有効な preset。
fn repository_patterns() -> Vec<SourcedPattern> {
    build_blocked_patterns(&repository_config())
}

/// 本リポジトリの config (`.claude/hooks-config.toml`)。
fn repository_config() -> Config {
    let path = repo_root().join(".claude/hooks-config.toml");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{} を読めない: {e}", path.display()));
    toml::from_str(&text).expect("hooks-config.toml を parse できる")
}

/// `command` を止める有効な preset の名前 (Bash と PowerShell のどちらかで止まれば返す)。
fn blocking_preset(command: &str, patterns: &[SourcedPattern]) -> Option<&'static str> {
    [Dialect::Bash, Dialect::PowerShell]
        .into_iter()
        .find_map(|dialect| validate_shell_command(command, dialect, patterns).map(|hit| hit.source))
}

/// `package.json` の scripts の名前。
fn package_scripts() -> Vec<String> {
    let path = repo_root().join("package.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{} を読めない: {e}", path.display()));
    let json: serde_json::Value = serde_json::from_str(&text).expect("package.json を parse できる");
    json["scripts"].as_object().expect("package.json に scripts がある").keys().cloned().collect()
}

/// `pnpm [-s] <script>` の script 名。`pnpm` で始まらないコマンドは `None`。
///
/// `-` で始まらない最初の語を script 名とみなす。値を取るフラグ (`pnpm --filter x build` の `x`) は
/// 区別しないので、そうした形を [`SUGGESTED`] に足すときはこの関数を直す。
fn pnpm_script(command: &str) -> Option<&str> {
    let mut words = command.split_whitespace();
    if words.next()? != "pnpm" {
        return None;
    }
    words.find(|w| !w.starts_with('-'))
}

/// preset の案内文。pattern の順に、同じ案内文の重複を除く。
fn messages_of(preset: &str) -> Vec<&'static str> {
    let (_, patterns) = resolve_preset_or_custom(preset);
    let mut messages: Vec<&'static str> = Vec::new();
    for pattern in patterns {
        if !messages.contains(&pattern.message) {
            messages.push(pattern.message);
        }
    }
    messages
}

fn rows_of(preset: &str) -> Vec<(&'static str, &'static [&'static str])> {
    SUGGESTED
        .iter()
        .filter(|(name, _, _)| *name == preset)
        .map(|(_, title, commands)| (*title, *commands))
        .collect()
}

#[test]
fn every_message_has_a_row() {
    for name in KNOWN_PRESET_NAMES {
        let titles: Vec<&str> = messages_of(name).iter().map(|m| m.lines().next().unwrap_or("")).collect();
        let row_titles: Vec<&str> = rows_of(name).iter().map(|(title, _)| *title).collect();
        assert_eq!(row_titles, titles, "{name}: SUGGESTED の行が案内文と 1 対 1 に並んでいない");
    }
    for (preset, _, _) in SUGGESTED {
        assert!(KNOWN_PRESET_NAMES.contains(preset), "{preset}: 知らない preset の行がある");
    }
}

#[test]
fn the_suggested_commands_are_written_in_their_message() {
    for name in KNOWN_PRESET_NAMES {
        for (index, (message, (title, commands))) in messages_of(name).into_iter().zip(rows_of(name)).enumerate() {
            for command in commands {
                assert!(
                    message.contains(command),
                    "{name} の {} 番目の案内文 ({title}): {command:?} が無い",
                    index + 1
                );
            }
        }
    }
}

#[test]
fn the_suggested_commands_pass_the_repository_presets() {
    let patterns = repository_patterns();
    for (preset, title, commands) in SUGGESTED {
        for command in *commands {
            if let Some(blocker) = blocking_preset(command, &patterns) {
                panic!("{preset} の {title}: 案内文が勧める {command:?} を {blocker} が止める");
            }
        }
    }
}

#[test]
fn the_suggested_pnpm_scripts_exist() {
    let scripts = package_scripts();
    for (preset, title, commands) in SUGGESTED {
        for script in commands.iter().filter_map(|c| pnpm_script(c)) {
            assert!(scripts.iter().any(|s| s == script), "{preset} の {title}: package.json に script {script:?} が無い");
        }
    }
}

/// 陽性対照: 止められる案内や、無い script を勧める案内を書いたら、検査が実際に落ちる。
#[test]
fn a_blocked_or_missing_suggestion_is_caught() {
    let patterns = repository_patterns();
    assert_eq!(blocking_preset("jj new", &patterns), Some("jj-message-required"));
    assert_eq!(blocking_preset("jj git push", &patterns), Some("jj-push-guard"));
    assert_eq!(pnpm_script("pnpm -s wsl-run sync"), Some("wsl-run"));
    assert!(!package_scripts().iter().any(|s| s == "jj-start-change"));
}

/// todo の stale 検知の案内文 (`todo_staleness.rs`) も、本リポジトリの既定ブランチで止められない。
#[test]
fn the_todo_staleness_fix_command_passes_the_repository_presets() {
    let branch = repository_config()
        .pre_tool_validate
        .and_then(|c| c.todo_staleness)
        .and_then(|t| t.default_branch)
        .expect("本リポジトリは todo_staleness.default_branch を設定している");
    let message = crate::todo_staleness::build_todo_staleness_message("docs/x.md", Some(1), &[], &branch)
        .expect("stale なら案内文を出す");
    let commands: Vec<&str> = message.split('`').skip(1).step_by(2).filter(|span| span.starts_with("jj ")).collect();
    assert!(!commands.is_empty(), "案内文から jj のコマンドを取り出せない: {message}");
    let patterns = repository_patterns();
    for command in commands {
        assert_eq!(blocking_preset(command, &patterns), None, "todo の stale 検知の案内 {command:?} が止められる");
    }
}
