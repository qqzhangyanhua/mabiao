import { describe, expect, it } from "vitest";
import { countSourceLines, MAX_STYLE_FILE_LINES } from "../lib/cssStructure";
import {
  collectPosterCssCoverage,
  WRAPPED_ANNUAL_STYLESHEET,
  WRAPPED_ANNUAL_COMPACT_STYLESHEET,
  WRAPPED_ASPECTS_STYLESHEET,
  WRAPPED_BASE_STYLESHEET,
  WRAPPED_HIGHLIGHTS_STYLESHEET,
  WRAPPED_LONG_POSTER_STYLESHEET,
  WRAPPED_SEMANTIC_STYLESHEET,
  WRAPPED_VISUALS_STYLESHEET,
  WRAPPED_VOCABULARY_STYLESHEET,
} from "./posterCssCoverage";
import {
  extractCssImports,
  findExportedComponentFile,
  inspectPosterCss,
  parseCssCustomPropertyNames,
  stripCssComments,
} from "./posterCssGuard";
import { WORK_NOTES_POSTER_STYLES } from "../workNotes/posterStyleRegistry";
import { REPORT_POSTER_STYLES } from "./posterStyleRegistry";
import { WRAPPED_SKINS } from "./wrapped/skinRegistry";

const APP_TOKENS = parseCssCustomPropertyNames(`
:root {
  --bg: #070b16;
  --purple: #8b6cff;
  --muted: #8b97ab;
}
`);

describe("inspectPosterCss", () => {
  it("allows color-mix and backdrop-filter on weekly report styles", () => {
    const css = `.glass {
  background: color-mix(in srgb, #ffffff 18%, transparent);
  backdrop-filter: blur(18px);
  -webkit-backdrop-filter: blur(18px);
}`;
    expect(inspectPosterCss(css, APP_TOKENS)).toEqual([]);
  });

  it("rejects stylesheet @import on weekly report styles even when glass effects are present", () => {
    const css = `@import "../styles.css";
.glass { background: color-mix(in srgb, #fff 20%, transparent); }`;
    const issues = inspectPosterCss(css, APP_TOKENS);
    expect(issues.map((issue) => issue.kind)).toEqual(["stylesheet_import", "main_stylesheet_reuse"]);
  });

  it("rejects a hypothetical new style that points at the app stylesheet tree without @import", () => {
    const css = `.glass { background-image: url("./styles/base/tokens.css"); }`;
    expect(inspectPosterCss(css, APP_TOKENS).map((issue) => issue.kind)).toEqual([
      "main_stylesheet_reuse",
    ]);
  });

  it("rejects a hypothetical new style that reuses app tokens", () => {
    const css = `.neon { color: var(--purple); background: var(--bg); }`;
    expect(inspectPosterCss(css, APP_TOKENS).map((issue) => issue.kind)).toEqual([
      "main_stylesheet_reuse",
    ]);
  });

  it("does not treat poster-local tokens as app-token reuse", () => {
    const css = `.report-poster { background: var(--rp-bg); color: var(--rp-fg); }`;
    expect(inspectPosterCss(css, APP_TOKENS)).toEqual([]);
  });

  it("ignores forbidden tokens that only appear inside comments", () => {
    const css = `/* @import "../styles.css"; color-mix(); backdrop-filter: blur(1px); */
.report-poster { color: #fff; }`;
    expect(stripCssComments(css)).not.toMatch(/@import/);
    expect(inspectPosterCss(css, APP_TOKENS)).toEqual([]);
  });

  it("rejects external network URLs while allowing inline data URIs", () => {
    const remote = `.wrapped-card { background-image: url("https://cdn.example.com/bg.png"); }`;
    const protocolRelative = `.wrapped-card { background-image: url(//cdn.example.com/bg.png); }`;
    const dataUri = `.wrapped-card { background-image: url("data:image/svg+xml,%3Csvg/%3E"); }`;
    expect(inspectPosterCss(remote, APP_TOKENS).map((issue) => issue.kind)).toEqual([
      "external_resource",
    ]);
    expect(inspectPosterCss(protocolRelative, APP_TOKENS).map((issue) => issue.kind)).toEqual([
      "external_resource",
    ]);
    expect(inspectPosterCss(dataUri, APP_TOKENS)).toEqual([]);
  });
});

describe("poster CSS coverage", () => {
  it("extracts CSS imports and locates exported style components", () => {
    expect(extractCssImports('import "./poster.css";\nexport function DarkAnalyticsPoster() {}')).toEqual([
      "./poster.css",
    ]);
    expect(
      findExportedComponentFile(
        [{ path: "darkAnalyticsPoster.tsx", source: "export function DarkAnalyticsPoster() {}" }],
        "DarkAnalyticsPoster",
      ),
    ).toBe("darkAnalyticsPoster.tsx");
  });

  it("covers every registered weekly report style plus spike CSS", () => {
    const coverage = collectPosterCssCoverage();
    expect(coverage.errors, JSON.stringify(coverage.errors)).toEqual([]);
    expect(coverage.appTokenNames).toContain("bg");
    expect(coverage.appTokenNames).toContain("purple");

    const names = coverage.files.map((file) => file.name);
    expect(names).toContain("spike.css");
    for (const style of REPORT_POSTER_STYLES) {
      expect(names, `missing CSS for ${style.id}`).toContain(style.stylesheet);
    }

    const weekly = coverage.files.filter((file) => file.kind === "weekly-report");
    expect(weekly.length).toBeGreaterThanOrEqual(REPORT_POSTER_STYLES.length);
  });

  it("covers every registered work notes style", () => {
    const coverage = collectPosterCssCoverage();
    expect(coverage.errors, JSON.stringify(coverage.errors)).toEqual([]);

    const names = coverage.files.map((file) => file.name);
    for (const style of WORK_NOTES_POSTER_STYLES) {
      expect(names, `missing CSS for ${style.id}`).toContain(style.stylesheet);
    }

    const notes = coverage.files.filter((file) => file.kind === "work-notes");
    expect(notes.length).toBeGreaterThanOrEqual(WORK_NOTES_POSTER_STYLES.length);
  });

  it("covers every registered wrapped skin and base stylesheet", () => {
    const coverage = collectPosterCssCoverage();
    expect(coverage.errors, JSON.stringify(coverage.errors)).toEqual([]);

    const names = coverage.files.map((file) => file.name);
    expect(names).toContain(WRAPPED_BASE_STYLESHEET);
    expect(names).toContain(WRAPPED_VISUALS_STYLESHEET);
    expect(names).toContain(WRAPPED_ASPECTS_STYLESHEET);
    expect(names).toContain(WRAPPED_ANNUAL_STYLESHEET);
    expect(names).toContain(WRAPPED_ANNUAL_COMPACT_STYLESHEET);
    expect(names).toContain(WRAPPED_HIGHLIGHTS_STYLESHEET);
    expect(names).toContain(WRAPPED_LONG_POSTER_STYLESHEET);
    expect(names).toContain(WRAPPED_VOCABULARY_STYLESHEET);
    expect(names).toContain(WRAPPED_SEMANTIC_STYLESHEET);
    for (const skin of WRAPPED_SKINS) {
      expect(names, `missing CSS for ${skin.id}`).toContain(skin.stylesheet);
    }

    const wrapped = coverage.files.filter((file) => file.kind === "wrapped");
    expect(wrapped.length).toBeGreaterThanOrEqual(WRAPPED_SKINS.length + 6);
  });

  it("enforces isolation and 400-line ceiling on every covered file", () => {
    const coverage = collectPosterCssCoverage();
    expect(coverage.errors).toEqual([]);

    for (const file of coverage.files) {
      expect(file.source.length, file.name).toBeGreaterThan(0);
      const issues = inspectPosterCss(file.source, coverage.appTokenNames);
      expect(issues, file.name).toEqual([]);
      expect(countSourceLines(file.source), `${file.name} exceeds ${MAX_STYLE_FILE_LINES} lines`).toBeLessThanOrEqual(
        MAX_STYLE_FILE_LINES,
      );
    }
  });
});
