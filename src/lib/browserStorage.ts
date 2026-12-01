/** 解析可用的浏览器 `localStorage`；在无存储环境或访问抛错时返回 `null`。 */
export function resolveBrowserStorage(storage?: Storage | null): Storage | null {
  if (storage !== undefined) {
    return storage;
  }
  try {
    return typeof localStorage !== "undefined" ? localStorage : null;
  } catch {
    return null;
  }
}
