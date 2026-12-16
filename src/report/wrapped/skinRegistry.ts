import "./wrappedBase.css";
import "./wrappedVisuals.css";
import "./wrappedAspects.css";
import "./wrappedAnnual.css";
import "./wrappedAnnualCompact.css";
import "./wrappedHighlights.css";
import "./wrappedLongPoster.css";
import "./wrappedVocabulary.css";
import "./wrappedSemantic.css";
import "./wrappedMidnight.css";
import "./wrappedEditorial.css";
import "./wrappedDaylight.css";
import "./wrappedTerminal.css";

/** 开发者维护的 Wrapped 内置皮肤色板，不跟随应用主题。 */
export type WrappedSkinSwatch = {
  background: string;
  accent: string;
};

export const WRAPPED_SKINS = [
  {
    id: "wrapped-midnight",
    label: "午夜流光",
    /** 相对 `src/report/` 的样式表；CSS 门禁从注册表读这份清单。 */
    stylesheet: "wrapped/wrappedMidnight.css",
    className: "wrapped-skin-midnight",
    frameBackdrop: "#050814",
    swatch: {
      background: "#090d1f",
      accent: "#8b6cff",
    },
  },
  {
    id: "wrapped-daylight",
    label: "晨雾浅色",
    stylesheet: "wrapped/wrappedDaylight.css",
    className: "wrapped-skin-daylight",
    frameBackdrop: "#e4edf7",
    swatch: {
      background: "#f4f7fb",
      accent: "#2563eb",
    },
  },
  {
    id: "wrapped-editorial",
    label: "画报白纸",
    stylesheet: "wrapped/wrappedEditorial.css",
    className: "wrapped-skin-editorial",
    frameBackdrop: "#ece3d4",
    swatch: {
      background: "#f8f4ec",
      accent: "#c2410c",
    },
  },
  {
    id: "wrapped-terminal",
    label: "终端绿",
    stylesheet: "wrapped/wrappedTerminal.css",
    className: "wrapped-skin-terminal",
    frameBackdrop: "#030805",
    swatch: {
      background: "#060d09",
      accent: "#34d399",
    },
  },
] as const;

export type WrappedSkinId = (typeof WRAPPED_SKINS)[number]["id"];

export const DEFAULT_WRAPPED_SKIN_ID = "wrapped-midnight" satisfies WrappedSkinId;

export type WrappedSkin = {
  id: WrappedSkinId;
  label: string;
  stylesheet: string;
  className: string;
  frameBackdrop: string;
  swatch: WrappedSkinSwatch;
};

const WRAPPED_SKIN_BY_ID = new Map<string, WrappedSkin>(
  WRAPPED_SKINS.map((skin) => [skin.id, skin]),
);

export function isWrappedSkinId(value: unknown): value is WrappedSkinId {
  return typeof value === "string" && WRAPPED_SKIN_BY_ID.has(value);
}

/** 缺省、空串或未知皮肤 ID 一律回退默认午夜流光皮肤。 */
export function resolveWrappedSkinId(value: unknown): WrappedSkinId {
  return isWrappedSkinId(value) ? value : DEFAULT_WRAPPED_SKIN_ID;
}

export function resolveWrappedSkin(value: unknown): WrappedSkin {
  return WRAPPED_SKIN_BY_ID.get(resolveWrappedSkinId(value)) ?? WRAPPED_SKINS[0];
}
