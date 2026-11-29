//! CI・CodeRabbit 状態チェッカー (スタンドアロン exe)
//!
//! push / PR 作成後に CI (GitHub Actions) と CodeRabbit レビューの状態を
//! gh CLI 経由で取得し、構造化 JSON を stdout に出力する。
//! cli-pr-monitor の single-shot check から呼び出される (WP-17 PR 3 で
//! CronCreate ポーリング前提を廃止)。
//!
//! 使い方:
//!   check-ci-coderabbit.exe --push-time "2026-04-01T12:00:00Z" [--repo owner/repo] [--pr 42]
//!   check-ci-coderabbit.exe --list-findings --pr 42 [--repo owner/repo]
//!
//! `--list-findings` モード: ADR-034 Bundle a Sub-PR 1 で追加。
//! CodeRabbit のインラインレビューコメントと、レビュー本文の「Outside diff range comments」節の
//! 指摘 (順位 610、`source: "review_body"`) を構造化 JSON `{"findings": [...]}`
//! として stdout に出力する。CI / rate-limit / status check は実行しない。
//! cli-pr-monitor および Claude (応答時の listing) からの呼び出しを想定。
//!
//! 終了コード:
//!   0 - チェック完了 (結果は stdout JSON の action フィールドを参照)
//!   1 - 引数エラーまたは致命的エラー

mod decide;
mod findings;
mod markers;
mod models;
mod outside_diff;
mod parsers;
mod pre_merge;
mod rate_limit;
mod severity_readout;

use std::process::Command;
use std::time::Duration;

use crate::decide::{build_summary, decide};
use crate::findings::{parse_findings, parse_listed_findings};
use crate::models::{
    CheckResult, CiRunSummary, CiStatus, CodeRabbitStatus, ListFindingsOutput,
};
use crate::outside_diff::parse_review_body_findings;
use crate::parsers::{
    merge_paginated_arrays, parse_actionable_comments, parse_ci_rollup, parse_coderabbit_status,
    parse_new_comments, parse_unresolved_threads, parse_walkthrough_clean_marker,
    resolve_review_state,
};
use crate::pre_merge::{apply_pre_merge_gate, parse_pre_merge_checks, summary_part};
use crate::rate_limit::parse_rate_limit;
use crate::severity_readout::{
    apply_severity_gate, read_severities, summary_part as severity_summary_part, warn_on_stderr,
    SeverityReadout,
};

const EPOCH_PUSH_TIME: &str = "1970-01-01T00:00:00Z";

struct CliArgs {
    push_time: String,
    repo: Option<String>,
    pr: Option<u64>,
    list_findings: bool,
}

fn parse_args() -> Result<CliArgs, String> {
    let args: Vec<String> = std::env::args().collect();
    let mut push_time = None;
    let mut repo = None;
    let mut pr = None;
    let mut list_findings = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--push-time" => {
                i += 1;
                push_time = args.get(i).cloned();
            }
            "--repo" => {
                i += 1;
                repo = args.get(i).cloned();
            }
            "--pr" => {
                i += 1;
                pr = args.get(i).and_then(|s| s.parse::<u64>().ok());
            }
            "--list-findings" => {
                list_findings = true;
            }
            _ => {}
        }
        i += 1;
    }

    let push_time = if list_findings {
        push_time.unwrap_or_else(|| EPOCH_PUSH_TIME.to_string())
    } else {
        push_time.ok_or("--push-time は必須です")?
    };

    Ok(CliArgs {
        push_time,
        repo,
        pr,
        list_findings,
    })
}

// ─── gh CLI 実行 ───

/// PID を指定して子プロセスを強制終了する (Windows: `taskkill /F` / Unix: `kill -9`)。
///
/// `run_gh` のタイマースレッドは `child` を move できない (メインスレッドが
/// `wait_with_output` でパイプを読むため) ので、PID 経由で外から殺す。
///
/// **この分岐が片肺だと timeout が機能しない**: kill されなければ `wait_with_output`
/// は子の自然終了までブロックし続け、`timeout_flag` が立っても制御が戻らない。
/// WP-15 以前は Windows 分岐しか無く、Linux では gh がハングすると CI 監視が
/// 永久停止する状態だった。
///
/// 外部コマンド経由なのは libc 依存を増やさないため。kill 自体の失敗は握り潰す
/// (既に自然終了していれば失敗するのが正常で、その場合 timeout 判定も無害)。
fn kill_process_by_id(pid: u32) {
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("taskkill")
            .args(["/F", "/PID", &pid.to_string()])
            .output();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = Command::new("kill").args(["-9", &pid.to_string()]).output();
    }
}

/// タイムアウト監視スレッドを起動し `(timeout_flag, done_flag)` を返す。
///
/// スレッドは deadline まで一括で寝るのではなく 100ms 刻みで `done_flag` を見て
/// 早期終了する (正常終了時にプロセスの exit を 30 秒引き延ばさないため)。
/// deadline 到達時は `timeout_flag` を立ててから PID 経由で子を強制終了する。
///
/// 呼び出し側は `wait_with_output` から戻ったら**必ず `done_flag` を立てる**こと。
/// 立て忘れるとスレッドが deadline まで生き残り、既に終了した子の PID を kill する
/// (PID 再利用があれば無関係のプロセスを殺しうる)。
fn spawn_timeout_killer(
    child_id: u32,
) -> (
    std::sync::Arc<std::sync::atomic::AtomicBool>,
    std::sync::Arc<std::sync::atomic::AtomicBool>,
) {
    let timeout_flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let done_flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag_clone = timeout_flag.clone();
    let done_clone = done_flag.clone();

    std::thread::spawn(move || {
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        while std::time::Instant::now() < deadline {
            if done_clone.load(std::sync::atomic::Ordering::Relaxed) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        flag_clone.store(true, std::sync::atomic::Ordering::Relaxed);
        kill_process_by_id(child_id);
    });

    (timeout_flag, done_flag)
}

/// gh コマンドを実行し stdout を返す。タイムアウト 30 秒。
/// パイプのデッドロックを防ぐため、タイムアウトは別スレッドで kill し、
/// メインスレッドは wait_with_output でパイプを安全に読み取る。
///
/// **`wait_with_output` の結果は一旦変数に受けてから `?` する**。エラーを直接
/// 伝播させると `done_flag` を立てる前に関数を抜け、タイマースレッドが deadline
/// まで生き残って PID 再利用時に無関係のプロセスを kill しうる
/// (`spawn_timeout_killer` の doc が要求する契約。CodeRabbit PR #307 指摘)。
fn run_gh(args: &[&str]) -> Result<String, String> {
    let child = Command::new("gh")
        .args(args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("gh の起動に失敗: {}", e))?;

    let (timeout_flag, done_flag) = spawn_timeout_killer(child.id());

    let wait_result = child.wait_with_output();
    done_flag.store(true, std::sync::atomic::Ordering::Relaxed);
    let output = wait_result.map_err(|e| format!("gh 出力の取得に失敗: {}", e))?;

    if timeout_flag.load(std::sync::atomic::Ordering::Relaxed) {
        return Err("gh コマンドがタイムアウトしました".to_string());
    }

    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(format!("gh エラー: {}", stderr))
    }
}









fn auto_detect_repo() -> Result<String, String> {
    run_gh(&[
        "repo",
        "view",
        "--json",
        "nameWithOwner",
        "-q",
        ".nameWithOwner",
    ])
}

fn auto_detect_pr() -> Result<u64, String> {
    let output = run_gh(&["pr", "view", "--json", "number", "-q", ".number"])?;
    output
        .parse::<u64>()
        .map_err(|_| format!("PR番号のパースに失敗: {}", output))
}

/// 解決済み repo/PR から head SHA を取得する (順位258 harm #2 fix)。
///
/// 旧実装は無指定 `gh pr view` で cwd の branch auto-detection に依存していたが、
/// monitor は auto-detection が不安定なため checker に `--repo`/`--pr` を明示的に渡す。
/// jj workspace 等で cwd の branch が PR branch と食い違うと `gh pr view` は
/// `fatal: not a git repository` 等で SHA を取得できず、`fetch_coderabbit_commit_state`
/// が `not_found` に倒れて「指摘ゼロで commit status success 完了」の park ループが
/// 終了しなくなる (PR #247 実測)。解決済み repo/PR で `repos/{repo}/pulls/{pr}` の
/// `.head.sha` を直接照会して確実化する。
fn get_head_sha(repo: &str, pr: u64) -> Result<String, String> {
    run_gh(&[
        "api",
        &format!("repos/{}/pulls/{}", repo, pr),
        "--jq",
        ".head.sha",
    ])
}

// ─── 入力値検証 ───

/// repo が "owner/name" 形式 (英数字・ハイフン・ドット・アンダースコア) であることを検証
fn is_valid_repo(repo: &str) -> bool {
    let re = regex::Regex::new(r"^[a-zA-Z0-9._-]+/[a-zA-Z0-9._-]+$").unwrap();
    re.is_match(repo)
}

/// head_sha が 40文字の16進数であることを検証
fn is_valid_sha(sha: &str) -> bool {
    sha.len() == 40 && sha.chars().all(|c| c.is_ascii_hexdigit())
}

// ─── メインロジック ───

/// 通常監視の 1 回分: CI・CodeRabbit・pre-merge checks を読み、判定と summary を組み立てる。
fn run_check(args: CliArgs) -> CheckResult {
    let (repo, pr) = match resolve_repo_and_pr(&args) {
        Ok(v) => v,
        Err(error_result) => return *error_result,
    };

    let ci = fetch_ci(&repo, pr);
    let comments_json = fetch_issue_comments_json(&repo, pr);
    let head_sha = fetch_valid_head_sha(&repo, pr);
    let cr_state = resolve_review_state(
        fetch_coderabbit_commit_state(&repo, head_sha.as_deref()),
        &comments_json,
        &args.push_time,
    );
    let pre_merge_checks = parse_pre_merge_checks(&comments_json, head_sha.as_deref());
    let new_comments = parse_new_comments(&comments_json, &args.push_time);
    let walkthrough_clean = parse_walkthrough_clean_marker(&comments_json, &args.push_time);
    let rate_limit = parse_rate_limit(&comments_json, &args.push_time);

    let actionable = fetch_actionable_count(&repo, pr, &args.push_time);
    let unresolved = fetch_unresolved_threads(&repo, pr);

    let cr = CodeRabbitStatus {
        review_state: cr_state,
        new_comments,
        actionable_comments: actionable,
        unresolved_threads: unresolved,
        walkthrough_clean,
    };

    let (findings, severity_readout) = fetch_findings(&repo, pr, &args.push_time);
    let (status, action, summary) =
        judge(&ci, &cr, rate_limit.as_ref(), pre_merge_checks.as_ref(), &severity_readout);

    CheckResult {
        status,
        action,
        ci,
        coderabbit: cr,
        summary,
        findings,
        severity_readout,
        rate_limit,
        pre_merge_checks,
    }
}

/// 判定 (status, action) と summary を決める。success は pre-merge check の失敗と、重大度を
/// 全件読めなかったこと (`crate::severity_readout`) で止める。
fn judge(
    ci: &CiStatus,
    cr: &CodeRabbitStatus,
    rate_limit: Option<&models::RateLimitInfo>,
    pre_merge_checks: Option<&models::PreMergeChecks>,
    severity_readout: &SeverityReadout,
) -> (String, String, String) {
    let (status, action) = apply_severity_gate(
        apply_pre_merge_gate(decide(ci, cr, rate_limit), pre_merge_checks),
        severity_readout,
    );
    let summary = build_full_summary(ci, cr, rate_limit, pre_merge_checks, severity_readout);
    (status, action, summary)
}

/// CI / CodeRabbit の summary に、pre-merge check の失敗と、重大度を読めなかった指摘があれば
/// その文言を足す。
fn build_full_summary(
    ci: &CiStatus,
    cr: &CodeRabbitStatus,
    rate_limit: Option<&models::RateLimitInfo>,
    pre_merge_checks: Option<&models::PreMergeChecks>,
    severity_readout: &SeverityReadout,
) -> String {
    let parts = [summary_part(pre_merge_checks), severity_summary_part(severity_readout)];
    std::iter::once(build_summary(ci, cr, rate_limit))
        .chain(parts.into_iter().flatten())
        .collect::<Vec<_>>()
        .join("。")
}

fn resolve_repo_and_pr(args: &CliArgs) -> Result<(String, u64), Box<CheckResult>> {
    let repo_result = args.repo.clone().map(Ok).unwrap_or_else(auto_detect_repo);
    let pr_result = args.pr.map(Ok).unwrap_or_else(auto_detect_pr);

    let repo_err = repo_result.as_ref().err().cloned();
    let pr_err = pr_result.as_ref().err().cloned();
    let repo = repo_result.unwrap_or_default();
    let pr = pr_result.unwrap_or(0);

    if repo.is_empty() || pr == 0 || !is_valid_repo(&repo) {
        return Err(Box::new(build_init_error_result(&repo, pr, repo_err, pr_err)));
    }
    Ok((repo, pr))
}

/// repo / PR 番号を解決できなかったときの結果 (`stop_monitoring_failure`)。
fn build_init_error_result(
    repo: &str,
    pr: u64,
    repo_err: Option<String>,
    pr_err: Option<String>,
) -> CheckResult {
    let mut reasons = vec![];
    if repo.is_empty() {
        let detail = repo_err.unwrap_or_else(|| "不明".to_string());
        reasons.push(format!("リポジトリ取得失敗: {}", detail));
    } else if !is_valid_repo(repo) {
        reasons.push(format!("リポジトリ名が不正: {}", repo));
    }
    if pr == 0 {
        let detail = pr_err.unwrap_or_else(|| "不明".to_string());
        reasons.push(format!("PR番号取得失敗: {}", detail));
    }
    let summary = format!("初期化エラー: {}", reasons.join("; "));
    eprintln!("[check-ci-coderabbit] {}", summary);
    CheckResult {
        status: "error".to_string(),
        action: "stop_monitoring_failure".to_string(),
        ci: CiStatus {
            overall: "error".to_string(),
            runs: vec![],
        },
        coderabbit: CodeRabbitStatus {
            review_state: "error".to_string(),
            ..Default::default()
        },
        summary,
        findings: vec![],
        severity_readout: SeverityReadout::default(),
        rate_limit: None,
        pre_merge_checks: None,
    }
}

/// PR head に紐づく check を `statusCheckRollup` から取得する。
///
/// **ブランチ名を使わない**理由 (2026-08-01、PR #342 で実観測): 旧実装は
/// `git branch --show-current` でブランチ名を解決して `gh run list --branch` を叩いて
/// いたが、本リポジトリは jj colocated で **git HEAD が detached** のためブランチ名が
/// 常に空になり、`fetch_ci("")` が早期 return して CI が恒久的に `pending` になっていた。
/// PR に status check を出す workflow が存在しなかった間は「CI 未設定」と区別できず、
/// この blind spot は表面化していなかった。
///
/// 併せて **古い SHA の run 混入**も解消する: `gh run list --branch X --limit 5` は
/// ブランチ上の全 SHA の run を返すため、push 後に前 commit の結論を現在の結論として
/// 報告しうる (ADR-064 が排除した陽性証拠なき success と同型)。rollup は PR head SHA に
/// 紐づく check だけを返すため、この経路が構造的に閉じる。
fn fetch_ci(repo: &str, pr: u64) -> CiStatus {
    fetch_ci_with(repo, pr, run_gh)
}

/// [`fetch_ci`] の本体。`gh` の呼び出しを差し替えられるようにして、渡す引数
/// (PR 番号で引き、ブランチ名を使わない) をテストで固定する (順位 363)。
fn fetch_ci_with(
    repo: &str,
    pr: u64,
    gh: impl FnOnce(&[&str]) -> Result<String, String>,
) -> CiStatus {
    match gh(&[
        "pr",
        "view",
        &pr.to_string(),
        "--repo",
        repo,
        "--json",
        "statusCheckRollup",
        "-q",
        ".statusCheckRollup",
    ]) {
        Ok(ci_json) => parse_ci_rollup(&ci_json),
        Err(e) => {
            eprintln!("[check-ci-coderabbit] CI 取得エラー (pending 扱い): {}", e);
            CiStatus {
                overall: "pending".to_string(),
                runs: vec![CiRunSummary {
                    name: "(API error)".to_string(),
                    conclusion: "".to_string(),
                }],
            }
        }
    }
}

/// PR head の SHA。取れない・形が不正なら None (呼び出し側がそれぞれ安全側に倒す)。
fn fetch_valid_head_sha(repo: &str, pr: u64) -> Option<String> {
    get_head_sha(repo, pr).ok().filter(|sha| is_valid_sha(sha))
}

/// head の commit status から CodeRabbit の状態を読む。head が不明なら `not_found`。
fn fetch_coderabbit_commit_state(repo: &str, head_sha: Option<&str>) -> String {
    let Some(head_sha) = head_sha else {
        return "not_found".to_string();
    };
    let statuses_json = run_gh(&[
        "api",
        &format!("repos/{}/commits/{}/statuses", repo, head_sha),
    ])
    .unwrap_or_else(|_| "[]".to_string());
    parse_coderabbit_status(&statuses_json)
}

/// issue comments を全ページ取る。取れなければ `[]` (各 parser が「無い」側に倒す)。
///
/// 1 ページ (30 件) だけだと、コメントの多い PR で要約コメントや新しいコメントを落とす。
fn fetch_issue_comments_json(repo: &str, pr: u64) -> String {
    fetch_all_pages(&format!("repos/{}/issues/{}/comments", repo, pr)).unwrap_or_else(|e| {
        eprintln!("[check-ci-coderabbit] issue comments 取得失敗: {}", e);
        "[]".to_string()
    })
}

/// `gh api --paginate` で全ページを取り、1 つの JSON 配列にまとめる ([`merge_paginated_arrays`])。
fn fetch_all_pages(endpoint: &str) -> Result<String, String> {
    merge_paginated_arrays(&run_gh(&["api", "--paginate", endpoint])?)
}

/// `push_time` 以降のレビュー本文から actionable comments の件数を読む (全ページ)。
fn fetch_actionable_count(repo: &str, pr: u64, push_time: &str) -> Option<usize> {
    let reviews_json = fetch_all_pages(&format!("repos/{}/pulls/{}/reviews", repo, pr))
        .unwrap_or_else(|_| "[]".to_string());
    parse_actionable_comments(&reviews_json, push_time)
}

fn fetch_unresolved_threads(repo: &str, pr: u64) -> Option<usize> {
    let (owner, name) = repo.split_once('/').unwrap_or(("", ""));
    if owner.is_empty() || name.is_empty() {
        return None;
    }
    let query = format!(
        r#"{{ repository(owner: "{}", name: "{}") {{ pullRequest(number: {}) {{ reviewThreads(first: 100) {{ nodes {{ isResolved }} }} }} }} }}"#,
        owner, name, pr
    );
    let graphql_json = run_gh(&["api", "graphql", "-f", &format!("query={}", query)])
        .unwrap_or_else(|e| {
            eprintln!("[check-ci-coderabbit] GraphQL クエリ失敗: {}", e);
            "{}".to_string()
        });
    parse_unresolved_threads(&graphql_json)
}

/// `push_time` 以降のインライン指摘を findings にし (全ページ)、重大度を読めたかを集計する。
/// 読めなかった指摘があれば stderr に警告する。
fn fetch_findings(
    repo: &str,
    pr: u64,
    push_time: &str,
) -> (Vec<lib_report_formatter::Finding>, SeverityReadout) {
    let pull_comments_json = fetch_all_pages(&format!("repos/{}/pulls/{}/comments", repo, pr))
        .unwrap_or_else(|_| "[]".to_string());
    let findings = parse_findings(&pull_comments_json, push_time);
    let readout = read_severities(&findings, |f| &f.severity);
    warn_on_stderr(&readout);
    (findings, readout)
}

/// `--list-findings` モードの実行: PR インラインコメントを取得して
/// `ListedFinding` 配列にして返す。CI / rate-limit / status check は実行しない。
fn run_list_findings(args: CliArgs) -> Result<ListFindingsOutput, String> {
    let repo = args
        .repo
        .map(Ok)
        .unwrap_or_else(auto_detect_repo)
        .map_err(|e| format!("リポジトリ取得失敗: {}", e))?;
    if !is_valid_repo(&repo) {
        return Err(format!("リポジトリ名が不正: {}", repo));
    }
    let pr = args
        .pr
        .map(Ok)
        .unwrap_or_else(auto_detect_pr)
        .map_err(|e| format!("PR番号取得失敗: {}", e))?;

    let pull_comments_json = fetch_all_pages(&format!("repos/{}/pulls/{}/comments", repo, pr))
        .map_err(|e| format!("pull comments 取得失敗: {}", e))?;
    let comments_json = fetch_issue_comments_strict(&repo, pr)?;
    let head_sha = fetch_valid_head_sha(&repo, pr);

    let reviews_json = fetch_all_pages(&format!("repos/{}/pulls/{}/reviews", repo, pr))
        .map_err(|e| format!("reviews 取得失敗: {}", e))?;

    let mut findings = parse_listed_findings(&pull_comments_json, &args.push_time);
    let review_body = parse_review_body_findings(&reviews_json, &args.push_time)?;
    findings.extend(review_body.findings);
    for unreadable in &review_body.unreadable {
        eprintln!(
            "[check-ci-coderabbit] レビュー本文の Outside diff 節を読めなかった ({}): {}。本文の指摘を取りこぼしている。\
本文の実物と src/check-ci-coderabbit/src/outside_diff.rs を突き合わせて原因を調べる",
            unreadable.reason, unreadable.url
        );
    }
    let severity_readout = read_severities(&findings, |f| &f.severity);
    warn_on_stderr(&severity_readout);
    Ok(ListFindingsOutput {
        findings,
        severity_readout,
        review_body_unreadable: review_body.unreadable,
        pre_merge_checks: parse_pre_merge_checks(&comments_json, head_sha.as_deref()),
    })
}

/// issue comments を取る。取れなければエラーで止める (`--list-findings` 用)。
///
/// [`fetch_issue_comments_json`] のように `[]` に倒すと、pre-merge check の節が無いときと
/// 同じ見え方 (None) になり、取れなかったことが「失敗なし」に化ける。
fn fetch_issue_comments_strict(repo: &str, pr: u64) -> Result<String, String> {
    fetch_all_pages(&format!("repos/{}/issues/{}/comments", repo, pr))
        .map_err(|e| format!("issue comments 取得失敗: {}", e))
}

fn print_json<T: serde::Serialize>(value: &T) {
    let json = serde_json::to_string_pretty(value).unwrap_or_else(|_| "{}".to_string());
    println!("{}", json);
}

/// GIT_DIR 注入時のログ adapter。stdout は機械可読 JSON 専用のため必ず stderr へ出す。
fn log_env_to_stderr(msg: &str) {
    eprintln!("[check-ci-coderabbit] {}", msg);
}

fn main() {
    lib_jj_helpers::inject_git_dir_for_gh(log_env_to_stderr);

    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("[check-ci-coderabbit] エラー: {}", e);
            eprintln!("使い方: check-ci-coderabbit.exe --push-time <ISO8601> [--repo owner/repo] [--pr N]");
            eprintln!("       check-ci-coderabbit.exe --list-findings --pr N [--repo owner/repo]");
            std::process::exit(1);
        }
    };

    if args.list_findings {
        match run_list_findings(args) {
            Ok(output) => {
                print_json(&output);
            }
            Err(e) => {
                eprintln!("[check-ci-coderabbit] --list-findings エラー: {}", e);
                std::process::exit(1);
            }
        }
        return;
    }

    let result = run_check(args);
    print_json(&result);
}

// ─── テスト ───

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_args_extracts_push_time() {
        // NOTE: parse_args reads std::env::args, so we test struct construction here.
        let args = CliArgs {
            push_time: "2026-04-01T12:00:00Z".to_string(),
            repo: Some("owner/repo".to_string()),
            pr: Some(42),
            list_findings: false,
        };
        assert_eq!(args.push_time, "2026-04-01T12:00:00Z");
        assert_eq!(args.repo, Some("owner/repo".to_string()));
        assert_eq!(args.pr, Some(42));
        assert!(!args.list_findings);
    }

    /// `fetch_ci_with` に `gh` の偽物を渡し、渡された引数を記録して `response` を返させる。
    fn fetch_ci_recording(response: Result<String, String>) -> (CiStatus, Vec<String>) {
        let mut seen = Vec::new();
        let ci = fetch_ci_with("owner/repo", 42, |args| {
            seen = args.iter().map(|a| a.to_string()).collect();
            response
        });
        (ci, seen)
    }

    /// CI 状態は PR 番号の statusCheckRollup で引き、ブランチ名を使わない (順位 363)。
    /// jj colocated の作業コピーは git の HEAD が detached でブランチ名が空になるので、
    /// `gh run list --branch` の経路に戻ると CI が恒久的に pending になる (PR #343)。
    #[test]
    fn fetch_ci_queries_the_pr_rollup_without_a_branch_name() {
        let (_, seen) = fetch_ci_recording(Ok("[]".to_string()));
        assert_eq!(
            seen,
            ["pr", "view", "42", "--repo", "owner/repo", "--json", "statusCheckRollup", "-q", ".statusCheckRollup"]
        );
        assert!(!seen.iter().any(|a| a == "--branch" || a == "run"), "ブランチ名の経路に戻っている: {seen:?}");
    }

    #[test]
    fn fetch_ci_reports_the_rollup_conclusions() {
        let rollup = r#"[{"__typename":"CheckRun","name":"rust (ubuntu-latest)","status":"COMPLETED","conclusion":"SUCCESS"}]"#;
        let (ci, _) = fetch_ci_recording(Ok(rollup.to_string()));
        assert_eq!(ci.overall, "success");
        assert_eq!(ci.runs.len(), 1);
        assert_eq!(ci.runs[0].name, "rust (ubuntu-latest)");
        assert_eq!(ci.runs[0].conclusion, "success");
    }

    /// `gh` が失敗したら success に倒さず pending とし、run に `(API error)` を残す (ADR-064)。
    #[test]
    fn fetch_ci_treats_a_gh_error_as_pending() {
        let (ci, _) = fetch_ci_recording(Err("HTTP 502".to_string()));
        assert_eq!(ci.overall, "pending");
        assert_eq!(ci.runs.len(), 1);
        assert_eq!(ci.runs[0].name, "(API error)");
        assert_eq!(ci.runs[0].conclusion, "");
    }
}
