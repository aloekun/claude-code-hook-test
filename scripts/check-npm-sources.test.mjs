/**
 * `scripts/check-npm-sources.mjs` (順位 648) のテスト。
 *
 * lockfile の resolution と importers の `link:`、.npmrc と pnpm-workspace.yaml の registry 設定を、
 * 合成した入力で固定する。
 * resolution の形は pnpm lockfile v9 が registry 以外の依存に書くもの (git / tarball / directory) に合わせた。
 */

import { describe, expect, it } from "vitest";

import { findNonRegistryPackages, findRegistryOverrides, findWorkspaceRegistryOverrides } from "./check-npm-sources.mjs";

function lockfile(...entries) {
  return ["lockfileVersion: '9.0'", "", "packages:", "", ...entries].join("\n");
}

const REGISTRY_ENTRY = ["  js-yaml@5.6.0:", "    resolution: {integrity: sha512-AAAA==}", "    hasBin: true", ""];

describe("findNonRegistryPackages", () => {
  it("accepts packages whose resolution is only an integrity", () => {
    expect(findNonRegistryPackages(lockfile(...REGISTRY_ENTRY))).toEqual([]);
  });

  it("reports a git dependency", () => {
    const problems = findNonRegistryPackages(
      lockfile(
        ...REGISTRY_ENTRY,
        "  evil@https://codeload.github.com/someone/evil/tar.gz/0123abcd:",
        "    resolution: {tarball: https://codeload.github.com/someone/evil/tar.gz/0123abcd}",
        "  other@git+https://github.com/someone/other.git#0123abcd:",
        "    resolution: {commit: 0123abcd, repo: https://github.com/someone/other.git, type: git}",
        "",
      ),
    );
    expect(problems).toHaveLength(2);
    expect(problems[0]).toMatch(/^evil@.*tarball/);
    expect(problems[1]).toMatch(/^other@.*"type":"git"/);
  });

  it("reports a tarball URL even when it carries an integrity", () => {
    const problems = findNonRegistryPackages(
      lockfile("  pkg@https://example.com/pkg-1.0.0.tgz:", "    resolution: {integrity: sha512-BBBB==, tarball: https://example.com/pkg-1.0.0.tgz}", ""),
    );
    expect(problems).toHaveLength(1);
  });

  it("reports a local directory dependency", () => {
    const problems = findNonRegistryPackages(
      lockfile("  local@file:vendor/local:", "    resolution: {directory: vendor/local, type: directory}", ""),
    );
    expect(problems).toEqual(['local@file:vendor/local: {"directory":"vendor/local","type":"directory"}']);
  });

  it("reports a package without a resolution", () => {
    expect(findNonRegistryPackages(lockfile("  bare@1.0.0:", "    hasBin: true", ""))).toHaveLength(1);
  });

  it("reports a link: dependency of an importer, which never appears in packages", () => {
    const lock = [
      "lockfileVersion: '9.0'",
      "",
      "importers:",
      "",
      "  .:",
      "    devDependencies:",
      "      js-yaml:",
      "        specifier: ^5.6.0",
      "        version: 5.6.0",
      "      local:",
      "        specifier: link:../outside",
      "        version: link:../outside",
      "    optionalDependencies:",
      "      sibling:",
      "        specifier: workspace:*",
      "        version: link:packages/sibling",
      "",
      "packages:",
      "",
      ...REGISTRY_ENTRY,
    ].join("\n");
    expect(findNonRegistryPackages(lock)).toEqual([". > local: link:../outside", ". > sibling: link:packages/sibling"]);
  });

  it("throws on a lockfile without packages instead of passing it", () => {
    expect(() => findNonRegistryPackages("lockfileVersion: '9.0'\n")).toThrow(/packages/);
    expect(() => findNonRegistryPackages("lockfileVersion: '9.0'\npackages: {}\n")).toThrow(/packages/);
  });
});

describe("findRegistryOverrides", () => {
  it("accepts the npmjs registry with or without the trailing slash", () => {
    expect(findRegistryOverrides("registry=https://registry.npmjs.org/\nregistry = https://registry.npmjs.org\n")).toEqual(
      [],
    );
  });

  it("ignores settings that are not a registry and comments", () => {
    expect(
      findRegistryOverrides("auto-install-peers=true\n# registry=https://evil.example/\n; registry=https://evil.example/\n"),
    ).toEqual([]);
  });

  it("reports a replaced registry and a scoped registry", () => {
    expect(
      findRegistryOverrides("registry=https://evil.example/\r\n@acme:registry=https://npm.acme.example/\n"),
    ).toEqual(["registry=https://evil.example/", "@acme:registry=https://npm.acme.example/"]);
  });
});

describe("findWorkspaceRegistryOverrides", () => {
  it("accepts a workspace file without registry settings and the npmjs registry", () => {
    expect(findWorkspaceRegistryOverrides("auditConfig:\n  ignoreGhsas: []\n")).toEqual([]);
    expect(
      findWorkspaceRegistryOverrides(
        "registry: https://registry.npmjs.org\nregistries:\n  default: https://registry.npmjs.org/\n",
      ),
    ).toEqual([]);
  });

  it("reports a replaced top-level registry, default registry and scoped registry", () => {
    expect(
      findWorkspaceRegistryOverrides(
        [
          "registry: https://evil.example/",
          "registries:",
          "  default: https://mirror.example/",
          "  '@acme': https://npm.acme.example/",
        ].join("\n"),
      ),
    ).toEqual([
      "registry: https://evil.example/",
      "registries.default: https://mirror.example/",
      "registries.@acme: https://npm.acme.example/",
    ]);
  });
});
