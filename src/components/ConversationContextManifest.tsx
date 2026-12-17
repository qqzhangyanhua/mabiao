import { useCallback, useLayoutEffect, useMemo, useRef, useState } from "react";
import { t } from "../i18n/index";
import { buildContextAllocation } from "../lib/contextAllocation";
import {
  contextCompletenessNote,
  contextLacksInjectionSnapshot,
  contextLayerItems,
  contextLayerNote,
  contextManifestSummary,
  contextMcpInitSummary,
} from "../lib/conversationContext";
import type { ConversationContextLayer, ConversationContextManifest } from "../types";
import { CollapsibleSection } from "./CollapsibleSection";
import { ContextLayer, type ContextLinkage } from "./ConversationContextLayer";
import { ConversationContextVisual } from "./ConversationContextVisual";

const LAYERS: ConversationContextLayer[] = ["injected", "observed", "on_disk_possible"];

export function ConversationContextManifestPanel({
  manifest,
  source,
  sessionId,
  highlightItemKey = null,
  embedded = false,
}: {
  manifest: ConversationContextManifest;
  source: string;
  sessionId: string;
  highlightItemKey?: string | null;
  embedded?: boolean;
}) {
  const mcpSummary = contextMcpInitSummary(manifest);
  const completeness = contextCompletenessNote(manifest);
  const volumeIsEstimate = manifest.volume_is_estimate === true;
  const allocation = useMemo(() => buildContextAllocation(manifest), [manifest]);
  const linkedKeys = useMemo(
    () => new Set(allocation?.items.map((entry) => entry.itemKey) ?? []),
    [allocation],
  );

  const sessionScope = `${source}:${sessionId}`;
  const [seenScope, setSeenScope] = useState(sessionScope);
  const [seenHighlight, setSeenHighlight] = useState(highlightItemKey);
  const [hoveredItemKey, setHoveredItemKey] = useState<string | null>(null);
  const [selectedItemKey, setSelectedItemKey] = useState<string | null>(null);
  const layersRef = useRef<HTMLDivElement | null>(null);

  if (sessionScope !== seenScope) {
    setSeenScope(sessionScope);
    setSeenHighlight(highlightItemKey);
    setHoveredItemKey(null);
    setSelectedItemKey(null);
  } else if (highlightItemKey !== seenHighlight) {
    setSeenHighlight(highlightItemKey);
    if (highlightItemKey) {
      setSelectedItemKey(null);
    }
  }

  const handleSelectItem = useCallback((itemKey: string) => {
    setSelectedItemKey((current) => (current === itemKey ? null : itemKey));
  }, []);
  const handleClearSelection = useCallback(() => {
    setSelectedItemKey(null);
  }, []);

  const effectiveSelectedKey = selectedItemKey ?? highlightItemKey;
  const linkage: ContextLinkage = {
    linkedKeys,
    hoveredItemKey,
    selectedItemKey,
    onHoverItem: setHoveredItemKey,
    onSelectItem: handleSelectItem,
  };

  useLayoutEffect(() => {
    if (!effectiveSelectedKey) {
      return;
    }
    const node = layersRef.current?.querySelector(
      `li[data-context-item-key="${CSS.escape(effectiveSelectedKey)}"]`,
    );
    node?.scrollIntoView?.({ block: "nearest" });
  }, [effectiveSelectedKey]);

  const body = (
    <>
      <p className="muted conversation-context-lead">
        {contextLacksInjectionSnapshot(manifest)
          ? t("复盘噪音用。该来源没有首轮注入快照。已观测来自本会话事件；磁盘项只表示可能生效。")
          : t("复盘噪音用。已注入来自首轮快照，可展开查看正文；已观测来自本会话事件；磁盘项只表示可能生效。")}
      </p>
      {mcpSummary ? <p className="conversation-context-mcp-summary">{mcpSummary}</p> : null}
      {completeness ? (
        <p className="conversation-context-completeness">{completeness}</p>
      ) : null}
      {allocation ? (
        <ConversationContextVisual
          allocation={allocation}
          hoveredItemKey={hoveredItemKey}
          selectedItemKey={effectiveSelectedKey}
          canClearSelection={selectedItemKey !== null}
          onHoverItem={setHoveredItemKey}
          onSelectItem={handleSelectItem}
          onClearSelection={handleClearSelection}
        />
      ) : null}
      <div className="conversation-context-layers" ref={layersRef}>
        {LAYERS.map((layer) => {
          const items = contextLayerItems(manifest, layer);
          if (layer === "on_disk_possible" && items.length === 0) {
            return null;
          }
          return (
            <ContextLayer
              key={layer}
              layer={layer}
              items={items}
              note={contextLayerNote(manifest, layer)}
              manifest={manifest}
              source={source}
              sessionId={sessionId}
              volumeIsEstimate={volumeIsEstimate}
              highlightItemKey={highlightItemKey}
              linkage={linkage}
            />
          );
        })}
      </div>
    </>
  );

  if (embedded) {
    return <div className="conversation-context-manifest is-embedded">{body}</div>;
  }

  return (
    <CollapsibleSection
      sectionId="conversation-context-manifest"
      title={t("上下文清单")}
      defaultOpen={false}
      forceOpen={Boolean(highlightItemKey)}
      className="conversation-context-manifest"
      collapsedSummary={contextManifestSummary(manifest)}
    >
      {body}
    </CollapsibleSection>
  );
}
