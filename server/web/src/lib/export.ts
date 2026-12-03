import type {
  AccountView,
  Breakdown,
  CoverageView,
  SessionDetail,
  SessionListItem,
  SummaryResponse,
  WorkTimelineResponse,
} from "../api/types";
import { catalogOf } from "../i18n/catalog";
import type { Locale } from "../i18n/locale";
import type { CsvCell } from "./csv";
import { formatDateTime } from "./format";

function stamp(value: string | null | undefined, locale: Locale): string | null {
  if (!value) return null;
  return formatDateTime(value, locale);
}

/** 当前视图的全部拆分表。两种费用都导出，不随页面上的切换变，方便在表格里自己对照。 */
export function summaryRows(summary: SummaryResponse, locale: Locale = "zh-CN"): CsvCell[][] {
  const labels = catalogOf(locale).export.summary;
  const dimensions: [string, Breakdown[]][] = [
    [labels.day, summary.by_day],
    [labels.account, summary.by_account],
    [labels.source, summary.by_source],
    [labels.model, summary.by_model],
    [labels.project, summary.by_project],
  ];
  const rows: CsvCell[][] = [
    [
      labels.dimension,
      labels.name,
      labels.records,
      labels.sessions,
      labels.tokens,
      labels.unified,
      labels.snapshot,
      labels.unpriced,
    ],
  ];
  for (const [dimension, items] of dimensions) {
    for (const item of items) {
      rows.push([
        dimension,
        item.label,
        item.record_count,
        item.session_count,
        item.total_tokens,
        item.unified_cost,
        item.cost_snapshot,
        item.unpriced_count,
      ]);
    }
  }
  return rows;
}

export function sessionRows(sessions: SessionListItem[], locale: Locale = "zh-CN"): CsvCell[][] {
  const labels = catalogOf(locale).export.sessions;
  return [
    [
      labels.member,
      labels.device,
      labels.source,
      labels.title,
      labels.project,
      labels.model,
      labels.started,
      labels.ended,
      labels.events,
      labels.pushed,
      labels.speed,
      labels.ttft,
    ],
    ...sessions.map((session) => [
      session.account,
      session.device_name,
      session.source,
      session.title,
      session.project_name ?? session.project,
      session.model,
      stamp(session.started_at, locale),
      stamp(session.ended_at, locale),
      session.event_count,
      stamp(session.pushed_at, locale),
      session.tokens_per_second ?? null,
      session.ttft_ms ?? null,
    ]),
  ];
}

export function timelineRows(timeline: WorkTimelineResponse, locale: Locale = "zh-CN"): CsvCell[][] {
  const labels = catalogOf(locale).export.timeline;
  return [
    [
      labels.day,
      labels.member,
      labels.title,
      labels.source,
      labels.project,
      labels.model,
      labels.start,
      labels.end,
      labels.tokens,
      labels.unified,
      labels.snapshot,
    ],
    ...timeline.days.flatMap((day) =>
      day.segments.map((segment) => [
        day.day,
        segment.account,
        segment.title,
        segment.source,
        segment.project_name ?? segment.project,
        segment.model,
        stamp(segment.start, locale),
        stamp(segment.end, locale),
        segment.total_tokens,
        segment.unified_cost,
        segment.cost_snapshot,
      ]),
    ),
  ];
}

export function memberRows(
  accounts: AccountView[],
  coverage: CoverageView[],
  locale: Locale = "zh-CN",
): CsvCell[][] {
  const copy = catalogOf(locale);
  const labels = copy.export.members;
  const byId = new Map(coverage.map((row) => [row.account_id, row]));
  return [
    [labels.account, labels.role, labels.status, labels.devices, labels.lastPush, labels.covered],
    ...accounts.map((account) => {
      const row = byId.get(account.id);
      return [
        account.account,
        account.role === "admin" ? copy.role.admin : copy.role.member,
        account.active ? copy.status.active : copy.status.inactive,
        row?.device_count ?? 0,
        stamp(row?.last_push_at, locale),
        row?.covered_through ?? null,
      ];
    }),
  ];
}

export function sessionsAsJson(sessions: SessionListItem[], locale: Locale = "zh-CN"): string {
  const labels = catalogOf(locale).export.sessions;
  return JSON.stringify(
    sessions.map((session) => ({
      [labels.member]: session.account,
      [labels.device]: session.device_name,
      [labels.source]: session.source,
      [labels.title]: session.title,
      [labels.project]: session.project_name ?? session.project,
      [labels.model]: session.model,
      [labels.started]: stamp(session.started_at, locale),
      [labels.ended]: stamp(session.ended_at, locale),
      [labels.events]: session.event_count,
      [labels.pushed]: stamp(session.pushed_at, locale),
      [labels.speed]: session.tokens_per_second ?? null,
      [labels.ttft]: session.ttft_ms ?? null,
    })),
    null,
    2,
  );
}

export function sessionDetailRows(detail: SessionDetail, locale: Locale = "zh-CN"): CsvCell[][] {
  const labels = catalogOf(locale).export.detail;
  const session = detail.session;
  const fields: [string, CsvCell][] = [
    [labels.member, session.account],
    [labels.source, session.source],
    [labels.title, session.title],
    [labels.project, session.project_name ?? session.project],
    [labels.model, session.model],
    [labels.device, session.device_name],
    [labels.started, stamp(session.started_at, locale)],
    [labels.ended, stamp(session.ended_at, locale)],
    [labels.events, session.event_count],
    [labels.redactions, detail.redaction_count],
  ];
  return [[labels.field, labels.value], ...fields];
}

export function toMarkdown(rows: CsvCell[][]): string {
  const header = rows[0] ?? [];
  const line = (cells: CsvCell[]) =>
    `| ${cells.map((cell) => String(cell ?? "").replace(/\|/g, "\\|").replace(/\r?\n/g, " ")).join(" | ")} |`;
  const rule = `| ${header.map(() => "---").join(" | ")} |`;
  return [line(header), rule, ...rows.slice(1).map(line)].join("\n") + "\n";
}

export function downloadText(filename: string, text: string, type: string): void {
  const blob = new Blob([text], { type });
  const url = URL.createObjectURL(blob);
  const link = document.createElement("a");
  link.href = url;
  link.download = filename;
  link.click();
  URL.revokeObjectURL(url);
}
