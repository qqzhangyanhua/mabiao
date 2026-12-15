import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { fitPosterScale } from "../lib/fitPosterScale";

type Fit = {
  scale: number;
  width: number;
  height: number;
};

/**
 * 预览缩放包在海报节点外。缩放不得加在海报根节点上，否则截图会吃到 getBoundingClientRect 的视觉尺寸。
 * - `contain`（默认）：同时按可用宽高缩放以完整放入视口（适用于单张卡片与经典海报）。
 * - `width`：仅在可用宽度窄于海报宽度时缩小，纵向保持自然滚动（适用于浓缩长图）。
 */
export function ReportPreviewFrame({
  children,
  fitMode = "contain",
}: {
  children: ReactNode;
  fitMode?: "contain" | "width";
}) {
  const frameRef = useRef<HTMLDivElement>(null);
  const scalerRef = useRef<HTMLDivElement>(null);
  const [fit, setFit] = useState<Fit | null>(null);

  useLayoutEffect(() => {
    const frame = frameRef.current;
    const scaler = scalerRef.current;
    if (!frame || !scaler) {
      return;
    }

    const posterOf = () => {
      const child = scaler.firstElementChild;
      return child instanceof HTMLElement ? child : null;
    };

    let poster: HTMLElement | null = null;
    const measure = (ro: ResizeObserver) => {
      const next = posterOf();
      if (next !== poster) {
        if (poster) {
          ro.unobserve(poster);
        }
        poster = next;
        if (poster) {
          ro.observe(poster);
        }
      }
      const width = poster?.offsetWidth ?? 0;
      const height = poster?.offsetHeight ?? 0;
      if (width <= 0 || height <= 0) {
        return;
      }
      let scale: number;
      if (fitMode === "width") {
        const availableWidth = Math.max(frame.clientWidth - 16, 0);
        if (availableWidth <= 0) {
          return;
        }
        scale = Math.min(1, availableWidth / width);
      } else {
        const availableWidth = frame.clientWidth;
        const availableHeight = frame.clientHeight;
        if (availableWidth <= 0 || availableHeight <= 0) {
          return;
        }
        scale = fitPosterScale(availableWidth, availableHeight, width, height);
      }
      setFit((prev) => {
        if (prev && prev.scale === scale && prev.width === width && prev.height === height) {
          return prev;
        }
        return { scale, width, height };
      });
    };
    const ro = new ResizeObserver(() => {
      measure(ro);
    });

    ro.observe(frame);
    const mo = new MutationObserver(() => {
      measure(ro);
    });
    mo.observe(scaler, { childList: true });
    measure(ro);

    return () => {
      ro.disconnect();
      mo.disconnect();
    };
  }, [fitMode]);

  const ready = fit != null;
  const isWidthMode = fitMode === "width";
  const frameClass = isWidthMode ? "report-long-frame" : "report-preview-frame";
  const stageBase = isWidthMode ? "report-long-stage" : "report-preview-stage";
  const scalerClass = isWidthMode ? "report-long-scaler" : "report-preview-scaler";

  return (
    <div ref={frameRef} className={frameClass}>
      <div
        className={ready ? stageBase : `${stageBase} is-pending`}
        style={ready ? { width: fit.width * fit.scale, height: fit.height * fit.scale } : undefined}
      >
        <div
          ref={scalerRef}
          className={scalerClass}
          style={ready ? { transform: `scale(${fit.scale})` } : undefined}
        >
          {children}
        </div>
      </div>
    </div>
  );
}
