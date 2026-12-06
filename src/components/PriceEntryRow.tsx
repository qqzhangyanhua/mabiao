import { useState } from "react";
import { t } from "../i18n/index";
import {
  concreteModelNames,
  hasAdvancedRates,
  inspectAlias,
  type AliasProblem,
} from "../lib/priceAlias";
import { formatPerMillionInput, parsePerMillionInput } from "../lib/priceUnits";
import type { PriceEntry } from "../types";
import { Button } from "./ui/Button";
import { Field } from "./ui/Field";

function RateField({
  label,
  value,
  onValue,
}: {
  label: string;
  value: number | undefined;
  onValue: (next: number) => void;
}) {
  return (
    <Field
      label={label}
      type="number"
      min="0"
      step="any"
      value={formatPerMillionInput(value ?? 0)}
      onChange={(event) => {
        const parsed = parsePerMillionInput(event.target.value);
        if (parsed === null) {
          return;
        }
        onValue(parsed);
      }}
    />
  );
}

function warningText(problem: AliasProblem): string {
  switch (problem) {
    case "missing":
      return t("目标不存在，这条别名不会计价");
    case "cycle":
      return t("别名成环，这条别名不会计价");
    case "too_long":
      return t("别名超过 8 跳，这条别名不会计价");
    case "empty":
      return t("请选择要继承单价的标准模型");
  }
}

function rateLine(entry: PriceEntry): string {
  const parts = [
    t("输入 ${v0}", { v0: formatPerMillionInput(entry.input) }),
    t("输出 ${v0}", { v0: formatPerMillionInput(entry.output) }),
    t("缓存读 ${v0}", { v0: formatPerMillionInput(entry.cache_read) }),
    t("缓存写 ${v0}", { v0: formatPerMillionInput(entry.cache_creation) }),
  ];
  if ((entry.cache_creation_1h ?? 0) > 0) {
    parts.push(`${t("1h 缓存写 / 1M")} ${formatPerMillionInput(entry.cache_creation_1h ?? 0)}`);
  }
  if ((entry.input_above_200k ?? 0) > 0) {
    parts.push(`${t("输入 >200k / 1M")} ${formatPerMillionInput(entry.input_above_200k ?? 0)}`);
  }
  if ((entry.output_above_200k ?? 0) > 0) {
    parts.push(`${t("输出 >200k / 1M")} ${formatPerMillionInput(entry.output_above_200k ?? 0)}`);
  }
  if ((entry.cache_read_above_200k ?? 0) > 0) {
    parts.push(`${t("缓存读 >200k / 1M")} ${formatPerMillionInput(entry.cache_read_above_200k ?? 0)}`);
  }
  if ((entry.cache_creation_above_200k ?? 0) > 0) {
    parts.push(
      `${t("缓存写 >200k / 1M")} ${formatPerMillionInput(entry.cache_creation_above_200k ?? 0)}`,
    );
  }
  if ((entry.cache_creation_1h_above_200k ?? 0) > 0) {
    parts.push(
      `${t("1h 缓存写 >200k / 1M")} ${formatPerMillionInput(entry.cache_creation_1h_above_200k ?? 0)}`,
    );
  }
  return parts.join(" / ");
}

function AdvancedRates({
  startOpen,
  row,
  onRate,
}: {
  startOpen: boolean;
  row: PriceEntry;
  onRate: (patch: Partial<PriceEntry>) => void;
}) {
  const [open, setOpen] = useState(startOpen);
  return (
    <details
      className="price-row-advanced"
      open={open}
      onToggle={(event) => setOpen(event.currentTarget.open)}
    >
      <summary>{t("高阶单价（>200k / 1h 缓存）")}</summary>
      <div className="price-row-advanced-grid">
        <RateField
          label={t("1h 缓存写 / 1M")}
          value={row.cache_creation_1h}
          onValue={(cache_creation_1h) => onRate({ cache_creation_1h })}
        />
        <RateField
          label={t("输入 >200k / 1M")}
          value={row.input_above_200k}
          onValue={(input_above_200k) => onRate({ input_above_200k })}
        />
        <RateField
          label={t("输出 >200k / 1M")}
          value={row.output_above_200k}
          onValue={(output_above_200k) => onRate({ output_above_200k })}
        />
        <RateField
          label={t("缓存读 >200k / 1M")}
          value={row.cache_read_above_200k}
          onValue={(cache_read_above_200k) => onRate({ cache_read_above_200k })}
        />
        <RateField
          label={t("缓存写 >200k / 1M")}
          value={row.cache_creation_above_200k}
          onValue={(cache_creation_above_200k) => onRate({ cache_creation_above_200k })}
        />
        <RateField
          label={t("1h 缓存写 >200k / 1M")}
          value={row.cache_creation_1h_above_200k}
          onValue={(cache_creation_1h_above_200k) => onRate({ cache_creation_1h_above_200k })}
        />
      </div>
    </details>
  );
}

export function PriceEntryRow({
  row,
  index,
  highlighted,
  userRows,
  catalog,
  onPatch,
  onDelete,
}: {
  row: PriceEntry;
  index: number;
  highlighted: boolean;
  userRows: PriceEntry[];
  catalog: PriceEntry[] | null;
  onPatch: (patch: Partial<PriceEntry>) => void;
  onDelete?: () => void;
}) {
  const alias = row.alias_of != null;
  const inspection = alias ? inspectAlias(row, userRows, catalog) : null;
  const names = concreteModelNames(userRows, catalog);
  const listId = `alias-targets-${index}`;
  const advanced = hasAdvancedRates(row);

  return (
    <div className={highlighted ? "price-row-card price-row-prefilled" : "price-row-card"}>
      <div className={alias ? "price-row price-row-alias" : "price-row"}>
        <Field
          label={t("模型")}
          placeholder={t("模型名")}
          value={row.model}
          onChange={(event) => onPatch({ model: event.target.value })}
        />
        <Field
          label={t("接口")}
          placeholder={t("可空")}
          value={row.provider ?? ""}
          onChange={(event) => onPatch({ provider: event.target.value || null })}
        />
        {alias ? null : (
          <>
            <RateField label={t("输入 / 1M")} value={row.input} onValue={(input) => onPatch({ input })} />
            <RateField
              label={t("输出 / 1M")}
              value={row.output}
              onValue={(output) => onPatch({ output })}
            />
            <RateField
              label={t("缓存读 / 1M")}
              value={row.cache_read}
              onValue={(cache_read) => onPatch({ cache_read })}
            />
            <RateField
              label={t("缓存写 / 1M")}
              value={row.cache_creation}
              onValue={(cache_creation) => onPatch({ cache_creation })}
            />
          </>
        )}
        <div className="price-row-actions">
          <Button size="sm" variant={alias ? "ghost" : "accent"} onClick={() => onPatch({ alias_of: null })}>
            {t("手工单价")}
          </Button>
          <Button
            size="sm"
            variant={alias ? "accent" : "ghost"}
            onClick={() => onPatch({ alias_of: row.alias_of?.trim() ? row.alias_of : "" })}
          >
            {t("映射为别名")}
          </Button>
          {onDelete ? (
            <Button variant="danger" className="price-row-delete" onClick={onDelete}>
              {t("删除")}
            </Button>
          ) : null}
        </div>
      </div>
      {alias ? (
        <div className="price-row-target">
          <div>
            <Field
              label={t("目标模型")}
              list={listId}
              value={row.alias_of ?? ""}
              onChange={(event) => onPatch({ alias_of: event.target.value })}
            />
            <datalist id={listId}>
              {names.map((name) => (
                <option key={name} value={name} />
              ))}
            </datalist>
          </div>
          <div>
            {inspection?.rates ? (
              <p className="price-row-readonly">
                {t("目标单价（只读）")} {rateLine(inspection.rates)}
              </p>
            ) : null}
            {inspection?.problem ? (
              <p className="panel-note tone-warn price-row-warning">{warningText(inspection.problem)}</p>
            ) : null}
          </div>
        </div>
      ) : (
        <AdvancedRates
          key={advanced ? "open" : "shut"}
          startOpen={advanced}
          row={row}
          onRate={onPatch}
        />
      )}
    </div>
  );
}
