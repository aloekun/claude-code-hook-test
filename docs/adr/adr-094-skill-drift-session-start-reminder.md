# ADR-094: deploy 済みのスキルと skills リポジトリのずれを、SessionStart で知らせる

## ステータス

試験運用 (2026-12-02)

> SessionStart hook が、skills リポジトリ (`$CLAUDE_SKILLS_REPO`) 直下の自作スキルの SKILL.md と、`~/.claude/skills/` に deploy した SKILL.md を比べる。内容が違うスキルと deploy されていないスキルがあれば、名前を挙げて `/skill-sync-check` を案内する。止めずに知らせるだけで、コピーはしない。

## コンテキスト

weekly-review の CI 時間 SLI の計測 ([ADR-092](adr-092-ci-time-sli.md)) が、何も言わずに飛ばされた。`~/.claude/skills/` に deploy した weekly-review の SKILL.md が skills リポジトリより古く、計測の手順が入っていなかったためで、ユーザーが指摘するまで気づかなかった (insights 2026-12-02)。

ずれを確かめる `skill-sync-check` スキルはあるが、呼ばない限り走らない。スキルを編集した後に deploy を忘れると、古い手順のまま動き続ける。覚えておく運用では、コンテキストを持たないセッションで抜ける ([ADR-042](adr-042-rule-vs-mechanism-boundary.md))。そこで、毎セッションの起動時に機械的に比べる。

## 決定

### 1. 比べる対象

skills リポジトリ直下のディレクトリのうち、SKILL.md を持つもの (自作スキル) だけを比べる。次のものは比べない。

- 外部スキル。skills リポジトリでは `external/` の下に置く規約なので、直下だけを見れば入らない。`external-skills.json` は読まない
- 名前が `.` で始まるもの、`_backup` で終わるもの (`skill-sync-check` と同じ除外)
- `~/.claude/skills/` にしか無いスキル。skills リポジトリで管理していないので、比べる相手が無い

### 2. 比べ方

SKILL.md の内容を、改行コード (CRLF と LF) をそろえてから比べる。skills リポジトリの ADR-0002 で、deploy するのは SKILL.md だけと決めている。references や evals は deploy 先に置かないので比べない。

ずれは 2 種類に分けて知らせる。

- **内容が違う**: どちらが新しいかは判定しない。deploy 先を直接編集した場合もあるので、向きは `/skill-sync-check` が diff を見て提案する
- **deploy されていない**: skills リポジトリにあって、`~/.claude/skills/<名前>/SKILL.md` が無い

退けた案: ファイルの更新時刻で新旧を決める。コピーや checkout で更新時刻が変わるので、内容が同じでも新旧が出る。

### 3. 知らせ方

ずれがあれば、additionalContext にスキル名の一覧と `/skill-sync-check` の案内を書き、systemMessage にも 1 行で出す ([ADR-059](adr-059-hook-system-message-visibility.md))。weekly / monthly review の reminder と同じく、takt の子セッションでは出さない。

止めない。ずれは「deploy を忘れた」以外に「deploy 先で試している」こともあり、セッションを止めるほどの確度が無い。

### 4. 確かめられないとき

`$CLAUDE_SKILLS_REPO` が未設定か空のとき、そのパスが無いとき、ホームディレクトリが分からないときは、何も出さない。ゲートではなく助言なので fail-open にする ([ADR-043](adr-043-security-gates-fail-closed.md) の fail-closed はゲートに限る)。

### 5. 有効にする条件

`hooks-config.toml` の `[session_start.skill_drift_reminder]` で opt-in する (code default は無効、[ADR-039](adr-039-experimental-feature-standard-pattern.md))。本リポジトリだけで有効にし、派生プロジェクトには section を置かない。

`~/.claude/skills/` はプロジェクトをまたいで共有されるので、どのリポジトリで知らせても同じ結果になる。派生プロジェクトでも有効にすると、同じずれを複数のリポジトリで重ねて知らせるだけになる。スキルを編集するのは本リポジトリか skills リポジトリのセッションなので、本リポジトリで知らせれば足りる。

## 結果

- スキルを編集して deploy を忘れると、次に本リポジトリでセッションを始めたときに名前が出る
- 本リポジトリ以外のセッションだけで作業していると、ずれに気づかない。そのときは `/skill-sync-check` を呼ぶ

## 関連

- [ADR-092](adr-092-ci-time-sli.md): 古いスキルで計測が飛んだ事例
- [ADR-059](adr-059-hook-system-message-visibility.md): systemMessage と additionalContext の使い分け
- [ADR-039](adr-039-experimental-feature-standard-pattern.md): opt-in と kill-switch
- 実装: `src/hooks-session-start/src/skill_drift.rs`
