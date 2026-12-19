//! transcript jsonl の時刻 range filter。
//!
//! `~/.claude/projects/<project-id>/*.jsonl` を commit 時刻 range で抽出し、
//! workflow が読む合成 transcript を書き出す。置き場所の解決は [`super::project_dir`]、
//! 各行の縮約は [`super::transcript_compact`] が持つ。

use crate::feedback::pr_metadata::PrTimeRange;
use crate::feedback::transcript_compact::compact_entry;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

/// transcript jsonl をフィルタして書き出す。
///
/// 入力: `sources` の各 transcript dir 配下の `*.jsonl`
/// 出力: `out_path` に [first_commit_time, merged_at] かつ type が user/assistant の行のみ。
/// 各行は [`compact_entry`] で縮約してから書く (重複・暗号化 thinking・付帯データを捨て、
/// 長い正常 tool_result の中ほどを省略する)
/// 戻り値: 書き込んだ行数
///
/// # 複数 workspace を横断する (順位 469)
///
/// `sources` は `(transcript dir, その workspace root)` の組。各エントリは **`cwd` が
/// 対の workspace root 配下にあること**を必須条件として通す。フォルダを増やすだけでは
/// 無関係なセッションを引き込むため、陽性一致で束縛する。
///
/// # 出力は timestamp 昇順であることを保証する (2026-08-18)
///
/// 旧実装はファイルを `(mtime, path)` 順に読み、その順のまま連結していた。これは
/// **決定論的ではあるが時系列ではない** — セッションが並行していれば、あるファイルが
/// 14 時間を覆う一方で別ファイルが数分を覆い、連結列の時刻が飛び飛びに前後する。
///
/// 実測 (PR #395 の範囲を再現): 1189 行中 **11 箇所で時刻が逆行**し、最大 **560 分**
/// 巻き戻っていた。先頭行は 15:18 だが実際の最古エントリは 15:02 と、先頭・末尾を見て
/// 範囲を推定すると誤る。実際 `session-analysis` facet はこの列を読み、14 時間分
/// (1189 行) が揃っているのに「2.5 分しか無い」と判断して `session_data_unavailable`
/// を報告した。**行数は合っていたのに範囲だけが誤る**ため、欠落として気づきにくい。
///
/// 決定論は失っていない。同一 timestamp は `(source_path, line_index)` で tie-break する
/// ため、同じ入力からは常に同じ出力になる ([`MatchedEntry::sort_key`])。
pub fn filter_transcripts(
    sources: &[(PathBuf, PathBuf)],
    range: &PrTimeRange,
    out_path: &Path,
) -> Result<usize, String> {
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("出力ディレクトリ作成失敗 {}: {}", parent.display(), e))?;
    }

    let mut writer = fs::File::create(out_path)
        .map(std::io::BufWriter::new)
        .map_err(|e| format!("出力ファイル作成失敗 {}: {}", out_path.display(), e))?;

    let mut entries = Vec::new();
    for (source_dir, workspace_root) in sources {
        let Some(jsonl_paths) = read_jsonl_paths_or_skip(source_dir) else {
            continue;
        };
        entries.extend(collect_matching_entries(
            &jsonl_paths,
            range,
            workspace_root,
        ));
    }
    entries.sort_by(|a, b| a.sort_key().cmp(&b.sort_key()));

    let written = entries.len();
    for entry in entries {
        writeln!(writer, "{}", entry.line).map_err(|e| format!("出力書込失敗: {}", e))?;
    }

    writer.flush().map_err(|e| format!("flush 失敗: {}", e))?;
    Ok(written)
}

/// 1 つの transcript dir を読む。読めなければログを残して `None`。
///
/// # 1 つの source の失敗で全 workspace 分を失わない
///
/// source が複数になったため、**1 ディレクトリが読めないだけで全体を `Err` にすると
/// 他の workspace の行も 1 行も出なくなる**。`workspace_transcript_dirs` は実在する
/// ディレクトリだけを返すが、解決から読み取りまでの間に削除や権限変更が起きうる
/// (TOCTOU)。
///
/// この層は助言用の入力生成なので fail-open が正しい ([ADR-043](../../../../docs/adr/adr-043-security-gates-fail-closed.md)
/// の助言層の扱い)。ただし**黙って飛ばさない** — 欠落に気づけなくなるのは順位 469 で
/// 直した問題そのものなので、飛ばした事実は必ずログへ出す。
fn read_jsonl_paths_or_skip(source_dir: &Path) -> Option<Vec<PathBuf>> {
    match collect_jsonl_paths_in_deterministic_order(source_dir) {
        Ok(paths) => Some(paths),
        Err(e) => {
            eprintln!(
                "[merge-pipeline] [feedback] transcript dir を読めないため飛ばします {}: {}",
                source_dir.display(),
                e
            );
            None
        }
    }
}

/// range に入る 1 行と、並べ替えに必要な位置情報。
struct MatchedEntry {
    /// 精度を揃えた timestamp (→ [`normalize_timestamp_for_comparison`])。
    timestamp: String,
    /// 出所を一意にするパス。同一 timestamp の tie-break に使う。
    ///
    /// workspace を横断すると別ディレクトリの同じ順番の行が並びうるため、
    /// ディレクトリ内の index だけでは順序が決まらない。
    source_path: PathBuf,
    /// ファイル内での出現順。
    line_index: usize,
    line: String,
}

impl MatchedEntry {
    fn sort_key(&self) -> (&str, &Path, usize) {
        (&self.timestamp, self.source_path.as_path(), self.line_index)
    }
}

/// 各ファイルを走査し、range に入る user/assistant 行のうち **`workspace_root` 配下の
/// セッションのもの**だけを集め、縮約した形で保持する。
fn collect_matching_entries(
    jsonl_paths: &[PathBuf],
    range: &PrTimeRange,
    workspace_root: &Path,
) -> Vec<MatchedEntry> {
    let mut entries = Vec::new();
    for path in jsonl_paths {
        let Ok(file) = fs::File::open(path) else {
            continue;
        };
        let reader = BufReader::new(file);
        for (line_index, line) in reader.lines().map_while(Result::ok).enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) else {
                continue;
            };
            let Some(timestamp) = matched_timestamp(&value, range, workspace_root) else {
                continue;
            };
            entries.push(MatchedEntry {
                timestamp,
                source_path: path.clone(),
                line_index,
                line: compact_entry(&value).to_string(),
            });
        }
    }
    entries
}

/// `source_dir` 内の `*.jsonl` を決定論的な順序で収集する。
///
/// `fs::read_dir` の走査順は OS/filesystem 依存で非決定的なため、
/// [`transcript_ordering_key`] でソートして複数セッション jsonl 間の
/// 処理順を決定論化する (ADR-030 determinism 目標)。
fn collect_jsonl_paths_in_deterministic_order(source_dir: &Path) -> Result<Vec<PathBuf>, String> {
    let entries = fs::read_dir(source_dir)
        .map_err(|e| format!("transcript dir 読込失敗 {}: {}", source_dir.display(), e))?;

    let mut jsonl_paths: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|s| s.to_str()) == Some("jsonl"))
        .collect();

    jsonl_paths.sort_by_key(|path| transcript_ordering_key(path));
    Ok(jsonl_paths)
}

/// transcript ソート用のキー: `(mtime, path)`。
///
/// 一次キーは mtime。mtime が同値の場合 (粒度の粗い filesystem や metadata 取得失敗で
/// `UNIX_EPOCH` に fallback したケース) でも二次キー `PathBuf` により read_dir の入力順に
/// 依存しない完全な決定論順序を保証する。
fn transcript_ordering_key(path: &Path) -> (std::time::SystemTime, PathBuf) {
    let mtime = fs::metadata(path)
        .and_then(|m| m.modified())
        .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
    (mtime, path.to_path_buf())
}

/// ISO 8601 UTC タイムスタンプを lexicographic 比較用に正規化する。
///
/// `gh api` は秒精度 (`…:SSZ`) を返し、Claude transcript は ms 精度 (`…:SS.fffZ`) を返す。
/// `'.'` (0x2E) < `'Z'` (0x5A) のため、精度が混在すると境界判定が狂う。
/// `Z` 末尾かつ小数部なしの文字列を `…:SS.000Z` に揃えることで同一精度での比較を保証する。
///
/// 入力契約: タイムスタンプは UTC (`Z` 末尾) であること。`+09:00` 等のオフセット形式は
/// このシステムでは現れない前提。
fn normalize_timestamp_for_comparison(ts: &str) -> String {
    if ts.ends_with('Z') && !ts.contains('.') {
        format!("{}.000Z", &ts[..ts.len() - 1])
    } else {
        ts.to_string()
    }
}

/// transcript の 1 行が時刻 range + type filter + workspace 所属を満たせば、
/// 正規化した timestamp を返す。
///
/// 並べ替えにも timestamp が要るため、判定と同時に取り出す。パースは呼び手が 1 回だけ行い、
/// 同じ値を縮約にも使う。
///
/// # `cwd` は必須 (順位 469)
///
/// 複数の project-id フォルダを走査するようになったため、**エントリがどの workspace の
/// ものかを本文で確認する**。`cwd` を持たない行は判定できないので通さない (実測では
/// 全 89,625 エントリが `cwd` を持つため、実質的な取りこぼしは無い)。`cwd` は判定にだけ
/// 使い、縮約で出力からは落とす。
fn matched_timestamp(
    value: &serde_json::Value,
    range: &PrTimeRange,
    workspace_root: &Path,
) -> Option<String> {
    let entry_type = value.get("type").and_then(|v| v.as_str()).unwrap_or("");
    if !matches!(entry_type, "user" | "assistant") {
        return None;
    }

    let cwd = value.get("cwd").and_then(|v| v.as_str())?;
    if !lib_jj_helpers::is_inside_workspace(cwd, workspace_root) {
        return None;
    }

    let ts = normalize_timestamp_for_comparison(value.get("timestamp").and_then(|v| v.as_str())?);
    let lower = normalize_timestamp_for_comparison(range.first_commit_time.as_str());
    let upper = normalize_timestamp_for_comparison(range.merged_at.as_str());
    (ts >= lower && ts <= upper).then_some(ts)
}

#[cfg(test)]
mod tests;
