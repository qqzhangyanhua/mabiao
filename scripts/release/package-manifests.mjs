#!/usr/bin/env node
// 按版本号和各平台 sha256 生成 Homebrew Cask、Scoop、Winget 清单。
// --print 把清单打到标准输出。--write 写回仓库。
// 不带校验和时 --check 核对已提交文件：5 份清单版本一致且不高于 package.json、校验和为真实 64 位十六进制且无 :no_check；传 --exact 时额外要求与 package.json 同版本。

import { readFileSync, writeFileSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const root = fileURLToPath(new URL("../..", import.meta.url));
const packageVersion = JSON.parse(readFileSync(join(root, "package.json"), "utf8")).version;

function fail(message) {
  console.error(message);
  process.exit(1);
}

function requireVersion(version) {
  if (!/^\d+\.\d+\.\d+$/.test(version ?? "")) {
    fail(`版本号不是 major.minor.patch：${version}`);
  }
  return version;
}

function compareVersion(left, right) {
  const a = left.split(".").map(Number);
  const b = right.split(".").map(Number);
  for (let i = 0; i < 3; i += 1) {
    if (a[i] !== b[i]) {
      return a[i] - b[i];
    }
  }
  return 0;
}

function requireSha(value, label) {
  if (!/^[a-f0-9]{64}$/.test(value ?? "") || /^0+$/.test(value)) {
    fail(`${label} 的 sha256 不是 64 位小写十六进制`);
  }
  return value;
}

const RELATIVE = [
  "packaging/homebrew/mabiao.rb",
  "packaging/scoop/mabiao.json",
  "packaging/winget/ZhangYanhua.Mabiao.yaml",
  "packaging/winget/ZhangYanhua.Mabiao.installer.yaml",
  "packaging/winget/ZhangYanhua.Mabiao.locale.en-US.yaml",
];

function render(version, dmgSha, exeSha) {
  const base = `https://github.com/qqzhangyanhua/mabiao/releases/download/v${version}`;
  return {
    "packaging/homebrew/mabiao.rb": `cask "mabiao" do
  version "${version}"
  sha256 "${dmgSha}"

  url "${base}/Mabiao_#{version}_aarch64.dmg"
  name "Mabiao"
  desc "Local usage statistics for AI coding tools"
  homepage "https://github.com/qqzhangyanhua/mabiao"

  app "Mabiao.app"
end
`,
    "packaging/scoop/mabiao.json": `${JSON.stringify(
      {
        version,
        description: "Local usage statistics for AI coding tools",
        homepage: "https://github.com/qqzhangyanhua/mabiao",
        license: "MIT",
        architecture: {
          "64bit": {
            url: `${base}/Mabiao_${version}_x64-setup.exe`,
            hash: exeSha,
          },
        },
      },
      null,
      2,
    )}\n`,
    "packaging/winget/ZhangYanhua.Mabiao.yaml": `PackageIdentifier: ZhangYanhua.Mabiao
PackageVersion: ${version}
DefaultLocale: en-US
ManifestType: version
ManifestVersion: 1.6.0
`,
    "packaging/winget/ZhangYanhua.Mabiao.installer.yaml": `PackageIdentifier: ZhangYanhua.Mabiao
PackageVersion: ${version}
InstallerType: nullsoft
Installers:
  - Architecture: x64
    InstallerUrl: ${base}/Mabiao_${version}_x64-setup.exe
    InstallerSha256: ${exeSha}
ManifestType: installer
ManifestVersion: 1.6.0
`,
    "packaging/winget/ZhangYanhua.Mabiao.locale.en-US.yaml": `PackageIdentifier: ZhangYanhua.Mabiao
PackageVersion: ${version}
PackageLocale: en-US
Publisher: Zhang Yanhua
PackageName: Mabiao
License: MIT
ShortDescription: Local usage statistics for AI coding tools
ManifestType: defaultLocale
ManifestVersion: 1.6.0
`,
  };
}

function readCommitted(relative) {
  try {
    return readFileSync(join(root, relative), "utf8");
  } catch {
    return "";
  }
}

const { values } = parseArgs({
  args: process.argv.slice(2),
  strict: true,
  options: {
    print: { type: "boolean" },
    write: { type: "boolean" },
    check: { type: "boolean" },
    exact: { type: "boolean" },
    version: { type: "string" },
    "dmg-sha256": { type: "string" },
    "exe-sha256": { type: "string" },
  },
});

const print = values.print === true;
const write = values.write === true;
const version = requireVersion(values.version ?? packageVersion);

if (print || write) {
  const files = render(
    version,
    requireSha(values["dmg-sha256"], "dmg"),
    requireSha(values["exe-sha256"], "exe"),
  );
  if (write) {
    for (const [relative, text] of Object.entries(files)) {
      const path = join(root, relative);
      mkdirSync(dirname(path), { recursive: true });
      writeFileSync(path, text);
    }
  }
  if (print) {
    process.stdout.write(Object.values(files).join(""));
  } else {
    process.stdout.write(`package manifests ${version}\n`);
  }
  process.exit(0);
}

requireVersion(packageVersion);
const cask = readCommitted("packaging/homebrew/mabiao.rb");
const scoop = readCommitted("packaging/scoop/mabiao.json");
const manifestVersion = requireVersion(cask.match(/^\s*version "(\d+\.\d+\.\d+)"/m)?.[1]);
const dmgSha = requireSha(cask.match(/^\s*sha256 "([a-f0-9]{64})"/m)?.[1], "dmg");
const exeSha = requireSha(scoop.match(/"hash": "([a-f0-9]{64})"/)?.[1], "exe");

const relation = compareVersion(manifestVersion, packageVersion);
if (relation > 0) {
  fail(`已提交清单版本 ${manifestVersion} 高于 package.json 的 ${packageVersion}`);
}
if (values.exact === true && relation !== 0) {
  fail(`已提交清单版本 ${manifestVersion} 与 package.json 的 ${packageVersion} 不一致`);
}

const expected = render(manifestVersion, dmgSha, exeSha);
let failed = false;
for (const relative of RELATIVE) {
  const text = readCommitted(relative);
  if (
    text !== expected[relative] ||
    text.includes(":no_check") ||
    text.includes("0".repeat(64))
  ) {
    console.error(`${relative} 与清单版本 ${manifestVersion} 不一致`);
    failed = true;
  }
}
if (failed) {
  process.exit(1);
}
process.stdout.write(`package manifests ${manifestVersion}\n`);
