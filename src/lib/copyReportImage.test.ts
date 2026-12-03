import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setActiveLocale } from "../i18n/runtime";

const invokeMock = vi.fn<(...args: unknown[]) => Promise<unknown>>();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

const { copyReportImage } = await import("./copyReportImage");

describe("copyReportImage", () => {
  beforeEach(() => {
    invokeMock.mockReset();
  });

  afterEach(() => {
    setActiveLocale("zh-CN");
  });

  it("strips the data URL prefix before invoking copy_image_to_clipboard", async () => {
    invokeMock.mockResolvedValueOnce(undefined);
    await copyReportImage("data:image/png;base64,AAAA");
    expect(invokeMock).toHaveBeenCalledWith("copy_image_to_clipboard", { base64: "AAAA" });
  });

  it("rejects a payload that is not a data URL", async () => {
    await expect(copyReportImage("AAAA")).rejects.toThrow("截图结果不是 PNG data URL");
    expect(invokeMock).not.toHaveBeenCalled();
  });

  it("rejects an empty PNG payload", async () => {
    await expect(copyReportImage("data:image/png;base64,")).rejects.toThrow("截图结果为空");
    expect(invokeMock).not.toHaveBeenCalled();
  });

  it("points a clipboard write failure at Save PNG as", async () => {
    invokeMock.mockRejectedValueOnce(new Error("写入剪贴板失败，请改用「另存 PNG」（busy）"));
    await expect(copyReportImage("data:image/png;base64,AAAA")).rejects.toThrow(
      "写入剪贴板失败，请改用「另存 PNG」",
    );

    setActiveLocale("en");
    invokeMock.mockRejectedValueOnce(new Error("clipboard busy"));
    await expect(copyReportImage("data:image/png;base64,AAAA")).rejects.toThrow(
      "Could not write the clipboard image. Use Save PNG as instead.",
    );
  });

  it("leaves decode errors unchanged", async () => {
    invokeMock.mockRejectedValueOnce(new Error("无法解码海报 PNG：不是 PNG"));
    await expect(copyReportImage("data:image/png;base64,AAAA")).rejects.toThrow(
      "无法解码海报 PNG：不是 PNG",
    );
  });
});
