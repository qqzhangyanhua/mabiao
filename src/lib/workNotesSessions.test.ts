import { describe, expect, it } from "vitest";
import type { WorkNotesSessionChoice } from "../types";
import {
  WORK_NOTES_SCENE_PRESETS,
  addSessionKeys,
  allSessionKeys,
  applyScenePreset,
  removeSessionKeys,
  scenePresetBody,
  selectedSessionRefs,
  visibleWorkNotesSessions,
  workNotesProjectOptions,
  workNotesSessionKey,
  workNotesSourceOptions,
} from "./workNotesSessions";

function choice(
  overrides: Partial<WorkNotesSessionChoice> = {},
): WorkNotesSessionChoice {
  return {
    source: "codex",
    session_id: "a",
    title: "对齐口径",
    project: "statistics",
    started_at: "2026-08-18T10:00:00+08:00",
    total_tokens: 2000,
    cached: false,
    ...overrides,
  };
}

describe("workNotesSessionKey", () => {
  it("keeps source and session id apart", () => {
    expect(workNotesSessionKey({ source: "codex", session_id: "a" })).toBe("codex\0a");
  });
});

describe("selectedSessionRefs", () => {
  it("keeps listed order and drops unchecked rows", () => {
    const sessions = [
      choice({ session_id: "a" }),
      choice({ source: "claude", session_id: "a" }),
      choice({ session_id: "b" }),
    ];
    const keys = new Set([
      workNotesSessionKey(sessions[0]),
      workNotesSessionKey(sessions[2]),
    ]);
    expect(selectedSessionRefs(sessions, keys)).toEqual([
      { source: "codex", session_id: "a" },
      { source: "codex", session_id: "b" },
    ]);
  });
});

describe("allSessionKeys", () => {
  it("covers every listed session", () => {
    const sessions = [choice({ session_id: "a" }), choice({ session_id: "b" })];
    expect(allSessionKeys(sessions).size).toBe(2);
  });
});

describe("visibleWorkNotesSessions", () => {
  const sessions = [
    choice({ session_id: "a", source: "codex", project: "statistics" }),
    choice({ session_id: "b", source: "claude", project: "statistics" }),
    choice({ session_id: "c", source: "codex", project: "other" }),
  ];

  it("filters by source and project together", () => {
    expect(visibleWorkNotesSessions(sessions, "codex", "statistics").map((item) => item.session_id)).toEqual([
      "a",
    ]);
    expect(workNotesSourceOptions(sessions)).toEqual(["claude", "codex"]);
    expect(workNotesProjectOptions(sessions)).toEqual(["other", "statistics"]);
  });

  it("selects and clears only the visible rows", () => {
    const visible = visibleWorkNotesSessions(sessions, "codex", "");
    const selected = addSessionKeys(new Set(), visible);
    const cleared = removeSessionKeys(addSessionKeys(new Set(), sessions), visible);
    expect([...selected].sort()).toEqual([
      workNotesSessionKey(sessions[0]),
      workNotesSessionKey(sessions[2]),
    ]);
    expect([...cleared]).toEqual([workNotesSessionKey(sessions[1])]);
    expect(selectedSessionRefs(visible, selected)).toEqual([
      { source: "codex", session_id: "a" },
      { source: "codex", session_id: "c" },
    ]);
  });
});

describe("scene presets", () => {
  it("fills an empty box, appends once, and follows the output language", () => {
    const weekly = WORK_NOTES_SCENE_PRESETS[0];
    expect(applyScenePreset("", scenePresetBody(weekly, "zh-CN"))).toBe(weekly.zh);
    expect(applyScenePreset("已有", scenePresetBody(weekly, "en"))).toBe(`已有\n${weekly.en}`);
    expect(applyScenePreset(`已有\n${weekly.en}`, weekly.en)).toBe(`已有\n${weekly.en}`);
    expect(WORK_NOTES_SCENE_PRESETS.map((preset) => preset.label)).toEqual([
      "周报",
      "每日站会",
      "技术复盘",
    ]);
  });
});
