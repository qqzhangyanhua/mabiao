import { t } from "../i18n/index";

function waitTwoFrames(): Promise<void> {
  return new Promise((resolve) => {
    requestAnimationFrame(() => {
      requestAnimationFrame(() => resolve());
    });
  });
}

function isPosterCanvas(node: Element | null): node is HTMLCanvasElement {
  return (
    node != null && typeof HTMLCanvasElement !== "undefined" && node instanceof HTMLCanvasElement
  );
}

export type CapturePosterOptions = {
  /** 实色外框衬底色；传入后为 PNG 补齐不透明外框与柔和投影，保留圆角并防止社媒黑角/白边。 */
  backdropColor?: string | null;
  /** 外框逻辑边距（px，默认 24，按 2× 导出换算）。 */
  framePadding?: number;
};

function isDarkHexColor(color: string): boolean {
  const match = /^#([0-9a-f]{6})$/i.exec(color.trim());
  if (!match) {
    return false;
  }
  const hex = match[1];
  const r = parseInt(hex.slice(0, 2), 16);
  const g = parseInt(hex.slice(2, 4), 16);
  const b = parseInt(hex.slice(4, 6), 16);
  return 0.299 * r + 0.587 * g + 0.114 * b < 128;
}

function loadImage(dataUrl: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => resolve(img);
    img.onerror = () => reject(new Error(t("截图结果为空")));
    img.src = dataUrl;
  });
}

export async function composeFramedPng(
  rawDataUrl: string,
  backdropColor: string,
  framePadding = 24,
): Promise<string> {
  const img = await loadImage(rawDataUrl);
  const width = img.naturalWidth || img.width;
  const height = img.naturalHeight || img.height;
  if (width <= 0 || height <= 0) {
    return rawDataUrl;
  }
  const pad = Math.max(0, Math.round(framePadding * 2));
  const canvas = document.createElement("canvas");
  canvas.width = width + pad * 2;
  canvas.height = height + pad * 2;
  const ctx = canvas.getContext("2d");
  if (!ctx) {
    return rawDataUrl;
  }
  ctx.fillStyle = backdropColor;
  ctx.fillRect(0, 0, canvas.width, canvas.height);
  if (pad > 0) {
    ctx.save();
    ctx.shadowColor = isDarkHexColor(backdropColor)
      ? "rgba(0, 0, 0, 0.44)"
      : "rgba(15, 23, 42, 0.16)";
    ctx.shadowBlur = 32;
    ctx.shadowOffsetX = 0;
    ctx.shadowOffsetY = 10;
    ctx.drawImage(img, pad, pad);
    ctx.restore();
  } else {
    ctx.drawImage(img, 0, 0);
  }
  const framed = canvas.toDataURL("image/png");
  return framed && framed !== "data:," ? framed : rawDataUrl;
}

/**
 * 把海报节点截成 PNG data URL。
 * canvas 海报（构成 / 旧报 / 水墨 / 票据 / 拼豆 / 混凝土）直接导出位图，foreignObject 拿不到画布像素；其余风格仍用 foreignObject。
 * 调用方负责传入海报根节点；空结果视为失败，不静默返回。
 */
export async function capturePoster(
  node: HTMLElement,
  options?: CapturePosterOptions,
): Promise<string> {
  await document.fonts.ready;
  await waitTwoFrames();
  const canvas = node.querySelector("[data-poster-canvas]");
  let dataUrl: string;
  if (isPosterCanvas(canvas)) {
    dataUrl = canvas.toDataURL("image/png");
    if (!dataUrl || dataUrl === "data:,") {
      throw new Error(t("截图结果为空"));
    }
  } else {
    const width = node.offsetWidth;
    const height = node.offsetHeight;
    const { domToPng } = await import("modern-screenshot");
    dataUrl = await domToPng(node, {
      scale: 2,
      // 预览父级可能有 transform:scale。必须传布局尺寸，库默认走 getBoundingClientRect 会把缩放算进去。
      ...(width > 0 && height > 0 ? { width, height } : {}),
      backgroundColor: null,
      features: {
        copyScrollbar: false,
        fixSvgXmlDecode: true,
      },
    });
    if (!dataUrl) {
      throw new Error(t("截图结果为空"));
    }
  }
  if (options?.backdropColor) {
    return composeFramedPng(dataUrl, options.backdropColor, options.framePadding);
  }
  return dataUrl;
}
