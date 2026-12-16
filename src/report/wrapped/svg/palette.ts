import type { WrappedSkinId } from "../skinRegistry";

/** 纯矢量 SVG 皮肤色板（与 wrappedMidnight / wrappedEditorial / wrappedTerminal 严格对齐，零 DOM/CSS 依赖）。 */
export type WrappedSvgPalette = {
  id: WrappedSkinId;
  bg: string;
  fg: string;
  soft: string;
  muted: string;
  accent: string;
  accentFg: string;
  accentSecondary: string;
  accentSecondaryBg: string;
  accentSecondaryBorder: string;
  pos: string;
  posBg: string;
  neg: string;
  negBg: string;
  titleFg: string;
  tableHeadBg: string;
  tablePeakBg: string;
  panel: string;
  chipBg: string;
  line: string;
  border: string;
  track: string;
  pillBg: string;
  pillBorder: string;
  cursorBg: string;
  cursorBorder: string;
  personaGradStart: string;
  personaGradEnd: string;
  clockGradStart: string;
  clockGradEnd: string;
  glowPrimary: string;
  glowSecondary: string;
  bar: string;
  barPeak: string;
  barZero: string;
  heat: readonly [string, string, string, string, string];
  circPeak: string;
  circQuiet: string;
  fontDisplay: string;
  fontBody: string;
  cardRadius: number;
  panelRadius: number;
  kickerPrefix: string;
  terminalDots: boolean;
};

const PALETTES: Record<WrappedSkinId, WrappedSvgPalette> = {
  "wrapped-midnight": {
    id: "wrapped-midnight",
    bg: "#080c1c",
    fg: "#eef3ff",
    soft: "#c7d4eb",
    muted: "#8b9bb8",
    accent: "#8b6cff",
    accentFg: "#c8b6ff",
    accentSecondary: "#22d3ee",
    accentSecondaryBg: "rgba(34, 211, 238, 0.14)",
    accentSecondaryBorder: "rgba(34, 211, 238, 0.34)",
    pos: "#34d399",
    posBg: "rgba(52, 211, 153, 0.16)",
    neg: "#fb7185",
    negBg: "rgba(251, 113, 133, 0.16)",
    titleFg: "#dce6ff",
    tableHeadBg: "rgba(139, 108, 255, 0.12)",
    tablePeakBg: "rgba(34, 211, 238, 0.07)",
    panel: "rgba(18, 26, 48, 0.84)",
    chipBg: "rgba(25, 36, 66, 0.88)",
    line: "rgba(148, 163, 210, 0.16)",
    border: "rgba(139, 108, 255, 0.28)",
    track: "rgba(148, 163, 210, 0.14)",
    pillBg: "rgba(139, 108, 255, 0.18)",
    pillBorder: "rgba(139, 108, 255, 0.36)",
    cursorBg: "rgba(34, 211, 238, 0.08)",
    cursorBorder: "rgba(34, 211, 238, 0.34)",
    personaGradStart: "rgba(139, 108, 255, 0.24)",
    personaGradEnd: "rgba(34, 211, 238, 0.1)",
    clockGradStart: "rgba(22, 31, 62, 0.92)",
    clockGradEnd: "rgba(11, 16, 36, 0.96)",
    glowPrimary: "rgba(139, 108, 255, 0.32)",
    glowSecondary: "rgba(34, 211, 238, 0.18)",
    bar: "#8b6cff",
    barPeak: "#22d3ee",
    barZero: "rgba(148, 163, 210, 0.16)",
    heat: [
      "rgba(148, 163, 210, 0.12)",
      "rgba(139, 108, 255, 0.34)",
      "rgba(139, 108, 255, 0.58)",
      "rgba(99, 148, 255, 0.82)",
      "#22d3ee",
    ],
    circPeak: "#22d3ee",
    circQuiet: "rgba(148, 163, 210, 0.32)",
    fontDisplay: "'SF Pro Display', 'PingFang SC', 'Noto Sans SC', -apple-system, sans-serif",
    fontBody: "'SF Pro Text', 'PingFang SC', 'Noto Sans SC', -apple-system, sans-serif",
    cardRadius: 26,
    panelRadius: 16,
    kickerPrefix: "",
    terminalDots: false,
  },
  "wrapped-daylight": {
    id: "wrapped-daylight",
    bg: "#f4f7fb",
    fg: "#0f172a",
    soft: "#334155",
    muted: "#64748b",
    accent: "#2563eb",
    accentFg: "#1d4ed8",
    accentSecondary: "#0d9488",
    accentSecondaryBg: "rgba(13, 148, 136, 0.1)",
    accentSecondaryBorder: "rgba(13, 148, 136, 0.3)",
    pos: "#15803d",
    posBg: "rgba(21, 128, 61, 0.11)",
    neg: "#dc2626",
    negBg: "rgba(220, 38, 38, 0.1)",
    titleFg: "#1e293b",
    tableHeadBg: "rgba(37, 99, 235, 0.07)",
    tablePeakBg: "rgba(13, 148, 136, 0.07)",
    panel: "#ffffff",
    chipBg: "#eef3fa",
    line: "#dce5f1",
    border: "#cbd8ea",
    track: "#e2e8f0",
    pillBg: "#e0ecff",
    pillBorder: "#bfdbfe",
    cursorBg: "#edf7f6",
    cursorBorder: "#99d6cf",
    personaGradStart: "#ffffff",
    personaGradEnd: "#e7f0ff",
    clockGradStart: "#ffffff",
    clockGradEnd: "#eaf2ff",
    glowPrimary: "rgba(37, 99, 235, 0.12)",
    glowSecondary: "rgba(13, 148, 136, 0.1)",
    bar: "#2563eb",
    barPeak: "#0d9488",
    barZero: "#dce5f1",
    heat: ["#e5edf6", "#bfdbfe", "#60a5fa", "#2563eb", "#0d9488"],
    circPeak: "#2563eb",
    circQuiet: "#cbd5e1",
    fontDisplay: "'SF Pro Display', 'PingFang SC', 'Noto Sans SC', -apple-system, sans-serif",
    fontBody: "'SF Pro Text', 'PingFang SC', 'Noto Sans SC', -apple-system, sans-serif",
    cardRadius: 26,
    panelRadius: 16,
    kickerPrefix: "",
    terminalDots: false,
  },
  "wrapped-editorial": {
    id: "wrapped-editorial",
    bg: "#f8f4ec",
    fg: "#181411",
    soft: "#3c342d",
    muted: "#70655a",
    accent: "#c2410c",
    accentFg: "#9a3412",
    accentSecondary: "#0f766e",
    accentSecondaryBg: "rgba(15, 118, 110, 0.1)",
    accentSecondaryBorder: "rgba(15, 118, 110, 0.3)",
    pos: "#15803d",
    posBg: "rgba(21, 128, 61, 0.12)",
    neg: "#b91c1c",
    negBg: "rgba(185, 28, 28, 0.11)",
    titleFg: "#2c241d",
    tableHeadBg: "rgba(194, 65, 12, 0.07)",
    tablePeakBg: "rgba(15, 118, 110, 0.06)",
    panel: "#fffdf9",
    chipBg: "#f2ebe0",
    line: "#dfd5c5",
    border: "#d2c4b0",
    track: "#e6ddce",
    pillBg: "#fae9de",
    pillBorder: "#e5b79c",
    cursorBg: "#f3efe7",
    cursorBorder: "#b8a894",
    personaGradStart: "#fffdf9",
    personaGradEnd: "#f5e8dc",
    clockGradStart: "#fffdf9",
    clockGradEnd: "#f3e6d8",
    glowPrimary: "rgba(194, 65, 12, 0.08)",
    glowSecondary: "rgba(212, 105, 54, 0.06)",
    bar: "#181411",
    barPeak: "#c2410c",
    barZero: "#dfd5c5",
    heat: ["#ebe3d6", "#f2c8b0", "#e69870", "#d46936", "#9a3412"],
    circPeak: "#c2410c",
    circQuiet: "#c7bba9",
    fontDisplay: "'Songti SC', 'STSong', 'Noto Serif SC', Georgia, serif",
    fontBody: "'SF Pro Text', 'PingFang SC', 'Noto Sans SC', -apple-system, sans-serif",
    cardRadius: 24,
    panelRadius: 12,
    kickerPrefix: "",
    terminalDots: false,
  },
  "wrapped-terminal": {
    id: "wrapped-terminal",
    bg: "#060d09",
    fg: "#d9ffe7",
    soft: "#9ce6be",
    muted: "#5fa07d",
    accent: "#34d399",
    accentFg: "#6ee7b7",
    accentSecondary: "#fbbf24",
    accentSecondaryBg: "rgba(251, 191, 36, 0.12)",
    accentSecondaryBorder: "rgba(251, 191, 36, 0.36)",
    pos: "#6ee7b7",
    posBg: "rgba(52, 211, 153, 0.16)",
    neg: "#fb923c",
    negBg: "rgba(251, 146, 60, 0.16)",
    titleFg: "#a7f3d0",
    tableHeadBg: "rgba(52, 211, 153, 0.11)",
    tablePeakBg: "rgba(251, 191, 36, 0.08)",
    panel: "rgba(11, 24, 17, 0.9)",
    chipBg: "rgba(15, 34, 24, 0.94)",
    line: "rgba(52, 211, 153, 0.22)",
    border: "rgba(52, 211, 153, 0.4)",
    track: "rgba(52, 211, 153, 0.14)",
    pillBg: "rgba(52, 211, 153, 0.14)",
    pillBorder: "rgba(52, 211, 153, 0.44)",
    cursorBg: "rgba(16, 185, 129, 0.08)",
    cursorBorder: "rgba(110, 231, 183, 0.4)",
    personaGradStart: "rgba(16, 44, 30, 0.92)",
    personaGradEnd: "rgba(7, 19, 13, 0.96)",
    clockGradStart: "rgba(12, 30, 21, 0.94)",
    clockGradEnd: "rgba(5, 13, 9, 0.98)",
    glowPrimary: "rgba(52, 211, 153, 0.16)",
    glowSecondary: "rgba(16, 185, 129, 0.1)",
    bar: "#22c55e",
    barPeak: "#6ee7b7",
    barZero: "rgba(52, 211, 153, 0.16)",
    heat: [
      "rgba(52, 211, 153, 0.1)",
      "rgba(34, 197, 94, 0.34)",
      "rgba(34, 197, 94, 0.58)",
      "rgba(52, 211, 153, 0.82)",
      "#6ee7b7",
    ],
    circPeak: "#6ee7b7",
    circQuiet: "rgba(95, 160, 125, 0.34)",
    fontDisplay: "'SF Mono', 'JetBrains Mono', Menlo, Consolas, monospace",
    fontBody: "'SF Mono', 'JetBrains Mono', 'PingFang SC', 'Noto Sans SC', monospace",
    cardRadius: 20,
    panelRadius: 10,
    kickerPrefix: "> ",
    terminalDots: true,
  },
};

export function svgPaletteFor(skinId: WrappedSkinId): WrappedSvgPalette {
  return PALETTES[skinId] ?? PALETTES["wrapped-midnight"];
}
