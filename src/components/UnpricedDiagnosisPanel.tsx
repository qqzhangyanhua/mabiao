import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { formatTokens, humanStatus } from "../lib/format";
import { prefillAliasPrice, prefillCandidatePrice, priceRowKey } from "../lib/priceCandidate";
import { formatPerMillionInput } from "../lib/priceUnits";
import type { PriceEntry, PriceTable, UnpricedGroupDto } from "../types";
import { EmptyState } from "./EmptyState";
import { SourceLabel } from "./SourceIcon";
import { Button } from "./ui/Button";
import { t } from "../i18n/index";

function providerLabel(provider: string): string {
  return provider || t("（未标注）");
}

function formatCalibers(entry: PriceEntry): string {
  return [
    t("输入 ${v0}", { v0: formatPerMillionInput(entry.input) }),
    t("输出 ${v0}", { v0: formatPerMillionInput(entry.output) }),
    t("缓存读 ${v0}", { v0: formatPerMillionInput(entry.cache_read) }),
    t("缓存写 ${v0}", { v0: formatPerMillionInput(entry.cache_creation) }),
  ].join(" / ");
}

function CandidateCell({
  group,
  onDraft,
}: {
  group: UnpricedGroupDto;
  onDraft: (group: UnpricedGroupDto, candidate: PriceEntry, mode: "alias" | "manual") => void;
}) {
  const candidate = group.candidate;
  if (!candidate) {
    return <p className="unpriced-candidate-miss">{t("快照里没有签名兼容的条目，可在下方价目表手填。")}</p>;
  }
  const fromSnapshot = candidate.origin !== "user";
  return (
    <div className="unpriced-candidate">
      <p className="unpriced-candidate-match">
        {t("匹配")} {candidate.model}
        {candidate.model !== group.model ? t("（名称不同）") : null}
      </p>
      <p className={fromSnapshot ? "unpriced-candidate-origin" : "unpriced-candidate-origin user"}>
        {fromSnapshot
          ? t("来自 LiteLLM 价目快照，不是你自己配的单价")
          : t("来自已有用户价目的签名兼容条目，不是精确匹配")}
      </p>
      <p className="unpriced-candidate-price">{formatCalibers(candidate)} {t("每百万 Token")}</p>
      <p className="panel-note tone-warn unpriced-candidate-warn">
        {t("签名匹配可能对上 flavor 不同的邻居，单价往往不一样。请核对后再保存。")}</p>
      <div className="row-actions">
        <Button size="sm" variant="accent" onClick={() => onDraft(group, candidate, "alias")}>
          {t("映射为别名（推荐）")}
        </Button>
        <Button size="sm" onClick={() => onDraft(group, candidate, "manual")}>
          {t("预填手改")}
        </Button>
      </div>
    </div>
  );
}

function GroupTable({
  rows,
  showModel,
  showCandidate,
  onDraft,
}: {
  rows: UnpricedGroupDto[];
  showModel: boolean;
  showCandidate: boolean;
  onDraft?: (group: UnpricedGroupDto, candidate: PriceEntry, mode: "alias" | "manual") => void;
}) {
  return (
    <div className="table-scroll">
      <table>
        <thead>
          <tr>
            {showModel ? <th>{t("模型")}</th> : null}
            <th>{t("接口")}</th>
            <th>{t("来源")}</th>
            <th>Token</th>
            <th>{t("记录")}</th>
            {showCandidate ? <th>{t("快照候选")}</th> : null}
          </tr>
        </thead>
        <tbody>
          {rows.map((row) => (
            <tr key={`${row.model}\u001f${row.provider}`}>
              {showModel ? <td>{row.model}</td> : null}
              <td>{providerLabel(row.provider)}</td>
              <td>
                <div className="unpriced-sources">
                  {row.sources.map((source) => (
                    <SourceLabel key={source} source={source} size={14} />
                  ))}
                </div>
              </td>
              <td>{formatTokens(row.total_tokens)}</td>
              <td>{formatTokens(row.record_count)}</td>
              {showCandidate && onDraft ? (
                <td>
                  <CandidateCell group={row} onDraft={onDraft} />
                </td>
              ) : null}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

export function UnpricedDiagnosisPanel({
  prices,
  onChange,
  onPrefillHighlight,
}: {
  prices: PriceTable;
  onChange: (prices: PriceTable) => void;
  onPrefillHighlight: (key: string) => void;
}) {
  const [groups, setGroups] = useState<UnpricedGroupDto[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [prefillNote, setPrefillNote] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    invoke<UnpricedGroupDto[]>("get_unpriced_diagnosis")
      .then((rows) => {
        if (alive) {
          setGroups(rows);
        }
      })
      .catch((err: unknown) => {
        if (alive) {
          setError(humanStatus(err));
        }
      });
    return () => {
      alive = false;
    };
  }, []);

  const pricable = groups?.filter((row) => row.reason === "pricable") ?? [];
  const structural = groups?.filter((row) => row.reason === "structurally_unbillable") ?? [];

  function draft(group: UnpricedGroupDto, candidate: PriceEntry, mode: "alias" | "manual") {
    onChange({
      prices:
        mode === "alias"
          ? prefillAliasPrice(prices.prices, group, candidate)
          : prefillCandidatePrice(prices.prices, group, candidate),
    });
    onPrefillHighlight(priceRowKey(group.model, group.provider || null));
    setPrefillNote(
      mode === "alias"
        ? t("已把 {v0} 预填成别名草稿，尚未写入价目文件。请核对后点保存。", { v0: group.model })
        : t("已把 {v0} 的单价预填成手工草稿，尚未写入价目文件。请核对后点保存。", { v0: group.model }),
    );
    document.getElementById("settings-prices")?.scrollIntoView({ block: "start" });
  }

  return (
    <section className="panel" id="settings-unpriced">
      <div className="panel-head">
        <div>
          <h2>{t("未定价诊断")}</h2>
          <p className="panel-note">
            {t("全库范围，不跟随分析页的时间、来源、模型或项目筛选，因此数量可能与拆分页「单价未配置」KPI 不一致。补单价是一次性全局配置；可补区若有 LiteLLM 价目快照的签名候选，可以预填成别名草稿或手工草稿，确认保存后才会写入，没有全部套用。")}</p>
        </div>
      </div>
      {error ? (
        <p className="panel-note tone-danger" role="alert">
          {error}
        </p>
      ) : null}
      {prefillNote ? <p className="panel-note tone-ok">{prefillNote}</p> : null}
      {groups === null && !error ? <p className="panel-note">{t("正在读取全库未定价分组…")}</p> : null}

      <div className="unpriced-zone">
        <h3>{t("可补单价")}</h3>
        <p className="panel-note">
          {t("模型名非空，但精确查价未命中。候选来自 LiteLLM 价目快照，不是你自己配的单价；可以预填成别名草稿或手工草稿，每一条都要单独确认，没有「全部套用」。手填后保存，这一区可以清零。")}</p>
        {groups !== null && pricable.length === 0 ? (
          <EmptyState
            compact
            icon="check"
            title={t("可补单价已全部配齐")}
            hint={t("有模型名的消耗记录现在都能算出费用。")}
          />
        ) : null}
        {pricable.length > 0 ? (
          <GroupTable rows={pricable} showModel showCandidate onDraft={draft} />
        ) : null}
      </div>

      <div className="unpriced-zone">
        <h3>{t("结构上无法计费")}</h3>
        <p className="panel-note">
          {t("本机消耗记录没有模型名（Factory / droid 就是这种）。价目表以模型名为键，没有按 接口计价的路径，补单价也算不出费用。")}</p>
        {groups !== null && structural.length === 0 ? (
          <p className="panel-note">{t("当前没有无模型名的消耗记录。")}</p>
        ) : null}
        {structural.length > 0 ? (
          <GroupTable rows={structural} showModel={false} showCandidate={false} />
        ) : null}
      </div>
    </section>
  );
}
