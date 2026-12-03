import type { WorkNotesSessionChoice, WorkNotesSessionRef } from "../types";
import { workNotesLanguage } from "./workNotesPreference";

export function workNotesSessionKey(session: {
  source: string;
  session_id: string;
}): string {
  return `${session.source}\0${session.session_id}`;
}

export function selectedSessionRefs(
  sessions: WorkNotesSessionChoice[],
  keys: ReadonlySet<string>,
): WorkNotesSessionRef[] {
  return sessions
    .filter((session) => keys.has(workNotesSessionKey(session)))
    .map((session) => ({
      source: session.source,
      session_id: session.session_id,
    }));
}

export function allSessionKeys(sessions: WorkNotesSessionChoice[]): Set<string> {
  return new Set(sessions.map(workNotesSessionKey));
}

export function visibleWorkNotesSessions(
  sessions: WorkNotesSessionChoice[],
  source: string,
  project: string,
): WorkNotesSessionChoice[] {
  return sessions.filter((session) => {
    if (source !== "" && session.source !== source) {
      return false;
    }
    if (project !== "" && session.project !== project) {
      return false;
    }
    return true;
  });
}

export function workNotesSourceOptions(sessions: WorkNotesSessionChoice[]): string[] {
  return uniqueSorted(sessions.map((session) => session.source));
}

export function workNotesProjectOptions(sessions: WorkNotesSessionChoice[]): string[] {
  return uniqueSorted(sessions.map((session) => session.project).filter((project) => project !== ""));
}

export function addSessionKeys(
  current: ReadonlySet<string>,
  sessions: WorkNotesSessionChoice[],
): Set<string> {
  const next = new Set(current);
  for (const session of sessions) {
    next.add(workNotesSessionKey(session));
  }
  return next;
}

export function removeSessionKeys(
  current: ReadonlySet<string>,
  sessions: WorkNotesSessionChoice[],
): Set<string> {
  const next = new Set(current);
  for (const session of sessions) {
    next.delete(workNotesSessionKey(session));
  }
  return next;
}

export type WorkNotesScenePreset = {
  id: string;
  label: string;
  zh: string;
  en: string;
};

export const WORK_NOTES_SCENE_PRESETS: readonly WorkNotesScenePreset[] = [
  {
    id: "weekly",
    label: "周报",
    zh: "按周报写：先讲这段时间的主线，再列完成、未完成和风险，少写过程。",
    en: "Write it as a weekly report: lead with the main thread, then done, not done, and risks. Skip play-by-play.",
  },
  {
    id: "standup",
    label: "每日站会",
    zh: "按每日站会写：每个项目只留完成了什么、接下来做什么、卡在哪里，每条一句话。",
    en: "Write it as a daily standup: for each project, one sentence each for done, next, and blockers.",
  },
  {
    id: "retro",
    label: "技术复盘",
    zh: "按技术复盘写：讲清问题、原因、改动和剩余风险，不要记流水账。",
    en: "Write it as a technical retro: problem, cause, change, and remaining risk. No status diary.",
  },
];

export function scenePresetBody(
  preset: WorkNotesScenePreset,
  language: string,
): string {
  return workNotesLanguage(language) === "en" ? preset.en : preset.zh;
}

export function applyScenePreset(current: string, preset: string): string {
  if (current.includes(preset)) {
    return current;
  }
  if (current.trim() === "") {
    return preset;
  }
  return `${current.replace(/\s+$/, "")}\n${preset}`;
}

function uniqueSorted(values: string[]): string[] {
  return [...new Set(values)].sort((left, right) => left.localeCompare(right));
}
