use super::*;

fn unique_temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "feedback-filter-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0),
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// テストが使う workspace root。fixture の `cwd` はこの配下にする。
const WORKSPACE_ROOT: &str = "/repo";

fn write_transcript_line(dir: &Path, name: &str, timestamp: &str, id: &str) -> PathBuf {
    write_transcript_line_with_cwd(dir, name, timestamp, id, WORKSPACE_ROOT)
}

/// 目印の `id` は `message.content` に置く (最上位の未知フィールドは縮約で落ちるため)。
fn write_transcript_line_with_cwd(
    dir: &Path,
    name: &str,
    timestamp: &str,
    id: &str,
    cwd: &str,
) -> PathBuf {
    let path = dir.join(name);
    let line = format!(
        r#"{{"type":"user","timestamp":"{timestamp}","cwd":"{cwd}","message":{{"role":"user","content":"{id}"}}}}"#
    );
    fs::write(&path, format!("{line}\n")).unwrap();
    path
}

/// `(transcript dir, workspace root)` の組を 1 つだけ持つ走査対象。
fn single_source(dir: &Path) -> Vec<(PathBuf, PathBuf)> {
    vec![(dir.to_path_buf(), PathBuf::from(WORKSPACE_ROOT))]
}

/// 1 行が range + type filter に該当するか (判定だけを見るテスト用の薄い包み)。
fn entry_matches_filter(line: &str, range: &PrTimeRange) -> bool {
    serde_json::from_str(line)
        .ok()
        .and_then(|value| matched_timestamp(&value, range, Path::new(WORKSPACE_ROOT)))
        .is_some()
}

/// `read_first` を `read_second` より古い mtime にする。
///
/// **`thread::sleep` で差をつけない。** mtime 分解能の粗い filesystem では同値になり得て、
/// 同値だと旧実装 (ファイル順のまま連結) も path 順で `aaa` を先に出すため、
/// [`filter_transcripts_orders_entries_chronologically_across_files`] が**旧実装でも
/// 通ってしまう**。回帰テストの識別力を filesystem の分解能に委ねない。
fn set_mtimes_so_the_later_timestamp_is_read_first(read_first: &Path, read_second: &Path) {
    set_mtime(read_first, 1_745_571_600);
    set_mtime(read_second, 1_745_571_601);
}

/// `path` の mtime を Unix 時刻 `secs` にする。Windows は属性の書き込みに write の
/// アクセスが要るので、write で開く。
fn set_mtime(path: &Path, secs: u64) {
    std::fs::OpenOptions::new()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs))
        .unwrap();
}

fn range_covering_0900_to_0930() -> PrTimeRange {
    PrTimeRange::without_head_branch("2026-04-25T08:00:00.000Z", "2026-04-25T10:00:00.000Z")
}

#[test]
fn entry_matches_user_in_range() {
    let range = PrTimeRange::without_head_branch(
        "2026-04-25T08:00:00.000Z",
        "2026-04-25T10:00:00.000Z",
    );
    let line = r#"{"type":"user","timestamp":"2026-04-25T09:00:00.000Z","cwd":"/repo"}"#;
    assert!(entry_matches_filter(line, &range));
}

#[test]
fn entry_skips_assistant_outside_range() {
    let range = PrTimeRange::without_head_branch(
        "2026-04-25T08:00:00.000Z",
        "2026-04-25T10:00:00.000Z",
    );
    let line = r#"{"type":"assistant","timestamp":"2026-04-25T11:00:00.000Z","cwd":"/repo"}"#;
    assert!(!entry_matches_filter(line, &range));
}

#[test]
fn entry_skips_queue_operation() {
    let range = PrTimeRange::without_head_branch(
        "2026-04-25T08:00:00.000Z",
        "2026-04-25T10:00:00.000Z",
    );
    let line =
        r#"{"type":"queue-operation","timestamp":"2026-04-25T09:00:00.000Z","cwd":"/repo"}"#;
    assert!(!entry_matches_filter(line, &range));
}

#[test]
fn entry_skips_attachment() {
    let range = PrTimeRange::without_head_branch(
        "2026-04-25T08:00:00.000Z",
        "2026-04-25T10:00:00.000Z",
    );
    let line = r#"{"type":"attachment","timestamp":"2026-04-25T09:00:00.000Z","cwd":"/repo"}"#;
    assert!(!entry_matches_filter(line, &range));
}

#[test]
fn entry_skips_invalid_json() {
    let range = PrTimeRange::without_head_branch(
        "2026-04-25T08:00:00.000Z",
        "2026-04-25T10:00:00.000Z",
    );
    assert!(!entry_matches_filter("not-json", &range));
}

#[test]
fn entry_includes_boundary_timestamps() {
    let range = PrTimeRange::without_head_branch(
        "2026-04-25T08:00:00.000Z",
        "2026-04-25T10:00:00.000Z",
    );
    let lower = r#"{"type":"user","timestamp":"2026-04-25T08:00:00.000Z","cwd":"/repo"}"#;
    let upper = r#"{"type":"user","timestamp":"2026-04-25T10:00:00.000Z","cwd":"/repo"}"#;
    assert!(entry_matches_filter(lower, &range));
    assert!(entry_matches_filter(upper, &range));
}

#[test]
fn entry_includes_lower_boundary_with_mixed_precision() {
    let range =
        PrTimeRange::without_head_branch("2026-04-25T08:00:00Z", "2026-04-25T10:00:00Z");
    let at_lower = r#"{"type":"user","timestamp":"2026-04-25T08:00:00.000Z","cwd":"/repo"}"#;
    assert!(entry_matches_filter(at_lower, &range));
}

#[test]
fn entry_excludes_past_upper_boundary_with_mixed_precision() {
    let range =
        PrTimeRange::without_head_branch("2026-04-25T08:00:00Z", "2026-04-25T10:00:00Z");
    let past_upper = r#"{"type":"user","timestamp":"2026-04-25T10:00:00.500Z","cwd":"/repo"}"#;
    assert!(!entry_matches_filter(past_upper, &range));
}

#[test]
fn filter_transcripts_writes_only_in_range() {
    let dir = std::env::temp_dir().join(format!(
        "feedback-filter-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0),
    ));
    fs::create_dir_all(&dir).unwrap();

    let session_path = dir.join("session-a.jsonl");
    let mut content = String::new();
    content.push_str(r#"{"type":"user","timestamp":"2026-04-25T07:00:00.000Z","cwd":"/repo"}"#);
    content.push('\n');
    content.push_str(r#"{"type":"user","timestamp":"2026-04-25T09:00:00.000Z","cwd":"/repo"}"#);
    content.push('\n');
    content.push_str(
        r#"{"type":"assistant","timestamp":"2026-04-25T09:30:00.000Z","cwd":"/repo"}"#,
    );
    content.push('\n');
    content.push_str(
        r#"{"type":"queue-operation","timestamp":"2026-04-25T09:00:00.000Z","cwd":"/repo"}"#,
    );
    content.push('\n');
    content.push_str(r#"{"type":"user","timestamp":"2026-04-25T11:00:00.000Z","cwd":"/repo"}"#);
    content.push('\n');
    fs::write(&session_path, content).unwrap();

    let out_path = dir.join("filtered.jsonl");
    let range = PrTimeRange::without_head_branch(
        "2026-04-25T08:00:00.000Z",
        "2026-04-25T10:00:00.000Z",
    );
    let written = filter_transcripts(&single_source(&dir), &range, &out_path).unwrap();
    assert_eq!(written, 2);

    let out = fs::read_to_string(&out_path).unwrap();
    assert!(out.contains("09:00:00"));
    assert!(out.contains("09:30:00"));
    assert!(!out.contains("07:00:00"));
    assert!(!out.contains("11:00:00"));
    assert!(!out.contains("queue-operation"));

    let _ = fs::remove_dir_all(&dir);
}

/// 書き出す行は縮約済みであること (配線の確認。縮約規則自体は `transcript_compact` のテスト)。
#[test]
fn filter_transcripts_writes_compacted_entries() {
    let dir = unique_temp_dir("compact");
    let line = r#"{"type":"assistant","timestamp":"2026-04-25T09:00:00.000Z","cwd":"/repo","uuid":"u-1","toolUseResult":{"stdout":"dup"},"message":{"role":"assistant","usage":{"input_tokens":1},"content":[{"type":"thinking","thinking":"","signature":"sig"},{"type":"text","text":"kept"}]}}"#;
    fs::write(dir.join("session.jsonl"), format!("{line}\n")).unwrap();

    let out_path = dir.join("filtered.jsonl");
    let written = filter_transcripts(
        &single_source(&dir),
        &range_covering_0900_to_0930(),
        &out_path,
    )
    .unwrap();
    assert_eq!(written, 1);

    let out: serde_json::Value =
        serde_json::from_str(fs::read_to_string(&out_path).unwrap().trim()).unwrap();
    assert_eq!(
        out,
        serde_json::json!({
            "type": "assistant",
            "timestamp": "2026-04-25T09:00:00.000Z",
            "message": {
                "role": "assistant",
                "content": [{ "type": "text", "text": "kept" }],
            },
        })
    );

    let _ = fs::remove_dir_all(&dir);
}

/// **順位 446 の核心**: 出力は timestamp 昇順で、ファイルの読み順に引きずられない。
///
/// fixture は「後に書かれた (= mtime が新しい) ファイルの方が古い timestamp を持つ」
/// 交差ケース。旧実装はファイル順のまま連結したため出力の時刻が逆行し、先頭・末尾から
/// 範囲を推定する消費側が誤った (PR #395 実測: 11 箇所逆行 / 最大 560 分巻き戻り)。
#[test]
fn filter_transcripts_orders_entries_chronologically_across_files() {
    let dir = unique_temp_dir("order");

    let zzz_path = write_transcript_line(
        &dir,
        "zzz-session.jsonl",
        "2026-04-25T09:05:00.000Z",
        "later-timestamp",
    );
    let aaa_path = write_transcript_line(
        &dir,
        "aaa-session.jsonl",
        "2026-04-25T09:00:00.000Z",
        "earlier-timestamp",
    );
    set_mtimes_so_the_later_timestamp_is_read_first(&zzz_path, &aaa_path);

    let out_path = dir.join("filtered.jsonl");
    let written = filter_transcripts(
        &single_source(&dir),
        &range_covering_0900_to_0930(),
        &out_path,
    )
    .unwrap();
    assert_eq!(written, 2);

    let out = fs::read_to_string(&out_path).unwrap();
    let earlier_pos = out
        .find("earlier-timestamp")
        .expect("earlier-timestamp 行が存在する");
    let later_pos = out
        .find("later-timestamp")
        .expect("later-timestamp 行が存在する");
    assert!(
        earlier_pos < later_pos,
        "mtime / filename に関わらず timestamp の昇順で並ぶべき: {out}"
    );

    let _ = fs::remove_dir_all(&dir);
}

/// timestamp が同値のときは、**出所のパス**が順序を決める (→ [`MatchedEntry::sort_key`])。
///
/// 時系列順にしても決定性を失わないことの担保。
///
/// **mtime は tie-break に入らない** (順位 469 で変更)。workspace を横断すると別
/// ディレクトリの行が混ざるため、ディレクトリ内の順番 index では順序が決まらない。
/// path を直接キーにしたことで `collect_jsonl_paths_in_deterministic_order` の
/// `(mtime, path)` 順は最終出力の順序へ影響しなくなった (決定論は保たれる)。
#[test]
fn filter_transcripts_breaks_timestamp_ties_by_source_path_deterministically() {
    let dir = unique_temp_dir("tie");

    let same_timestamp = "2026-04-25T09:00:00.000Z";
    let zzz_path = write_transcript_line(&dir, "zzz-session.jsonl", same_timestamp, "zzz-line");
    let aaa_path = write_transcript_line(&dir, "aaa-session.jsonl", same_timestamp, "aaa-line");

    set_mtime(&zzz_path, 1_745_571_600);
    set_mtime(&aaa_path, 1_745_571_600);

    let out_path = dir.join("filtered.jsonl");
    let written = filter_transcripts(
        &single_source(&dir),
        &range_covering_0900_to_0930(),
        &out_path,
    )
    .unwrap();
    assert_eq!(written, 2);

    let out = fs::read_to_string(&out_path).unwrap();
    let aaa_pos = out.find("aaa-line").expect("aaa-line 行が存在する");
    let zzz_pos = out.find("zzz-line").expect("zzz-line 行が存在する");
    assert!(
        aaa_pos < zzz_pos,
        "timestamp 同値なら出所パスの昇順 (aaa < zzz) で決まるべき: {out}"
    );

    let _ = fs::remove_dir_all(&dir);
}

/// 同一ファイル内で timestamp が同値の行は、元の出現順を保つ。
/// **順位 469 の核心**: 別 workspace のセッションも拾う。
///
/// PR #417 は `improve` workspace で実装され (編集 31 件)、main からマージされたため
/// 実装セッションが分析入力から丸ごと落ちた。走査対象を workspace ごとに持つ。
#[test]
fn filter_transcripts_collects_sessions_from_every_workspace() {
    let main_dir = unique_temp_dir("ws-main");
    let other_dir = unique_temp_dir("ws-other");
    write_transcript_line_with_cwd(
        &main_dir,
        "main.jsonl",
        "2026-04-25T09:00:00.000Z",
        "from-main",
        "/repo",
    );
    write_transcript_line_with_cwd(
        &other_dir,
        "other.jsonl",
        "2026-04-25T09:30:00.000Z",
        "from-other",
        "/repo-improve",
    );

    let out_path = main_dir.join("filtered.jsonl");
    let sources = vec![
        (main_dir.clone(), PathBuf::from("/repo")),
        (other_dir.clone(), PathBuf::from("/repo-improve")),
    ];
    let written =
        filter_transcripts(&sources, &range_covering_0900_to_0930(), &out_path).unwrap();

    assert_eq!(written, 2, "両 workspace のセッションを拾う");
    let out = fs::read_to_string(&out_path).unwrap();
    assert!(out.contains("from-main") && out.contains("from-other"));
    assert!(
        out.find("from-main").unwrap() < out.find("from-other").unwrap(),
        "workspace を跨いでも timestamp 昇順: {out}"
    );

    let _ = fs::remove_dir_all(&main_dir);
    let _ = fs::remove_dir_all(&other_dir);
}

/// **1 つの source が読めなくても他の workspace 分は出す** (fail-open)。
///
/// source が複数になったため、1 ディレクトリの読み取り失敗を全体の `Err` にすると
/// 他の workspace の行も 1 行も出なくなる。`workspace_transcript_dirs` は実在する
/// ディレクトリだけを返すが、解決から読み取りまでに削除されうる (TOCTOU)。
#[test]
fn filter_transcripts_skips_an_unreadable_source_and_keeps_the_others() {
    let good_dir = unique_temp_dir("fail-open-good");
    let missing_dir = good_dir.join("does-not-exist");
    write_transcript_line(
        &good_dir,
        "good.jsonl",
        "2026-04-25T09:00:00.000Z",
        "survivor",
    );

    let out_path = good_dir.join("filtered.jsonl");
    let sources = vec![
        (missing_dir, PathBuf::from(WORKSPACE_ROOT)),
        (good_dir.clone(), PathBuf::from(WORKSPACE_ROOT)),
    ];
    let written =
        filter_transcripts(&sources, &range_covering_0900_to_0930(), &out_path).unwrap();

    assert_eq!(written, 1, "読めない source は飛ばし、他は出す");
    assert!(fs::read_to_string(&out_path).unwrap().contains("survivor"));

    let _ = fs::remove_dir_all(&good_dir);
}

/// **広げるだけにしない**: `cwd` が対の workspace root 配下でないエントリは通さない。
///
/// project-id フォルダには別リポジトリのセッションが同居しうる。フォルダを増やした
/// だけで無条件に取り込むと、無関係な知見が feedback に混入する。
#[test]
fn filter_transcripts_rejects_entries_whose_cwd_is_outside_the_workspace() {
    let dir = unique_temp_dir("ws-foreign");
    write_transcript_line_with_cwd(
        &dir,
        "mine.jsonl",
        "2026-04-25T09:00:00.000Z",
        "mine",
        "/repo/src",
    );
    write_transcript_line_with_cwd(
        &dir,
        "foreign.jsonl",
        "2026-04-25T09:10:00.000Z",
        "foreign",
        "/somewhere/else",
    );
    write_transcript_line_with_cwd(
        &dir,
        "sibling.jsonl",
        "2026-04-25T09:20:00.000Z",
        "sibling",
        "/repo-improve",
    );

    let out_path = dir.join("filtered.jsonl");
    let written = filter_transcripts(
        &single_source(&dir),
        &range_covering_0900_to_0930(),
        &out_path,
    )
    .unwrap();

    assert_eq!(written, 1, "workspace root 配下のエントリだけ通す");
    let out = fs::read_to_string(&out_path).unwrap();
    assert!(out.contains("mine"), "サブディレクトリ起動は通す: {out}");
    assert!(!out.contains("foreign"), "無関係な cwd は落とす: {out}");
    assert!(
        !out.contains("sibling"),
        "前方一致するだけの別 workspace は落とす: {out}"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn filter_transcripts_keeps_original_line_order_within_a_file() {
    let dir = unique_temp_dir("within-file");

    let same_timestamp = "2026-04-25T09:00:00.000Z";
    let path = dir.join("session.jsonl");
    let body = format!(
        "{{\"type\":\"user\",\"timestamp\":\"{same_timestamp}\",\
         \"message\":{{\"role\":\"user\",\"content\":\"line-1\"}},\
         \"cwd\":\"{WORKSPACE_ROOT}\"}}\n\
         {{\"type\":\"user\",\"timestamp\":\"{same_timestamp}\",\
         \"message\":{{\"role\":\"user\",\"content\":\"line-2\"}},\
         \"cwd\":\"{WORKSPACE_ROOT}\"}}\n"
    );
    fs::write(&path, body).unwrap();

    let out_path = dir.join("filtered.jsonl");
    let written = filter_transcripts(
        &single_source(&dir),
        &range_covering_0900_to_0930(),
        &out_path,
    )
    .unwrap();
    assert_eq!(written, 2);

    let out = fs::read_to_string(&out_path).unwrap();
    assert!(
        out.find("line-1").unwrap() < out.find("line-2").unwrap(),
        "同一ファイル・同一 timestamp は元の行順を保つべき: {out}"
    );

    let _ = fs::remove_dir_all(&dir);
}

/// 日本語・マルチバイトを含む entry が filter → compact → 出力の経路で壊れないこと。
///
/// 期待値は `transcript_compact::trims_multibyte_text_on_char_boundaries` が固定した
/// 性質 (文字数で中ほどを省略し、文字境界を跨がない) に合わせる。
#[test]
fn filter_transcripts_keeps_multibyte_text_intact_through_the_pipeline() {
    let dir = unique_temp_dir("multibyte");
    let long_text = format!("{}{}", "前".repeat(1500), "後".repeat(1500));
    let entry = serde_json::json!({
        "type": "user",
        "timestamp": "2026-04-25T09:00:00.000Z",
        "cwd": WORKSPACE_ROOT,
        "message": {
            "role": "user",
            "content": [{
                "type": "tool_result",
                "tool_use_id": "toolu_1",
                "is_error": false,
                "content": long_text,
            }],
        },
    });
    fs::write(dir.join("session.jsonl"), format!("{entry}\n")).unwrap();

    let out_path = dir.join("filtered.jsonl");
    let written = filter_transcripts(
        &single_source(&dir),
        &range_covering_0900_to_0930(),
        &out_path,
    )
    .unwrap();
    assert_eq!(written, 1);

    let out: serde_json::Value =
        serde_json::from_str(fs::read_to_string(&out_path).unwrap().trim()).unwrap();
    let expected_text = format!(
        "{}\n[… 1000 文字省略 …]\n{}",
        "前".repeat(1000),
        "後".repeat(1000)
    );
    assert_eq!(
        out["message"]["content"][0]["content"],
        serde_json::json!(expected_text),
        "日本語テキストが文字境界で正しく省略されて出力に残ること"
    );

    let _ = fs::remove_dir_all(&dir);
}

/// エラーの tool_result を含む entry が filter → compact → 出力の経路で全文保持されること。
///
/// 期待値は `transcript_compact::keeps_an_error_tool_result_in_full_however_long` が
/// 固定した性質 (エラーは縮約せず全文を残す) に合わせる。
#[test]
fn filter_transcripts_keeps_an_error_tool_result_in_full_through_the_pipeline() {
    let dir = unique_temp_dir("tool-error");
    let long_error = "日本語エラー".repeat(1000);
    let entry = serde_json::json!({
        "type": "user",
        "timestamp": "2026-04-25T09:00:00.000Z",
        "cwd": WORKSPACE_ROOT,
        "message": {
            "role": "user",
            "content": [{
                "type": "tool_result",
                "tool_use_id": "toolu_1",
                "is_error": true,
                "content": long_error,
            }],
        },
    });
    fs::write(dir.join("session.jsonl"), format!("{entry}\n")).unwrap();

    let out_path = dir.join("filtered.jsonl");
    let written = filter_transcripts(
        &single_source(&dir),
        &range_covering_0900_to_0930(),
        &out_path,
    )
    .unwrap();
    assert_eq!(written, 1);

    let out: serde_json::Value =
        serde_json::from_str(fs::read_to_string(&out_path).unwrap().trim()).unwrap();
    assert_eq!(
        out["message"]["content"][0]["content"],
        serde_json::json!(long_error),
        "エラーの tool_result は長さに関わらず全文が出力に残ること"
    );

    let _ = fs::remove_dir_all(&dir);
}
