import { invoke } from "@tauri-apps/api/core";
import { t } from "../i18n/index";

/** 把海报 PNG data URL 交给后端写入系统剪贴板。不落盘。 */
export async function copyReportImage(dataUrl: string): Promise<void> {
  const comma = dataUrl.indexOf(",");
  if (comma < 0) {
    throw new Error(t("截图结果不是 PNG data URL"));
  }
  const base64 = dataUrl.slice(comma + 1);
  if (!base64) {
    throw new Error(t("截图结果为空"));
  }
  try {
    await invoke("copy_image_to_clipboard", { base64 });
  } catch (error: unknown) {
    const message = error instanceof Error ? error.message : String(error);
    if (message.includes("另存 PNG") || /clipboard/i.test(message)) {
      throw new Error(t("写入剪贴板失败，请改用「另存 PNG」"), { cause: error });
    }
    if (error instanceof Error) {
      throw error;
    }
    throw new Error(message, { cause: error });
  }
}
