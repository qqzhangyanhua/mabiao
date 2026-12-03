/** 发版清单测试在 Node 里跑脚本。应用 tsconfig 没有 @types/node。 */
declare module "node:child_process" {
  export function execFileSync(
    file: string,
    args: string[],
    options: { encoding: "utf8"; env?: Record<string, string | undefined> },
  ): string;
}

declare module "node:url" {
  export function fileURLToPath(url: URL): string;
}

declare const process: {
  execPath: string;
  env: Record<string, string | undefined>;
};
