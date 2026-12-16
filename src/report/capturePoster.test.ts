import { afterEach, describe, expect, it, vi } from "vitest";
import { composeFramedPng } from "./capturePoster";

describe("composeFramedPng", () => {
  const originalImage = globalThis.Image;
  const originalDocument = globalThis.document;

  afterEach(() => {
    vi.restoreAllMocks();
    Object.defineProperty(globalThis, "Image", {
      configurable: true,
      value: originalImage,
    });
    Object.defineProperty(globalThis, "document", {
      configurable: true,
      value: originalDocument,
    });
  });

  it("composites a rounded PNG onto an opaque backdrop canvas with 2x padding and soft shadow", async () => {
    class MockImage {
      naturalWidth = 1080;
      naturalHeight = 1920;
      width = 1080;
      height = 1920;
      onload: (() => void) | null = null;
      onerror: (() => void) | null = null;
      set src(_value: string) {
        queueMicrotask(() => this.onload?.());
      }
    }
    Object.defineProperty(globalThis, "Image", {
      configurable: true,
      value: MockImage,
    });

    const fillRect = vi.fn();
    const drawImage = vi.fn();
    const save = vi.fn();
    const restore = vi.fn();
    const ctx = {
      fillStyle: "",
      shadowColor: "",
      shadowBlur: 0,
      shadowOffsetX: 0,
      shadowOffsetY: 0,
      fillRect,
      drawImage,
      save,
      restore,
    };

    const fakeCanvas = {
      width: 0,
      height: 0,
      getContext: vi.fn(() => ctx),
      toDataURL: vi.fn(() => "data:image/png;base64,FRAMED"),
    };
    Object.defineProperty(globalThis, "document", {
      configurable: true,
      value: {
        createElement: vi.fn((tagName: string) =>
          tagName === "canvas" ? (fakeCanvas as unknown as HTMLCanvasElement) : null,
        ),
      },
    });

    const result = await composeFramedPng("data:image/png;base64,RAW", "#e4edf7", 24);
    expect(result).toBe("data:image/png;base64,FRAMED");
    // 24px 逻辑边距按 2x 导出换算为 48px
    expect(fakeCanvas.width).toBe(1080 + 96);
    expect(fakeCanvas.height).toBe(1920 + 96);
    expect(ctx.fillStyle).toBe("#e4edf7");
    expect(fillRect).toHaveBeenCalledWith(0, 0, 1176, 2016);
    expect(drawImage).toHaveBeenCalledWith(expect.any(MockImage), 48, 48);
    expect(ctx.shadowBlur).toBeGreaterThan(0);
    expect(save).toHaveBeenCalledTimes(1);
    expect(restore).toHaveBeenCalledTimes(1);
  });
});
