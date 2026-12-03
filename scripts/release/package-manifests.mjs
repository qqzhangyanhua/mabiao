#!/usr/bin/env node
// 按 package.json 的 version 生成 Homebrew Cask、Scoop、Winget 清单。
// --check 比对仓库里已提交的文件。--write 写回。

import { readFileSync, writeFileSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../..", import.meta.url));
const version = JSON.parse(readFileSync(join(root, "package.json"), "utf8")).version;
if (!/^\d+\.\d+\.\d+$/.test(version)) {
  console.error(`package.json version 不是 major.minor.patch：${version}`);
  process.exit(1);
}

const sha = "0".repeat(64);
const tag = `v${version}`;
const base = `https://github.com/qqzhangyanhua/mabiao/releases/download/${tag}`;

const files = {
  "packaging/homebrew/mabiao.rb": `cask "mabiao" do
  version "${version}"
  sha256 :no_check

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
          hash: sha,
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
    InstallerSha256: ${sha}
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

const write = process.argv.includes("--write");
const check = process.argv.includes("--check") || !write;
let failed = false;
for (const [relative, text] of Object.entries(files)) {
  const path = join(root, relative);
  if (write) {
    mkdirSync(dirname(path), { recursive: true });
    writeFileSync(path, text);
  }
  if (check) {
    let current = "";
    try {
      current = readFileSync(path, "utf8");
    } catch {
      current = "";
    }
    if (current !== text) {
      console.error(`${relative} 与 ${version} 不一致`);
      failed = true;
    }
  }
}
if (failed) {
  process.exit(1);
}
process.stdout.write(`package manifests ${version}\n`);
