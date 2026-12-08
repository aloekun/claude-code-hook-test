//! 判定の 3: target とその祖先に bookmark が見つからないときに、`jj bookmark list` から探す。
//!
//! takt fix が `@` を amend すると旧 commit が obsolete になり、revset では bookmark が見つからない
//! (PR #53)。`jj bookmark list` は obsolete commit 上の bookmark も返すので、こちらで再探索する。
//!
//! 前進させるのは、非 trunk bookmark が 1 つだけの場合と、複数あっても **target の祖先
//! (`trunk()..target`) にあるものが 1 つだけ**の場合 (順位 597)。祖先に無い bookmark は並行して
//! 進めている別の PR のものなので動かさない。祖先に 2 つ以上ある (スタック) か 1 つも無いときは、
//! 無関係な bookmark を動かすリスクがあるので止め、どれを選べばよいかを案内する。
//!
//! 祖先にあるのが 1 つでも、その子孫に別の bookmark があれば動かさない (#620。判定の 2 と同じ
//! [`super::nothing_stacked_above`])。
//!
//! **trunk の祖先を指す bookmark は、最初から候補に入れない** (順位 535、[`off_trunk`])。

use super::{nothing_stacked_above, query_names, JjQuery, BOOKMARK_PER_LINE_TEMPLATE};
use crate::bookmarks::{is_trunk_bookmark, partition_off_trunk, ON_TRUNK_BOOKMARKS_REVSET};

/// fallback で前進させる bookmark を返す。`Err` は候補を数えられなかったとき。
pub(super) fn plan(target: &str, jj: &impl JjQuery, notes: &mut Vec<String>) -> Result<Vec<String>, String> {
    let listed = parse_jj_bookmark_list(&jj.bookmark_list()?);
    let bookmarks = off_trunk(listed, jj, notes)?;
    match bookmarks.len() {
        0 => {
            notes.push("ローカル bookmark が見つかりません (新規ブランチ等)".to_string());
            Ok(Vec::new())
        }
        1 => {
            notes.push(format!("fallback: bookmark '{}' を {target} に前進させます", bookmarks[0]));
            Ok(bookmarks)
        }
        _ => Ok(plan_among_many(&bookmarks, target, jj, notes)),
    }
}

/// 非 trunk bookmark が複数あるとき。target の祖先にあるものが 1 つだけで、その子孫に別の
/// bookmark が無ければ、それだけを前進させる。
fn plan_among_many(
    bookmarks: &[String],
    target: &str,
    jj: &impl JjQuery,
    notes: &mut Vec<String>,
) -> Vec<String> {
    let ancestors = match query_names(jj, &format!("trunk()..{target}")) {
        Ok(names) => names,
        Err(e) => {
            notes.push(format!("祖先の bookmark の照会に失敗した: {e}"));
            Vec::new()
        }
    };
    let candidates: Vec<String> = ancestors.into_iter().filter(|a| bookmarks.contains(a)).collect();
    if let [only] = candidates.as_slice() {
        if !nothing_stacked_above(std::slice::from_ref(only), target, jj, notes) {
            return Vec::new();
        }
        notes.push(format!(
            "fallback: bookmark が {} 件あるうち、{target} の祖先にあるのは '{only}' だけなので前進させます",
            bookmarks.len()
        ));
        return vec![only.clone()];
    }
    notes.push(ambiguous_fallback_message(bookmarks, &candidates, target));
    Vec::new()
}

/// trunk の祖先を指す bookmark を前進候補から外す (順位 535、判定は [`partition_off_trunk`])。
/// 夜間ループのハンドオフマーカーは base commit を指すので、外さないと「非 trunk bookmark が
/// 1 つだけ」の経路で動く (#506 で観測)。照会に失敗したら `Err` を返し、前進させない
/// (外すべきものを数えられないため)。
fn off_trunk(listed: Vec<String>, jj: &impl JjQuery, notes: &mut Vec<String>) -> Result<Vec<String>, String> {
    if listed.is_empty() {
        return Ok(listed);
    }
    let on_trunk = jj
        .log(ON_TRUNK_BOOKMARKS_REVSET, BOOKMARK_PER_LINE_TEMPLATE)
        .map_err(|e| format!("trunk 上の bookmark の照会に失敗 (revset={ON_TRUNK_BOOKMARKS_REVSET}): {e}"))?;
    let on_trunk: Vec<String> = on_trunk.lines().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect();
    let (kept, dropped) = partition_off_trunk(listed, &on_trunk);
    if !dropped.is_empty() {
        notes.push(format!("trunk 上を指す bookmark は前進させません: {}", dropped.join(", ")));
    }
    Ok(kept)
}

/// fallback 更新を止めたときの案内。祖先の候補が 2 つ以上ならそれを、無ければ全 bookmark を
/// 選択肢として出し、手で移すコマンドを示す。
pub(super) fn ambiguous_fallback_message(bookmarks: &[String], candidates: &[String], target: &str) -> String {
    let (reason, choices) = if candidates.is_empty() {
        ("祖先に bookmark が無い".to_string(), bookmarks)
    } else {
        (format!("祖先に {} 件ある (スタック)", candidates.len()), candidates)
    };
    format!(
        "bookmark が {} 件あり、{target} の{reason}ため fallback 更新をスキップします。候補: {}。\
         push する bookmark を `jj bookmark set <名前> -r {target}` で移してから再実行してください",
        bookmarks.len(),
        choices.join(", "),
    )
}

/// `jj bookmark list` の出力から、非 trunk のローカル bookmark 名を重複なしで返す。
/// 出力形式: "name: commit_id description\n  @origin: commit_id\n"。インデントで始まる行は
/// リモート追跡情報なのでスキップする。
pub(super) fn parse_jj_bookmark_list(output: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for line in output.lines().filter(|l| !l.starts_with(' ') && !l.starts_with('\t')) {
        let name = line.split(':').next().unwrap_or("").trim();
        if !name.is_empty() && !is_trunk_bookmark(name) && !names.iter().any(|n| n == name) {
            names.push(name.to_string());
        }
    }
    names
}

