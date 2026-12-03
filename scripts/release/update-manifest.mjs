#!/usr/bin/env node
// 给定版本号和各平台 sha256，写出更新清单。
// 没设置 TAURI_SIGNING_PRIVATE_KEY 且没传 --print 时直接成功退出，不写文件。
// 签名由 `tauri signer sign` 单独做，这里只接收 --signature。

import { writeFileSync } from "node:fs";

const PLATFORMS = ["darwin-aarch64", "darwin-x86_64", "linux-x86_64", "windows-x86_64"];

const FILES = {
  "darwin-aarch64": (version) => `Mabiao_${version}_aarch64.dmg`,
  "darwin-x86_64": (version) => `Mabiao_${version}_x64.dmg`,
  "linux-x86_64": (version) => `Mabiao_${version}_amd64.AppImage`,
  "windows-x86_64": (version) => `Mabiao_${version}_x64-setup.exe`,
};

function fail(message) {
  console.error(message);
  process.exit(1);
}

function values(argv, flag) {
  const found = [];
  for (let index = 0; index < argv.length; index += 1) {
    if (argv[index] === flag) {
      const value = argv[index + 1];
      if (!value || value.startsWith("--")) {
        fail(`缺少 ${flag} 的取值`);
      }
      found.push(value);
      index += 1;
    }
  }
  return found;
}

function one(argv, flag) {
  const found = values(argv, flag);
  return found.length > 0 ? found[found.length - 1] : undefined;
}

function pair(entry, flag) {
  const split = entry.indexOf("=");
  if (split <= 0) {
    fail(`${flag} 需要 platform=value`);
  }
  return [entry.slice(0, split), entry.slice(split + 1)];
}

function build(version, checksums, signatures) {
  if (!/^\d+\.\d+\.\d+$/.test(version)) {
    fail(`版本号不是 major.minor.patch：${version}`);
  }
  const platforms = {};
  for (const name of PLATFORMS) {
    if (!Object.hasOwn(checksums, name)) {
      continue;
    }
    const sha256 = checksums[name];
    if (!/^[a-f0-9]{64}$/.test(sha256)) {
      fail(`${name} 的 sha256 不是 64 位小写十六进制`);
    }
    const file = FILES[name](version);
    const url = `https://github.com/qqzhangyanhua/mabiao/releases/download/v${version}/${file}`;
    const item = { url, sha256 };
    if (Object.hasOwn(signatures, name)) {
      const signature = signatures[name];
      if (!signature || signature.includes("\n")) {
        fail(`${name} 的签名为空或含换行`);
      }
      item.signature = signature;
    }
    platforms[name] = item;
  }
  if (Object.keys(platforms).length === 0) {
    fail("至少给一个 --checksum platform=sha256");
  }
  const doc = {
    version,
    pub_date: new Date().toISOString(),
    platforms,
  };
  for (const item of Object.values(doc.platforms)) {
    if (!item.url.startsWith("https://") || !item.url.includes(doc.version)) {
      fail("清单里的地址不合法");
    }
    if (Number.isNaN(Date.parse(doc.pub_date))) {
      fail("pub_date 不是时间");
    }
  }
  return `${JSON.stringify(doc, null, 2)}\n`;
}

const argv = process.argv.slice(2);
const print = argv.includes("--print");
const key = process.env.TAURI_SIGNING_PRIVATE_KEY ?? "";
if (!print && key.trim() === "") {
  process.exit(0);
}

const version = one(argv, "--version");
if (!version) {
  fail("需要 --version");
}
const checksums = {};
for (const entry of values(argv, "--checksum")) {
  const [platform, sha] = pair(entry, "--checksum");
  if (!Object.hasOwn(FILES, platform)) {
    fail(`未知平台：${platform}`);
  }
  checksums[platform] = sha;
}
const signatures = {};
for (const entry of values(argv, "--signature")) {
  const [platform, signature] = pair(entry, "--signature");
  if (!Object.hasOwn(FILES, platform)) {
    fail(`未知平台：${platform}`);
  }
  signatures[platform] = signature;
}

const text = build(version, checksums, signatures);
if (print) {
  process.stdout.write(text);
} else {
  const out = one(argv, "--out") ?? "latest.json";
  writeFileSync(out, text);
}
