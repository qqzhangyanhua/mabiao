import {
  DEFAULT_REPORT_POSTER_STYLE_ID,
  resolveReportPosterStyleId,
  type ReportPosterStyleId,
} from "../report/posterStyleRegistry";
import {
  DEFAULT_WRAPPED_SKIN_ID,
  resolveWrappedSkinId,
  type WrappedSkinId,
} from "../report/wrapped/skinRegistry";

/** 本机 webview 偏好：报告视图模式、Wrapped 皮肤、卡片墙画幅、隐私打码开关与经典海报风格。不进备份，不记忆周期与 offset。 */
export const SHARE_PREFERENCE_STORAGE_KEY = "mabiao:share-preference";

export const REPORT_VIEW_MODES = ["story", "gallery", "long", "compact", "classic"] as const;
export type ReportViewMode = (typeof REPORT_VIEW_MODES)[number];
export const DEFAULT_REPORT_VIEW_MODE = "story" satisfies ReportViewMode;

export const GALLERY_ASPECT_RATIOS = ["9:16", "1:1", "16:9"] as const;
export type GalleryAspectRatio = (typeof GALLERY_ASPECT_RATIOS)[number];
export const DEFAULT_GALLERY_ASPECT_RATIO = "9:16" satisfies GalleryAspectRatio;

export type SharePreference = {
  viewMode: ReportViewMode;
  wrappedSkinId: WrappedSkinId;
  galleryAspect: GalleryAspectRatio;
  privacyMask: boolean;
  posterStyleId: ReportPosterStyleId;
};

export function defaultSharePreference(): SharePreference {
  return {
    viewMode: DEFAULT_REPORT_VIEW_MODE,
    wrappedSkinId: DEFAULT_WRAPPED_SKIN_ID,
    galleryAspect: DEFAULT_GALLERY_ASPECT_RATIO,
    privacyMask: false,
    posterStyleId: DEFAULT_REPORT_POSTER_STYLE_ID,
  };
}

function isLegacyShareKind(value: unknown): boolean {
  return value === "week" || value === "quota";
}

export function resolveReportViewMode(value: unknown): ReportViewMode {
  return value === "story" ||
    value === "gallery" ||
    value === "long" ||
    value === "compact" ||
    value === "classic"
    ? value
    : DEFAULT_REPORT_VIEW_MODE;
}

export function resolveGalleryAspect(value: unknown): GalleryAspectRatio {
  return value === "9:16" || value === "1:1" || value === "16:9"
    ? value
    : DEFAULT_GALLERY_ASPECT_RATIO;
}

export function parseSharePreference(raw: string | null): SharePreference {
  const defaults = defaultSharePreference();
  if (raw == null || raw === "") {
    return defaults;
  }
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
      return defaults;
    }
    const record = parsed as Record<string, unknown>;
    if ("kind" in record && !isLegacyShareKind(record.kind)) {
      return defaults;
    }
    return {
      viewMode: resolveReportViewMode(record.viewMode),
      wrappedSkinId: resolveWrappedSkinId(record.wrappedSkinId),
      galleryAspect: resolveGalleryAspect(record.galleryAspect),
      privacyMask: record.privacyMask === true,
      posterStyleId: resolveReportPosterStyleId(record.posterStyleId),
    };
  } catch {
    return defaults;
  }
}

export function serializeSharePreference(preference: SharePreference): string {
  return JSON.stringify({
    kind: "week",
    quotaProvider: null,
    viewMode: resolveReportViewMode(preference.viewMode),
    wrappedSkinId: resolveWrappedSkinId(preference.wrappedSkinId),
    galleryAspect: resolveGalleryAspect(preference.galleryAspect),
    privacyMask: preference.privacyMask === true,
    posterStyleId: resolveReportPosterStyleId(preference.posterStyleId),
  });
}

export function loadSharePreference(): SharePreference {
  try {
    return parseSharePreference(localStorage.getItem(SHARE_PREFERENCE_STORAGE_KEY));
  } catch {
    return defaultSharePreference();
  }
}

export function saveSharePreference(preference: SharePreference): void {
  try {
    localStorage.setItem(SHARE_PREFERENCE_STORAGE_KEY, serializeSharePreference(preference));
  } catch {
    /* quota / private mode */
  }
}
