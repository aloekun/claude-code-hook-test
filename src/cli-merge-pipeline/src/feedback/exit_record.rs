//! post-merge-feedback の takt run が**なぜ**終わったかを、run dir に残す (順位 468)。
//!
//! PR #417 の調査で、起動から 34 秒以内に死ぬ run が 2 本見つかった (#281 / #374 の 1 本目)。
//! run dir には「いつ止まったか」しか残らず、終了コード・シグナル・stderr がどこにも無いので、
//! 死因を絞り込めなかった。ここでは観測だけを足す。死因の分類と対処は、記録が溜まってから行う
//! (再現しないまま塞がない)。
//!
//! # 記録の置き場所
//!
//! takt が今回作った run dir (起動前から在った同じ PR の run dir は除く) の
//! [`EXIT_RECORD_FILE_NAME`]。run dir が無い (起動に失敗した、run dir を作る前に死んだ) ときは
//! `.claude/feedback-reports/<pr>.takt-exit.json` に置く。どちらも git の管理外である。
//!
//! # stderr の扱い
//!
//! takt の stderr は pipe で受け、受けたバイト列をそのまま親の stderr へ流す。ただし takt からは
//! stderr が TTY に見えなくなるので、stderr への色付けや `\r` による進捗の再描画を takt が
//! 切り替えることはありうる (stdout は inherit のままなので、stdout 側の表示は変わらない)。
//! 同時に末尾 [`STDERR_TAIL_LINES`] 行を手元に残す。Windows の `child.kill()` は孫
//! プロセスを殺せず、孫が pipe を開いたまま走り続けることがある (`feedback::run` の Reconciliation
//! 設計) ので、読み取りの終わりは [`STDERR_DRAIN_WAIT`] だけ待ち、それまでに読めた分を記録する。

use crate::feedback::run_registry;
use crate::feedback::FEEDBACK_DIR;
use serde::Serialize;
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// run dir に置く記録のファイル名。takt が書くファイルと名前が重ならないよう、書き手を名前に含める。
pub(crate) const EXIT_RECORD_FILE_NAME: &str = "merge-pipeline-exit.json";

/// 記録に残す stderr の末尾の行数。
const STDERR_TAIL_LINES: usize = 40;

/// 1 行として残す長さの上限 (バイト)。改行を出さない進捗表示が 1 行を際限なく伸ばさないように切る。
const STDERR_LINE_MAX_BYTES: usize = 1000;

/// takt の終了後、stderr の読み取りが終わるのを待つ時間。
const STDERR_DRAIN_WAIT: Duration = Duration::from_secs(2);

/// takt がどう終わったか。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Outcome {
    /// プロセスが自分で終了した (正常・異常を問わない。中身は `exit_code` / `signal`)。
    Exited,
    /// timeout で kill した。
    Timeout,
    /// 起動できなかった。
    SpawnFailed,
    /// 状態を取得できず、kill した。
    WaitFailed,
}

/// run dir に残す 1 件の記録。
#[derive(Debug, Serialize)]
pub(crate) struct ExitRecord {
    pub(crate) pr_number: u64,
    pub(crate) outcome: Outcome,
    /// 終了コード。シグナルで死んだとき・終了しなかったときは `None`。
    pub(crate) exit_code: Option<i32>,
    /// 終了させたシグナル (unix のみ。Windows では常に `None`)。
    pub(crate) signal: Option<i32>,
    pub(crate) elapsed_ms: u64,
    pub(crate) recorded_at: String,
    /// 起動失敗・状態取得失敗のエラー。
    pub(crate) detail: Option<String>,
    pub(crate) stderr_tail: Vec<String>,
}

impl ExitRecord {
    pub(crate) fn new(pr_number: u64, outcome: Outcome, elapsed: Duration) -> Self {
        Self {
            pr_number,
            outcome,
            exit_code: None,
            signal: None,
            elapsed_ms: u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX),
            recorded_at: lib_pending_file::utc_now_iso8601(),
            detail: None,
            stderr_tail: Vec::new(),
        }
    }

    pub(crate) fn with_status(mut self, status: ExitStatus) -> Self {
        self.exit_code = status.code();
        self.signal = signal_of(status);
        self
    }

    pub(crate) fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub(crate) fn with_stderr_tail(mut self, tail: Vec<String>) -> Self {
        self.stderr_tail = tail;
        self
    }

    /// takt が自分で終了し、終了コードが 0 だったか。
    pub(crate) fn succeeded(&self) -> bool {
        self.outcome == Outcome::Exited && self.exit_code == Some(0)
    }
}

#[cfg(unix)]
fn signal_of(status: ExitStatus) -> Option<i32> {
    use std::os::unix::process::ExitStatusExt;
    status.signal()
}

#[cfg(not(unix))]
fn signal_of(_status: ExitStatus) -> Option<i32> {
    None
}

/// 起動前に在った、この PR の run dir。記録先から除くために使う。
pub(crate) fn existing_run_dirs(repo_root: &Path, pr_number: u64) -> Vec<PathBuf> {
    run_registry::collect_feedback_runs(&run_registry::runs_dir(repo_root))
        .into_iter()
        .filter(|run| run.pr_number == pr_number)
        .map(|run| run.dir)
        .collect()
}

/// 記録を書き、書いた先を返す。書き込みに失敗したときは stderr に出して `None` を返す
/// (観測のための記録なので、失敗で feedback 本体を止めない)。
pub(crate) fn write_exit_record(
    repo_root: &Path,
    preexisting_run_dirs: &[PathBuf],
    record: &ExitRecord,
) -> Option<PathBuf> {
    let path = record_path(repo_root, preexisting_run_dirs, record.pr_number);
    let written = serde_json::to_string_pretty(record)
        .map_err(|e| e.to_string())
        .and_then(|body| {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            std::fs::write(&path, body).map_err(|e| e.to_string())
        });
    match written {
        Ok(()) => Some(path),
        Err(e) => {
            eprintln!(
                "[merge-pipeline] [feedback] takt の終了理由を書けませんでした ({}): {}",
                path.display(),
                e
            );
            None
        }
    }
}

/// 今回の run dir があればその中、無ければ feedback dir の `<pr>.takt-exit.json`。
fn record_path(repo_root: &Path, preexisting_run_dirs: &[PathBuf], pr_number: u64) -> PathBuf {
    run_registry::collect_feedback_runs(&run_registry::runs_dir(repo_root))
        .into_iter()
        .rfind(|run| run.pr_number == pr_number && !preexisting_run_dirs.contains(&run.dir))
        .map(|run| run.dir.join(EXIT_RECORD_FILE_NAME))
        .unwrap_or_else(|| {
            repo_root
                .join(FEEDBACK_DIR)
                .join(format!("{pr_number}.takt-exit.json"))
        })
}

/// 子プロセスの stderr を `sink` へ流しながら、末尾の行を残す。
pub(crate) struct StderrTail {
    kept: Arc<Mutex<KeptTail>>,
    done: mpsc::Receiver<()>,
}

/// 読み取りスレッドと [`StderrTail::finish`] が共有する、残した末尾。
///
/// 改行がまだ来ていない行も `partial` に置く。読み取りが終わらないまま待ちが切れたとき、
/// 最後に出た改行なしの診断 (例: `fatal`) を記録から落とさないため。行が確定したら
/// `partial` は空に戻すので、`lines` と重複しない。
#[derive(Default)]
struct KeptTail {
    lines: VecDeque<String>,
    partial: Vec<u8>,
}

impl KeptTail {
    fn push(&mut self, byte: u8) {
        if byte == b'\n' || byte == b'\r' {
            self.close_line();
        } else if self.partial.len() < STDERR_LINE_MAX_BYTES {
            self.partial.push(byte);
        }
    }

    fn close_line(&mut self) {
        if self.partial.is_empty() {
            return;
        }
        let line = String::from_utf8_lossy(&self.partial).into_owned();
        self.partial.clear();
        if self.lines.len() == STDERR_TAIL_LINES {
            self.lines.pop_front();
        }
        self.lines.push_back(line);
    }

    fn snapshot(&self) -> Vec<String> {
        let mut lines: Vec<String> = self.lines.iter().cloned().collect();
        if !self.partial.is_empty() {
            if lines.len() == STDERR_TAIL_LINES {
                lines.remove(0);
            }
            lines.push(String::from_utf8_lossy(&self.partial).into_owned());
        }
        lines
    }
}

impl StderrTail {
    /// 読み取りが終わるのを最大 `wait` だけ待ち、それまでに残した末尾の行を返す。
    /// 改行がまだ来ていない行も含める。
    pub(crate) fn finish(self, wait: Duration) -> Vec<String> {
        let _ = self.done.recv_timeout(wait);
        self.kept
            .lock()
            .map(|kept| kept.snapshot())
            .unwrap_or_default()
    }

    /// [`STDERR_DRAIN_WAIT`] だけ待って末尾の行を返す。
    pub(crate) fn finish_default(self) -> Vec<String> {
        self.finish(STDERR_DRAIN_WAIT)
    }
}

/// `source` を別スレッドで読み、受けた分をそのまま `sink` へ書き、末尾の行を残す。
pub(crate) fn tee_stderr(
    source: impl Read + Send + 'static,
    sink: impl Write + Send + 'static,
) -> StderrTail {
    let kept = Arc::new(Mutex::new(KeptTail::default()));
    let (done_tx, done) = mpsc::channel();
    let shared = Arc::clone(&kept);
    std::thread::spawn(move || {
        copy_keeping_tail(source, sink, &shared);
        let _ = done_tx.send(());
    });
    StderrTail { kept, done }
}

fn copy_keeping_tail(mut source: impl Read, mut sink: impl Write, kept: &Mutex<KeptTail>) {
    let mut chunk = [0u8; 4096];
    loop {
        let read = match source.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        let _ = sink.write_all(&chunk[..read]);
        let _ = sink.flush();
        if let Ok(mut kept) = kept.lock() {
            chunk[..read].iter().for_each(|&byte| kept.push(byte));
        }
    }
    if let Ok(mut kept) = kept.lock() {
        kept.close_line();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// `.takt/runs/<slug>/meta.json` を置き、run dir を返す。
    fn write_run(repo_root: &Path, slug: &str, pr: u64) -> PathBuf {
        let dir = repo_root.join(".takt").join("runs").join(slug);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("meta.json"),
            format!(r#"{{"task":"post-merge-feedback for #{pr}","status":"running"}}"#),
        )
        .unwrap();
        dir
    }

    fn read_record(path: &Path) -> serde_json::Value {
        serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
    }

    #[derive(Clone, Default)]
    struct SharedSink(Arc<Mutex<Vec<u8>>>);

    impl Write for SharedSink {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// 起動前から在った同じ PR の run dir (前回の失敗) ではなく、今回できた run dir に書く。
    #[test]
    fn writes_into_the_run_dir_created_by_this_run() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let old = write_run(root, "20261201-100000-post-merge-feedback-for-9", 9);
        let before = existing_run_dirs(root, 9);
        assert_eq!(before, vec![old.clone()]);
        let new = write_run(root, "20261201-110000-post-merge-feedback-for-9", 9);
        write_run(root, "20261201-120000-post-merge-feedback-for-10", 10);

        let record = ExitRecord::new(9, Outcome::Timeout, Duration::from_millis(1500));
        let path = write_exit_record(root, &before, &record).expect("書けること");

        assert_eq!(path, new.join(EXIT_RECORD_FILE_NAME));
        assert!(!old.join(EXIT_RECORD_FILE_NAME).exists());
        let written = read_record(&path);
        assert_eq!(written["pr_number"], 9);
        assert_eq!(written["outcome"], "timeout");
        assert_eq!(written["elapsed_ms"], 1500);
    }

    /// 今回の run dir が無い (起動前に在ったものしか無い) ときは feedback dir に置く。
    #[test]
    fn falls_back_to_the_feedback_dir_without_a_new_run_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write_run(root, "20261201-100000-post-merge-feedback-for-4", 4);
        let before = existing_run_dirs(root, 4);

        let record = ExitRecord::new(4, Outcome::SpawnFailed, Duration::ZERO)
            .with_detail("program not found");
        let path = write_exit_record(root, &before, &record).expect("書けること");

        assert_eq!(path, root.join(FEEDBACK_DIR).join("4.takt-exit.json"));
        let written = read_record(&path);
        assert_eq!(written["outcome"], "spawn_failed");
        assert_eq!(written["detail"], "program not found");
    }

    /// 実際に異常終了したプロセスの終了コードを残す。
    #[test]
    fn keeps_the_exit_code_of_a_failed_process() {
        let status = failing_status();
        let record = ExitRecord::new(1, Outcome::Exited, Duration::ZERO).with_status(status);
        assert_eq!(record.exit_code, Some(3));
        assert_eq!(record.signal, None);
        assert!(!record.succeeded());
    }

    /// 成功は「自分で終了し、終了コードが 0」だけ。timeout や起動失敗は終了コードを持たない。
    #[test]
    fn only_a_zero_exit_counts_as_success() {
        let ok = ExitRecord::new(1, Outcome::Exited, Duration::ZERO).with_status(succeeding_status());
        assert!(ok.succeeded());
        for outcome in [Outcome::Timeout, Outcome::SpawnFailed, Outcome::WaitFailed] {
            assert!(!ExitRecord::new(1, outcome, Duration::ZERO).succeeded(), "{outcome:?}");
        }
    }

    #[cfg(windows)]
    fn succeeding_status() -> ExitStatus {
        std::process::Command::new("cmd")
            .args(["/C", "exit 0"])
            .status()
            .unwrap()
    }

    #[cfg(not(windows))]
    fn succeeding_status() -> ExitStatus {
        std::process::Command::new("sh")
            .args(["-c", "exit 0"])
            .status()
            .unwrap()
    }

    #[cfg(windows)]
    fn failing_status() -> ExitStatus {
        std::process::Command::new("cmd")
            .args(["/C", "exit 3"])
            .status()
            .unwrap()
    }

    #[cfg(not(windows))]
    fn failing_status() -> ExitStatus {
        std::process::Command::new("sh")
            .args(["-c", "exit 3"])
            .status()
            .unwrap()
    }

    /// シグナルで死んだプロセスは、終了コードではなくシグナルを残す。
    #[cfg(unix)]
    #[test]
    fn keeps_the_signal_of_a_killed_process() {
        use std::os::unix::process::ExitStatusExt;
        let record = ExitRecord::new(1, Outcome::Exited, Duration::ZERO)
            .with_status(ExitStatus::from_raw(9));
        assert_eq!(record.exit_code, None);
        assert_eq!(record.signal, Some(9));
    }

    /// 受けた分はそのまま流し、末尾の行だけを残す。`\r` も行の区切りとして扱う。
    #[test]
    fn passes_stderr_through_and_keeps_only_the_tail() {
        let mut input = String::new();
        for i in 0..(STDERR_TAIL_LINES + 5) {
            input.push_str(&format!("line {i}\n"));
        }
        input.push_str("progress 1\rprogress 2\rlast without newline");
        let sink = SharedSink::default();

        let tail = tee_stderr(std::io::Cursor::new(input.clone().into_bytes()), sink.clone())
            .finish(Duration::from_secs(5));

        assert_eq!(String::from_utf8(sink.0.lock().unwrap().clone()).unwrap(), input);
        assert_eq!(tail.len(), STDERR_TAIL_LINES);
        assert_eq!(tail.last().unwrap(), "last without newline");
        assert_eq!(tail[tail.len() - 2], "progress 2");
        assert!(!tail.contains(&"line 0".to_string()), "古い行は残さない");
    }

    /// 実際の子プロセスの stderr (pipe) から末尾を残せる。
    #[test]
    fn keeps_the_tail_of_a_real_child_stderr() {
        let mut child = stderr_writing_command()
            .stderr(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let tail = tee_stderr(child.stderr.take().unwrap(), std::io::sink());
        assert!(!child.wait().unwrap().success());
        let lines = tail.finish(Duration::from_secs(5));
        assert_eq!(lines.last().map(|l| l.trim_end()), Some("takt died"));
    }

    #[cfg(windows)]
    fn stderr_writing_command() -> std::process::Command {
        let mut command = std::process::Command::new("cmd");
        command.args(["/C", "echo takt died 1>&2 & exit 1"]);
        command
    }

    #[cfg(not(windows))]
    fn stderr_writing_command() -> std::process::Command {
        let mut command = std::process::Command::new("sh");
        command.args(["-c", "echo takt died 1>&2; exit 1"]);
        command
    }

    /// 改行の無い長い出力は、1 行の上限で切って残す。
    #[test]
    fn truncates_a_line_without_newline() {
        let input = "x".repeat(STDERR_LINE_MAX_BYTES * 3);
        let tail = tee_stderr(std::io::Cursor::new(input.into_bytes()), std::io::sink())
            .finish(Duration::from_secs(5));
        assert_eq!(tail, vec!["x".repeat(STDERR_LINE_MAX_BYTES)]);
    }

    /// 読み取りが終わらない (孫プロセスが pipe を開いたまま) ときも、待つのは `wait` までで、
    /// それまでに読めた行を返す。
    #[test]
    fn returns_what_was_read_when_the_pipe_stays_open() {
        let lines = finish_while_the_pipe_stays_open(b"started\n");
        assert_eq!(lines, vec!["started".to_string()]);
    }

    /// pipe が開いたまま待ちが切れたときも、改行がまだ来ていない最後の行を記録に含める。
    #[test]
    fn keeps_an_unterminated_last_line_when_the_pipe_stays_open() {
        let lines = finish_while_the_pipe_stays_open(b"started\nfatal");
        assert_eq!(lines, vec!["started".to_string(), "fatal".to_string()]);
    }

    /// 改行前の行を足しても、残すのは末尾 [`STDERR_TAIL_LINES`] 行までにする。
    #[test]
    fn an_unterminated_last_line_still_respects_the_tail_limit() {
        let payload: String = (0..STDERR_TAIL_LINES)
            .map(|i| format!("line {i}\n"))
            .chain(std::iter::once("fatal".to_string()))
            .collect();
        let lines = finish_while_the_pipe_stays_open(payload.leak().as_bytes());
        assert_eq!(lines.len(), STDERR_TAIL_LINES);
        assert_eq!(lines.first().map(String::as_str), Some("line 1"));
        assert_eq!(lines.last().map(String::as_str), Some("fatal"));
    }

    /// `payload` を 1 回だけ返し、その後は読み取りが終わらない source で `finish` する。
    fn finish_while_the_pipe_stays_open(payload: &'static [u8]) -> Vec<String> {
        struct NeverEnds {
            payload: Option<&'static [u8]>,
        }
        impl Read for NeverEnds {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                let Some(payload) = self.payload.take() else {
                    std::thread::sleep(Duration::from_secs(60));
                    return Ok(0);
                };
                buf[..payload.len()].copy_from_slice(payload);
                Ok(payload.len())
            }
        }

        let tail = tee_stderr(
            NeverEnds {
                payload: Some(payload),
            },
            std::io::sink(),
        );
        std::thread::sleep(Duration::from_millis(200));
        let started = std::time::Instant::now();
        let lines = tail.finish(Duration::from_millis(300));
        assert!(started.elapsed() < Duration::from_secs(5));
        lines
    }
}
