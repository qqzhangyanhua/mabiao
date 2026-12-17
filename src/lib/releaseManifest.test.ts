import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const updateScript = fileURLToPath(new URL("../../scripts/release/update-manifest.mjs", import.meta.url));
const packageScript = fileURLToPath(new URL("../../scripts/release/package-manifests.mjs", import.meta.url));

function packageVersion(): string {
  const parsed: unknown = JSON.parse(
    readFileSync(fileURLToPath(new URL("../../package.json", import.meta.url)), "utf8"),
  );
  if (typeof parsed !== "object" || parsed == null || !("version" in parsed)) {
    throw new Error("package.json 没有 version");
  }
  const version = parsed.version;
  if (typeof version !== "string") {
    throw new Error("package.json version 不是字符串");
  }
  return version;
}

function run(script: string, args: string[], env?: Record<string, string | undefined>): string {
  return execFileSync(process.execPath, [script, ...args], {
    encoding: "utf8",
    env: env ?? process.env,
  });
}

function platform(value: unknown): { url?: string; sha256?: string; signature?: string } | undefined {
  if (typeof value !== "object" || value == null) {
    return undefined;
  }
  const url = "url" in value && typeof value.url === "string" ? value.url : undefined;
  const sha256 = "sha256" in value && typeof value.sha256 === "string" ? value.sha256 : undefined;
  const signature =
    "signature" in value && typeof value.signature === "string" ? value.signature : undefined;
  return { url, sha256, signature };
}

describe("release manifests", () => {
  it("emits a legal update manifest for a version and checksums", () => {
    const sha = (digit: string) => digit.repeat(64);
    const raw = run(updateScript, [
      "--print",
      "--version",
      "0.1.8",
      "--checksum",
      `darwin-aarch64=${sha("a")}`,
      "--checksum",
      `darwin-x86_64=${sha("b")}`,
      "--checksum",
      `linux-x86_64=${sha("c")}`,
      "--checksum",
      `windows-x86_64=${sha("d")}`,
      "--signature",
      "darwin-aarch64=sig",
    ]);
    const doc: unknown = JSON.parse(raw);
    if (
      typeof doc !== "object" ||
      doc == null ||
      !("platforms" in doc) ||
      !("version" in doc) ||
      !("pub_date" in doc)
    ) {
      throw new Error("清单不是对象");
    }
    expect(doc.version).toBe("0.1.8");
    expect(typeof doc.pub_date).toBe("string");
    expect(Number.isNaN(Date.parse(String(doc.pub_date)))).toBe(false);
    const platforms = doc.platforms;
    if (typeof platforms !== "object" || platforms == null) {
      throw new Error("清单没有 platforms");
    }
    const apple = platform("darwin-aarch64" in platforms ? platforms["darwin-aarch64"] : undefined);
    const linux = platform("linux-x86_64" in platforms ? platforms["linux-x86_64"] : undefined);
    const windows = platform("windows-x86_64" in platforms ? platforms["windows-x86_64"] : undefined);
    expect(apple?.url?.startsWith("https://")).toBe(true);
    expect(apple?.url?.includes("0.1.8")).toBe(true);
    expect(apple?.url?.endsWith("Mabiao_0.1.8_aarch64.dmg")).toBe(true);
    expect(apple?.sha256).toBe(sha("a"));
    expect(apple?.signature).toBe("sig");
    expect(linux?.signature).toBeUndefined();
    expect(windows?.url?.endsWith("Mabiao_0.1.8_x64-setup.exe")).toBe(true);
  });

  it("exits without writing when the signing key is unset", () => {
    const env = { ...process.env, TAURI_SIGNING_PRIVATE_KEY: "" };
    const raw = run(updateScript, ["--version", "0.1.8"], env);
    expect(raw).toBe("");
  });

  it("rejects a checksum that is not 64 hex digits", () => {
    expect(() =>
      run(updateScript, ["--print", "--version", "0.1.8", "--checksum", "linux-x86_64=abcd"]),
    ).toThrow();
  });

  it("keeps committed package manifests valid and no newer than package version", () => {
    const raw = run(packageScript, ["--check"]).trim();
    const match = /^package manifests (\d+\.\d+\.\d+)$/.exec(raw);
    expect(match).not.toBeNull();
    const manifestParts = match![1].split(".").map(Number);
    const packageParts = packageVersion().split(".").map(Number);
    const cmp =
      manifestParts[0] !== packageParts[0]
        ? manifestParts[0] - packageParts[0]
        : manifestParts[1] !== packageParts[1]
          ? manifestParts[1] - packageParts[1]
          : manifestParts[2] - packageParts[2];
    expect(cmp).toBeLessThanOrEqual(0);
  });

  it("writes the given checksums and does not use :no_check", () => {
    const dmg = "a".repeat(64);
    const exe = "b".repeat(64);
    const raw = run(packageScript, [
      "--print",
      "--version",
      "0.1.8",
      "--dmg-sha256",
      dmg,
      "--exe-sha256",
      exe,
    ]);
    expect(raw).toContain(`sha256 "${dmg}"`);
    expect(raw).toContain(`"hash": "${exe}"`);
    expect(raw).toContain(`InstallerSha256: ${exe}`);
    expect(raw).not.toContain(":no_check");
    expect(raw).toContain('version "0.1.8"');
    expect(raw).toContain("Mabiao_#{version}_aarch64.dmg");
    expect(raw).toContain("Mabiao_0.1.8_x64-setup.exe");
  });
});
