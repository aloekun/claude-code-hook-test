// npm の依存が registry から来ていることを確かめる (順位 648)。
//
// 動機: install script は install の時に任意のコードを実行できるので、依存の出どころが崩れると
// それだけで手元と CI の環境に任意のコードが入る。Rust 側は cargo-deny の sources が
// crates.io 以外を拒否する (deny.toml)。pnpm には同じ検査が無いので、lockfile と .npmrc を読む。
//
//   - pnpm-lock.yaml の packages の resolution が `{integrity: ...}` だけであること。registry 以外
//     (git / tarball の URL / ローカルの directory や file) から来た依存は、resolution に
//     `type` や `tarball` や `directory` が付くか、integrity が無い形になる
//   - .npmrc が registry を差し替えていないこと。lockfile は registry の URL を残さないので、
//     差し替えられると integrity だけの resolution でも別の registry から取ってくる
//
// 既知の脆弱性は `pnpm audit` が見る (CI の deps job)。
//
// 使い方: node scripts/check-npm-sources.mjs [lockfile] [.npmrc]
//
// 判定は export した関数が持ち、`check-npm-sources.test.mjs` が固定する。ファイルの読み取りと
// 結果の出力は main だけが行う。

import { existsSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { pathToFileURL } from "node:url";

// js-yaml 5.x は CommonJS のみで default export を持たない (scripts/lint-workflows.mjs と同じ取り方)。
const yaml = createRequire(import.meta.url)("js-yaml");

const DEFAULT_REGISTRY = "https://registry.npmjs.org/";

/**
 * lockfile の packages のうち、resolution が `{integrity: ...}` だけでないものを
 * `<package>: <resolution の JSON>` の形で返す。
 * packages が 1 件も無い lockfile は読み違いとみなして例外にする (空のまま通すと、
 * 何も検査していないのに OK になる)。
 */
export function findNonRegistryPackages(lockText) {
  const lock = yaml.load(lockText);
  const packages = lock?.packages;
  if (!packages || typeof packages !== "object" || Object.keys(packages).length === 0) {
    throw new Error("lockfile に packages がありません。lockfile の形が変わった可能性があります");
  }
  return Object.entries(packages)
    .filter(([, entry]) => !isRegistryResolution(entry?.resolution))
    .map(([name, entry]) => `${name}: ${JSON.stringify(entry?.resolution ?? null)}`);
}

function isRegistryResolution(resolution) {
  if (!resolution || typeof resolution !== "object") {
    return false;
  }
  const keys = Object.keys(resolution);
  return keys.length === 1 && keys[0] === "integrity" && typeof resolution.integrity === "string";
}

/**
 * .npmrc のうち、registry を npmjs 以外へ向ける行を返す。
 * `registry=` と、scope ごとの `@scope:registry=` の両方を見る。
 */
export function findRegistryOverrides(npmrcText) {
  return npmrcText
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => !line.startsWith("#") && !line.startsWith(";"))
    .filter((line) => {
      const match = /^(@[^:=\s]+:)?registry\s*=\s*(.*)$/i.exec(line);
      return match !== null && normalizeRegistry(match[2]) !== DEFAULT_REGISTRY;
    });
}

function normalizeRegistry(value) {
  const url = value.trim().replace(/^["']|["']$/g, "");
  return url.endsWith("/") ? url : `${url}/`;
}

function main(argv) {
  const [lockPath = "pnpm-lock.yaml", npmrcPath = ".npmrc"] = argv;
  const problems = [
    ...findNonRegistryPackages(readFileSync(lockPath, "utf8")).map((p) => `registry 以外から来た依存: ${p}`),
    ...(existsSync(npmrcPath) ? findRegistryOverrides(readFileSync(npmrcPath, "utf8")) : []).map(
      (line) => `${npmrcPath} が registry を差し替えています: ${line}`,
    ),
  ];
  if (problems.length > 0) {
    process.stderr.write(`[npm-sources] ${problems.length} 件の問題:\n${problems.map((p) => `  - ${p}`).join("\n")}\n`);
    return 1;
  }
  process.stdout.write("[npm-sources] OK: すべての依存が registry から integrity 付きで来ています\n");
  return 0;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    process.exitCode = main(process.argv.slice(2));
  } catch (e) {
    process.stderr.write(`[npm-sources] ${e.message}\n`);
    process.exitCode = 1;
  }
}
