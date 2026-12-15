import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { REPORT_POSTER_STYLES } from "../report/posterStyleRegistry";
import { WRAPPED_SKINS } from "../report/wrapped/skinRegistry";
import {
  defaultSharePreference,
  loadSharePreference,
  parseSharePreference,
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
  it("defaults to story mode, wrapped-midnight skin, privacyMask off, and dark-analytics classic style", () => {
    expect(defaultSharePreference()).toEqual({
      viewMode: "story",
      wrappedSkinId: "wrapped-midnight",
      privacyMask: false,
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

  it("remains backward compatible with legacy payloads containing only posterStyleId and legacy kind", () => {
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
  });

  it("reads every registered classic poster style and wrapped skin", () => {
    for (const style of REPORT_POSTER_STYLES) {
      expect(
        parseSharePreference(JSON.stringify({ kind: "week", posterStyleId: style.id }))
          .posterStyleId,
      ).toBe(style.id);
    }
    for (const skin of WRAPPED_SKINS) {
      expect(
        parseSharePreference(JSON.stringify({ viewMode: "classic", wrappedSkinId: skin.id })),
      ).toEqual({
        ...defaultSharePreference(),
        viewMode: "classic",
        wrappedSkinId: skin.id,
      });
    }
  });

  it("falls back safely for unknown viewMode, wrappedSkinId, privacyMask, or posterStyleId", () => {
    expect(
      parseSharePreference(
        JSON.stringify({
          kind: "week",
          viewMode: "unknown-view",
          wrappedSkinId: "neon-custom",
          privacyMask: "yes",
          posterStyleId: "not-a-style",
        }),
      ),
    ).toEqual(defaultSharePreference());
  });
});

describe("serializeSharePreference", () => {
  it("writes viewMode, wrappedSkinId, privacyMask, and posterStyleId without ever persisting period or offset", () => {
    const pref: SharePreference = {
      viewMode: "classic",
      wrappedSkinId: "wrapped-editorial",
      privacyMask: true,
      posterStyleId: "light-glass",
    };
    const serialized = serializeSharePreference(pref);
    expect(JSON.parse(serialized)).toEqual({
      kind: "week",
      quotaProvider: null,
      viewMode: "classic",
      wrappedSkinId: "wrapped-editorial",
      privacyMask: true,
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
      const preference: SharePreference = {
        viewMode: "story",
        wrappedSkinId: skin.id,
        privacyMask: skin.id === "wrapped-terminal",
        posterStyleId: "ink-wash",
      };
      expect(parseSharePreference(serializeSharePreference(preference))).toEqual(preference);
    }
  });

  it("loads stored preferences from localStorage and persists updates", () => {
    expect(loadSharePreference()).toEqual(defaultSharePreference());

    const saved: SharePreference = {
      viewMode: "classic",
      wrappedSkinId: "wrapped-terminal",
      privacyMask: true,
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
