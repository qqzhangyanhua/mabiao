import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { t } from "../i18n/index";
import { priceRowKey } from "../lib/priceCandidate";
import { normalizeAliasPrices, normalizeAliasRow } from "../lib/priceAlias";
import type { PriceEntry, PriceTable } from "../types";
import { PriceEntryRow } from "./PriceEntryRow";
import { Button } from "./ui/Button";

export function PriceConfigPanel({
  prices,
  highlightKey,
  targets,
  onChange,
  onSave,
}: {
  prices: PriceTable;
  highlightKey?: string | null;
  /** 传入时不再请求目标目录。`null` 表示目录还没加载。 */
  targets?: PriceEntry[] | null;
  onChange: (prices: PriceTable) => void;
  onSave: (prices?: PriceTable) => void | Promise<void>;
}) {
  const [fetched, setFetched] = useState<PriceEntry[] | null>(null);

  useEffect(() => {
    if (targets !== undefined) {
      return;
    }
    let alive = true;
    invoke<PriceEntry[]>("list_alias_targets")
      .then((rows) => {
        if (alive) {
          setFetched(rows);
        }
      })
      .catch(() => {
        if (alive) {
          setFetched(null);
        }
      });
    return () => {
      alive = false;
    };
  }, [targets]);

  const catalog = targets !== undefined ? targets : fetched;

  function update(index: number, patch: Partial<PriceEntry>) {
    const next = prices.prices.map((row, i) =>
      i === index ? normalizeAliasRow({ ...row, ...patch }) : row,
    );
    onChange({ prices: next });
  }

  function save() {
    const next = normalizeAliasPrices(prices);
    onChange(next);
    void Promise.resolve(onSave(next));
  }

  return (
    <section className="panel" id="settings-prices">
      <div className="panel-head">
        <div>
          <h2>{t("单价配置")}</h2>
          <p className="panel-note">{t("单价按 USD / 1M Token 填写；保存后仍按每 Token 存储。")}</p>
          <p className="panel-note">
            {t("别名行继承目标模型的单价，不另填数字。超过 8 跳、成环或目标不存在时不会计价。")}
          </p>
        </div>
        <div className="row-actions">
          <Button
            onClick={() =>
              onChange({
                prices: [
                  ...prices.prices,
                  {
                    model: "",
                    provider: null,
                    input: 0,
                    output: 0,
                    cache_read: 0,
                    cache_creation: 0,
                  },
                ],
              })
            }
          >
            {t("新增")}
          </Button>
          <Button variant="accent" onClick={save}>
            {t("保存")}
          </Button>
        </div>
      </div>
      {prices.prices.map((row, index) => (
        <PriceEntryRow
          key={index}
          row={row}
          index={index}
          highlighted={
            highlightKey != null && priceRowKey(row.model, row.provider) === highlightKey
          }
          userRows={prices.prices}
          catalog={catalog}
          onPatch={(patch) => update(index, patch)}
          onDelete={() => onChange({ prices: prices.prices.filter((_, i) => i !== index) })}
        />
      ))}
    </section>
  );
}
