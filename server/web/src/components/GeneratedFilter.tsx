import { Sparkles } from "lucide-react";
import { useI18n } from "../i18n/provider";
import { FilterSelect } from "./FilterSelect";

export type GeneratedFilter = "all" | "only" | "hide";

/** 传给 `Api.sessions` 的 `generatedByWorkNotes`：不过滤时为 `undefined`。 */
export function generatedParam(filter: GeneratedFilter): boolean | undefined {
  return filter === "all" ? undefined : filter === "only";
}

/** 会话列表的「码表生成」标记过滤。 */
export function GeneratedFilterSelect({
  value,
  onChange,
}: {
  value: GeneratedFilter;
  onChange: (value: GeneratedFilter) => void;
}) {
  const { m } = useI18n();
  const options: { id: GeneratedFilter; label: string }[] = [
    { id: "all", label: m.sessions.all },
    { id: "hide", label: m.sessions.hideGenerated },
    { id: "only", label: m.sessions.onlyGenerated },
  ];
  return (
    <FilterSelect
      icon={<Sparkles size={15} />}
      label={m.sessions.filter}
      value={value}
      onChange={(e) => onChange(e.target.value as GeneratedFilter)}
      className="max-w-none min-w-[9.5rem]"
    >
      {options.map((o) => (
        <option key={o.id} value={o.id}>
          {o.label}
        </option>
      ))}
    </FilterSelect>
  );
}
