import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { REPORT_POSTER_STYLES } from "../report/posterStyleRegistry";
import { WRAPPED_SKINS } from "../report/wrapped/skinRegistry";
import {
  defaultSharePreference,
  displayShareSignature,
  GALLERY_ASPECT_RATIOS,
  loadSharePreference,
  MAX_SHARE_SIGNATURE_LENGTH,
  parseSharePreference,
  REPORT_VIEW_MODES,
  sanitizeShareSignature,
  saveSharePreference,
  SHARE_PREFERENCE_STORAGE_KEY,
  serializeSharePreference,
  type SharePreference,
} from "./sharePreference";

function installMemoryStorage() {
  const store = new Map<string, string>();
  const memory: Storage = {
    get length() {
      return store.size;
    },
    clear() {
      store.clear();
    },
    getItem(key) {
      return store.get(key) ?? null;
    },
    key(index) {
      return [...store.keys()][index] ?? null;
    },
    removeItem(key) {
      store.delete(key);
    },
    setItem(key, value) {
      store.set(key, value);
    },
  };
  Object.defineProperty(globalThis, "localStorage", {
    configurable: true,
    value: memory,
  });
}

describe("parseSharePreference", () => {
  it("defaults to story mode, wrapped-midnight skin, 9:16 gallery aspect, privacyMask off, and dark-analytics classic style", () => {
    expect(REPORT_VIEW_MODES).toEqual(["story", "gallery", "long", "compact", "classic"]);
    expect(GALLERY_ASPECT_RATIOS).toEqual(["9:16", "3:4", "1:1", "16:9"]);
    expect(defaultSharePreference()).toEqual({
      viewMode: "story",
      wrappedSkinId: "wrapped-midnight",
      galleryAspect: "9:16",
      privacyMask: false,
      hideCost: false,
      pngBackdrop: false,
      signature: "",
      posterStyleId: "dark-analytics",
    });
    expect(parseSharePreference(null)).toEqual(defaultSharePreference());
    expect(parseSharePreference("")).toEqual(defaultSharePreference());
    expect(parseSharePreference("{")).toEqual(defaultSharePreference());
    expect(parseSharePreference("[]")).toEqual(defaultSharePreference());
    expect(parseSharePreference('"quota"')).toEqual(defaultSharePreference());
  });

  it("defaults when kind is unknown", () => {
    expect(parseSharePreference(JSON.stringify({ kind: "template" }))).toEqual(
      defaultSharePreference(),
    );
  });

  it("remains backward compatible with legacy payloads containing only posterStyleId, legacy kind, or missing galleryAspect", () => {
    expect(
      parseSharePreference(
        JSON.stringify({ kind: "quota", quotaProvider: "custom:abc", posterStyleId: "fuse-bead" }),
      ),
    ).toEqual({
      ...defaultSharePreference(),
      posterStyleId: "fuse-bead",
    });
    expect(parseSharePreference(JSON.stringify({ kind: "week", quotaProvider: "cursor" }))).toEqual(
      defaultSharePreference(),
    );
    expect(
      parseSharePreference(
        JSON.stringify({
          viewMode: "story",
          wrappedSkinId: "wrapped-editorial",
          privacyMask: true,
          posterStyleId: "light-glass",
        }),
      ),
    ).toEqual({
      viewMode: "story",
      wrappedSkinId: "wrapped-editorial",
      galleryAspect: "9:16",
      privacyMask: true,
      hideCost: false,
      pngBackdrop: false,
      signature: "",
      posterStyleId: "light-glass",
    });
  });

  it("reads every registered viewMode, galleryAspect, classic poster style, and wrapped skin", () => {
    for (const viewMode of REPORT_VIEW_MODES) {
      expect(parseSharePreference(JSON.stringify({ viewMode })).viewMode).toBe(viewMode);
    }
    for (const galleryAspect of GALLERY_ASPECT_RATIOS) {
      expect(parseSharePreference(JSON.stringify({ galleryAspect })).galleryAspect).toBe(
        galleryAspect,
      );
    }
    for (const style of REPORT_POSTER_STYLES) {
      expect(
        parseSharePreference(JSON.stringify({ kind: "week", posterStyleId: style.id }))
          .posterStyleId,
      ).toBe(style.id);
    }
    for (const skin of WRAPPED_SKINS) {
      expect(
        parseSharePreference(
          JSON.stringify({ viewMode: "gallery", galleryAspect: "16:9", wrappedSkinId: skin.id }),
        ),
      ).toEqual({
        ...defaultSharePreference(),
        viewMode: "gallery",
        galleryAspect: "16:9",
        wrappedSkinId: skin.id,
      });
    }
  });

  it("falls back safely for unknown viewMode, galleryAspect, wrappedSkinId, privacyMask, or posterStyleId", () => {
    expect(
      parseSharePreference(
        JSON.stringify({
          kind: "week",
          viewMode: "unknown-view",
          galleryAspect: "4:3",
          wrappedSkinId: "neon-custom",
          privacyMask: "yes",
          hideCost: "yes",
          pngBackdrop: "yes",
          signature: 12345,
          posterStyleId: "not-a-style",
        }),
      ),
    ).toEqual(defaultSharePreference());
  });

  it("sanitizes, trims, and caps optional personal signature safely", () => {
    expect(displayShareSignature("   ")).toBeNull();
    expect(displayShareSignature("  @dev\n\tteam  ")).toBe("@dev team");
    const overlong = `@${"码".repeat(MAX_SHARE_SIGNATURE_LENGTH + 10)}`;
    expect(Array.from(sanitizeShareSignature(overlong))).toHaveLength(MAX_SHARE_SIGNATURE_LENGTH);
    expect(
      parseSharePreference(JSON.stringify({ signature: `  ${overlong}  ` })).signature,
    ).toHaveLength(MAX_SHARE_SIGNATURE_LENGTH - 2);
  });
});

describe("serializeSharePreference", () => {
  it("writes viewMode, wrappedSkinId, galleryAspect, privacyMask, hideCost, signature, and posterStyleId without ever persisting period or offset", () => {
    const pref: SharePreference = {
      viewMode: "long",
      wrappedSkinId: "wrapped-editorial",
      galleryAspect: "3:4",
      privacyMask: true,
      hideCost: true,
      pngBackdrop: true,
      signature: " @yanhua ",
      posterStyleId: "light-glass",
    };
    const serialized = serializeSharePreference(pref);
    expect(JSON.parse(serialized)).toEqual({
      kind: "week",
      quotaProvider: null,
      viewMode: "long",
      wrappedSkinId: "wrapped-editorial",
      galleryAspect: "3:4",
      privacyMask: true,
      hideCost: true,
      pngBackdrop: true,
      signature: "@yanhua",
      posterStyleId: "light-glass",
    });
    expect(serialized).not.toContain("offset");
    expect(serialized).not.toContain("period");
    expect(serialized).not.toContain("includeCurrent");
  });
});

describe("share preference round-trip", () => {
  beforeEach(() => {
    installMemoryStorage();
  });

  afterEach(() => {
    localStorage.clear();
  });

  it("preserves all preference fields through serialize and parse", () => {
    for (const skin of WRAPPED_SKINS) {
      for (const galleryAspect of GALLERY_ASPECT_RATIOS) {
        const preference: SharePreference = {
          viewMode: "gallery",
          wrappedSkinId: skin.id,
          galleryAspect,
          privacyMask: skin.id === "wrapped-terminal",
          hideCost: skin.id === "wrapped-editorial",
          pngBackdrop: skin.id === "wrapped-daylight",
          signature: skin.id === "wrapped-midnight" ? "@alice" : "",
          posterStyleId: "ink-wash",
        };
        expect(parseSharePreference(serializeSharePreference(preference))).toEqual(preference);
      }
    }
  });

  it("loads stored preferences from localStorage and persists updates", () => {
    expect(loadSharePreference()).toEqual(defaultSharePreference());

    const saved: SharePreference = {
      viewMode: "long",
      wrappedSkinId: "wrapped-daylight",
      galleryAspect: "3:4",
      privacyMask: true,
      hideCost: true,
      pngBackdrop: true,
      signature: "@mabiao",
      posterStyleId: "bauhaus-print",
    };
    saveSharePreference(saved);
    expect(loadSharePreference()).toEqual(saved);

    localStorage.setItem(
      SHARE_PREFERENCE_STORAGE_KEY,
      JSON.stringify({ kind: "week", posterStyleId: "unknown-style" }),
    );
    expect(loadSharePreference()).toEqual(defaultSharePreference());
  });
});
