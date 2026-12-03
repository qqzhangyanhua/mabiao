import { Settings } from "lucide-react";
import { useCallback, useState, type FormEvent } from "react";
import { clientFailure } from "../api/client";
import { useAuth } from "../auth";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { Empty, ErrorNote, Loading } from "../components/Feedback";
import { PageHeader } from "../components/PageHeader";
import { Button } from "../components/ui/button";
import { glassClass, panelClass } from "../components/ui/card";
import { FieldLabel, Input } from "../components/ui/input";
import { numCellClass, tableClass, thClass, theadRowClass, trClass } from "../components/ui/table";
import { useAsync, useHashRoute } from "../hooks";
import { useI18n } from "../i18n/provider";
import { cn } from "../lib/cn";
import { formatDateTime } from "../lib/format";
import {
  RATE_FIELDS,
  formatPerMillion,
  parsePerMillion,
  rateOf,
  type RateField,
} from "../lib/priceUnits";
import { hashSearch } from "../lib/query";
import type { TeamPrice } from "../api/types";

type PriceNotice =
  | { kind: "saved"; count: number }
  | { kind: "updated"; model: string; count: number }
  | { kind: "deleted"; count: number }
  | { kind: "recomputed"; count: number }
  | { kind: "refreshed"; count: number };

function modelFromHash(hash: string): string {
  return hashSearch(hash).get("model")?.trim() ?? "";
}

function blankRates(): Record<RateField, string> {
  return {
    input: "",
    output: "",
    cache_read: "0",
    cache_creation: "0",
    cache_creation_1h: "0",
    input_above_200k: "0",
    output_above_200k: "0",
    cache_read_above_200k: "0",
    cache_creation_above_200k: "0",
    cache_creation_1h_above_200k: "0",
  };
}

function ratesFromPrice(price: TeamPrice): Record<RateField, string> {
  return Object.fromEntries(RATE_FIELDS.map(([key]) => [key, formatPerMillion(rateOf(price, key))])) as Record<
    RateField,
    string
  >;
}

function ratesToBody(rates: Record<RateField, string>) {
  return Object.fromEntries(RATE_FIELDS.map(([key]) => [key, parsePerMillion(rates[key] ?? "")])) as Record<
    RateField,
    number
  >;
}

export function PricingPage() {
  const { api } = useAuth();
  const { m, locale } = useI18n();
  const p = m.pricing;
  const hash = useHashRoute();
  const load = useCallback(() => api.pricing(), [api]);
  const { data, error, loading, reload } = useAsync(load);
  const [seenHash, setSeenHash] = useState(hash);
  const [model, setModel] = useState(() => modelFromHash(hash));
  const [provider, setProvider] = useState("");
  const [rates, setRates] = useState(blankRates);
  const [editingId, setEditingId] = useState<number | null>(null);
  const [draft, setDraft] = useState(blankRates);
  const [busy, setBusy] = useState(false);
  const [formError, setFormError] = useState<Error | null>(null);
  const [notice, setNotice] = useState<PriceNotice | null>(null);
  const [pendingId, setPendingId] = useState<number | null>(null);
  const [removing, setRemoving] = useState(false);
  if (hash !== seenHash) {
    setSeenHash(hash);
    const next = modelFromHash(hash);
    if (next) setModel(next);
  }

  function setRate(key: RateField, value: string) {
    setRates((current) => ({ ...current, [key]: value }));
  }

  async function save(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setFormError(null);
    setNotice(null);
    try {
      const result = await api.setPrice({
        model: model.trim(),
        provider: provider.trim() || undefined,
        ...ratesToBody(rates),
      });
      setNotice({ kind: "saved", count: result.recomputed });
      setModel("");
      setProvider("");
      setRates(blankRates());
      reload();
    } catch (cause) {
      setFormError(clientFailure("save_failed", cause));
    } finally {
      setBusy(false);
    }
  }

  async function saveRow(price: TeamPrice) {
    setBusy(true);
    setFormError(null);
    setNotice(null);
    try {
      const result = await api.setPrice({
        model: price.model,
        provider: price.provider ?? undefined,
        ...ratesToBody(draft),
      });
      setNotice({ kind: "updated", model: price.model, count: result.recomputed });
      setEditingId(null);
      reload();
    } catch (cause) {
      setFormError(clientFailure("save_failed", cause));
    } finally {
      setBusy(false);
    }
  }

  async function remove(id: number) {
    setRemoving(true);
    setFormError(null);
    try {
      const result = await api.deletePrice(id);
      setNotice({ kind: "deleted", count: result.recomputed });
      reload();
    } catch (cause) {
      setFormError(clientFailure("delete_failed", cause));
    } finally {
      setRemoving(false);
      setPendingId(null);
    }
  }

  async function recompute() {
    setBusy(true);
    setFormError(null);
    try {
      const result = await api.recomputePricing();
      setNotice({ kind: "recomputed", count: result.recomputed });
    } catch (cause) {
      setFormError(clientFailure("recompute_failed", cause));
    } finally {
      setBusy(false);
    }
  }

  async function refreshSnapshot() {
    setBusy(true);
    setFormError(null);
    try {
      const result = await api.refreshPriceSnapshot();
      setNotice({ kind: "refreshed", count: result.recomputed });
      reload();
    } catch (cause) {
      setFormError(clientFailure("refresh_failed", cause));
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <PageHeader
        icon={<Settings size={22} strokeWidth={1.8} />}
        title={p.title}
        subtitle={p.subtitle}
        extra={
          <div className="flex gap-2">
            <Button type="button" variant="outline" size="sm" disabled={busy} onClick={() => void refreshSnapshot()}>
              {p.refresh}
            </Button>
            <Button type="button" variant="outline" size="sm" disabled={busy} onClick={() => void recompute()}>
              {p.recompute}
            </Button>
          </div>
        }
      />
      {notice && (
        <p role="status" className="text-sm text-success">
          {notice.kind === "saved" ? p.saved(notice.count)
            : notice.kind === "updated" ? p.updatedNotice(notice.model, notice.count)
            : notice.kind === "deleted" ? p.deleted(notice.count)
            : notice.kind === "recomputed" ? p.recomputed(notice.count)
            : p.refreshed(notice.count)}
        </p>
      )}
      {formError && <ErrorNote error={formError} />}
      <ConfirmDialog
        open={pendingId !== null}
        title={p.deleteTitle}
        description={p.deleteBody(data?.prices.find((price) => price.id === pendingId)?.model ?? p.modelFallback)}
        confirmLabel={p.confirm}
        busyLabel={p.busy}
        busy={removing}
        onConfirm={() => pendingId !== null && void remove(pendingId)}
        onCancel={() => setPendingId(null)}
      />
      <div className={cn(glassClass, "p-4")}>
        <form onSubmit={(event) => void save(event)} className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
          <label className="flex flex-col gap-1 text-sm">
            <FieldLabel>{p.model}</FieldLabel>
            <Input value={model} onChange={(event) => setModel(event.target.value)} required />
          </label>
          <label className="flex flex-col gap-1 text-sm">
            <FieldLabel>{p.provider}</FieldLabel>
            <Input value={provider} onChange={(event) => setProvider(event.target.value)} />
          </label>
          {RATE_FIELDS.map(([key]) => (
            <label key={key} className="flex flex-col gap-1 text-sm">
              <FieldLabel>
                {p.perMillion(p.rates[key])}
              </FieldLabel>
              <Input
                value={rates[key]}
                onChange={(event) => setRate(key, event.target.value)}
                required={key === "input" || key === "output"}
              />
            </label>
          ))}
          <div className="flex items-end">
            <Button type="submit" disabled={busy}>
              {p.save}
            </Button>
          </div>
        </form>
      </div>
      {error ? (
        <ErrorNote error={error} onRetry={reload} />
      ) : loading || !data ? (
        <Loading />
      ) : (
        <>
          <p className="text-xs text-muted-foreground">
            {p.snapshot(data.snapshot.source, data.snapshot.as_of, data.snapshot.count)}
          </p>
          {data.prices.length === 0 ? (
            <Empty>{p.empty}</Empty>
          ) : (
            <div className={cn(panelClass, "overflow-x-auto")}>
              <table className={tableClass}>
                <caption className="sr-only">{p.caption}</caption>
                <thead>
                  <tr className={theadRowClass}>
                    <th scope="col" className={`px-4 py-2 ${thClass}`}>
                      {p.model}
                    </th>
                    <th scope="col" className={`px-4 py-2 ${thClass}`}>
                      {p.providerCol}
                    </th>
                    {RATE_FIELDS.map(([key]) => (
                      <th key={key} scope="col" className={`px-4 py-2 ${numCellClass} ${thClass}`}>
                        {p.rates[key]}
                      </th>
                    ))}
                    <th scope="col" className={`px-4 py-2 ${thClass}`}>
                      {p.updated}
                    </th>
                    <th scope="col" className="px-4 py-2" />
                  </tr>
                </thead>
                <tbody>
                  {data.prices.map((price) => (
                    <tr key={price.id} className={trClass}>
                      <th scope="row" className="px-4 py-2 text-left font-normal">
                        {price.model}
                      </th>
                      <td className="px-4 py-2">{price.provider ?? "—"}</td>
                      {RATE_FIELDS.map(([key]) => (
                        <td key={key} className={`px-4 py-2 ${numCellClass}`}>
                          {editingId === price.id ? (
                            <Input
                              aria-label={`${price.model} ${p.rates[key]}`}
                              value={draft[key]}
                              onChange={(event) =>
                                setDraft((current) => ({ ...current, [key]: event.target.value }))
                              }
                            />
                          ) : (
                            formatPerMillion(rateOf(price, key))
                          )}
                        </td>
                      ))}
                      <td className="px-4 py-2">{formatDateTime(price.updated_at, locale)}</td>
                      <td className="px-4 py-2 text-right">
                        {editingId === price.id ? (
                          <button
                            type="button"
                            className="text-primary hover:underline"
                            disabled={busy}
                            onClick={() => void saveRow(price)}
                          >
                            {p.saveRow}
                          </button>
                        ) : (
                          <button
                            type="button"
                            className="mr-3 hover:underline"
                            onClick={() => {
                              setEditingId(price.id);
                              setDraft(ratesFromPrice(price));
                            }}
                          >
                            {p.edit}
                          </button>
                        )}
                        <button
                          type="button"
                          onClick={() => setPendingId(price.id)}
                          className="text-destructive hover:underline"
                        >
                          {p.remove}
                        </button>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </>
      )}
    </>
  );
}
