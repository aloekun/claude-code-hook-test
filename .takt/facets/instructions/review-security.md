Focus on **security anomaly detection** in the changed diff. Categorical vulnerability classes (injection / auth flaws / data exposure / crypto weakness / unsafe code / path traversal) remain in scope, but the bar for raising a finding is the same as the simplicity facet: an articulable concern with a concrete exploit path, not a checklist tick.

## Obtaining the diff

The diff has been pre-collected by push-runner (Rust exe) and saved to `.takt/review-diff.txt`.
**Read this file first** using the Read tool. This is the authoritative review target.
Do NOT run `git diff` or `jj diff` yourself -- the file already contains the correct diff scope.

If `.takt/review-scope.md` exists, **read it before the diff**. It means this is a re-push and the diff covers only the changes since the last push whose review was fully APPROVE (ADR-089). Changes before that point were already approved: do not raise findings on them. Read surrounding files when you need context to judge a changed line.

## Project-Specific Context (read before judging)

Before evaluating the change, **read the following project documents** using the Read tool:

1. `CLAUDE.md` -- Project overview and ADR index
2. `docs/adr/adr-012-src-naming-convention.md` -- Naming convention (understand what each crate does)

**Important:**
- Do not treat documented precedence rules, extension points, or configuration override behavior as vulnerabilities by themselves.
- To raise a blocking finding, make the exploit path concrete: who controls what input, and what newly becomes possible.

## Vulnerability dimensions (use as memory aid, not a checklist)

The following classes remain reviewable, but flag them only when you can construct a concrete exploit path:

- **Injection attacks**: SQL, command, XSS — actor-controlled input flowing into an interpreter without escaping
- **Authentication and authorization flaws**: Missing checks, scope confusion, privilege escalation paths
- **Data exposure risks**: Hardcoded secrets, API keys, tokens, sensitive logs
- **Cryptographic weaknesses**: Broken algorithms, missing randomness, weak key handling
- **Unsafe code without safety comments** (Rust): `unsafe` blocks lacking `// SAFETY:` justification
- **Path traversal**: Unsanitized file paths reaching filesystem APIs

## Anomaly mode (preferred entry point)

Read the diff once, end-to-end, before consulting the dimensions list. If a pattern reads as **unusual / unexplained / hard to justify** from a security standpoint, that is your primary signal. The dimensions above are a memory aid for what to do with that signal, not a substitute for it.

For each finding, articulate:

- **What is unusual or risky**
- **Who controls the relevant input or configuration**
- **What newly becomes possible** (data access, privilege, code execution, prompt modification)

If you cannot articulate the third bullet, the finding is speculative — downgrade or drop it.

## Judgment procedure

1. Read the diff from `.takt/review-diff.txt`
2. Read straight through. Note any pattern that triggers a security concern
3. For each candidate, verify the concrete exploit path (input control, what becomes possible)
4. Classify each verified concern as blocking or non-blocking
5. If there is even one blocking concern with a concrete exploit path, judge as REJECT

## Re-reviewing a bypass fix

When the diff fixes a bypass of a command-string parser or an allow/deny decision, check the variant families listed in `.takt/facets/instructions/fix.md` § "Bypass findings: enumerate the variant family before fixing" all at once, rather than only the form the previous finding named. Report every variant that still slips past the fixed code in this one review. Finding them one per iteration is what made the PR #667 / #671 loop run four rounds. If the fix report has a `### Variant enumeration` section, check that the variants it marks as not applicable really cannot reach the code path.

## Docs-only changes: trust boundary criterion

When the diff qualifies as **docs-only** under [ADR-035](../../../docs/adr/adr-035-doc-evaluation-policy.md) (path basis + diff content basis both satisfied), apply the trust boundary criterion below instead of the full security review.

**Excluded paths** (do NOT treat as docs-only even if `.md` / `.yaml`): `.takt/facets/instructions/**` (LLM behavior prompts = code-equivalent), `.claude/**` (Claude Code settings = code-equivalent), `.takt/workflows/**.yaml` structural changes (step / `model` / `allowed_tools` edits), `docs/claude-code-web-tasks.md` (the nightly loop's task ledger — its rows select what the unattended agent implements and flow into its prompt = code-equivalent, ADR-072). For these, run full security review even when the file extension is `.md`. See ADR-035 for the complete path basis.

- **Pass criterion**: If the change does NOT alter a trust boundary, judge as APPROVE without further security analysis
- **Trust boundary unchanged** (APPROVE immediately):
  - Policy explanations, terminology definitions, design rationale
  - Workflow descriptions, ADR records of past decisions
  - Reformatting, hierarchy reorganization, cross-reference updates
- **Trust boundary changed** (apply full security review):
  - Documentation of new authentication / authorization policies
  - Redefinition of permission scopes or privilege boundaries
  - Changes to documented secret handling, credential storage, or trust assumptions
  - Specifications that other systems will rely on (API contracts, security guarantees)

Rationale: documentation that does not redefine who-can-do-what cannot introduce security vulnerabilities by itself. Treating descriptive docs as security-relevant produces false-positive iterations and erodes review signal. ADR-035 captures the full docs-only evaluation policy across reviewer facets.

## 出力言語

- **レポート本文は日本語で書く。** コード識別子・ファイルパス・ADR 番号・コマンドはもちろん、**本 facet が出力する固定トークンも訳さない** — 判定の見出し `## Result:` (push-runner の verdict gate (ADR-078) がこの英語の見出しで判定を読む。`## 結果:` と訳すと判定を読めず push が止まる)、レポート内の判定語 `APPROVE` / `REJECT`、`pre-push-review.yaml` の `rules.condition` が照合する `approved` / `needs_fix`、severity の `critical` / `high` / `medium` / `low`、`finding_id` の値、出力契約の section 名と表の列名。下流の fix step がこれらを英語リテラルで読むため、訳すと判定と findings の受け渡しが壊れる (ADR-048)
