import type { SeriesPoint } from "../types";

export type SettingsTabId = "general" | "sources" | "quota" | "pricing" | "cursor";

export type SettingsTab = {
  id: SettingsTabId;
  label: string;
  anchors: readonly string[];
};

export type { OfficialQuotaProviderId } from "./overviewLayout";

export type { SourceIconId } from "./sourceIcon";

export type TrendStats = {
  totalTokens: number;
  hasCost: boolean;
  totalCost: number;
  hasCacheSavings: boolean;
  totalCacheSavings: number;
  bucketAvg: number;
  peak: SeriesPoint | null;
  sparkTokens: number[];
  sparkCost: number[];
  sparkCacheSavings: number[];
  maxTotal: number;
};

export type TrendTableRow = {
  point: SeriesPoint;
  chronologicalIndex: number;
  shareOfTotal: number;
  periodDelta: number | null;
};
