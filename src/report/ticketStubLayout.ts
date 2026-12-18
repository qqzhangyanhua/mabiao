import { POSTER_FRAME_HEIGHT, offsetPackedY, splitFrameExtra } from "./posterFrame";
import { formatSourceSharePct, posterNarrativeLines, type PosterViewModel } from "./posterTypes";
import { t } from "../i18n/index";

export const TICKET_WIDTH = 720;
export const TICKET_SCALE = 2;
export const PAD_X = 64;
export const CONTENT_W = TICKET_WIDTH - PAD_X * 2;

const FACE = '"Iowan Old Style", "Times New Roman", "Songti SC", "Noto Serif SC", "STSong", serif';

export type TextMeasure = (font: string, text: string) => number;

export function ticketFont(weight: number, px: number): string {
  return `${weight} ${px}px ${FACE}`;
}

function wrapChars(measure: TextMeasure, font: string, text: string, maxWidth: number): string[] {
  const lines: string[] = [];
  let current = "";
  for (const ch of [...text]) {
    const next = current + ch;
    if (current !== "" && measure(font, next) > maxWidth) {
      lines.push(current);
      current = ch;
    } else {
      current = next;
    }
  }
  if (current !== "") {
    lines.push(current);
  }
  return lines;
}

export function wrapText(
  measure: TextMeasure,
  font: string,
  text: string,
  maxWidth: number,
): string[] {
  if (text.length === 0) {
    return [];
  }
  if (maxWidth <= 0) {
    return [text];
  }
  const tokens = text.split(/( · |\/|\s+)/).filter((token) => token.length > 0);
  const lines: string[] = [];
  let current = "";
  const flush = () => {
    if (current !== "") {
      lines.push(current);
      current = "";
    }
  };
  for (const token of tokens) {
    const next = current + token;
    if (current !== "" && measure(font, next) > maxWidth) {
      flush();
    }
    if (current === "" && measure(font, token) > maxWidth) {
      for (const piece of wrapChars(measure, font, token, maxWidth)) {
        lines.push(piece);
      }
      continue;
    }
    current += token;
  }
  flush();
  return lines.length > 0 ? lines : [text];
}

function pad2(value: string): string {
  return value.padStart(2, "0");
}

const ENGLISH_MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

function serialFrom(monthA: string, dayA: string, monthB: string, dayB: string): string {
  return `No. ${pad2(monthA)}${pad2(dayA)}-${pad2(monthB)}${pad2(dayB)}`;
}

/** 从周期文案抽出票号。中文 8月24日–8月30日、英文 Aug 10 – Aug 16, 2026 → No. MMDD-MMDD。不是新数据。 */
export function ticketSerial(rangeLabel: string): string | null {
  const zh = [...rangeLabel.matchAll(/(\d{1,2})月(\d{1,2})日/g)];
  const zhStart = zh[0];
  const zhEnd = zh[1];
  if (zhStart?.[1] && zhStart[2] && zhEnd?.[1] && zhEnd[2]) {
    return serialFrom(zhStart[1], zhStart[2], zhEnd[1], zhEnd[2]);
  }
  const en = [...rangeLabel.matchAll(/\b(Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)\s+(\d{1,2})\b/g)];
  const enStart = en[0];
  const enEnd = en[1];
  if (!enStart?.[1] || !enStart[2] || !enEnd?.[1] || !enEnd[2]) {
    return null;
  }
  const startMonth = ENGLISH_MONTHS.indexOf(enStart[1]) + 1;
  const endMonth = ENGLISH_MONTHS.indexOf(enEnd[1]) + 1;
  if (startMonth < 1 || endMonth < 1) {
    return null;
  }
  return serialFrom(String(startMonth), enStart[2], String(endMonth), enEnd[2]);
}

export type TicketStubLayout = {
  height: number;
  serial: string | null;
  numberSize: number;
  chartH: number;
  comments: { y: number; text: string }[];
  sourceLines: { y: number; text: string }[];
  y: {
    kicker: number;
    date: number;
    number: number;
    unit: number;
    comments: number | null;
    chart: number | null;
    sources: number | null;
    stats: number | null;
    footer: number;
  };
};

export const TICKET_CHART_H = 92;

export function layoutTicketStubPoster(
  data: PosterViewModel,
  measure: TextMeasure,
): TicketStubLayout {
  let numberSize = 64;
  while (
    numberSize > 44 &&
    measure(ticketFont(700, numberSize), data.totalTokensLabel) > CONTENT_W
  ) {
    numberSize -= 2;
  }

  const y = {
    kicker: 36,
    date: 68,
    number: 102,
    unit: 102 + numberSize + 12,
    comments: null as number | null,
    chart: null as number | null,
    sources: null as number | null,
    stats: null as number | null,
    footer: 0,
  };

  let cursor = y.unit + 36;
  const bodyFont = ticketFont(500, 16);
  const comments: { y: number; text: string }[] = [];
  const narrative = posterNarrativeLines(data);
  if (narrative.length > 0) {
    y.comments = cursor;
    for (const comment of narrative) {
      for (const line of wrapText(measure, bodyFont, comment, CONTENT_W)) {
        comments.push({ y: cursor, text: line });
        cursor += 24;
      }
    }
    cursor += 16;
  }

  if (data.days.length > 0) {
    y.chart = cursor;
    cursor += TICKET_CHART_H + 36;
  }

  const smallFont = ticketFont(500, 13);
  const sourceLines: { y: number; text: string }[] = [];
  if (data.sources.length > 0) {
    y.sources = cursor;
    cursor += 52;
    const line = data.sources
      .map((source) => `${t(source.label)} ${formatSourceSharePct(source.pct)}`)
      .join(" · ");
    for (const text of wrapText(measure, smallFont, line, CONTENT_W)) {
      sourceLines.push({ y: cursor, text });
      cursor += 20;
    }
    cursor += 28;
  }

  if (data.stats.length > 0) {
    y.stats = cursor;
    cursor += data.stats.length * 28 + 12;
  }

  y.footer = cursor + 8;
  const packedHeight = cursor + 44;
  const { chartExtra, gaps } = splitFrameExtra(
    packedHeight,
    4,
    y.chart == null ? 0 : 160,
  );
  const afterComments = gaps[0] ?? 0;
  const afterChart = gaps[1] ?? 0;
  const afterSources = gaps[2] ?? 0;
  const afterStats = gaps[3] ?? 0;
  if (y.chart != null) {
    y.chart += afterComments;
  }
  const afterChartBlock = afterComments + chartExtra + afterChart;
  if (y.sources != null) {
    y.sources += afterChartBlock;
  }
  if (y.stats != null) {
    y.stats += afterChartBlock + afterSources;
  }
  y.footer += afterChartBlock + afterSources + afterStats;
  return {
    height: packedHeight < POSTER_FRAME_HEIGHT ? POSTER_FRAME_HEIGHT : packedHeight,
    serial: ticketSerial(data.rangeLabel),
    numberSize,
    chartH: TICKET_CHART_H + chartExtra,
    comments,
    sourceLines: offsetPackedY(sourceLines, afterChartBlock),
    y,
  };
}
