import { invoke } from "@tauri-apps/api/core";
import { useEffect, useMemo, useRef, useState } from "react";
import { Icon } from "../icons";
import { t } from "../i18n/index";
import { consumeEscape } from "../lib/escapeShortcut";
import { humanStatus } from "../lib/format";
import {
  applyCandidateToDraft,
  matchUnpricedCandidate,
  normalizeInlineTarget,
  removeInlinePrice,
  resolveInlinePriceDraft,
  upsertInlinePrice,
  type InlinePriceTarget,
} from "../lib/inlinePrice";
import { normalizeAliasRow } from "../lib/priceAlias";
import { formatPerMillionInput } from "../lib/priceUnits";
import type { PriceEntry, PriceTable, UnpricedGroupDto } from "../types";
import { PriceEntryRow } from "./PriceEntryRow";
import { Button } from "./ui/Button";

function formatCandidateRates(entry: PriceEntry): string {
  return [
    t("输入 ${v0}", { v0: formatPerMillionInput(entry.input) }),
    t("输出 ${v0}", { v0: formatPerMillionInput(entry.output) }),
    t("缓存读 ${v0}", { v0: formatPerMillionInput(entry.cache_read) }),
    t("缓存写 ${v0}", { v0: formatPerMillionInput(entry.cache_creation) }),
  ].join(" / ");
}

export function InlinePriceDialog({
  target,
  loadPrices,
  onSavePrices,
  onClose,
  aliasTargets,
  unpricedGroups,
}: {
  target: InlinePriceTarget;
  loadPrices: () => Promise<PriceTable>;
  onSavePrices: (prices: PriceTable) => Promise<void>;
  onClose: () => void;
  aliasTargets?: PriceEntry[] | null;
  unpricedGroups?: UnpricedGroupDto[] | null;
}) {
  const titleId = "inline-price-dialog-title";
  const normalizedTarget = useMemo(() => normalizeInlineTarget(target), [target]);
  const [table, setTable] = useState<PriceTable | null>(null);
  const [existingIndex, setExistingIndex] = useState<number | null>(null);
  const [draft, setDraft] = useState<PriceEntry>(() => ({
    model: normalizedTarget.model,
    provider: normalizedTarget.provider,
    input: 0,
    output: 0,
    cache_read: 0,
    cache_creation: 0,
  }));
  const [fetchedCatalog, setFetchedCatalog] = useState<PriceEntry[] | null>(null);
  const [fetchedGroups, setFetchedGroups] = useState<UnpricedGroupDto[] | null>(null);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const savingRef = useRef(false);
  const onCloseRef = useRef(onClose);

  useEffect(() => {
    savingRef.current = saving;
    onCloseRef.current = onClose;
  });

  useEffect(() => {
    const previousFocus =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;

    function onDocKeyDown(event: KeyboardEvent) {
      if (consumeEscape(event) && !savingRef.current) {
        onCloseRef.current();
      }
    }
    document.addEventListener("keydown", onDocKeyDown, true);
    return () => {
      document.removeEventListener("keydown", onDocKeyDown, true);
      if (previousFocus?.isConnected) {
        previousFocus.focus();
      }
    };
  }, []);

  useEffect(() => {
    let alive = true;
    const loadCatalog =
      aliasTargets !== undefined
        ? Promise.resolve(aliasTargets)
        : invoke<PriceEntry[]>("list_alias_targets").catch(() => null);
    const loadGroups =
      unpricedGroups !== undefined
        ? Promise.resolve(unpricedGroups)
        : invoke<UnpricedGroupDto[]>("get_unpriced_diagnosis").catch(() => null);

    void Promise.all([loadPrices(), loadCatalog, loadGroups])
      .then(([loadedTable, loadedCatalog, loadedGroups]) => {
        if (!alive) {
          return;
        }
        const resolved = resolveInlinePriceDraft(loadedTable, target);
        setTable(loadedTable);
        setExistingIndex(resolved.existingIndex);
        setDraft(resolved.entry);
        setFetchedCatalog(loadedCatalog);
        setFetchedGroups(loadedGroups);
        setError(null);
      })
      .catch((caught: unknown) => {
        if (alive) {
          setError(humanStatus(caught));
        }
      })
      .finally(() => {
        if (alive) {
          setLoading(false);
        }
      });

    return () => {
      alive = false;
    };
  }, [target, loadPrices, aliasTargets, unpricedGroups]);

  const catalog = aliasTargets !== undefined ? aliasTargets : fetchedCatalog;
  const groups = unpricedGroups !== undefined ? unpricedGroups : fetchedGroups;
  const matchedGroup = useMemo(
    () => (groups ? matchUnpricedCandidate(groups, { model: draft.model, provider: draft.provider }) : null),
    [groups, draft.model, draft.provider],
  );
  const previewRows = useMemo(
    () => (table ? upsertInlinePrice(table, draft, existingIndex).prices : [draft]),
    [table, draft, existingIndex],
  );

  function patchDraft(patch: Partial<PriceEntry>) {
    setDraft((current) => normalizeAliasRow({ ...current, ...patch }));
    setError(null);
  }

  function applyCandidate(mode: "alias" | "manual") {
    if (!matchedGroup?.candidate) {
      return;
    }
    setDraft((current) => applyCandidateToDraft(current, matchedGroup.candidate!, mode));
    setError(null);
  }

  async function handleSave() {
    if (!table || draft.model.trim() === "") {
      return;
    }
    setSaving(true);
    setError(null);
    try {
      const next = upsertInlinePrice(table, draft, existingIndex);
      await onSavePrices(next);
      onClose();
    } catch (caught: unknown) {
      setError(humanStatus(caught));
    } finally {
      setSaving(false);
    }
  }

  async function handleRemove() {
    if (!table || existingIndex === null) {
      return;
    }
    setSaving(true);
    setError(null);
    try {
      const next = removeInlinePrice(table, existingIndex);
      await onSavePrices(next);
      onClose();
    } catch (caught: unknown) {
      setError(humanStatus(caught));
    } finally {
      setSaving(false);
    }
  }

  return (
    <div
      className="conversation-summary-backdrop"
      data-testid="inline-price-backdrop"
      onClick={(event) => {
        if (event.target === event.currentTarget && !saving) {
          onClose();
        }
      }}
    >
      <div
        className="conversation-summary-dialog inline-price-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
      >
        <header>
          <div>
            <h3 id={titleId}>
              {t("设置单价")} · {normalizedTarget.model}
            </h3>
            <p className="panel-note">
              {t("复用用户价目与别名映射配置；保存后立即刷新当前页费用统计。")}
            </p>
          </div>
          <Button
            variant="icon"
            disabled={saving}
            aria-label={t("关闭单价设置")}
            onClick={onClose}
          >
            <Icon name="close" size={14} />
          </Button>
        </header>

        {error ? (
          <p className="conversation-summary-error" role="alert">
            {error}
          </p>
        ) : null}

        {loading ? (
          <p className="panel-note">{t("正在读取当前价目配置…")}</p>
        ) : (
          <div className="inline-price-body">
            {matchedGroup?.candidate ? (
              <div className="inline-price-candidate">
                <div className="inline-price-candidate-copy">
                  <strong>
                    {t("快照候选")}：{matchedGroup.candidate.model}
                  </strong>
                  <span>
                    {formatCandidateRates(matchedGroup.candidate)} {t("每百万 Token")}
                  </span>
                </div>
                <div className="row-actions">
                  <Button
                    size="sm"
                    variant="accent"
                    disabled={saving}
                    onClick={() => applyCandidate("alias")}
                  >
                    {t("映射为别名（推荐）")}
                  </Button>
                  <Button size="sm" disabled={saving} onClick={() => applyCandidate("manual")}>
                    {t("预填手改")}
                  </Button>
                </div>
              </div>
            ) : null}

            <PriceEntryRow
              row={draft}
              index={0}
              highlighted={false}
              userRows={previewRows}
              catalog={catalog}
              onPatch={patchDraft}
            />
          </div>
        )}

        <footer>
          {existingIndex !== null && !loading ? (
            <Button
              variant="danger"
              size="sm"
              className="inline-price-delete"
              disabled={saving}
              onClick={() => void handleRemove()}
            >
              {t("删除该条目")}
            </Button>
          ) : null}
          <div className="conversation-summary-actions">
            <Button variant="ghost" disabled={saving} onClick={onClose}>
              {t("取消")}
            </Button>
            <Button
              variant="accent"
              disabled={
                loading ||
                saving ||
                table == null ||
                draft.model.trim() === "" ||
                (draft.alias_of != null && draft.alias_of.trim() === "")
              }
              onClick={() => void handleSave()}
            >
              {saving ? t("正在保存…") : t("保存并刷新")}
            </Button>
          </div>
        </footer>
      </div>
    </div>
  );
}
