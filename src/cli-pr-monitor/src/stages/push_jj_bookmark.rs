//! takt 自動修正後の auto re-push で bookmark が旧 commit に取り残されないよう
//! advance する helper。PR #50 で cli-push-runner に入った
//! `push_jj_bookmark::advance_jj_bookmarks` を cli-pr-monitor 用に port したもの。
//!
//! # 背景 (PR #53)
//!
//! `run_push` は `jj new` → push の 2 段構成だが、takt fix が `@` を amend すると
//! 旧 commit が obsolete 化する。この状態で `jj git push --bookmark <name>` を
//! 実行しても bookmark は旧 commit のまま動かず、remote に修正差分が届かない。
//!
//! # 設計
//!
//! 2 段構えで bookmark の前進先を決定する:
//!
//! 1. 主経路: target から祖先方向で最も近い、bookmark のあるコミットの bookmark (trunk 系を名前で
//!    除く、順位 607)。fix commit を PR の bookmark の子に積む運用はこちらで解決する
//! 2. fallback: `jj bookmark list` の出力から非 trunk bookmark を抽出
//!    (obsolete commit 上の bookmark も含まれるため、PR #53 症状をここで救済)。
//!    安全策として非 trunk bookmark が 1 つだけのときにのみ前進させる
//!
//! # 共通化 (ADR-024)
//!
//! cli-push-runner 側と同一ロジック。まず port で機能等価を確認し、
//! 後続で `lib-jj-helpers` への集約を検討する (todo.md task 5 の設計メモ参照)。
use std::process::Command;

use lib_jj_helpers::{
    classify_advance_target, is_trunk_bookmark, parse_bookmark_list_output as parse_jj_log_output,
    partition_off_trunk, query_bookmarks_on_trunk, AdvanceTarget, ADVANCE_TARGET_REVSET,
};

use crate::log::log_info;

pub(crate) fn advance_jj_bookmarks() -> Result<(), String> {
    let target = match determine_target_revision()? {
        Some(rev) => rev,
        None => return Ok(()), // root commit 等で有効な target がない
    };
    let bookmarks = get_bookmarks_in_range(&target)?;

    if bookmarks.is_empty() {
        // Fallback: takt fix が @ を amend すると旧 commit が obsolete になり、
        // revset ベースの検索では発見できない。`jj bookmark list` は obsolete
        // commit 上の bookmark も返すため、こちらで再探索する。
        return advance_bookmarks_via_list(&target);
    }

    apply_bookmarks(&bookmarks, &target, "");
    Ok(())
}

fn apply_bookmarks(bookmarks: &[String], target: &str, label: &str) {
    for bookmark in bookmarks {
        match set_bookmark(bookmark, target) {
            Ok(()) => log_info(&format!(
                "[action] bookmark '{}' を {} に自動更新{}",
                bookmark, target, label
            )),
            Err(e) => {
                log_info(&format!(
                    "[action] bookmark '{}' の更新失敗{} (続行): {}",
                    bookmark, label, e
                ));
            }
        }
    }
}

/// `jj bookmark list` の出力から非 trunk ローカル bookmark を取得し、target に前進させる。
/// revset ベースの `get_bookmarks_in_range` が空を返した場合のフォールバック。
///
/// 安全策: 非 trunk bookmark が 1 つだけの場合のみ前進させる。
/// 複数ある場合は無関係な bookmark を誤って移動するリスクがあるためスキップする。
///
/// **trunk の祖先を指す bookmark は、最初から候補に入れない** ([`off_trunk`]、順位 535)。
fn advance_bookmarks_via_list(target: &str) -> Result<(), String> {
    let bookmarks = off_trunk(get_local_bookmarks_from_list()?)?;
    dispatch_bookmark_advance(&bookmarks, target, |b, t| {
        apply_bookmarks(b, t, " (fallback)")
    });
    Ok(())
}

/// trunk の祖先を指す bookmark を前進候補から外す (順位 535、判定は
/// [`lib_jj_helpers::partition_off_trunk`])。夜間ループのハンドオフマーカーは base commit を
/// 指すので、外さないと「非 trunk bookmark が 1 つだけ」の経路で動く (#506 で観測)。
/// 照会に失敗したら `Err` を返し、前進させない (外すべきものを数えられないため)。
/// cli-push-runner の同名関数と同じ規則で、片方だけ直すと同じ不具合が別の顔で残る。
fn off_trunk(listed: Vec<String>) -> Result<Vec<String>, String> {
    if listed.is_empty() {
        return Ok(listed);
    }
    let (kept, dropped) = partition_off_trunk(listed, &query_bookmarks_on_trunk()?);
    if !dropped.is_empty() {
        log_info(&format!(
            "[state] trunk 上を指す bookmark は前進させません: {}",
            dropped.join(", ")
        ));
    }
    Ok(kept)
}

fn dispatch_bookmark_advance(
    bookmarks: &[String],
    target: &str,
    apply: impl FnOnce(&[String], &str),
) {
    match bookmarks.len() {
        0 => {
            log_info("[state] ローカル bookmark が見つかりません (新規ブランチ等)");
        }
        1 => {
            log_info(&format!(
                "[action] fallback: bookmark '{}' を {} に前進させます",
                bookmarks[0], target
            ));
            apply(bookmarks, target);
        }
        _ => {
            // 複数の非 trunk bookmark がある場合、無関係な bookmark を
            // 誤って移動するリスクがあるためスキップする
            log_info(&format!(
                "[state] 複数の bookmark ({}) が存在するため fallback 更新をスキップします: {}",
                bookmarks.len(),
                bookmarks.join(", ")
            ));
        }
    }
}

/// advance の移動先: **@ から祖先方向で最も近い、説明のあるコミット** (順位 386)。
///
/// 旧規則 (「@ が非空なら @、空なら @-」) は description を見ないため、監視・自動 fix
/// 経路が積んだ説明なしコミットへ bookmark を移し、push が `Won't push commit ...
/// since it has no description` で失敗した (#385/#370 実観測 — 本 crate の
/// `finalize_commit_structure` が積む `jj new` の空 WC child が連なった場合も、
/// 説明なしコミットを何段でも飛ばして fix commit へ届く)。revset と分類の設計根拠は
/// `lib_jj_helpers::ADVANCE_TARGET_REVSET` の doc を参照。port 元
/// (cli-push-runner) と同一の規則 — 片方だけ直すと同じ不具合が別の顔で残る。
fn determine_target_revision() -> Result<Option<String>, String> {
    let raw = run_jj_log(ADVANCE_TARGET_REVSET, "commit_id ++ \"\\n\"")?;
    let ids: Vec<String> = raw
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect();
    match classify_advance_target(ids) {
        AdvanceTarget::Commit(id) => Ok(Some(id)),
        AdvanceTarget::Ambiguous(ids) => {
            log_info(&format!(
                "[state] advance 先の候補が複数 (マージ祖先) のため bookmark 自動更新をスキップします: {:?}",
                ids
            ));
            Ok(None)
        }
        AdvanceTarget::None => {
            log_info("[state] 説明のあるコミットが @ の祖先に無いため bookmark 自動更新をスキップします");
            Ok(None)
        }
    }
}

/// 前進対象の bookmark を返す: **target から祖先方向で最も近い、bookmark のあるコミットの
/// bookmark だけ** (順位 607)。照会は `heads((trunk()..target) & bookmarks())`。
///
/// 旧実装は `(trunk()..target) & bookmarks()` で PR 範囲全体の bookmark を集めていたので、
/// スタック (feat/pr1 ← feat/pr2) ではレビュー済みの feat/pr1 まで feat/pr2 の tip へ動かしていた。
/// `heads` で最も近いものに絞るので、祖先の feat/pr1 は対象に入らない。
///
/// cli-push-runner (順位 376) は target を直接照会するだけである。pr-monitor は fix commit を
/// PR の bookmark の子に `jj new` で積む (`fix_commit::abandon`) ので、直接照会では bookmark が
/// 見つからない。fallback は非 trunk bookmark が 1 つのときしか動かないため、並行 workspace の
/// ブランチが 1 つでもあると PR の bookmark が fix commit へ届かなかった (PR #681 の CodeRabbit
/// 指摘)。target の祖先でない無関係な bookmark は、この照会に入らない。
///
/// trunk 系は名前で外す ([`parse_jj_log_output`] = `lib_jj_helpers` の
/// `parse_bookmark_list_output` が除く)。照会に失敗したら警告して空を返し、fallback に任せる
/// (push-runner と同じ)。空のときのログは中立な文言にする。呼び出し側が fallback に進むので、
/// ここで「スキップ」と出すと、fallback が成功したときに矛盾したログになる。
fn get_bookmarks_in_range(target: &str) -> Result<Vec<String>, String> {
    const BOOKMARK_TEMPLATE: &str = "local_bookmarks.map(|b| b.name()).join(\",\") ++ \"\\n\"";

    let revset = format!("heads((trunk()..{}) & bookmarks())", target);
    let bookmarks = match run_jj_log(&revset, BOOKMARK_TEMPLATE) {
        Ok(output) => parse_jj_log_output(&output),
        Err(e) => {
            log_info(&format!("[state] target の bookmark の照会に失敗しました: {}", e));
            Vec::new()
        }
    };
    if bookmarks.is_empty() {
        log_info("[state] target とその祖先に前進対象の bookmark が無いため fallback 判定に進みます");
    }
    Ok(bookmarks)
}

const JJ_TIMEOUT_SECS: u64 = 30;

fn run_jj(args: &[&str], error_prefix: &str) -> Result<String, String> {
    use std::process::Stdio;

    let mut child = Command::new("jj")
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{}: {}", error_prefix, e))?;

    let stdout_handle =
        lib_subprocess::drain_pipe_unlimited(child.stdout.take().expect("stdout must be piped"));
    let stderr_handle =
        lib_subprocess::drain_pipe_unlimited(child.stderr.take().expect("stderr must be piped"));

    let status =
        lib_subprocess::wait_with_timeout_safe(error_prefix, &mut child, JJ_TIMEOUT_SECS)
            .map_err(|e| format!("{}: {}", error_prefix, e))?;

    let stdout_text = stdout_handle.join().unwrap_or_default();
    let stderr_text = stderr_handle.join().unwrap_or_default();

    match status {
        None => Err(format!(
            "{}: タイムアウト ({}s)",
            error_prefix, JJ_TIMEOUT_SECS
        )),
        Some(s) if s.success() => Ok(stdout_text),
        Some(_) => Err(stderr_text.trim().to_string()),
    }
}

fn set_bookmark(name: &str, target: &str) -> Result<(), String> {
    run_jj(
        &["bookmark", "set", "-r", target, "--", name],
        "jj bookmark set 実行失敗",
    )?;
    Ok(())
}

fn run_jj_log(revset: &str, template: &str) -> Result<String, String> {
    run_jj(
        &["log", "-r", revset, "--no-graph", "-T", template],
        "jj log 実行失敗",
    )
}

/// `jj bookmark list` の出力をパースし、非 trunk のローカル bookmark 名を返す。
/// 出力形式: "name: commit_id description\n  @origin: commit_id\n"
/// インデントで始まる行はリモート追跡情報なのでスキップする。
fn get_local_bookmarks_from_list() -> Result<Vec<String>, String> {
    let output = run_jj(&["bookmark", "list"], "jj bookmark list 実行失敗")?;
    Ok(dedup(parse_bookmark_list_output(&output)))
}

/// PR tip の commit id を、単一の非 trunk local bookmark から解決する。
///
/// task 6 (cleanup 後 @ の re-parent) 用。非 trunk bookmark が 1 つだけの場合
/// のみ Some を返し、0 件や複数件 (stacked PR 等) では None を返して
/// 呼び出し側に fallback (= reparent スキップ) を委ねる。
///
/// 位置に依存しない `jj bookmark list` ベースのため、`jj abandon` 直後の
/// 孤児 WC 上からも確実に PR tip を発見できる。
pub(crate) fn resolve_pr_tip_commit_id() -> Option<String> {
    let bookmarks = get_local_bookmarks_from_list().ok()?;
    if bookmarks.len() != 1 {
        return None;
    }
    let name = &bookmarks[0];
    let out = run_jj_log(name, "commit_id").ok()?;
    let trimmed = out.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn parse_bookmark_list_output(output: &str) -> Vec<String> {
    output
        .lines()
        .filter(|line| !line.starts_with(' ') && !line.starts_with('\t'))
        .filter_map(|line| line.split(':').next())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && !is_trunk_bookmark(s))
        .collect()
}

fn dedup(items: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    items
        .into_iter()
        .filter(|s| seen.insert(s.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- dedup ---

    #[test]
    fn dedup_preserves_order_and_removes_duplicates() {
        let input = vec![
            "a".to_string(),
            "b".to_string(),
            "a".to_string(),
            "c".to_string(),
            "b".to_string(),
        ];
        assert_eq!(dedup(input), vec!["a", "b", "c"]);
    }

    #[test]
    fn dedup_empty_returns_empty() {
        assert_eq!(dedup(Vec::new()), Vec::<String>::new());
    }

    #[test]
    fn dedup_single_unchanged() {
        assert_eq!(dedup(vec!["x".to_string()]), vec!["x"]);
    }

    // --- parse_bookmark_list_output ---

    #[test]
    fn parse_bookmark_list_typical_output() {
        let output = "\
feat/xyz: abc1234 add feature
  @origin: abc1234 add feature
main: def5678 initial
  @origin: def5678 initial
";
        assert_eq!(parse_bookmark_list_output(output), vec!["feat/xyz"]);
    }

    #[test]
    fn parse_bookmark_list_multiple_feature_bookmarks() {
        let output = "\
feat/a: 111 desc
feat/b: 222 desc
main: 333 desc
";
        assert_eq!(parse_bookmark_list_output(output), vec!["feat/a", "feat/b"]);
    }

    #[test]
    fn parse_bookmark_list_empty_output() {
        assert_eq!(parse_bookmark_list_output(""), Vec::<String>::new());
    }

    #[test]
    fn parse_bookmark_list_only_trunk() {
        let output = "main: abc123 desc\nmaster: def456 desc\n";
        assert_eq!(parse_bookmark_list_output(output), Vec::<String>::new());
    }

    #[test]
    fn parse_bookmark_list_skips_indented_remote_lines() {
        let output = "\
feat/xyz: abc1234 desc
  @origin: abc1234 desc
  @upstream: abc1234 desc
";
        assert_eq!(parse_bookmark_list_output(output), vec!["feat/xyz"]);
    }

    // --- dispatch_bookmark_advance ---

    #[test]
    fn dispatch_zero_bookmarks_does_not_call_apply() {
        let called = std::cell::Cell::new(false);
        dispatch_bookmark_advance(&[], "abc123", |_, _| called.set(true));
        assert!(!called.get());
    }

    #[test]
    fn dispatch_one_bookmark_calls_apply_with_correct_args() {
        let captured = std::cell::RefCell::new(None::<(Vec<String>, String)>);
        dispatch_bookmark_advance(&["feat/xyz".to_string()], "abc123", |b, t| {
            *captured.borrow_mut() = Some((b.to_vec(), t.to_string()))
        });
        assert_eq!(
            *captured.borrow(),
            Some((vec!["feat/xyz".to_string()], "abc123".to_string()))
        );
    }

    #[test]
    fn dispatch_multiple_bookmarks_does_not_call_apply() {
        let called = std::cell::Cell::new(false);
        dispatch_bookmark_advance(
            &["feat/a".to_string(), "feat/b".to_string()],
            "abc123",
            |_, _| called.set(true),
        );
        assert!(!called.get());
    }

    // ─── 統合テスト (外部依存: jj CLI) ───
    //
    // 実 jj プロセスと working copy を使い、PR #53 で観測した症状 (auto re-push で
    // bookmark が旧 commit から動かない) の退行を防ぐ。
    //
    // 実行方法 (push-runner-config.toml の rust-test group と同じ):
    //   cargo test --manifest-path src/cli-pr-monitor/Cargo.toml -- --ignored --test-threads=1
    //
    // --test-threads=1 は `std::env::set_current_dir` の同時呼び出しを避けるため。
    // push pipeline (push-runner-config.toml) でのみ実行することを想定し、
    // PostToolUse / Stop hook では走らせない。

    /// cwd を Drop タイミングで元に戻す RAII ガード (ADR-025)。
    /// panic でテストが中断しても cwd が復元されることを保証する。
    struct CwdRestore {
        original: std::path::PathBuf,
    }

    impl Drop for CwdRestore {
        fn drop(&mut self) {
            let _ = std::env::set_current_dir(&self.original);
        }
    }

    /// 指定した name の bookmark が指す commit id を取得する。見つからなければ None。
    /// revset として bookmark 名を直接指定し、解決先 commit の id を取得する。
    fn bookmark_commit_id(repo: &std::path::Path, name: &str) -> Option<String> {
        let output = std::process::Command::new("jj")
            .args([
                "log",
                "-r",
                name,
                "--no-graph",
                "-T",
                "commit_id ++ \"\\n\"",
            ])
            .current_dir(repo)
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let s = String::from_utf8_lossy(&output.stdout);
        let first = s.lines().next().map(|line| line.trim().to_string())?;
        if first.is_empty() {
            None
        } else {
            Some(first)
        }
    }

    /// 統合: `jj new` 直後 (empty @) で bookmark が旧 commit にある状態から
    /// `advance_jj_bookmarks` を呼ぶと、bookmark が `@-` (fix commit) に前進する。
    ///
    /// PR #53 の症状再現: auto re-push 直前に bookmark が動かず remote 未反映だった。
    #[test]
    #[ignore = "integration: requires jj in PATH; run via `cargo test -- --ignored --test-threads=1`"]
    fn integration_advance_moves_bookmark_to_parent_after_jj_new() {
        use std::process::Command as StdCommand;

        let temp = tempfile::tempdir().expect("tempdir 作成失敗");
        let repo_dir = temp.path();

        // 1. jj git init
        assert!(
            StdCommand::new("jj")
                .args(["git", "init"])
                .current_dir(repo_dir)
                .status()
                .expect("jj git init 実行失敗")
                .success(),
            "jj git init が失敗"
        );

        // 2. C1 を作成: ファイル追加 + describe
        std::fs::write(repo_dir.join("a.txt"), "content1\n").expect("write a.txt 失敗");
        assert!(StdCommand::new("jj")
            .args(["describe", "-m", "C1"])
            .current_dir(repo_dir)
            .status()
            .expect("jj describe C1 失敗")
            .success());

        // 3. bookmark feat/test を C1 (=@) に設定
        assert!(StdCommand::new("jj")
            .args(["bookmark", "create", "feat/test", "-r", "@"])
            .current_dir(repo_dir)
            .status()
            .expect("jj bookmark create 失敗")
            .success());
        let c1_id = bookmark_commit_id(repo_dir, "feat/test").expect("feat/test の c1_id 取得失敗");

        // 4. C2 を作成: jj new + ファイル追加 + describe (takt fix 相当の子 commit)
        assert!(StdCommand::new("jj")
            .args(["new"])
            .current_dir(repo_dir)
            .status()
            .expect("jj new C2 失敗")
            .success());
        std::fs::write(repo_dir.join("b.txt"), "content2\n").expect("write b.txt 失敗");
        assert!(StdCommand::new("jj")
            .args(["describe", "-m", "C2 (fix commit)"])
            .current_dir(repo_dir)
            .status()
            .expect("jj describe C2 失敗")
            .success());

        // 5. run_push の step 1 相当: jj new で @ を空にする
        //    (@ = empty, @- = C2, bookmark feat/test は C1 のまま)
        assert!(StdCommand::new("jj")
            .args(["new"])
            .current_dir(repo_dir)
            .status()
            .expect("jj new (empty @) 失敗")
            .success());

        // advance 呼び出し前に @- の commit id を取得 (= C2、fix commit 相当)。
        // PR #53 症状の退行防止として「@- に動いた」ことを厳密に検証するため。
        let expected_id = bookmark_commit_id(repo_dir, "@-").expect("@- の id 取得失敗");

        // 6. cwd を tempdir に切り替え (advance_jj_bookmarks は cwd 依存)
        let original_cwd = std::env::current_dir().expect("cwd 取得失敗");
        std::env::set_current_dir(repo_dir).expect("cd 失敗");
        let _cwd_guard = CwdRestore {
            original: original_cwd,
        };

        // 7. advance_jj_bookmarks 実行
        //    期待: target = @- (C2)、bookmark feat/test が C1 → C2 に前進
        let result = advance_jj_bookmarks();
        assert!(result.is_ok(), "advance_jj_bookmarks が失敗: {:?}", result);

        // 8. bookmark が @- (fix commit C2) に前進したことを厳密に確認。
        //    assert_ne! で「stuck at C1 ではない」ことも併記し、失敗時の triage を分かりやすくする。
        let after_id = bookmark_commit_id(repo_dir, "feat/test").expect("advance 後の id 取得失敗");
        assert_ne!(
            after_id, c1_id,
            "bookmark feat/test が前進していない (stuck at C1={})",
            c1_id
        );
        assert_eq!(
            after_id, expected_id,
            "bookmark feat/test が期待した commit (@-={}) ではなく {} に動いた",
            expected_id, after_id
        );

        // cwd は `_cwd_guard` の Drop で自動復元される
    }

    /// 順位 535 (#506 の観測): base commit を指すハンドオフマーカーしかローカル bookmark が
    /// 無いとき、fallback の「1 つだけなら前進」でマーカーが作業コミットへ動いていた。
    /// `trunk()` は remote が無いと root に解決されるので、実運用と同じく master を指させる。
    #[test]
    #[ignore = "integration: requires jj in PATH; run via `cargo test -- --ignored --test-threads=1`"]
    fn integration_a_handoff_marker_on_trunk_is_not_advanced() {
        use std::process::Command as StdCommand;

        let jj = |dir: &std::path::Path, args: &[&str]| {
            let ok = StdCommand::new("jj")
                .args(args)
                .current_dir(dir)
                .status()
                .unwrap_or_else(|e| panic!("jj {:?} 実行失敗: {}", args, e))
                .success();
            assert!(ok, "jj {:?} が失敗", args);
        };
        let temp = tempfile::tempdir().expect("tempdir 作成失敗");
        let repo_dir = temp.path();
        jj(repo_dir, &["git", "init", "--colocate"]);
        jj(repo_dir, &["config", "set", "--repo", "revset-aliases.\"trunk()\"", "master"]);
        std::fs::write(repo_dir.join("a.txt"), "base\n").expect("write a.txt 失敗");
        jj(repo_dir, &["describe", "-m", "chore: base"]);
        jj(repo_dir, &["bookmark", "create", "master", "-r", "@"]);
        jj(repo_dir, &["bookmark", "create", "claude/nightly-12", "-r", "@"]);
        jj(repo_dir, &["new", "-m", "feat: work"]);
        std::fs::write(repo_dir.join("b.txt"), "one\n").expect("write b.txt 失敗");

        let marker_before = bookmark_commit_id(repo_dir, "claude/nightly-12").expect("マーカーの id 取得失敗");
        let original_cwd = std::env::current_dir().expect("cwd 取得失敗");
        std::env::set_current_dir(repo_dir).expect("cd 失敗");
        let _cwd_guard = CwdRestore {
            original: original_cwd,
        };

        advance_jj_bookmarks().expect("advance は成功するはず");

        assert_eq!(
            bookmark_commit_id(repo_dir, "claude/nightly-12"),
            Some(marker_before),
            "trunk 上を指すマーカーを作業コミットへ動かしてはならない"
        );
    }

    /// 順位 607: 主経路を push-runner (順位 376) と同じ「target を直接照会する」形に揃えたことの
    /// 実 jj テスト。構成は push-runner の `advance_scope` と同じにしてある (helper は ADR-084 で複製)。
    mod advance_scope {
        use super::super::*;
        use std::path::{Path, PathBuf};
        use std::process::Command as StdCommand;

        fn jj(dir: &Path, args: &[&str]) {
            assert!(
                StdCommand::new("jj")
                    .args(args)
                    .current_dir(dir)
                    .status()
                    .unwrap_or_else(|e| panic!("jj {:?} 実行失敗: {}", args, e))
                    .success(),
                "jj {:?} が失敗",
                args
            );
        }

        fn jj_stdout(dir: &Path, args: &[&str]) -> String {
            let out = StdCommand::new("jj")
                .args(args)
                .current_dir(dir)
                .output()
                .unwrap_or_else(|e| panic!("jj {:?} 実行失敗: {}", args, e));
            assert!(out.status.success(), "jj {:?} が失敗", args);
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        }

        struct CwdRestore {
            original: PathBuf,
        }

        impl Drop for CwdRestore {
            fn drop(&mut self) {
                let _ = std::env::set_current_dir(&self.original);
            }
        }

        fn enter(dir: &Path) -> CwdRestore {
            let original = std::env::current_dir().expect("cwd");
            std::env::set_current_dir(dir).expect("cd");
            CwdRestore { original }
        }

        fn commit_of(dir: &Path, revset: &str) -> String {
            jj_stdout(dir, &["log", "-r", revset, "--no-graph", "-T", "commit_id"])
        }

        fn init_base(repo: &Path) {
            std::fs::create_dir_all(repo).unwrap();
            jj(repo, &["git", "init", "--colocate"]);
            std::fs::write(repo.join("a.txt"), "base\n").unwrap();
            jj(repo, &["describe", "-m", "chore: base"]);
            jj(repo, &["bookmark", "create", "master", "-r", "@"]);
        }

        /// 実運用と同じく `trunk()` を master に解決させる (remote が無いと root になる)。
        fn init_base_with_trunk(repo: &Path) {
            init_base(repo);
            jj(repo, &["config", "set", "--repo", "revset-aliases.\"trunk()\"", "master"]);
        }

        /// スタック構成では **@ の bookmark だけ**が前進対象になること (順位 376 の不具合が
        /// pr-monitor に残っていた)。
        #[test]
        #[ignore = "integration: requires jj in PATH; run via `cargo test -- --ignored --test-threads=1`"]
        fn stacked_bookmarks_do_not_advance_ancestors() {
            let tmp = tempfile::tempdir().unwrap();
            let repo = tmp.path().join("r");
            init_base(&repo);
            jj(&repo, &["new", "-m", "feat: pr1"]);
            std::fs::write(repo.join("b.txt"), "one\n").unwrap();
            jj(&repo, &["bookmark", "create", "feat/pr1", "-r", "@"]);
            jj(&repo, &["new", "-m", "feat: pr2"]);
            std::fs::write(repo.join("c.txt"), "two\n").unwrap();
            jj(&repo, &["bookmark", "create", "feat/pr2", "-r", "@"]);

            let pr1_before = commit_of(&repo, "feat/pr1");
            let _guard = enter(&repo);

            assert_eq!(
                get_bookmarks_in_range("@").expect("照会は成功するはず"),
                vec!["feat/pr2".to_string()],
                "スタックの祖先 bookmark (feat/pr1) を前進対象に含めてはならない"
            );
            advance_jj_bookmarks().expect("advance は成功するはず");
            assert_eq!(
                commit_of(&repo, "feat/pr1"),
                pr1_before,
                "レビュー済み feat/pr1 が feat/pr2 の tip へ動いてはならない"
            );
        }

        /// fix commit を PR の bookmark の子に積む構成 (`fix_commit::abandon` の `jj new -m`) で、
        /// 無関係な off-trunk bookmark があっても PR の bookmark だけが fix commit へ前進すること。
        /// target を直接照会するだけでは見つからず、fallback は候補 2 つで止まっていた (PR #681 の
        /// CodeRabbit 指摘)。スタックの祖先 bookmark も合わせて動かさないことを確かめる。
        #[test]
        #[ignore = "integration: requires jj in PATH; run via `cargo test -- --ignored --test-threads=1`"]
        fn the_nearest_ancestor_bookmark_advances_to_a_fix_commit() {
            let tmp = tempfile::tempdir().unwrap();
            let repo = tmp.path().join("r");
            init_base_with_trunk(&repo);
            jj(&repo, &["new", "-m", "feat: other", "master"]);
            std::fs::write(repo.join("x.txt"), "x\n").unwrap();
            jj(&repo, &["bookmark", "create", "feat/other", "-r", "@"]);
            jj(&repo, &["new", "-m", "feat: pr1", "master"]);
            std::fs::write(repo.join("b.txt"), "one\n").unwrap();
            jj(&repo, &["bookmark", "create", "feat/pr1", "-r", "@"]);
            jj(&repo, &["new", "-m", "feat: pr2"]);
            std::fs::write(repo.join("c.txt"), "two\n").unwrap();
            jj(&repo, &["bookmark", "create", "feat/pr2", "-r", "@"]);
            jj(&repo, &["new", "-m", "fix(review): apply CodeRabbit fixes"]);
            std::fs::write(repo.join("c.txt"), "three\n").unwrap();

            let head = commit_of(&repo, "@");
            let other_before = commit_of(&repo, "feat/other");
            let pr1_before = commit_of(&repo, "feat/pr1");
            let _guard = enter(&repo);
            advance_jj_bookmarks().expect("advance は成功するはず");

            assert_eq!(commit_of(&repo, "feat/pr2"), head, "PR の bookmark は fix commit へ前進すること");
            assert_eq!(commit_of(&repo, "feat/other"), other_before, "無関係な bookmark は動かさない");
            assert_eq!(commit_of(&repo, "feat/pr1"), pr1_before, "スタックの祖先 bookmark は動かさない");
        }

        /// target が trunk を指す構成で、trunk bookmark を前進対象に含めない (除外は名前で行う)。
        #[test]
        #[ignore = "integration: requires jj in PATH; run via `cargo test -- --ignored --test-threads=1`"]
        fn trunk_bookmark_is_excluded_from_advance_targets() {
            let tmp = tempfile::tempdir().unwrap();
            let repo = tmp.path().join("r");
            init_base(&repo);
            let _guard = enter(&repo);

            assert!(
                get_bookmarks_in_range("@").expect("照会は成功するはず").is_empty(),
                "@ が master を指す構成で master を前進対象にしてはならない"
            );
        }

        /// 対比: マーカーと並ぶ作業 bookmark は fallback で前進する。主経路は target の祖先の
        /// bookmark を拾うので、この構成では fallback に入らない。fallback の規則 (順位 535) を
        /// 確かめるため、fallback を直接呼ぶ (主経路が空になる obsolete commit の構成は作りにくい)。
        #[test]
        #[ignore = "integration: requires jj in PATH; run via `cargo test -- --ignored --test-threads=1`"]
        fn a_branch_off_trunk_still_advances_next_to_a_marker() {
            let tmp = tempfile::tempdir().unwrap();
            let repo = tmp.path().join("r");
            init_base_with_trunk(&repo);
            jj(&repo, &["bookmark", "create", "claude/nightly-12", "-r", "master"]);
            jj(&repo, &["new", "-m", "feat: nightly 13"]);
            std::fs::write(repo.join("b.txt"), "one\n").unwrap();
            jj(&repo, &["bookmark", "create", "claude/nightly-13", "-r", "@"]);
            jj(&repo, &["new", "-m", "fix: 13 のレビュー指摘"]);
            std::fs::write(repo.join("b.txt"), "two\n").unwrap();

            let head = commit_of(&repo, "@");
            let marker_before = commit_of(&repo, "claude/nightly-12");
            let _guard = enter(&repo);
            assert_eq!(
                determine_target_revision().expect("target の決定は成功するはず"),
                Some(head.clone()),
                "target は説明のある @ (fix commit) であること"
            );
            advance_bookmarks_via_list(&head).expect("fallback は成功するはず");

            assert_eq!(commit_of(&repo, "claude/nightly-13"), head, "trunk より先の bookmark は前進すること");
            assert_eq!(commit_of(&repo, "claude/nightly-12"), marker_before);
        }
    }
}
