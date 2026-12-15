import type { SettingsTab, SettingsTabId } from "./type";

export const SETTINGS_SCAN_PATHS_ANCHOR = "settings-scan-paths";
export const SETTINGS_TERMINAL_ANCHOR = "settings-terminal";
export const SETTINGS_OFFICIAL_QUOTA_ANCHOR = "settings-official-quota";
export const SETTINGS_BUDGET_ANCHOR = "settings-budget";
export const SETTINGS_UNPRICED_ANCHOR = "settings-unpriced";
export const REMOTE_SERVER_ANCHOR = "settings-remote-server";

export const SETTINGS_TABS: readonly SettingsTab[] = [
  {
    id: "general",
    label: "通用",
    anchors: ["settings-appearance", SETTINGS_TERMINAL_ANCHOR, "settings-overview", REMOTE_SERVER_ANCHOR],
  },
  {
    id: "sources",
    label: "数据",
    anchors: [
      SETTINGS_SCAN_PATHS_ANCHOR,
      "settings-diagnostics",
      "settings-conversation-index",
      "settings-work-notes-engines",
      "settings-backup",
    ],
  },
  {
    id: "quota",
    label: "额度",
    anchors: [SETTINGS_OFFICIAL_QUOTA_ANCHOR, "settings-custom-quota"],
  },
  {
    id: "pricing",
    label: "费用",
    anchors: [
      SETTINGS_BUDGET_ANCHOR,
      "settings-litellm",
      SETTINGS_UNPRICED_ANCHOR,
      "settings-presets",
      "settings-prices",
    ],
  },
  { id: "cursor", label: "Cursor", anchors: ["settings-cursor-account"] },
];

const HASH_ALIASES: Record<string, SettingsTabId> = {
  settings: "general",
  "settings-general": "general",
  "settings-refresh": "general",
  "settings-display": "general",
  "settings-sources": "sources",
  "settings-quota": "quota",
  "settings-pricing": "pricing",
};

const ANCHOR_TO_TAB = Object.fromEntries(
  SETTINGS_TABS.flatMap((tab) => tab.anchors.map((anchor) => [anchor, tab.id])),
) as Record<string, SettingsTabId>;

export function tabFromHash(raw: string): SettingsTabId {
  const hash = raw.replace(/^#/, "");
  return HASH_ALIASES[hash] ?? ANCHOR_TO_TAB[hash] ?? "general";
}

export function hashForTab(id: SettingsTabId): string {
  const tab = SETTINGS_TABS.find((item) => item.id === id);
  return tab?.anchors[0] ?? "settings-appearance";
}
