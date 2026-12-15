import type { ViewScope } from "../hooks/usage/viewFreshness";
import type { Filter, View } from "../types";
import { filterChips, type FilterChip } from "./filterChips";
import { formatRangeLabel } from "./format";

export type LentDimensionKind = "project" | "source" | "model" | "provider";
export type LentFilterOrigin = "chart" | "rank" | "deeplink";

export type LentRangeOverride = {
  preset: string;
  from: string | null;
  to: string | null;
};

export type LentFilterPatch = {
  projects?: string[];
  sources?: string[];
  models?: string[];
  providers?: string[];
  range?: LentRangeOverride;
};

export type LentFilterState = {
  view: View;
  patch: LentFilterPatch;
  origin: LentFilterOrigin;
};

export type AnnotatedFilterChip = FilterChip & {
  lent: boolean;
};

function dimensionField(kind: LentDimensionKind): "projects" | "sources" | "models" | "providers" {
  switch (kind) {
    case "project":
      return "projects";
    case "source":
      return "sources";
    case "model":
      return "models";
    case "provider":
      return "providers";
  }
}

function sameStringList(left: readonly string[], right: readonly string[]): boolean {
  if (left.length !== right.length) {
    return false;
  }
  const other = new Set(right);
  return left.every((item) => other.has(item));
}

export function isLentPatchEmpty(patch: LentFilterPatch): boolean {
  return (
    patch.projects === undefined &&
    patch.sources === undefined &&
    patch.models === undefined &&
    patch.providers === undefined &&
    patch.range === undefined
  );
}

export function cloneLentPatch(patch: LentFilterPatch): LentFilterPatch {
  const next: LentFilterPatch = {};
  if (patch.projects !== undefined) next.projects = [...patch.projects];
  if (patch.sources !== undefined) next.sources = [...patch.sources];
  if (patch.models !== undefined) next.models = [...patch.models];
  if (patch.providers !== undefined) next.providers = [...patch.providers];
  if (patch.range !== undefined) next.range = { ...patch.range };
  return next;
}

export function mergeLentFilter(
  current: LentFilterState | null,
  view: View,
  patch: LentFilterPatch,
  origin: LentFilterOrigin,
): LentFilterState | null {
  const base = current && current.view === view ? cloneLentPatch(current.patch) : {};
  if (patch.projects !== undefined) base.projects = [...patch.projects];
  if (patch.sources !== undefined) base.sources = [...patch.sources];
  if (patch.models !== undefined) base.models = [...patch.models];
  if (patch.providers !== undefined) base.providers = [...patch.providers];
  if (patch.range !== undefined) base.range = { ...patch.range };
  if (isLentPatchEmpty(base)) {
    return null;
  }
  return { view, patch: base, origin };
}

export function effectiveViewScope(
  base: ViewScope,
  view: View,
  lent: LentFilterState | null,
): ViewScope {
  if (!lent || lent.view !== view) {
    return base;
  }
  const { patch } = lent;
  return {
    preset: patch.range ? patch.range.preset : base.preset,
    filter: {
      from: patch.range ? patch.range.from : base.filter.from,
      to: patch.range ? patch.range.to : base.filter.to,
      projects: patch.projects ?? base.filter.projects,
      sources: patch.sources ?? base.filter.sources,
      models: patch.models ?? base.filter.models,
      providers: patch.providers ?? base.filter.providers,
    },
  };
}

export function dropLentDimension(
  lent: LentFilterState | null,
  kind: LentDimensionKind,
): LentFilterState | null {
  if (!lent) {
    return null;
  }
  const field = dimensionField(kind);
  if (lent.patch[field] === undefined) {
    return lent;
  }
  const next = cloneLentPatch(lent.patch);
  delete next[field];
  return isLentPatchEmpty(next) ? null : { ...lent, patch: next };
}

export function dropLentRange(lent: LentFilterState | null): LentFilterState | null {
  if (!lent || lent.patch.range === undefined) {
    return lent;
  }
  const next = cloneLentPatch(lent.patch);
  delete next.range;
  return isLentPatchEmpty(next) ? null : { ...lent, patch: next };
}

export function dropAllLentDimensions(lent: LentFilterState | null): LentFilterState | null {
  if (!lent) {
    return null;
  }
  if (!lent.patch.range) {
    return null;
  }
  return {
    ...lent,
    patch: { range: { ...lent.patch.range } },
  };
}

export function removeLentChip(
  lent: LentFilterState | null,
  chip: FilterChip,
): LentFilterState | null {
  if (!lent) {
    return null;
  }
  const field = dimensionField(chip.kind);
  const current = lent.patch[field];
  if (current === undefined) {
    return lent;
  }
  const remaining = current.filter((item) => item !== chip.value);
  const next = cloneLentPatch(lent.patch);
  if (remaining.length === 0) {
    delete next[field];
  } else {
    next[field] = remaining;
  }
  return isLentPatchEmpty(next) ? null : { ...lent, patch: next };
}

export function isDimensionLent(
  lent: LentFilterState | null,
  view: View,
  kind: LentDimensionKind,
): boolean {
  if (!lent || lent.view !== view) {
    return false;
  }
  return lent.patch[dimensionField(kind)] !== undefined;
}

export function hasActiveLentFilter(lent: LentFilterState | null, view: View): boolean {
  return lent != null && lent.view === view && !isLentPatchEmpty(lent.patch);
}

export function lentRangeLabel(lent: LentFilterState | null, view: View): string | null {
  if (!lent || lent.view !== view || !lent.patch.range) {
    return null;
  }
  const { preset, from, to } = lent.patch.range;
  return formatRangeLabel(
    { from, to, projects: [], sources: [], models: [], providers: [] },
    preset,
  );
}

export function annotatedFilterChips(
  filter: Filter,
  view: View,
  lent: LentFilterState | null,
): AnnotatedFilterChip[] {
  return filterChips(filter).map((chip) => ({
    ...chip,
    lent: isDimensionLent(lent, view, chip.kind),
  }));
}

export function withExplicitDimension(
  filter: Filter,
  kind: LentDimensionKind,
  values: string[],
): Filter {
  const field = dimensionField(kind);
  return { ...filter, [field]: [...values] };
}

export function diffDimensionPatch(current: Filter, next: Filter): LentFilterPatch {
  const patch: LentFilterPatch = {};
  if (!sameStringList(current.projects, next.projects)) patch.projects = [...next.projects];
  if (!sameStringList(current.sources, next.sources)) patch.sources = [...next.sources];
  if (!sameStringList(current.models, next.models)) patch.models = [...next.models];
  if (!sameStringList(current.providers, next.providers)) patch.providers = [...next.providers];
  return patch;
}
