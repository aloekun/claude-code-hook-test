use super::fallback::{ambiguous_fallback_message, parse_jj_bookmark_list};
use super::*;
use crate::bookmarks::ON_TRUNK_BOOKMARKS_REVSET;
use std::cell::RefCell;
use std::collections::HashMap;

fn names(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn lines(items: &[&str]) -> String {
    items.iter().map(|s| format!("{s}\n")).collect()
}

/// revset ごとの応答を決めた偽の jj。決めていない revset を照会したら panic する (照会の形を固定する)。
struct FakeJj {
    logs: HashMap<String, Result<String, String>>,
    list: Result<String, String>,
    asked: RefCell<Vec<String>>,
}

impl FakeJj {
    fn new() -> Self {
        Self { logs: HashMap::new(), list: Ok(String::new()), asked: RefCell::new(Vec::new()) }
    }

    fn with(mut self, revset: &str, bookmarks: &[&str]) -> Self {
        self.logs.insert(revset.to_string(), Ok(lines(bookmarks)));
        self
    }

    fn failing(mut self, revset: &str) -> Self {
        self.logs.insert(revset.to_string(), Err("jj が失敗".to_string()));
        self
    }

    fn listing(mut self, bookmarks: &[&str]) -> Self {
        self.list = Ok(bookmarks.iter().map(|b| format!("{b}: 0000 desc\n  @origin: 0000 desc\n")).collect());
        self
    }
}

impl JjQuery for FakeJj {
    fn log(&self, revset: &str, template: &str) -> Result<String, String> {
        assert_eq!(template, BOOKMARK_PER_LINE_TEMPLATE);
        self.asked.borrow_mut().push(revset.to_string());
        self.logs.get(revset).cloned().unwrap_or_else(|| panic!("想定していない revset: {revset}"))
    }

    fn bookmark_list(&self) -> Result<String, String> {
        self.list.clone()
    }
}

const T: &str = "abc123";
const NEAREST: &str = "heads((trunk()..abc123) & bookmarks())";
const ANCESTORS: &str = "trunk()..abc123";

fn above(name: &str) -> String {
    format!("bookmarks(exact:\"{name}\")+:: & bookmarks()")
}

#[test]
fn a_bookmark_on_the_target_advances_without_looking_at_ancestors() {
    let jj = FakeJj::new().with(T, &["feat/a", "master"]);
    let plan = plan_bookmark_advance(T, &jj).unwrap();
    assert_eq!(plan.bookmarks, names(&["feat/a"]));
    assert!(!plan.via_fallback);
    assert_eq!(*jj.asked.borrow(), names(&[T]));
}

/// PR #681 の CodeRabbit 指摘: 修正コミットを PR の bookmark の子に積んだとき、無関係な
/// bookmark があっても PR の bookmark が前進する。
#[test]
fn the_nearest_ancestor_advances_when_nothing_is_stacked_above_it() {
    let jj = FakeJj::new().with(T, &[]).with(NEAREST, &["feat/pr"]).with(&above("feat/pr"), &["feat/pr"]);
    let plan = plan_bookmark_advance(T, &jj).unwrap();
    assert_eq!(plan.bookmarks, names(&["feat/pr"]));
    assert!(!plan.via_fallback);
}

/// target が trunk だけを指すとき、trunk は動かさずに祖先を見る。
#[test]
fn a_trunk_bookmark_on_the_target_is_not_advanced() {
    let jj = FakeJj::new().with(T, &["master"]).with(NEAREST, &["main"]).listing(&[]);
    let plan = plan_bookmark_advance(T, &jj).unwrap();
    assert!(plan.bookmarks.is_empty(), "{plan:?}");
}

/// #620 と同じ形: スタックの上の PR の bookmark が置き去りになると、祖先には下の PR の
/// bookmark しか残らない。その子孫に bookmark があれば、主経路でも動かさない。
#[test]
fn the_nearest_ancestor_with_a_bookmark_above_it_stays() {
    let jj = FakeJj::new()
        .with(T, &[])
        .with(NEAREST, &["feat/pr1"])
        .with(&above("feat/pr1"), &["feat/pr1", "feat/pr2"]);
    let plan = plan_bookmark_advance(T, &jj).unwrap();
    assert!(plan.bookmarks.is_empty());
    assert!(!plan.via_fallback, "止めたら fallback にも進まない");
    let note = plan.notes.join("\n");
    assert!(note.contains("'feat/pr1'") && note.contains("feat/pr2"), "{note}");
    assert!(note.contains("jj bookmark set <名前> -r abc123"), "{note}");
}

/// PR #682 の CodeRabbit 指摘: master から分かれた feat/a と feat/b を bookmark の無い
/// マージコミットでまとめると、heads は両方を返す。両方を動かすと各 PR に他方の変更が混ざる。
#[test]
fn ancestors_on_different_commits_stay() {
    let jj = FakeJj::new()
        .with(T, &[])
        .with(NEAREST, &["feat/a", "feat/b"])
        .with(&exact_bookmark_revset("feat/a"), &["feat/a"]);
    let plan = plan_bookmark_advance(T, &jj).unwrap();
    assert!(plan.bookmarks.is_empty(), "{plan:?}");
    assert!(!plan.via_fallback, "止めたら fallback にも進まない");
    let note = plan.notes.join("\n");
    assert!(note.contains("feat/a, feat/b"), "{note}");
    assert!(note.contains("jj bookmark set <名前> -r abc123"), "{note}");
}

/// 同じコミットに並ぶ複数の bookmark は、まとめて前進させる。
#[test]
fn ancestors_on_one_commit_advance_together() {
    let jj = FakeJj::new()
        .with(T, &[])
        .with(NEAREST, &["feat/a", "feat/b"])
        .with(&exact_bookmark_revset("feat/a"), &["feat/a", "feat/b"])
        .with(&above("feat/a"), &["feat/a", "feat/b"])
        .with(&above("feat/b"), &["feat/a", "feat/b"]);
    let plan = plan_bookmark_advance(T, &jj).unwrap();
    assert_eq!(plan.bookmarks, names(&["feat/a", "feat/b"]));
}

/// 同じコミットかを確かめる照会に失敗したら、動かさない (fail-closed)。
#[test]
fn ancestors_stay_when_their_commit_cannot_be_checked() {
    let jj = FakeJj::new()
        .with(T, &[])
        .with(NEAREST, &["feat/a", "feat/b"])
        .failing(&exact_bookmark_revset("feat/a"));
    let plan = plan_bookmark_advance(T, &jj).unwrap();
    assert!(plan.bookmarks.is_empty(), "{plan:?}");
    assert!(!plan.via_fallback);
}

/// 子孫の照会に失敗したら、数えられないので動かさない (fail-closed)。
#[test]
fn the_nearest_ancestor_stays_when_bookmarks_above_cannot_be_counted() {
    let jj = FakeJj::new().with(T, &[]).with(NEAREST, &["feat/pr"]).failing(&above("feat/pr"));
    let plan = plan_bookmark_advance(T, &jj).unwrap();
    assert!(plan.bookmarks.is_empty());
    assert!(!plan.via_fallback);
}

#[test]
fn the_fallback_advances_the_only_listed_bookmark() {
    let jj = FakeJj::new()
        .with(T, &[])
        .with(NEAREST, &[])
        .with(ON_TRUNK_BOOKMARKS_REVSET, &["master"])
        .listing(&["feat/a", "master"]);
    let plan = plan_bookmark_advance(T, &jj).unwrap();
    assert_eq!(plan.bookmarks, names(&["feat/a"]));
    assert!(plan.via_fallback);
}

/// 照会に失敗しても止めずに fallback へ進む (fallback が自分の安全策を持つ)。
#[test]
fn a_failed_main_query_hands_over_to_the_fallback() {
    let jj = FakeJj::new().failing(T).with(ON_TRUNK_BOOKMARKS_REVSET, &[]).listing(&["feat/a"]);
    let plan = plan_bookmark_advance(T, &jj).unwrap();
    assert_eq!(plan.bookmarks, names(&["feat/a"]));
    assert!(plan.via_fallback);
}

/// 順位 535: trunk の祖先を指すハンドオフマーカーは、名前に依らず候補から外す。
#[test]
fn the_fallback_drops_a_marker_on_trunk() {
    let jj = FakeJj::new()
        .with(T, &[])
        .with(NEAREST, &[])
        .with(ON_TRUNK_BOOKMARKS_REVSET, &["claude/nightly-12"])
        .listing(&["claude/nightly-12"]);
    let plan = plan_bookmark_advance(T, &jj).unwrap();
    assert!(plan.bookmarks.is_empty());
    assert!(plan.notes.join("\n").contains("claude/nightly-12"));
}

/// 対比: マーカーと作業 bookmark が並ぶとき、マーカーを数えずに作業 bookmark を前進させる。
#[test]
fn the_fallback_advances_branch_work_next_to_a_marker() {
    let jj = FakeJj::new()
        .with(T, &[])
        .with(NEAREST, &[])
        .with(ON_TRUNK_BOOKMARKS_REVSET, &["claude/nightly-12", "master"])
        .listing(&["claude/nightly-12", "claude/nightly-13"]);
    let plan = plan_bookmark_advance(T, &jj).unwrap();
    assert_eq!(plan.bookmarks, names(&["claude/nightly-13"]));
    assert!(plan.via_fallback);
}

#[test]
fn the_fallback_fails_when_the_list_or_the_trunk_query_fails() {
    let mut jj = FakeJj::new().with(T, &[]).with(NEAREST, &[]);
    jj.list = Err("list 失敗".to_string());
    assert!(plan_bookmark_advance(T, &jj).is_err());

    let jj = FakeJj::new().with(T, &[]).with(NEAREST, &[]).failing(ON_TRUNK_BOOKMARKS_REVSET).listing(&["feat/a"]);
    assert!(plan_bookmark_advance(T, &jj).is_err());
}

/// 順位 597: PR を並べて進めると bookmark が複数になる。祖先にあるのが 1 つならそれだけを動かす。
#[test]
fn the_fallback_advances_the_only_ancestor_among_many() {
    let jj = FakeJj::new()
        .with(T, &[])
        .with(NEAREST, &[])
        .with(ON_TRUNK_BOOKMARKS_REVSET, &[])
        .with(ANCESTORS, &["release", "feat/b"])
        .with(&above("feat/b"), &["feat/b"])
        .listing(&["feat/a", "feat/b", "feat/c"]);
    let plan = plan_bookmark_advance(T, &jj).unwrap();
    assert_eq!(plan.bookmarks, names(&["feat/b"]), "一覧に無い名前 (release) は数えない");
    assert!(plan.via_fallback);
}

#[test]
fn the_fallback_keeps_the_only_ancestor_with_a_bookmark_above_it() {
    let jj = FakeJj::new()
        .with(T, &[])
        .with(NEAREST, &[])
        .with(ON_TRUNK_BOOKMARKS_REVSET, &[])
        .with(ANCESTORS, &["feat/pr1"])
        .with(&above("feat/pr1"), &["feat/pr2"])
        .listing(&["feat/pr1", "feat/pr2"]);
    assert!(plan_bookmark_advance(T, &jj).unwrap().bookmarks.is_empty());
}

#[test]
fn the_fallback_stops_on_stacked_or_missing_ancestors() {
    let stacked = FakeJj::new()
        .with(T, &[])
        .with(NEAREST, &[])
        .with(ON_TRUNK_BOOKMARKS_REVSET, &[])
        .with(ANCESTORS, &["feat/pr1", "feat/pr2"])
        .listing(&["feat/pr1", "feat/pr2", "feat/other"]);
    assert!(plan_bookmark_advance(T, &stacked).unwrap().bookmarks.is_empty());

    let missing = FakeJj::new()
        .with(T, &[])
        .with(NEAREST, &[])
        .with(ON_TRUNK_BOOKMARKS_REVSET, &[])
        .failing(ANCESTORS)
        .listing(&["feat/a", "feat/b"]);
    assert!(plan_bookmark_advance(T, &missing).unwrap().bookmarks.is_empty());
}

#[test]
fn ambiguous_fallback_message_names_the_choices_and_the_command() {
    let stacked = ambiguous_fallback_message(&names(&["a", "b", "c"]), &names(&["a", "b"]), T);
    assert!(stacked.contains("候補: a, b。"), "{stacked}");
    assert!(stacked.contains("jj bookmark set <名前> -r abc123"), "{stacked}");
    let none = ambiguous_fallback_message(&names(&["a", "b"]), &[], T);
    assert!(none.contains("祖先に bookmark が無い"), "{none}");
    assert!(none.contains("候補: a, b。"), "{none}");
}

/// #620 の CodeRabbit 指摘: カンマを含む bookmark 名を割らない。trunk と重複は除く。
#[test]
fn parse_bookmark_lines_keeps_commas_in_names() {
    assert_eq!(
        parse_bookmark_lines("feat/a,fix\n\nmaster\n feat/b \nfeat/a,fix\n"),
        names(&["feat/a,fix", "feat/b"])
    );
}

#[test]
fn parse_jj_bookmark_list_skips_remote_lines_trunk_and_duplicates() {
    let output = "feat/xyz: abc desc\n  @origin: abc desc\n\t@upstream: abc\nmain: def desc\nfeat/b: 1\nfeat/xyz: abc\n";
    assert_eq!(parse_jj_bookmark_list(output), names(&["feat/xyz", "feat/b"]));
    assert!(parse_jj_bookmark_list("").is_empty());
}

#[test]
fn exact_bookmark_revset_escapes_quotes_and_backslashes() {
    assert_eq!(exact_bookmark_revset("feat/x"), "bookmarks(exact:\"feat/x\")");
    assert_eq!(exact_bookmark_revset("a\"b\\c"), "bookmarks(exact:\"a\\\"b\\\\c\")");
}

/// revset と template を実 jj で確かめる。偽の jj では、照会の文字列が jj に通るかは分からない。
mod real_jj {
    use super::super::*;
    use crate::bookmarks::ON_TRUNK_BOOKMARKS_REVSET;
    use std::path::{Path, PathBuf};
    use std::process::Command as StdCommand;

    struct RealJj {
        dir: PathBuf,
    }

    impl RealJj {
        fn run(&self, args: &[&str]) -> Result<String, String> {
            let out = StdCommand::new("jj")
                .args(args)
                .current_dir(&self.dir)
                .output()
                .map_err(|e| e.to_string())?;
            if out.status.success() {
                Ok(String::from_utf8_lossy(&out.stdout).into_owned())
            } else {
                Err(String::from_utf8_lossy(&out.stderr).into_owned())
            }
        }
    }

    impl JjQuery for RealJj {
        fn log(&self, revset: &str, template: &str) -> Result<String, String> {
            self.run(&["log", "-r", revset, "--no-graph", "-T", template])
        }

        fn bookmark_list(&self) -> Result<String, String> {
            self.run(&["bookmark", "list"])
        }
    }

    fn jj(dir: &Path, args: &[&str]) {
        let status = StdCommand::new("jj")
            .args(args)
            .current_dir(dir)
            .status()
            .unwrap_or_else(|e| panic!("jj {args:?} 実行失敗: {e}"));
        assert!(status.success(), "jj {args:?} が失敗");
    }

    fn commit_of(dir: &Path, revset: &str) -> String {
        RealJj { dir: dir.to_path_buf() }
            .log(revset, "commit_id")
            .unwrap_or_else(|e| panic!("{revset} の照会に失敗: {e}"))
    }

    /// master を trunk にした repo。`trunk()` は remote が無いと root に解決されるので alias を置く。
    fn init(repo: &Path) -> RealJj {
        std::fs::create_dir_all(repo).unwrap();
        jj(repo, &["git", "init", "--colocate"]);
        jj(repo, &["config", "set", "--repo", "revset-aliases.\"trunk()\"", "master"]);
        std::fs::write(repo.join("base.txt"), "base\n").unwrap();
        jj(repo, &["describe", "-m", "chore: base"]);
        jj(repo, &["bookmark", "create", "master", "-r", "@"]);
        RealJj { dir: repo.to_path_buf() }
    }

    fn commit(repo: &Path, parent: &str, message: &str, file: &str, bookmark: Option<&str>) {
        jj(repo, &["new", "-m", message, parent]);
        std::fs::write(repo.join(file), message).unwrap();
        if let Some(name) = bookmark {
            jj(repo, &["bookmark", "create", name, "-r", "@"]);
        }
    }

    /// 修正コミットを PR の bookmark の子に積み、無関係な bookmark もある構成 (PR #681)。
    #[test]
    #[ignore = "integration: requires jj in PATH; run via `cargo test -- --ignored --test-threads=1`"]
    fn the_pr_bookmark_advances_to_a_fix_commit_on_top_of_it() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("r");
        let real = init(&repo);
        commit(&repo, "master", "feat: other", "x.txt", Some("feat/other"));
        commit(&repo, "master", "feat: pr", "a.txt", Some("feat/pr"));
        commit(&repo, "@", "fix: review", "a2.txt", None);
        let target = commit_of(&repo, "@");

        let plan = plan_bookmark_advance(&target, &real).unwrap();
        assert_eq!(plan.bookmarks, vec!["feat/pr".to_string()], "{plan:?}");
        assert!(!plan.via_fallback);
    }

    /// pr1 ← pr2 のスタックで、pr1 の上に修正コミットを積んだ構成。祖先で最も近いのは pr1 だが、
    /// その子孫に pr2 があるので動かさない (置き去りの pr2 と区別できない)。
    #[test]
    #[ignore = "integration: requires jj in PATH; run via `cargo test -- --ignored --test-threads=1`"]
    fn a_lower_stack_bookmark_with_an_upper_one_above_it_stays() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("r");
        let real = init(&repo);
        commit(&repo, "master", "feat: pr1", "a.txt", Some("feat/pr1"));
        commit(&repo, "@", "feat: pr2", "b.txt", Some("feat/pr2"));
        commit(&repo, "feat/pr1", "fix: pr1", "a2.txt", None);
        let target = commit_of(&repo, "@");

        let plan = plan_bookmark_advance(&target, &real).unwrap();
        assert!(plan.bookmarks.is_empty(), "{plan:?}");
        assert!(plan.notes.join("\n").contains("feat/pr2"), "{plan:?}");
    }

    /// PR #682 の CodeRabbit 指摘: feat/a と feat/b を bookmark の無いマージコミットでまとめた
    /// 構成。heads は両方を返すが、別々の PR なので動かさない。
    #[test]
    #[ignore = "integration: requires jj in PATH; run via `cargo test -- --ignored --test-threads=1`"]
    fn two_bookmarks_merged_without_a_bookmark_stay() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("r");
        let real = init(&repo);
        commit(&repo, "master", "feat: a", "a.txt", Some("feat/a"));
        commit(&repo, "master", "feat: b", "b.txt", Some("feat/b"));
        jj(&repo, &["new", "-m", "merge: a and b", "feat/a", "feat/b"]);
        let target = commit_of(&repo, "@");

        let plan = plan_bookmark_advance(&target, &real).unwrap();
        assert!(plan.bookmarks.is_empty(), "{plan:?}");
        let note = plan.notes.join("\n");
        assert!(note.contains("別々のコミット") && note.contains("feat/a") && note.contains("feat/b"), "{plan:?}");
    }

    /// 順位 535: trunk の祖先を指すハンドオフマーカーを trunk 上の照会が拾い、trunk より先の
    /// bookmark は拾わない。fallback はマーカーを外し、作業 bookmark だけを前進させる。
    #[test]
    #[ignore = "integration: requires jj in PATH; run via `cargo test -- --ignored --test-threads=1`"]
    fn the_on_trunk_query_finds_the_marker_but_not_branch_work() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("r");
        let real = init(&repo);
        jj(&repo, &["bookmark", "create", "claude/nightly-12", "-r", "master"]);
        commit(&repo, "master", "feat: work", "f.txt", Some("feat/x"));

        let on_trunk = real.log(ON_TRUNK_BOOKMARKS_REVSET, BOOKMARK_PER_LINE_TEMPLATE).unwrap();
        assert!(on_trunk.lines().any(|l| l == "claude/nightly-12"), "{on_trunk}");
        assert!(!on_trunk.lines().any(|l| l == "feat/x"), "{on_trunk}");
    }
}
