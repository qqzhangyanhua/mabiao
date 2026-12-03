import { Settings } from "lucide-react";
import { useCallback, useState, type FormEvent } from "react";
import { useAuth } from "../auth";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { Empty, ErrorNote, Loading } from "../components/Feedback";
import { PageHeader } from "../components/PageHeader";
import { Button } from "../components/ui/button";
import { glassClass, panelClass } from "../components/ui/card";
import { FieldLabel, Input } from "../components/ui/input";
import { numCellClass, tableClass, thClass, theadRowClass, trClass } from "../components/ui/table";
import { useAsync, useHashRoute } from "../hooks";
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
  const [formError, setFormError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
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
      setNotice(`已写入价目，重算了 ${result.recomputed} 条消耗记录`);
      setModel("");
      setProvider("");
      setRates(blankRates());
      reload();
    } catch (cause) {
      setFormError(cause instanceof Error ? cause.message : "保存失败");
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
      setNotice(`已更新 ${price.model}，重算了 ${result.recomputed} 条消耗记录`);
      setEditingId(null);
      reload();
    } catch (cause) {
      setFormError(cause instanceof Error ? cause.message : "保存失败");
    } finally {
      setBusy(false);
    }
  }

  async function remove(id: number) {
    setRemoving(true);
    setFormError(null);
    try {
      const result = await api.deletePrice(id);
      setNotice(`已删除，重算了 ${result.recomputed} 条`);
      reload();
    } catch (cause) {
      setFormError(cause instanceof Error ? cause.message : "删除失败");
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
      setNotice(`已全量重算 ${result.recomputed} 条`);
    } catch (cause) {
      setFormError(cause instanceof Error ? cause.message : "重算失败");
    } finally {
      setBusy(false);
    }
  }

  async function refreshSnapshot() {
    setBusy(true);
    setFormError(null);
    try {
      const result = await api.refreshPriceSnapshot();
      setNotice(`已刷新价目快照，重算了 ${result.recomputed} 条`);
      reload();
    } catch (cause) {
      setFormError(cause instanceof Error ? cause.message : "刷新快照失败");
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <PageHeader
        icon={<Settings size={22} strokeWidth={1.8} />}
        title="团队价目"
        subtitle="跨人对比费用看统一价：来源自带费用优先，其次团队价目，再是内置 LiteLLM 快照。这里按每百万 token 填，保存时换成每 token。1 小时缓存写和超过 20 万 token 的阶梯价留 0 表示未单独配置。"
        extra={
          <div className="flex gap-2">
            <Button type="button" variant="outline" size="sm" disabled={busy} onClick={() => void refreshSnapshot()}>
              刷新价目快照
            </Button>
            <Button type="button" variant="outline" size="sm" disabled={busy} onClick={() => void recompute()}>
              全量重算
            </Button>
          </div>
        }
      />
      {notice && (
        <p role="status" className="text-sm text-success">
          {notice}
        </p>
      )}
      {formError && <ErrorNote error={new Error(formError)} />}
      <ConfirmDialog
        open={pendingId !== null}
        title="删除这条团队价目？"
        description={`${
          data?.prices.find((price) => price.id === pendingId)?.model ?? "该模型"
        } 的团队价目会被删除，同名模型回落到内置快照，并重算相关消耗记录。`}
        confirmLabel="确认删除"
        busyLabel="删除中…"
        busy={removing}
        onConfirm={() => pendingId !== null && void remove(pendingId)}
        onCancel={() => setPendingId(null)}
      />
      <div className={cn(glassClass, "p-4")}>
        <form onSubmit={(event) => void save(event)} className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
          <label className="flex flex-col gap-1 text-sm">
            <FieldLabel>模型</FieldLabel>
            <Input value={model} onChange={(event) => setModel(event.target.value)} required />
          </label>
          <label className="flex flex-col gap-1 text-sm">
            <FieldLabel>提供商（可空）</FieldLabel>
            <Input value={provider} onChange={(event) => setProvider(event.target.value)} />
          </label>
          {RATE_FIELDS.map(([key, label]) => (
            <label key={key} className="flex flex-col gap-1 text-sm">
              <FieldLabel>
                {label}（每百万 token）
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
              保存价目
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
            内置快照 {data.snapshot.source} · {data.snapshot.as_of} · {data.snapshot.count} 条
          </p>
          {data.prices.length === 0 ? (
            <Empty>还没有团队价目，统一费用会走内置快照</Empty>
          ) : (
            <div className={cn(panelClass, "overflow-x-auto")}>
              <table className={tableClass}>
                <caption className="sr-only">团队价目</caption>
                <thead>
                  <tr className={theadRowClass}>
                    <th scope="col" className={`px-4 py-2 ${thClass}`}>
                      模型
                    </th>
                    <th scope="col" className={`px-4 py-2 ${thClass}`}>
                      提供商
                    </th>
                    {RATE_FIELDS.map(([, label]) => (
                      <th key={label} scope="col" className={`px-4 py-2 ${numCellClass} ${thClass}`}>
                        {label}
                      </th>
                    ))}
                    <th scope="col" className={`px-4 py-2 ${thClass}`}>
                      更新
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
                      {RATE_FIELDS.map(([key, label]) => (
                        <td key={key} className={`px-4 py-2 ${numCellClass}`}>
                          {editingId === price.id ? (
                            <Input
                              aria-label={`${price.model} ${label}`}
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
                      <td className="px-4 py-2">{formatDateTime(price.updated_at)}</td>
                      <td className="px-4 py-2 text-right">
                        {editingId === price.id ? (
                          <button
                            type="button"
                            className="text-primary hover:underline"
                            disabled={busy}
                            onClick={() => void saveRow(price)}
                          >
                            保存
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
                            编辑
                          </button>
                        )}
                        <button
                          type="button"
                          onClick={() => setPendingId(price.id)}
                          className="text-destructive hover:underline"
                        >
                          删除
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
