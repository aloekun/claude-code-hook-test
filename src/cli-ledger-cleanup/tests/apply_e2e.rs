//! 実 exe を起動して、`--apply` の安全側の挙動を固定する統合テスト (順位 458)。
//!
//! [#405](https://github.com/aloekun/claude-code-hook-test/pull/405) /
//! [#406](https://github.com/aloekun/claude-code-hook-test/pull/406) では、実台帳のコピーに
//! 対して 3 つの手動実測 (完了なら削除 / 未完了なら 3 ファイル無変更 / パストラバーサル拒否)
//! で確かめたが、その手順は再実行されなかった。台帳の削除は取り返しがつかないので、
//! **止まるべき場面で 1 バイトも書かないこと**をここで回し続ける。
//!
//! crate 内の単体テスト (`src/main.rs` / `src/apply.rs`) は `run()` や `plan_removal()` を
//! 直接呼ぶ。本ファイルは引数解析から exit コード・書き込みまでを実 exe で通し、
//! **docs ディレクトリ全体のバイト列を前後で比べる** (一部の文字列の有無だけを見ると、
//! 想定外のファイルへの書き込みを見逃す)。
//!
//! fixture は実台帳の書式に合わせる: タスク表は 8 列 (`PRタイトル` 列を含む)、同じ順位を
//! 載せた棚卸し履歴の表 (無人可 列を持たない) が並び、順位 table は複数 part に分かれる。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use lib_subprocess::{drain_pipe_unlimited, wait_with_timeout_safe};

/// 判定と書き込みはファイル数個ぶんで即座に終わる。ハングは不具合なのでテストを落とす。
const TIMEOUT_SECS: u64 = 30;

const EXIT_COMPLETE: i32 = 0;
const EXIT_USAGE: i32 = 2;
const EXIT_INCOMPLETE: i32 = 3;
const EXIT_UNVERIFIABLE: i32 = 4;
const EXIT_REMOVAL_FAILED: i32 = 5;

const LEDGER: &str = "# 台帳\n\n\
## 採用タスク\n\n\
| 順位 | Tier | 無人可 | 内容 | 対象ファイル (実パス) | 工数 | 注意 | PRタイトル |\n\
|---|---|---|---|---|---|---|---|\n\
| 203 | T2 | ✅ | x | `src/a.rs` + `docs/b.md` | XS | - |  |\n\
| 240 | T2 | — | y | `src/c.rs` + fixtures | XS | - |  |\n\
| 250 | T2 | ✅ | z | `src/d.rs` | XS | - |  |\n\n\
## 棚卸し履歴\n\n\
| 順位 | 節 | 判定 | 根拠 |\n\
|---|---|---|---|\n\
| 203 | 採用タスク | 宣言を修正 | 履歴は後始末で消さない |\n";

const SUMMARY: &str = "# サマリー\n\n\
| 順位 | Tier | タスク | ファイル | 工数 | 依存 |\n\
|---|---|---|---|---|---|\n\
| 203 | Tier 2 | **タイトル A** | todo10.md | XS | なし |\n\
| 240 | Tier 2 | **タイトル B** | todo10.md | XS | なし |\n";

const SUMMARY3: &str = "# サマリー 3\n\n\
| 順位 | Tier | タスク | ファイル | 工数 | 依存 |\n\
|---|---|---|---|---|---|\n\
| 250 | Tier 2 | **タイトル C** | todo10.md | XS | なし |\n";

const DETAIL: &str = "# TODO\n\n---\n\n\
### 順位 203: タイトル A\n\n> 動機 A\n\n---\n\n\
### 順位 240: タイトル B\n\n> 動機 B\n\n---\n\n\
### 順位 250: タイトル C\n\n> 動機 C\n";

/// 詳細エントリを置くファイルの、fixture の root からの相対パス。
/// 順位 table のファイル列 (`todo10.md`) と同じ名前を docs の下に置く。
///
/// `docs/` と結合済みのリテラルで書かないのは、custom lint `no-ephemeral-todo-reference`
/// が実在の台帳ファイルへの参照と見分けられずに警告するため (fixture の名前であって参照ではない)。
fn detail_path() -> String {
    format!("docs/{}", "todo10.md")
}

/// docs ディレクトリの外に置く、書き換えられてはならないファイル。
///
/// **順位 203 の見出しを持たせる。** 見出しが無いと、ファイル列の検証を外しても
/// 「詳細エントリが見つからない」で別に止まり、テストが検証の有無を見分けられない
/// (変異で確かめた)。外を狙う側は消せる形のファイルを指すので、その最悪の形に揃える。
const OUTSIDE: &str = "# docs の外\n\n---\n\n### 順位 203: タイトル A\n\n> 消されてはならない\n";

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    /// `case` はテスト関数ごとに固有の名前。process id と組み合わせて、同じテストを
    /// 別プロセスが同時に回しても (quality_gate と手元の `cargo test` など) 衝突させない。
    fn new(case: &str) -> Self {
        let root = std::env::temp_dir()
            .join(format!("cli-ledger-cleanup-e2e-{}-{case}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).expect("前回の fixture を消せない");
        }
        let docs = root.join("docs");
        std::fs::create_dir_all(&docs).expect("mkdir");
        let fixture = Self { root };
        fixture.write("docs/claude-code-web-tasks.md", LEDGER);
        fixture.write("docs/todo-summary.md", SUMMARY);
        fixture.write("docs/todo-summary3.md", SUMMARY3);
        fixture.write(&detail_path(), DETAIL);
        fixture.write("outside.md", OUTSIDE);
        fixture
    }

    fn write(&self, relative: &str, content: &str) {
        std::fs::write(self.root.join(relative), content).expect("write fixture");
    }

    fn read(&self, relative: &str) -> String {
        std::fs::read_to_string(self.root.join(relative)).expect("read fixture")
    }

    /// fixture の全ファイルのバイト列。比較の対象から外れるファイルを作らないよう、
    /// 名前を列挙せずディレクトリを走査する。
    fn snapshot(&self) -> BTreeMap<String, Vec<u8>> {
        let mut files = BTreeMap::new();
        collect(&self.root, &self.root, &mut files);
        files
    }

    /// `--apply` 付きで実 exe を起動する。変更ファイル一覧は docs の外 (fixture の root) に置く。
    ///
    /// **起動直前のスナップショットを `Run` に持たせる。** 「何も書いていない」は起動前と
    /// 起動後の比較でしか言えない。起動後に 2 回撮って比べる形は常に通ってしまう
    /// (本ファイルの初版がその形だった)。
    fn apply(&self, ranks: &str, changed: &str) -> Run {
        self.write("changed.txt", changed);
        let before = self.snapshot();
        let mut run = run_exe(&[
            "--ledger",
            &self.root.join("docs/claude-code-web-tasks.md").to_string_lossy(),
            "--ranks",
            ranks,
            "--changed-files",
            &self.root.join("changed.txt").to_string_lossy(),
            "--apply",
        ]);
        run.before = before;
        run
    }
}

/// テストが終わったら fixture を消す。失敗したテストの fixture も消えるが、
/// 調べるのに要る内容 (exit コード・出力・差分) は assert のメッセージに出している。
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn collect(root: &Path, dir: &Path, files: &mut BTreeMap<String, Vec<u8>>) {
    for entry in std::fs::read_dir(dir).expect("read_dir") {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            collect(root, &path, files);
            continue;
        }
        let name = path
            .strip_prefix(root)
            .expect("fixture 配下")
            .to_string_lossy()
            .replace('\\', "/");
        files.insert(name, std::fs::read(&path).expect("read"));
    }
}

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
    /// 起動直前の fixture 全体。[`Fixture::apply`] が埋める。
    before: BTreeMap<String, Vec<u8>>,
}

fn run_exe(args: &[&str]) -> Run {
    let mut child = Command::new(env!("CARGO_BIN_EXE_cli-ledger-cleanup"))
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("cli-ledger-cleanup を起動できない");
    let stdout_drain = drain_pipe_unlimited(child.stdout.take().expect("child stdout"));
    let stderr_drain = drain_pipe_unlimited(child.stderr.take().expect("child stderr"));
    let status = wait_with_timeout_safe("cli-ledger-cleanup", &mut child, TIMEOUT_SECS)
        .expect("wait_with_timeout_safe errored");
    let stdout = stdout_drain.join().expect("stdout drain thread panicked");
    let stderr = stderr_drain.join().expect("stderr drain thread panicked");
    let status =
        status.unwrap_or_else(|| panic!("cli-ledger-cleanup が {TIMEOUT_SECS}s で終わらなかった"));
    Run {
        code: status.code().expect("exit code が取れない"),
        stdout,
        stderr,
        before: BTreeMap::new(),
    }
}

/// 止まるべき場面の共通の確認: 期待した exit コードで終わり、どのファイルも書き換えていない。
///
/// **止めた理由 (`reason`) まで確かめる。** exit コードは同じでも、止まった理由が狙いと
/// 違うことがある。たとえば Linux では `..\x.md` も `C:x.md` も実在しないファイル名なので、
/// ファイル列の検証を外しても「詳細エントリのファイルを読めない」で同じ exit 5 になる
/// (CodeRabbit #691)。
fn assert_stopped_without_writing(fixture: &Fixture, run: &Run, expected: i32, reason: &str) {
    assert_eq!(
        run.code, expected,
        "stdout:\n{}\nstderr:\n{}",
        run.stdout, run.stderr
    );
    assert!(
        run.stderr.contains("[LEDGER_CLEANUP_BLOCK]"),
        "止めた理由が出ていない:\n{}",
        run.stderr
    );
    assert!(
        run.stderr.contains(reason),
        "狙いと違う理由で止まっている (期待: {reason:?}):\n{}",
        run.stderr
    );
    assert!(!run.before.is_empty(), "起動前のスナップショットが無い");
    assert_eq!(
        run.before,
        fixture.snapshot(),
        "止まったはずなのにファイルが書き換わっている"
    );
}

/// 手動実測 1: 宣言どおりに変更されていれば、台帳・順位 table・詳細エントリの 3 か所から
/// その順位だけが消え、ほかの順位と棚卸し履歴は残る。
///
/// 3 ファイルとも中身を完全一致で比べる。部分文字列の有無だけでは、同じファイルの中で
/// ほかの順位・本文・区切り線まで消しすぎても通ってしまう (CodeRabbit #691)。
#[test]
fn a_completed_rank_is_removed_from_all_three_places_and_nothing_else() {
    let fixture = Fixture::new("complete");

    let run = fixture.apply("203", "src/a.rs\ndocs/b.md\n");
    let before = &run.before;

    assert_eq!(run.code, EXIT_COMPLETE, "stderr:\n{}", run.stderr);
    assert!(
        run.stdout.contains("順位 203 (タイトル A) を後始末しました"),
        "stdout:\n{}",
        run.stdout
    );

    let ledger_row = "| 203 | T2 | ✅ | x | `src/a.rs` + `docs/b.md` | XS | - |  |\n";
    let summary_row = "| 203 | Tier 2 | **タイトル A** | todo10.md | XS | なし |\n";
    assert!(LEDGER.contains(ledger_row) && SUMMARY.contains(summary_row), "fixture と期待値がずれている");
    assert_eq!(fixture.read("docs/claude-code-web-tasks.md"), LEDGER.replace(ledger_row, ""));
    assert_eq!(fixture.read("docs/todo-summary.md"), SUMMARY.replace(summary_row, ""));
    assert_eq!(
        fixture.read(&detail_path()),
        "# TODO\n\n---\n\n\
         ### 順位 240: タイトル B\n\n> 動機 B\n\n---\n\n\
         ### 順位 250: タイトル C\n\n> 動機 C\n"
    );

    let after = fixture.snapshot();
    let changed: Vec<String> = before
        .keys()
        .filter(|name| before.get(*name) != after.get(*name))
        .cloned()
        .collect();
    assert_eq!(
        changed,
        [
            "docs/claude-code-web-tasks.md".to_string(),
            "docs/todo-summary.md".to_string(),
            detail_path(),
        ],
        "書き換えたのが 3 ファイルちょうどではない"
    );
    assert_eq!(before.len(), after.len(), "ファイルが増減している");
}

/// 第 3 part の順位 table に載った順位も同じ経路で消える (part を決め打ちしない)。
#[test]
fn a_rank_listed_in_a_later_summary_part_is_removed_there() {
    let fixture = Fixture::new("later-part");

    let run = fixture.apply("250", "src/d.rs\n");

    assert_eq!(run.code, EXIT_COMPLETE, "stderr:\n{}", run.stderr);
    assert!(!fixture.read("docs/todo-summary3.md").contains("タイトル C"));
    assert_eq!(fixture.read("docs/todo-summary.md"), SUMMARY, "別の part を書き換えている");
}

/// 手動実測 2 (#394 の形): 宣言の一部しか変更されていなければ、`--apply` でも何も消さない。
#[test]
fn an_incomplete_rank_leaves_every_file_untouched() {
    let fixture = Fixture::new("incomplete");
    let run = fixture.apply("203", "src/a.rs\n");
    assert_stopped_without_writing(&fixture, &run, EXIT_INCOMPLETE, "1 件が未変更です");
    assert!(run.stderr.contains("docs/b.md"), "足りない成果物が出ていない:\n{}", run.stderr);
}

/// 変更が 1 件も無い (空の一覧) 場合も、未完了として何も消さない。
#[test]
fn an_empty_change_list_leaves_every_file_untouched() {
    let fixture = Fixture::new("no-change");
    let run = fixture.apply("203", "");
    assert_stopped_without_writing(&fixture, &run, EXIT_INCOMPLETE, "2 件が未変更です");
}

/// 対象ファイル列を解釈できない順位は、`--apply` でも何も消さない。
#[test]
fn an_unverifiable_rank_leaves_every_file_untouched() {
    let fixture = Fixture::new("unverifiable");
    let run = fixture.apply("240", "src/c.rs\n");
    assert_stopped_without_writing(&fixture, &run, EXIT_UNVERIFIABLE, "対象ファイル列を解釈できません");
}

/// 手動実測 3: 順位 table のファイル列で docs の外を指されても、外のファイルにも
/// 3 ファイルにも書かない。`C:evil.md` は Windows の `Path::join` が基底を置き換える形で、
/// 区切り文字を含まないので別に確かめる。
#[test]
fn a_file_column_pointing_outside_docs_is_rejected_without_writing() {
    for (case, file_column) in [
        ("traversal-parent", "../outside.md"),
        ("traversal-backslash", "..\\outside.md"),
        ("traversal-drive", "C:outside.md"),
    ] {
        let fixture = Fixture::new(case);
        fixture.write(
            "docs/todo-summary.md",
            &SUMMARY.replace(
                "| 203 | Tier 2 | **タイトル A** | todo10.md |",
                &format!("| 203 | Tier 2 | **タイトル A** | {file_column} |"),
            ),
        );
        assert!(
            fixture.read("docs/todo-summary.md").contains(file_column),
            "fixture の書き換えが効いていない: {case}"
        );

        let run = fixture.apply("203", "src/a.rs\ndocs/b.md\n");

        assert_stopped_without_writing(&fixture, &run, EXIT_REMOVAL_FAILED, "ファイル名として不正です");
        assert_eq!(fixture.read("outside.md"), OUTSIDE, "docs の外を書き換えた: {case}");
    }
}

/// 順位 table の列順が入れ替わったら、別の列をファイル名として読んで書き進めず止まる
/// (#406 の CodeRabbit 指摘。列は位置で読んでいる)。
#[test]
fn a_summary_table_with_swapped_columns_is_rejected_without_writing() {
    let fixture = Fixture::new("swapped-columns");
    fixture.write(
        "docs/todo-summary.md",
        "# サマリー\n\n\
         | 順位 | Tier | ファイル | タスク | 工数 | 依存 |\n\
         |---|---|---|---|---|---|\n\
         | 203 | Tier 2 | todo10.md | **タイトル A** | XS | なし |\n",
    );

    let run = fixture.apply("203", "src/a.rs\ndocs/b.md\n");

    assert_stopped_without_writing(&fixture, &run, EXIT_REMOVAL_FAILED, "ファイル名として不正です");
}

/// 詳細エントリが見つからなければ、台帳と順位 table も消さない (孤児を作らない)。
#[test]
fn a_missing_detail_entry_leaves_the_ledger_and_summary_untouched() {
    let fixture = Fixture::new("missing-detail");
    fixture.write(&detail_path(), &DETAIL.replace("### 順位 203: タイトル A", "### 順位 999: 別"));

    let run = fixture.apply("203", "src/a.rs\ndocs/b.md\n");

    assert_stopped_without_writing(&fixture, &run, EXIT_REMOVAL_FAILED, "順位 203 の詳細エントリが見つかりません");
}

/// 台帳の対象ファイル列に制御文字があれば、解釈の段階で止めて何も書かない。止めた理由にも
/// 制御文字そのものは出さない (run log は public repo では第三者に可視)。
#[test]
fn control_characters_in_the_ledger_stop_the_run_and_are_not_echoed() {
    let fixture = Fixture::new("control-chars");
    fixture.write(
        "docs/claude-code-web-tasks.md",
        &LEDGER.replace("`docs/b.md`", "`docs/b\u{1b}[31m.md`"),
    );

    let run = fixture.apply("203", "src/a.rs\ndocs/b.md\n");

    assert_stopped_without_writing(&fixture, &run, EXIT_USAGE, "制御文字");
    assert!(!run.stderr.contains('\u{1b}'), "制御文字が出力に残っている: {:?}", run.stderr);
    assert!(run.stderr.contains("U+001B"), "止めた理由が制御文字を名指ししていない: {:?}", run.stderr);
}
