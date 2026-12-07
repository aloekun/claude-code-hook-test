//! bookmark の自動前進で、どの bookmark を target へ動かすかの判定 (順位 621)。
//!
//! cli-push-runner と cli-pr-monitor の両方がこの判定を通る。以前は両 crate に複製があり、
//! スタック安全策 (順位 597) が push-runner 側にしか無かった。片方だけ直すと、同じ不具合が
//! 別の顔で残る (順位 376 / #620)。
//!
//! jj の呼び出しは [`JjQuery`] で注入する。timeout 付きの subprocess は crate ごとに持つ
//! (ADR-044)。ログも出さず、[`AdvancePlan::notes`] で返す。prefix は呼び出し側が付ける。
//!
//! # 判定の順序
//!
//! 1. target を指す bookmark (trunk 系を名前で除く) があれば、それを前進させる
//! 2. 無ければ、target から祖先方向で最も近い bookmark
//!    (`heads((trunk()..target) & bookmarks())`) を前進させる。修正コミットを PR の
//!    bookmark の子に積む運用 (pr-monitor の `jj new -m`、手で積む push) はここで解決する。
//!    **ただし、その bookmark の子孫に別の bookmark があれば動かさない**。スタック
//!    (pr1 ← pr2) で pr2 の bookmark が古いコミットに置き去りになると、祖先には pr1 しか
//!    残らず、pr1 を pr2 の tip へ動かしてしまう (#620 の CodeRabbit 指摘と同じ形)。
//!    **候補が別々のコミットにあっても動かさない** (bookmark の無いマージコミットの下の
//!    feat/a と feat/b、#682 の CodeRabbit 指摘)
//! 3. 1 と 2 で見つからなければ、`jj bookmark list` から探す fallback
//!    ([`fallback`] の doc、順位 53 / 535 / 597)
//!
//! 祖先の範囲全体 (`(trunk()..target) & bookmarks()`) は使わない。スタックではレビュー済みの
//! pr1 まで pr2 の tip へ動かす (順位 376、2026-08-06 実観測)。

use crate::bookmarks::is_trunk_bookmark;

/// jj の呼び出し。crate ごとの timeout 付き wrapper を渡す。
pub trait JjQuery {
    /// `jj log -r <revset> --no-graph -T <template>` の stdout。
    fn log(&self, revset: &str, template: &str) -> Result<String, String>;
    /// `jj bookmark list` の stdout。
    fn bookmark_list(&self) -> Result<String, String>;
}

/// 前進の判定結果。`bookmarks` が空なら何も動かさない。
#[derive(Debug, Default, PartialEq, Eq)]
pub struct AdvancePlan {
    /// target へ動かす bookmark。
    pub bookmarks: Vec<String>,
    /// fallback (`jj bookmark list`) で決めたか。ログの文言を分けるのに使う。
    pub via_fallback: bool,
    /// 判定の経緯。呼び出し側が自分の prefix を付けてログに出す。
    pub notes: Vec<String>,
}

/// 1 bookmark 1 行の template。ref 名は改行を含めないので、カンマを含む名前も割らずに読める
/// (#620 の CodeRabbit 指摘)。
pub(crate) const BOOKMARK_PER_LINE_TEMPLATE: &str =
    "local_bookmarks.map(|b| b.name() ++ \"\\n\").join(\"\")";

/// target へ動かす bookmark を決める。`Err` は fallback の候補を数えられなかったとき
/// (`jj bookmark list` か trunk 上の bookmark の照会に失敗)。呼び出し側は前進させない。
pub fn plan_bookmark_advance(target: &str, jj: &impl JjQuery) -> Result<AdvancePlan, String> {
    let mut notes = Vec::new();
    match main_path(target, jj, &mut notes) {
        MainPath::Advance(bookmarks) => Ok(AdvancePlan { bookmarks, via_fallback: false, notes }),
        MainPath::Stop => Ok(AdvancePlan { bookmarks: Vec::new(), via_fallback: false, notes }),
        MainPath::NotFound => {
            let bookmarks = fallback::plan(target, jj, &mut notes)?;
            Ok(AdvancePlan { bookmarks, via_fallback: true, notes })
        }
    }
}

enum MainPath {
    Advance(Vec<String>),
    Stop,
    NotFound,
}

/// 判定の 1 と 2。照会に失敗したら fallback に任せる (fallback が自分で安全策を持つ)。
fn main_path(target: &str, jj: &impl JjQuery, notes: &mut Vec<String>) -> MainPath {
    let on_target = match query_names(jj, target) {
        Ok(names) => names,
        Err(e) => {
            notes.push(format!("target の bookmark の照会に失敗したため fallback 判定に進みます: {e}"));
            return MainPath::NotFound;
        }
    };
    if !on_target.is_empty() {
        return MainPath::Advance(on_target);
    }
    let nearest = match query_names(jj, &nearest_ancestor_revset(target)) {
        Ok(names) => names,
        Err(e) => {
            notes.push(format!("祖先の bookmark の照会に失敗したため fallback 判定に進みます: {e}"));
            return MainPath::NotFound;
        }
    };
    if nearest.is_empty() {
        notes.push("target とその祖先に前進対象の bookmark が無いため fallback 判定に進みます".to_string());
        return MainPath::NotFound;
    }
    if on_one_commit(&nearest, target, jj, notes) && nothing_stacked_above(&nearest, target, jj, notes) {
        notes.push(format!(
            "target を指す bookmark が無いため、祖先で最も近い bookmark ({}) を前進させます",
            nearest.join(", ")
        ));
        MainPath::Advance(nearest)
    } else {
        MainPath::Stop
    }
}

/// target から祖先方向で最も近い、bookmark のあるコミット (target 自身を含む)。
fn nearest_ancestor_revset(target: &str) -> String {
    format!("heads((trunk()..{target}) & bookmarks())")
}

/// 祖先の候補が 1 つのコミットに並んでいるかを確かめる。bookmark の無いマージコミットの下に
/// 別々の PR の bookmark があると、heads は両方を返す。両方を動かすと各 PR に他方の変更が
/// 混ざる (#682 の CodeRabbit 指摘)。別々か、確かめられなければ、案内を `notes` に足して
/// `false` を返す (= 前進させない)。
fn on_one_commit(names: &[String], target: &str, jj: &impl JjQuery, notes: &mut Vec<String>) -> bool {
    let [first, rest @ ..] = names else { return true };
    if rest.is_empty() {
        return true;
    }
    let reason = match query_names(jj, &exact_bookmark_revset(first)) {
        Ok(same) if names.iter().all(|n| same.contains(n)) => return true,
        Ok(_) => "別々のコミットにある".to_string(),
        Err(e) => format!("同じコミットにあるかを確かめられない ({e})"),
    };
    notes.push(format!(
        "{target} の祖先で前進させる候補 ({}) が{reason}ため bookmark 自動更新をスキップします \
         (別々の PR の bookmark なら、両方を動かすと互いの変更が混ざる)。\
         push する bookmark を `jj bookmark set <名前> -r {target}` で移してから再実行してください",
        names.join(", ")
    ));
    false
}

/// `names` の子孫 (自身は除く) に別の bookmark が無いかを確かめる。あるか、数えられなければ、
/// 案内を `notes` に足して `false` を返す (= 前進させない)。
fn nothing_stacked_above(
    names: &[String],
    target: &str,
    jj: &impl JjQuery,
    notes: &mut Vec<String>,
) -> bool {
    let mut stacked: Vec<String> = Vec::new();
    for name in names {
        let revset = format!("{}+:: & bookmarks()", exact_bookmark_revset(name));
        match query_names(jj, &revset) {
            Ok(found) => {
                for b in found {
                    if !names.contains(&b) && !stacked.contains(&b) {
                        stacked.push(b);
                    }
                }
            }
            Err(e) => {
                notes.push(format!(
                    "'{name}' の子孫にある bookmark を数えられないため bookmark 自動更新をスキップします ({e})。\
                     push する bookmark を `jj bookmark set <名前> -r {target}` で移してから再実行してください"
                ));
                return false;
            }
        }
    }
    if stacked.is_empty() {
        return true;
    }
    notes.push(stacked_above_message(&names.join(", "), &stacked, target));
    false
}

/// 祖先の候補の子孫に別の bookmark があって、前進を止めたときの案内。
fn stacked_above_message(only: &str, stacked: &[String], target: &str) -> String {
    format!(
        "{target} の祖先で前進させる候補は '{only}' だが、その子孫に {} があるため bookmark 自動更新をスキップします \
         (置き去りになった上の PR の bookmark なら、'{only}' を動かすと別 PR の変更が混ざる)。\
         push する bookmark を `jj bookmark set <名前> -r {target}` で移してから再実行してください",
        stacked.join(", ")
    )
}

/// bookmark 名を revset の記号として解釈させず、文字列リテラルで完全一致させる。
fn exact_bookmark_revset(name: &str) -> String {
    let escaped = name.replace('\\', "\\\\").replace('"', "\\\"");
    format!("bookmarks(exact:\"{escaped}\")")
}

/// revset の非 trunk bookmark を重複なしで返す。
fn query_names(jj: &impl JjQuery, revset: &str) -> Result<Vec<String>, String> {
    jj.log(revset, BOOKMARK_PER_LINE_TEMPLATE).map(|out| parse_bookmark_lines(&out))
}

/// 1 行 1 bookmark の出力から、非 trunk の bookmark を重複なしで取り出す。
fn parse_bookmark_lines(raw: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for name in raw.lines().map(str::trim) {
        if !name.is_empty() && !is_trunk_bookmark(name) && !names.iter().any(|n| n == name) {
            names.push(name.to_string());
        }
    }
    names
}

#[path = "bookmark_advance/fallback.rs"]
mod fallback;

#[cfg(test)]
#[path = "bookmark_advance/tests.rs"]
mod tests;
