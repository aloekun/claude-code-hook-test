//! UserPromptSubmit hook — L2 Recovery (ADR-030)
//!
//! ユーザーが何か入力するたびに発火し、`.claude/feedback-reports/*.md.failed`
//! marker を検出した場合は `additionalContext` で Claude に再実行を促す。
//!
//! 設計 (ADR-030 §L2 Recovery):
//!   - 失敗ポリシーは soft: L1 (cli-merge-pipeline → takt workflow) が失敗しても
//!     merge は成功扱い、marker を残してこの hook が後続 prompt で拾う
//!   - `.failed` marker 自体に失敗理由 + 復旧手順が書かれている (feedback.rs)。
//!     hook は「marker の場所を Claude に教える」役割に徹する
//!   - exit 0 で fail-open。UserPromptSubmit で exit 2 を返すと prompt 自体が
//!     ブロックされるため、解析失敗 / I/O 失敗 すべて silent exit に倒す
//!
//! 想定外動作:
//!   - hook が複数回連続で発火しても問題ない (markers は L1 が成功した瞬間に
//!     `cleanup_failed_marker` で削除される)
//!   - PR 番号が parse できない marker は skip (defensive)
//!   - 仮マーカー (理由が pending) は takt の run の実行中は伝えない (順位 634、`markers_to_report`)

use serde::Serialize;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// feedback-reports ディレクトリ (exe からの相対 = `.claude/feedback-reports/`)
const FEEDBACK_DIR_NAME: &str = "feedback-reports";

/// additionalContext の先頭タグ。Stop hook の `[POST_MERGE_FEEDBACK_TRIGGER]` と
/// 同じ命名規約で、検出時のフィルタや障害解析を容易にする。
const TAG: &str = "[POST_MERGE_FEEDBACK_RECOVERY]";

#[derive(Serialize)]
struct HookSpecificOutput {
    #[serde(rename = "hookEventName")]
    hook_event_name: &'static str,
    #[serde(rename = "additionalContext")]
    additional_context: String,
}

#[derive(Serialize)]
struct Output {
    #[serde(rename = "hookSpecificOutput")]
    hook_specific_output: HookSpecificOutput,
}

/// `.claude/feedback-reports/` の絶対パス。exe と同じ階層 (`.claude/`) を起点とする。
fn feedback_dir() -> PathBuf {
    std::env::current_exe()
        .unwrap_or_default()
        .parent()
        .unwrap_or(Path::new("."))
        .join(FEEDBACK_DIR_NAME)
}

/// 検出された `.failed` marker の情報。
struct FailedMarker {
    pr_number: u64,
    /// `.claude/feedback-reports/<pr>.md.failed` の絶対パス。
    /// additionalContext で Claude に直接 Read させるためフルパスを保持する。
    path: PathBuf,
    /// 仮マーカー (理由が pending) か。本文を読めないものは `false` (失敗として伝える側)。
    pending: bool,
}

/// `<pr>.md.failed` ファイル名から PR 番号を抜き出す。
///
/// 想定外形式 (例: `abc.md.failed`, `123.md`, `123.failed`) は `None` を返す。
fn parse_pr_from_filename(name: &str) -> Option<u64> {
    let stem = name.strip_suffix(".md.failed")?;
    stem.parse::<u64>().ok()
}

/// feedback dir を走査し、`<pr>.md.failed` 形式のエントリを PR 番号昇順で返す。
fn collect_failed_markers(dir: &Path) -> Vec<FailedMarker> {
    let mut markers: Vec<FailedMarker> = match std::fs::read_dir(dir) {
        Ok(entries) => entries
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                if !path.is_file() {
                    return None;
                }
                let name = path.file_name()?.to_string_lossy().into_owned();
                let pr_number = parse_pr_from_filename(&name)?;
                let pending = std::fs::read_to_string(&path)
                    .is_ok_and(|body| lib_pending_file::failed_marker_is_pending(&body));
                Some(FailedMarker {
                    pr_number,
                    path,
                    pending,
                })
            })
            .collect(),
        Err(_) => Vec::new(),
    };
    markers.sort_by_key(|m| m.pr_number);
    markers
}

/// 伝える marker を返す。
///
/// 仮マーカー (理由が pending のもの) は、takt の run が実行中なら伝えない (順位 634)。
/// `pnpm merge-pr` は feedback の takt を起動する前に仮マーカーを書き、成功したら消す。
/// takt の子セッションでもこの hook は発火するので、伝えると分析役が実行中の仮マーカーを
/// 失敗として report に書く (#673〜#676 の 4 本すべてで起きた)。
///
/// 判定は「何かの takt run が実行中か」([`lib_takt_runs::takt_subsession_active`]) なので、
/// `pnpm push` の takt の実行中も仮マーカーは伝えない。異常終了で仮マーカーのまま残ったものは、
/// takt の run が終わった後の最初の入力で伝わる (orphan の run は 25 分の鮮度判定で外れる)。
/// 失敗が確定した marker は理由が書き換わっているので、takt の実行中でも遅らせずに伝える。
fn markers_to_report(feedback_dir: &Path) -> Vec<FailedMarker> {
    let markers = collect_failed_markers(feedback_dir);
    let mut takt_running = None;
    markers
        .into_iter()
        .filter(|marker| {
            if !marker.pending {
                return true;
            }
            let running = *takt_running.get_or_insert_with(|| {
                repo_root_of(feedback_dir).is_some_and(lib_takt_runs::takt_subsession_active)
            });
            !running
        })
        .collect()
}

/// `<root>/.claude/feedback-reports` から `<root>` を返す。
fn repo_root_of(feedback_dir: &Path) -> Option<&Path> {
    feedback_dir.parent()?.parent()
}

/// additionalContext の本文を組み立てる。
///
/// フォーマットは Stop hook (`hooks-stop-feedback-dispatch`) の慣例に倣い、
/// 1 行目を固定タグにして Claude / 解析ツール双方が検出しやすくする。
fn build_additional_context(markers: &[FailedMarker]) -> String {
    let mut lines = Vec::with_capacity(markers.len() + 4);
    lines.push(TAG.to_string());
    lines.push(format!("count: {}", markers.len()));
    lines.push(
        "未完了の post-merge-feedback があります。各 marker ファイルには失敗理由と \
         復旧手順が書かれています — 内容を Read で確認し、必要なら手動で再実行してください。"
            .to_string(),
    );
    lines.push("markers:".to_string());
    for marker in markers {
        lines.push(format!(
            "  - PR #{}: {}",
            marker.pr_number,
            marker.path.display()
        ));
    }
    lines.join("\n")
}

/// JSON を stdout に書き出す。
fn emit(markers: &[FailedMarker]) {
    let output = Output {
        hook_specific_output: HookSpecificOutput {
            hook_event_name: "UserPromptSubmit",
            additional_context: build_additional_context(markers),
        },
    };
    if let Ok(json) = serde_json::to_string(&output) {
        println!("{}", json);
    }
}

fn main() {
    // stdin を読む。失敗時も silent exit (UserPromptSubmit で exit != 0 は危険)。
    let mut input = String::new();
    let _ = io::stdin().read_to_string(&mut input);

    // payload は今のところ参照不要だが、将来 prompt 内容で抑制する等の拡張に
    // 備えて parse は試みる (失敗しても無視)。
    let _: serde_json::Value = serde_json::from_str(&input).unwrap_or(serde_json::Value::Null);

    let markers = markers_to_report(&feedback_dir());
    if markers.is_empty() {
        return;
    }

    emit(&markers);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn unique_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "hooks-user-prompt-feedback-recovery-{}-{}-{}",
            label,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.subsec_nanos())
                .unwrap_or(0),
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn parse_pr_accepts_numeric_stem() {
        assert_eq!(parse_pr_from_filename("77.md.failed"), Some(77));
        assert_eq!(parse_pr_from_filename("12345.md.failed"), Some(12345));
    }

    #[test]
    fn parse_pr_rejects_non_marker_names() {
        assert_eq!(parse_pr_from_filename("77.md"), None);
        assert_eq!(parse_pr_from_filename("77.failed"), None);
        assert_eq!(parse_pr_from_filename("abc.md.failed"), None);
        assert_eq!(parse_pr_from_filename(".md.failed"), None);
        assert_eq!(parse_pr_from_filename(""), None);
    }

    #[test]
    fn collect_returns_empty_when_dir_missing() {
        let path = std::env::temp_dir().join(format!(
            "missing-feedback-dir-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        assert!(collect_failed_markers(&path).is_empty());
    }

    #[test]
    fn collect_returns_empty_when_dir_empty() {
        let dir = unique_dir("empty");
        assert!(collect_failed_markers(&dir).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn collect_finds_single_marker() {
        let dir = unique_dir("single");
        fs::write(dir.join("77.md.failed"), "failure body").unwrap();

        let markers = collect_failed_markers(&dir);
        assert_eq!(markers.len(), 1);
        assert_eq!(markers[0].pr_number, 77);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn collect_ignores_success_reports_and_other_files() {
        let dir = unique_dir("mixed");
        fs::write(dir.join("78.md"), "success report").unwrap();
        fs::write(dir.join("readme.txt"), "other").unwrap();
        fs::write(dir.join("not-a-pr.md.failed"), "should be skipped").unwrap();
        fs::write(dir.join("99.md.failed"), "failure body").unwrap();

        let markers = collect_failed_markers(&dir);
        assert_eq!(markers.len(), 1);
        assert_eq!(markers[0].pr_number, 99);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn collect_sorts_multiple_markers_by_pr_number() {
        let dir = unique_dir("multi-sorted");
        // 意図的に逆順に作成
        for pr in &[120u64, 5, 77] {
            fs::write(dir.join(format!("{}.md.failed", pr)), "body").unwrap();
        }

        let markers = collect_failed_markers(&dir);
        let prs: Vec<u64> = markers.iter().map(|m| m.pr_number).collect();
        assert_eq!(prs, vec![5, 77, 120]);

        let _ = fs::remove_dir_all(&dir);
    }

    /// 本番の配置 `<root>/.claude/feedback-reports/` を作り、その feedback dir を返す。
    fn repo_layout(label: &str) -> (PathBuf, PathBuf) {
        let root = unique_dir(label);
        let feedback = root.join(".claude").join(FEEDBACK_DIR_NAME);
        fs::create_dir_all(&feedback).unwrap();
        (root, feedback)
    }

    fn write_marker(feedback: &Path, pr: u64, reason: &str) {
        let body = format!(
            "# post-merge-feedback failed (PR #{pr})\n\n{}\n\n{reason}\n\n## 復旧手順\n",
            lib_pending_file::FAILED_MARKER_REASON_HEADING
        );
        fs::write(feedback.join(format!("{pr}.md.failed")), body).unwrap();
    }

    fn pending_reason() -> String {
        format!("{} takt が完了する前に終了した可能性", lib_pending_file::FAILED_MARKER_PENDING_PREFIX)
    }

    fn start_takt_run(root: &Path) {
        let run = root.join(".takt").join("runs").join("run-1");
        fs::create_dir_all(&run).unwrap();
        fs::write(run.join("meta.json"), r#"{"status":"running"}"#).unwrap();
    }

    fn reported_prs(feedback: &Path) -> Vec<u64> {
        markers_to_report(feedback).iter().map(|m| m.pr_number).collect()
    }

    /// 順位 634: feedback の takt の実行中 (子セッションを含む) は、仮マーカーを失敗として伝えない。
    #[test]
    fn a_pending_marker_is_not_reported_while_takt_runs() {
        let (root, feedback) = repo_layout("pending-running");
        write_marker(&feedback, 676, &pending_reason());
        start_takt_run(&root);

        assert_eq!(reported_prs(&feedback), Vec::<u64>::new());
        let _ = fs::remove_dir_all(&root);
    }

    /// 異常終了で残った仮マーカーは、takt が走っていなければ伝える。
    #[test]
    fn a_pending_marker_is_reported_when_no_takt_runs() {
        let (root, feedback) = repo_layout("pending-idle");
        write_marker(&feedback, 676, &pending_reason());

        assert_eq!(reported_prs(&feedback), vec![676]);
        let _ = fs::remove_dir_all(&root);
    }

    /// 失敗が確定した marker は、takt の実行中でも伝える (通知を遅らせない)。
    #[test]
    fn a_confirmed_failure_is_reported_even_while_takt_runs() {
        let (root, feedback) = repo_layout("confirmed-running");
        write_marker(&feedback, 675, "takt timeout (1200s)");
        write_marker(&feedback, 676, &pending_reason());
        start_takt_run(&root);

        assert_eq!(reported_prs(&feedback), vec![675]);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn additional_context_starts_with_tag() {
        let dir = unique_dir("ctx-tag");
        let marker = FailedMarker {
            pr_number: 42,
            path: dir.join("42.md.failed"),
            pending: false,
        };
        let ctx = build_additional_context(&[marker]);
        assert!(
            ctx.starts_with("[POST_MERGE_FEEDBACK_RECOVERY]\n"),
            "tag must be on first line for reliable detection: {}",
            ctx
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn additional_context_lists_all_markers_with_paths() {
        let dir = unique_dir("ctx-list");
        let markers = vec![
            FailedMarker {
                pr_number: 7,
                path: dir.join("7.md.failed"),
                pending: false,
            },
            FailedMarker {
                pr_number: 42,
                path: dir.join("42.md.failed"),
                pending: false,
            },
        ];
        let ctx = build_additional_context(&markers);

        assert!(ctx.contains("count: 2"));
        assert!(ctx.contains("PR #7"));
        assert!(ctx.contains("PR #42"));
        assert!(ctx.contains("7.md.failed"));
        assert!(ctx.contains("42.md.failed"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn additional_context_count_matches_marker_count() {
        let dir = unique_dir("ctx-count");
        let markers: Vec<FailedMarker> = (1..=3)
            .map(|pr| FailedMarker {
                pr_number: pr,
                path: dir.join(format!("{}.md.failed", pr)),
                pending: false,
            })
            .collect();
        let ctx = build_additional_context(&markers);
        assert!(ctx.contains("count: 3"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn output_serializes_with_correct_keys() {
        let dir = unique_dir("ser");
        let markers = vec![FailedMarker {
            pr_number: 1,
            path: dir.join("1.md.failed"),
            pending: false,
        }];
        let output = Output {
            hook_specific_output: HookSpecificOutput {
                hook_event_name: "UserPromptSubmit",
                additional_context: build_additional_context(&markers),
            },
        };
        let json = serde_json::to_string(&output).unwrap();
        assert!(json.contains(r#""hookSpecificOutput""#));
        assert!(json.contains(r#""hookEventName":"UserPromptSubmit""#));
        assert!(json.contains(r#""additionalContext""#));
        let _ = fs::remove_dir_all(&dir);
    }
}
