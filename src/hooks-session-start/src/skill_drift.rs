//! ADR-094: deploy 済みのスキルと skills リポジトリの SKILL.md のずれを知らせる。
//!
//! skills リポジトリ (`$CLAUDE_SKILLS_REPO`) 直下で SKILL.md を持つディレクトリ (自作スキル) を、
//! `~/.claude/skills/<名前>/SKILL.md` と比べる。外部スキルは `external/` の下にあるので直下の
//! 走査に入らない。`~/.claude/skills/` にしか無いスキルは比べる相手が無いので見ない。
//!
//! 比べるのは SKILL.md だけ (skills リポジトリの ADR-0002: deploy するのは SKILL.md のみ)。
//! 改行コードはそろえてから比べる。どちらが新しいかは判定せず、向きは `/skill-sync-check` に任せる。
//!
//! fail-open: `$CLAUDE_SKILLS_REPO` が未設定・空・存在しない、ホームが分からない、deploy 先が
//! 無いときは何も出さない。助言の出力であってゲートではない (ADR-043 の fail-closed はゲート限定)。

use lib_hook_output::SingleLineMessage;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::hooks_config::SkillDriftReminderConfig;

const SKILL_FILE: &str = "SKILL.md";

/// additionalContext に付す明示指示 (ADR-059 defense-in-depth)。
const SKILL_DRIFT_TELL_USER_INSTRUCTION: &str =
    "セッション最初の応答で、ずれているスキルの名前をユーザーに伝え、`/skill-sync-check` の実行を提案すること (ADR-094)。";

#[derive(Debug, PartialEq, Eq)]
enum DriftKind {
    /// 両方にあるが内容が違う
    Differs,
    /// skills リポジトリにあって deploy 先に無い
    NotDeployed,
}

#[derive(Debug, PartialEq, Eq)]
struct Drift {
    name: String,
    kind: DriftKind,
}

/// skill drift nudge の出力 (ADR-059 の 2 層可視化チャネル)。
pub(crate) struct SkillDriftNudge {
    pub(crate) additional_context: String,
    pub(crate) system_message: Option<SingleLineMessage>,
}

/// 1 スキルの SKILL.md を比べる。改行コードの違いだけならずれとしない。
fn classify(repo_skill_md: &str, deployed_skill_md: Option<&str>) -> Option<DriftKind> {
    let Some(deployed) = deployed_skill_md else {
        return Some(DriftKind::NotDeployed);
    };
    (normalize_newlines(repo_skill_md) != normalize_newlines(deployed)).then_some(DriftKind::Differs)
}

fn normalize_newlines(content: &str) -> String {
    content.replace("\r\n", "\n")
}

/// 比べる対象の名前か (`skill-sync-check` と同じ除外: 隠しディレクトリと `_backup`)。
fn is_compared_name(name: &str) -> bool {
    !name.starts_with('.') && !name.ends_with("_backup")
}

/// deploy 先の SKILL.md を読む。無ければ `Ok(None)`、無い以外の理由で読めなければ `Err`
/// (読めないものを「deploy されていない」と取り違えない)。
fn read_deployed(path: &Path) -> Result<Option<String>, ()> {
    match std::fs::read_to_string(path) {
        Ok(content) => Ok(Some(content)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(()),
    }
}

/// skills リポジトリ直下の自作スキルを deploy 先と比べ、ずれを名前順で返す。
fn find_drifts(skills_repo: &Path, deploy_dir: &Path) -> Vec<Drift> {
    let Ok(entries) = std::fs::read_dir(skills_repo) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| is_compared_name(name))
        .collect();
    names.sort();

    names
        .into_iter()
        .filter_map(|name| {
            let repo_content = std::fs::read_to_string(skills_repo.join(&name).join(SKILL_FILE)).ok()?;
            let deployed = read_deployed(&deploy_dir.join(&name).join(SKILL_FILE)).ok()?;
            let kind = classify(&repo_content, deployed.as_deref())?;
            Some(Drift { name, kind })
        })
        .collect()
}

/// skills リポジトリと deploy 先のパスを決める。どちらかが確かめられなければ `None`。
///
/// ホームは `USERPROFILE` を先に見る (Windows で `HOME` が Git Bash 形式の `/c/...` になることがある)。
fn resolve_dirs(skills_repo_env: Option<OsString>, home: Option<OsString>) -> Option<(PathBuf, PathBuf)> {
    let skills_repo = PathBuf::from(skills_repo_env.filter(|v| !v.to_string_lossy().trim().is_empty())?);
    let deploy_dir = PathBuf::from(home.filter(|v| !v.is_empty())?).join(".claude").join("skills");
    (skills_repo.is_dir() && deploy_dir.is_dir()).then_some((skills_repo, deploy_dir))
}

fn join_names(drifts: &[Drift], kind: &DriftKind) -> Option<String> {
    let names: Vec<&str> = drifts
        .iter()
        .filter(|d| &d.kind == kind)
        .map(|d| d.name.as_str())
        .collect();
    (!names.is_empty()).then(|| names.join(", "))
}

fn build_nudge(drifts: &[Drift], system_message_enabled: bool) -> Option<SkillDriftNudge> {
    if drifts.is_empty() {
        return None;
    }
    let mut lines = vec![
        "[SKILL_DRIFT]".to_string(),
        "deploy 済みのスキル (`~/.claude/skills/`) の SKILL.md が、skills リポジトリ (`$CLAUDE_SKILLS_REPO`) とずれています (ADR-094)。".to_string(),
    ];
    if let Some(names) = join_names(drifts, &DriftKind::Differs) {
        lines.push(format!("- 内容が違う: {}", names));
    }
    if let Some(names) = join_names(drifts, &DriftKind::NotDeployed) {
        lines.push(format!("- deploy されていない: {}", names));
    }
    lines.push(
        "古い SKILL.md のまま動くと、スキルの手順が黙って飛ばされる (weekly-review の CI 時間 SLI の計測で実例あり、ADR-092)。\
         `/skill-sync-check` で差分と同期の向きを確かめ、コピーはユーザーの承認を得てから行うこと。"
            .to_string(),
    );
    lines.push(String::new());
    lines.push(SKILL_DRIFT_TELL_USER_INSTRUCTION.to_string());

    let system_message = system_message_enabled.then(|| {
        let names: Vec<&str> = drifts.iter().map(|d| d.name.as_str()).collect();
        SingleLineMessage::new(format!(
            "スキルのずれ: {}。/skill-sync-check で確認してください (ADR-094)",
            names.join(", ")
        ))
    });
    Some(SkillDriftNudge {
        additional_context: lines.join("\n"),
        system_message,
    })
}

/// ADR-094: skill drift nudge を組み立てる。無効、確かめられない、ずれが無いときは `None`。
pub(crate) fn compute_skill_drift_nudge(config: &SkillDriftReminderConfig) -> Option<SkillDriftNudge> {
    if !config.enabled.unwrap_or(false) {
        return None;
    }
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
    let (skills_repo, deploy_dir) = resolve_dirs(std::env::var_os("CLAUDE_SKILLS_REPO"), home)?;
    let drifts = find_drifts(&skills_repo, &deploy_dir);
    build_nudge(&drifts, config.system_message_enabled.unwrap_or(false))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_skill(root: &Path, name: &str, content: &str) {
        let dir = root.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(SKILL_FILE), content).unwrap();
    }

    fn drift(name: &str, kind: DriftKind) -> Drift {
        Drift {
            name: name.to_string(),
            kind,
        }
    }

    #[test]
    fn classify_same_content_is_not_drift() {
        assert_eq!(classify("a\nb\n", Some("a\nb\n")), None);
    }

    #[test]
    fn classify_ignores_crlf_vs_lf() {
        assert_eq!(classify("a\r\nb\r\n", Some("a\nb\n")), None);
    }

    #[test]
    fn classify_different_content_is_differs() {
        assert_eq!(classify("a\nb\n", Some("a\n")), Some(DriftKind::Differs));
    }

    #[test]
    fn classify_missing_deploy_is_not_deployed() {
        assert_eq!(classify("a\n", None), Some(DriftKind::NotDeployed));
    }

    #[test]
    fn is_compared_name_excludes_hidden_and_backup() {
        assert!(is_compared_name("weekly-review"));
        assert!(!is_compared_name(".git"));
        assert!(!is_compared_name("weekly-review_backup"));
    }

    #[test]
    fn find_drifts_reports_differs_and_not_deployed_in_name_order() {
        let repo = tempfile::tempdir().unwrap();
        let deploy = tempfile::tempdir().unwrap();
        write_skill(repo.path(), "zeta", "new\n");
        write_skill(deploy.path(), "zeta", "old\n");
        write_skill(repo.path(), "alpha", "only in repo\n");
        write_skill(repo.path(), "same", "x\r\n");
        write_skill(deploy.path(), "same", "x\n");

        assert_eq!(
            find_drifts(repo.path(), deploy.path()),
            vec![drift("alpha", DriftKind::NotDeployed), drift("zeta", DriftKind::Differs)]
        );
    }

    #[test]
    fn find_drifts_ignores_external_backup_and_deploy_only_skills() {
        let repo = tempfile::tempdir().unwrap();
        let deploy = tempfile::tempdir().unwrap();
        let external_skills_dir = repo.path().join("external");
        write_skill(&external_skills_dir, "rust-patterns", "upstream\n");
        write_skill(repo.path(), "old_backup", "backup\n");
        write_skill(deploy.path(), "grill-me", "deploy only\n");
        let dir_without_skill_md = repo.path().join("docs");
        std::fs::create_dir_all(dir_without_skill_md).unwrap();

        assert_eq!(find_drifts(repo.path(), deploy.path()), Vec::new());
    }

    #[test]
    fn find_drifts_skips_deployed_skill_md_that_exists_but_cannot_be_read() {
        let repo = tempfile::tempdir().unwrap();
        let deploy = tempfile::tempdir().unwrap();
        write_skill(repo.path(), "locked", "x\n");
        let unreadable_skill_md = deploy.path().join("locked").join(SKILL_FILE);
        std::fs::create_dir_all(unreadable_skill_md).unwrap();

        assert_eq!(find_drifts(repo.path(), deploy.path()), Vec::new());
    }

    #[test]
    fn resolve_dirs_requires_env_home_and_both_dirs() {
        let repo = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let repo_env = || Some(repo.path().as_os_str().to_os_string());
        let home_env = || Some(home.path().as_os_str().to_os_string());

        assert_eq!(resolve_dirs(None, home_env()), None);
        assert_eq!(resolve_dirs(Some(OsString::from("  ")), home_env()), None);
        assert_eq!(resolve_dirs(repo_env(), None), None);
        let missing_deploy_dir_yields_nothing = resolve_dirs(repo_env(), home_env());
        assert_eq!(missing_deploy_dir_yields_nothing, None);

        let deploy = home.path().join(".claude").join("skills");
        std::fs::create_dir_all(&deploy).unwrap();
        assert_eq!(
            resolve_dirs(repo_env(), home_env()),
            Some((repo.path().to_path_buf(), deploy))
        );
        assert_eq!(resolve_dirs(Some(OsString::from("Z:/no/such/repo")), home_env()), None);
    }

    #[test]
    fn build_nudge_is_none_without_drift() {
        assert!(build_nudge(&[], true).is_none());
    }

    #[test]
    fn build_nudge_lists_names_by_kind_and_tells_user() {
        let drifts = vec![
            drift("alpha", DriftKind::NotDeployed),
            drift("weekly-review", DriftKind::Differs),
        ];
        let nudge = build_nudge(&drifts, true).unwrap();
        assert!(nudge.additional_context.starts_with("[SKILL_DRIFT]\n"));
        assert!(nudge.additional_context.contains("- 内容が違う: weekly-review\n"));
        assert!(nudge.additional_context.contains("- deploy されていない: alpha\n"));
        assert!(nudge.additional_context.ends_with(SKILL_DRIFT_TELL_USER_INSTRUCTION));
        assert_eq!(
            nudge.system_message.unwrap().as_str(),
            "スキルのずれ: alpha, weekly-review。/skill-sync-check で確認してください (ADR-094)"
        );
    }

    #[test]
    fn build_nudge_omits_system_message_when_disabled() {
        let nudge = build_nudge(&[drift("a", DriftKind::Differs)], false).unwrap();
        assert!(nudge.system_message.is_none());
        assert!(!nudge.additional_context.contains("deploy されていない"));
    }

    #[test]
    fn compute_skill_drift_nudge_is_none_when_disabled() {
        let config = SkillDriftReminderConfig {
            enabled: None,
            system_message_enabled: Some(true),
        };
        assert!(compute_skill_drift_nudge(&config).is_none());
    }
}
