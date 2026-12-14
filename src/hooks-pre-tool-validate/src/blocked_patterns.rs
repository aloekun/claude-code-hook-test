//! `BlockedPattern` 型定義と pattern build / validate ロジック。

use crate::config::Config;
use crate::deletion_guard::Dialect;
use crate::inert_text::{strip_inert_text, uses_inert_text};
use crate::presets::{
    default_preset_names, normalize_source_tag, preset_applies_on_this_os, resolve_preset_or_custom,
};
use regex::Regex;

pub(crate) struct BlockedPattern {
    pub(crate) pattern: Regex,
    /// 順位 144 (PR #171 T3-#8 採用): pattern match 後にこの regex が hit する場合は allow。
    /// Rust 標準 regex crate は negative lookahead 非対応のため 2 段判定で「pattern match
    /// AND exception 不一致」の semantic を実現する。`None` の場合は従来通り pattern match で block。
    pub(crate) exception: Option<Regex>,
    pub(crate) message: &'static str,
}

/// `BlockedPattern` に発火元の preset 名を付与したもの。発火テレメトリ (WP-12) が
/// 「どの preset が block したか」を id として記録するため、build 層で source をタグ付けする。
/// preset コンストラクタ (14+ 箇所の struct literal) を無変更に保つための薄い newtype。
///
/// `source` が `&'static str` なのは意図的である。config 由来の `String` を代入できない
/// ので、生 regex が telemetry id に載る経路が型で塞がる ([`crate::presets::normalize_source_tag`])。
pub(crate) struct SourcedPattern {
    pub(crate) source: &'static str,
    pub(crate) inner: BlockedPattern,
}

/// `BlockedPattern` 群を発火元 preset 名で `SourcedPattern` に包む。
///
/// 受けた名前は [`normalize_source_tag`] を必ず通す — allowlist に無い名前は
/// `custom-block` になり、呼び手の文字列がそのまま残ることはない。
pub(crate) fn tag_source(source: &str, patterns: Vec<BlockedPattern>) -> Vec<SourcedPattern> {
    let source = normalize_source_tag(source);
    patterns
        .into_iter()
        .map(|inner| SourcedPattern { source, inner })
        .collect()
}

pub(crate) fn build_blocked_patterns(config: &Config) -> Vec<SourcedPattern> {
    let preset_names: Vec<String> = config
        .pre_tool_validate
        .as_ref()
        .and_then(|c| c.blocked_patterns.as_ref())
        .cloned()
        .unwrap_or_else(default_preset_names);
    preset_names
        .iter()
        .filter(|name| preset_applies_on_this_os(name))
        .flat_map(|name| {
            let (source, patterns) = resolve_preset_or_custom(name.as_str());
            tag_source(&source, patterns)
        })
        .collect()
}

/// command にマッチする最初の `SourcedPattern` を返す (exception 不一致のもの)。
///
/// 文字列をそのまま照合する。シェルのコマンドには [`validate_shell_command`] を使う。
pub(crate) fn validate_command<'a>(
    command: &str,
    patterns: &'a [SourcedPattern],
) -> Option<&'a SourcedPattern> {
    patterns.iter().find(|sourced| blocks(&sourced.inner, command))
}

/// シェルのコマンドを照合する。jj 系の preset ([`uses_inert_text`]) だけは、実行されない
/// `-m` の値と heredoc の本文を外した文字列で照合する (順位 620、[`strip_inert_text`])。
/// 他の preset は元の文字列のまま照合する。
pub(crate) fn validate_shell_command<'a>(
    command: &str,
    dialect: Dialect,
    patterns: &'a [SourcedPattern],
) -> Option<&'a SourcedPattern> {
    let stripped = std::cell::OnceCell::new();
    patterns.iter().find(|sourced| {
        let text = if uses_inert_text(sourced.source) {
            stripped.get_or_init(|| strip_inert_text(command, dialect)).as_str()
        } else {
            command
        };
        blocks(&sourced.inner, text)
    })
}

/// `pattern` が `text` に当たり、exception には当たらないか。
fn blocks(pattern: &BlockedPattern, text: &str) -> bool {
    pattern.pattern.is_match(text) && !pattern.exception.as_ref().is_some_and(|exc| exc.is_match(text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, PreToolValidateConfig};

    fn patterns_with_presets(presets: &[&str]) -> Vec<SourcedPattern> {
        let config = Config {
            pre_tool_validate: Some(PreToolValidateConfig {
                blocked_patterns: Some(presets.iter().map(|s| s.to_string()).collect()),
                extra_protected_files: None,
                todo_staleness: None,
                allowed_commands: None,
                pushed_commit_guard: None,
            }),
        };
        build_blocked_patterns(&config)
    }

    fn is_blocked(command: &str) -> bool {
        validate_command(command, &build_blocked_patterns(&Config::default())).is_some()
    }

    fn is_blocked_with(command: &str, presets: &[&str]) -> bool {
        validate_command(command, &patterns_with_presets(presets)).is_some()
    }

    fn shell_blocked_with(command: &str, presets: &[&str]) -> bool {
        validate_shell_command(command, Dialect::Bash, &patterns_with_presets(presets)).is_some()
    }

    const JJ_ALL: &[&str] = &["jj-immutable", "jj-main-guard", "jj-push-guard", "jj-message-required"];

    /// コミットメッセージや heredoc の本文に語を書いただけでは、jj 系の preset は止めない (順位 620)。
    #[test]
    fn jj_presets_ignore_words_in_message_values_and_quoted_heredoc_bodies() {
        for cmd in [
            "jj describe -m 'avoid --ignore-immutable'",
            "jj describe -m \"jj git push is blocked\"",
            "pnpm threads fixed 3 --stdin <<'EOF'\njj new で直した\njj git push は使わない\nEOF\n",
            "jj describe --stdin <<'EOF'\n--ignore-immutable を足さない\nEOF\n",
        ] {
            assert!(!shell_blocked_with(cmd, JJ_ALL), "止まった: {cmd:?}");
        }
    }

    /// 引数として渡した bypass と、既存の bypass の形はこれまでどおり止まる。
    #[test]
    fn jj_presets_still_block_real_arguments_next_to_stripped_text() {
        for cmd in [
            "jj describe -m 'x' --ignore-immutable",
            "jj rebase\n--ignore-immutable -r abc -d main",
            "jj rebase \"--ignore-immutable\" -r x",
            "jj describe -m 'x' && jj git push",
            "cat <<'EOF'\nbody\nEOF\njj new",
            "jj new \"main\" -m 'x'",
            "bash <<'EOF'\njj git push\nEOF\n",
        ] {
            assert!(shell_blocked_with(cmd, JJ_ALL), "止まらなかった: {cmd:?}");
        }
    }

    /// jj 系以外の preset は元の文字列のまま照合する (2026-11-25 のヒアリングで範囲を jj 系に限った)。
    #[test]
    fn non_jj_presets_still_see_the_raw_command() {
        let cmd = "jj describe -m 'x' && bash -c 'git push'";
        assert!(shell_blocked_with(cmd, &["git"]));
        let raw_only = "cat <<'EOF'\nbash -c 'git push'\nEOF\n";
        assert_eq!(
            shell_blocked_with(raw_only, &["git"]),
            validate_command(raw_only, &patterns_with_presets(&["git"])).is_some(),
            "git preset の判定が前処理で変わった"
        );
    }

    #[test]
    fn default_config_enables_all_presets() {
        assert!(is_blocked("git push"));
        assert!(is_blocked(r"cd /d e:\work"));
        assert!(is_blocked("jj --ignore-immutable rebase"));
        assert!(is_blocked("jj new main"));
        assert!(is_blocked("electron ."));
    }

    #[test]
    fn empty_presets_blocks_nothing() {
        let patterns = patterns_with_presets(&[]);
        assert!(validate_command("git push", &patterns).is_none());
        assert!(validate_command(r"cd /d e:\work", &patterns).is_none());
    }

    #[test]
    fn custom_regex_pattern() {
        assert!(is_blocked_with("docker rm -f container", &[r"docker\s+rm"]));
        assert!(!is_blocked_with("docker ps", &[r"docker\s+rm"]));
    }

    /// 順位 635: 古い exe が新しい preset 名を知らないとき、その名前を正規表現として
    /// 当てない。当てると、名前を含むコマンド (bookmark 名など) を止めるだけで、
    /// 新しい preset の保護はどちらにしても効かない (#676 で bookmark 作成が止まった)。
    #[test]
    fn an_unknown_preset_shaped_name_blocks_nothing() {
        let name = "future-multiline-arg-block";
        assert!(crate::presets::resolve_preset_or_custom(name).1.is_empty());
        assert!(!is_blocked_with(
            "jj bookmark create fix-future-multiline-arg-block -r @",
            &[name]
        ));
    }

    /// 順位 635 の境界: 正規表現の記号を含む値と、ハイフンを含まない 1 語は、
    /// 従来どおりカスタム正規表現として効く。
    #[test]
    fn custom_regexes_outside_the_preset_shape_still_block() {
        for (pattern, cmd) in [
            (r"rm\s+-rf", "rm -rf build"),
            ("docker-compose.*down", "docker-compose -f x.yml down"),
            ("sudo", "sudo ls"),
        ] {
            assert!(is_blocked_with(cmd, &[pattern]), "{pattern:?} が {cmd:?} を止めなかった");
        }
    }

    #[test]
    fn tagged_source_matches_firing_preset() {
        let patterns = patterns_with_presets(&["git"]);
        let hit = validate_command("git push", &patterns).unwrap();
        assert_eq!(hit.source, "git");
    }

    /// 順位 310: custom-regex fallback の source は生 regex 文字列ではなく合成 id
    /// `"custom-block"` に正規化される (ADR-055 プライバシー原則、config 由来入力にも適用)。
    #[test]
    fn custom_regex_source_is_normalized_not_raw_regex() {
        let patterns = patterns_with_presets(&[r"docker\s+rm"]);
        let hit = validate_command("docker rm -f container", &patterns).unwrap();
        assert_eq!(hit.source, "custom-block");
        assert_ne!(hit.source, r"docker\s+rm");
    }

    /// allowlist と `resolve_preset_or_custom` の match arm が 1:1 であること。
    ///
    /// 名前を消す / 綴りを変える側のずれをここで捕まえる。逆向き (arm を足して
    /// allowlist に載せ忘れる) は `tag_source` が `custom-block` へ倒すので**穴にはならない** —
    /// telemetry でその preset が `custom-block` に混ざるのが載せ忘れの合図になる。
    #[test]
    fn every_known_preset_name_resolves_to_itself() {
        for name in crate::presets::KNOWN_PRESET_NAMES {
            let (source, patterns) = resolve_preset_or_custom(name);
            assert_eq!(&source, name, "allowlist の名前が custom へ落ちている");
            assert!(!patterns.is_empty(), "{name}: preset が空");
        }
        assert!(
            !crate::presets::KNOWN_PRESET_NAMES.contains(&crate::presets::CUSTOM_BLOCK_SOURCE),
            "合成 id を preset 名の allowlist に混ぜない"
        );
    }

    /// Windows 専用 preset は Windows でだけ効き、他の OS では config に書かれていても外れる。
    #[test]
    fn a_windows_only_preset_is_active_only_on_windows() {
        let multi_line = "node -e 'console.log(1)\nconsole.log(2)'";
        assert_eq!(
            is_blocked_with(multi_line, &["node-eval-cmd-meta-block"]),
            cfg!(windows)
        );
        let multi_line_arg = "pnpm create-pr -- --body 'line1\nline2'";
        assert_eq!(
            is_blocked_with(multi_line_arg, &["volta-multiline-arg-block"]),
            cfg!(windows)
        );
    }

    /// Windows 専用の一覧は既知の preset 名だけを指す (綴り違いで無言に効かなくなるのを防ぐ)。
    #[test]
    fn windows_only_preset_names_are_all_known() {
        for name in crate::presets::WINDOWS_ONLY_PRESET_NAMES {
            assert!(
                crate::presets::KNOWN_PRESET_NAMES.contains(name),
                "{name} が allowlist に無い"
            );
        }
    }

    /// 既定で有効だが、本リポジトリの `blocked_patterns` から意図して外した preset (順位 583)。
    /// `electron` は Electron アプリの派生プロジェクト向けで、本リポジトリには止める対象が無い。
    /// 有効のままだと `grep -rn electron docs` のような検索まで止める。
    const DELIBERATELY_UNLISTED: &[&str] = &["electron"];

    /// 外した preset は既定のまま残っている (外す理由が「本リポジトリに対象が無い」だけなので)。
    #[test]
    fn deliberately_unlisted_presets_stay_on_by_default() {
        let defaults = default_preset_names();
        for name in DELIBERATELY_UNLISTED {
            assert!(defaults.iter().any(|d| d == name), "{name} が既定から消えた。DELIBERATELY_UNLISTED から外す");
        }
    }

    /// **本リポジトリの config は既定で有効な preset をすべて列挙している。**
    ///
    /// `.claude/hooks-config.toml` は `blocked_patterns` を明示列挙しており、列挙すると
    /// [`default_preset_names`] は使われない。既定で有効な preset を足したときに toml への
    /// 追記を忘れると、その preset は本リポジトリでだけ無言で無効になる
    /// (`powershell-destructive-write-block` は導入 (#215) から 2026-09-26 まで無効だった)。
    ///
    /// [`DELIBERATELY_UNLISTED`] は、意図して本リポジトリから外した既定の preset。
    #[test]
    fn the_repository_config_lists_every_default_preset() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.claude/hooks-config.toml");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{} を読めない: {e}", path.display()));
        let config: Config = toml::from_str(&text).expect("hooks-config.toml を parse できる");
        let listed = config
            .pre_tool_validate
            .and_then(|c| c.blocked_patterns)
            .expect("本リポジトリは blocked_patterns を明示列挙している");
        for name in DELIBERATELY_UNLISTED {
            assert!(
                !listed.iter().any(|l| l == name),
                "{name} は意図して外した preset なのに blocked_patterns に載っている (DELIBERATELY_UNLISTED の doc 参照)"
            );
        }
        let missing: Vec<String> = default_preset_names()
            .into_iter()
            .filter(|name| !listed.contains(name) && !DELIBERATELY_UNLISTED.contains(&name.as_str()))
            .collect();
        assert!(
            missing.is_empty(),
            "既定で有効な preset が .claude/hooks-config.toml の blocked_patterns に無い: {missing:?}"
        );
    }

    /// `blocked_patterns` を持つ config の (パス, 列挙された名前)。本リポジトリの config と、
    /// `templates/` の `.toml` のうち `[pre_tool_validate] blocked_patterns` を持つものすべて。
    /// templates はファイル名で選ばず、中身で選ぶ (順位 638: 増えても対象から漏れない)。
    fn configs_with_blocked_patterns() -> Vec<(std::path::PathBuf, Vec<String>)> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut paths = vec![root.join(".claude/hooks-config.toml")];
        let templates = std::fs::read_dir(root.join("templates")).expect("templates/ を読めない");
        let mut template_paths: Vec<std::path::PathBuf> = templates
            .map(|entry| entry.expect("templates/ の entry を読めない").path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
            .collect();
        template_paths.sort();
        paths.extend(template_paths);
        paths
            .into_iter()
            .filter_map(|path| {
                let text = std::fs::read_to_string(&path)
                    .unwrap_or_else(|e| panic!("{} を読めない: {e}", path.display()));
                let value: toml::Value =
                    toml::from_str(&text).unwrap_or_else(|e| panic!("{} を parse できない: {e}", path.display()));
                let names = value.get("pre_tool_validate")?.get("blocked_patterns")?.as_array()?;
                let names = names
                    .iter()
                    .map(|n| n.as_str().unwrap_or_else(|| panic!("{}: 文字列でない要素", path.display())).to_string())
                    .collect();
                Some((path, names))
            })
            .collect()
    }

    /// **config に書いた preset 名の形の名前は、すべて exe の知っている名前である** (順位 638)。
    ///
    /// 順位 635 から、preset 名の形 ([`crate::presets::has_preset_name_shape`]) で exe の知らない
    /// 名前は読み飛ばす。綴りを間違えた preset 名も同じく読み飛ばされ、その保護は知らせなく
    /// 外れる (#676 / #679 で config と exe が続けてずれた)。判定は exe と同じ関数で行う。
    ///
    /// **検査の限界**: 1 語の名前 (`git` 等) は preset 名の形にならず、カスタム正規表現として
    /// 扱われる。`git` を `gti` と綴り間違えたような 1 語の誤りは、このテストでは検出できない。
    #[test]
    fn every_preset_shaped_name_in_the_configs_is_known() {
        let configs = configs_with_blocked_patterns();
        let root_config = configs.iter().any(|(path, _)| path.ends_with(".claude/hooks-config.toml"));
        assert!(root_config, "本リポジトリの config を読めていない: {configs:?}");
        assert!(
            configs.iter().any(|(path, _)| path.components().any(|c| c.as_os_str() == "templates")),
            "blocked_patterns を持つ template が 1 つも見つからない (列挙が壊れている): {configs:?}"
        );
        let unknown: Vec<String> = configs
            .iter()
            .flat_map(|(path, names)| {
                names
                    .iter()
                    .filter(|name| crate::presets::has_preset_name_shape(name))
                    .filter(|name| !crate::presets::KNOWN_PRESET_NAMES.contains(&name.as_str()))
                    .map(move |name| format!("{}: {name}", path.display()))
            })
            .collect();
        assert!(unknown.is_empty(), "exe の知らない preset 名が config にある (綴りを確かめる): {unknown:?}");
    }

    /// 既定で有効な名前はすべて allowlist の中にある (既定が `custom-block` に落ちない)。
    #[test]
    fn the_default_preset_names_are_all_known() {
        for name in default_preset_names() {
            assert!(
                crate::presets::KNOWN_PRESET_NAMES.contains(&name.as_str()),
                "{name} が allowlist に無い"
            );
        }
    }

    /// **config 由来の文字列は source tag にならない。** `tag_source` へ直接渡しても
    /// allowlist の要素へ落ちる — 将来 `resolve_preset_or_custom` に arm を足した人が
    /// config の値を返しても、telemetry には出ない (ADR-043 の fail-closed をプライバシー側に)。
    ///
    /// ブロック自体は続くことも併せて確認する。fail-closed にするのは記録に対してであって、
    /// ゲートに対してではない。
    #[test]
    fn a_config_derived_tag_never_reaches_telemetry() {
        let leaky = r"(?i)api[_-]?key\s*=\s*['\x22][A-Za-z0-9]{20,}";
        let tagged = tag_source(leaky, crate::presets::custom_regex_pattern(leaky));
        assert_eq!(tagged.len(), 1, "パターンが落ちている");
        assert_eq!(tagged[0].source, "custom-block");
        assert!(
            crate::presets::KNOWN_PRESET_NAMES
                .iter()
                .chain(std::iter::once(&crate::presets::CUSTOM_BLOCK_SOURCE))
                .any(|allowed| *allowed == tagged[0].source),
            "allowlist 外の tag が付いた: {}",
            tagged[0].source
        );
        assert!(
            validate_command("export api_key='ABCDEFGHIJKLMNOPQRSTUVWXYZ'", &tagged).is_some(),
            "記録を絞ったせいでブロックまで止めている"
        );
    }
}
