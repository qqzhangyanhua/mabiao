import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useRef, useState } from "react";
import { t } from "../i18n/index";
import {
  contextInjectedDegraded,
  contextItemCharText,
  contextItemExpandable,
  contextItemKey,
  contextItemMetaText,
  contextItemsTokenSummary,
  contextKindLabel,
  contextLayerBadge,
  contextLayerHint,
  contextLayerTitle,
  contextMetricsFromCache,
  partitionContextItems,
} from "../lib/conversationContext";
import { useKeyedAsyncLoad } from "../lib/useKeyedAsyncLoad";
import type {
  ConversationContextItem,
  ConversationContextItemContentDto,
  ConversationContextLayer,
  ConversationContextManifest,
} from "../types";
import { Spinner } from "./Spinner";

export type ContextLinkage = {
  linkedKeys: ReadonlySet<string>;
  hoveredItemKey: string | null;
  selectedItemKey: string | null;
  onHoverItem: (itemKey: string | null) => void;
  onSelectItem: (itemKey: string) => void;
};

export function ContextLayer({
  layer,
  items,
  note,
  manifest,
  source,
  sessionId,
  volumeIsEstimate,
  highlightItemKey,
  linkage,
}: {
  layer: ConversationContextLayer;
  items: ConversationContextItem[];
  note?: string | null;
  manifest: ConversationContextManifest;
  source: string;
  sessionId: string;
  volumeIsEstimate: boolean;
  highlightItemKey: string | null;
  linkage: ContextLinkage;
}) {
  const title = contextLayerTitle(layer, manifest);
  const degraded = contextInjectedDegraded(layer, manifest);
  const fromCache = layer === "injected" && contextMetricsFromCache(manifest);
  const stateClass = degraded ? " is-degraded" : fromCache ? " is-from-cache" : "";

  return (
    <section
      className={`conversation-context-layer layer-${layer}${stateClass}`}
      aria-label={title}
    >
      <header>
        <h3>{title}</h3>
        <span className={`conversation-context-badge layer-${layer}${stateClass}`}>
          {contextLayerBadge(layer, manifest)}
        </span>
      </header>
      <p className="muted">{contextLayerHint(layer, manifest)}</p>
      {items.length === 0 ? (
        <p className="conversation-context-empty" role="status">
          {note ?? t("源文件未落盘，无法确认。")}
        </p>
      ) : (
        <ContextItemGroups
          items={items}
          source={source}
          sessionId={sessionId}
          volumeIsEstimate={volumeIsEstimate}
          highlightItemKey={highlightItemKey}
          linkage={linkage}
        />
      )}
      {items.length > 0 && note ? <p className="muted conversation-context-note">{note}</p> : null}
    </section>
  );
}

function ContextItemGroups({
  items,
  source,
  sessionId,
  volumeIsEstimate,
  highlightItemKey,
  linkage,
}: {
  items: ConversationContextItem[];
  source: string;
  sessionId: string;
  volumeIsEstimate: boolean;
  highlightItemKey: string | null;
  linkage: ContextLinkage;
}) {
  const { primary, unusedInstalls, editorBuiltin, disconnectedMcp } = partitionContextItems(items);
  const builtinSummary = contextItemsTokenSummary(editorBuiltin, volumeIsEstimate);
  const revealKey = linkage.selectedItemKey ?? highlightItemKey;
  return (
    <>
      {primary.length > 0 ? (
        <ul>
          {primary.map((item) => (
            <ContextItemRow
              key={`${item.layer}:${item.kind}:${item.id}`}
              item={item}
              source={source}
              sessionId={sessionId}
              volumeIsEstimate={volumeIsEstimate}
              highlightItemKey={highlightItemKey}
              linkage={linkage}
            />
          ))}
        </ul>
      ) : null}
      {editorBuiltin.length > 0 ? (
        <details
          className="conversation-context-builtin"
          {...(editorBuiltin.some(
            (item) => contextItemKey(item.layer, item.kind, item.id) === revealKey,
          )
            ? { open: true }
            : {})}
        >
          <summary>
            {t("编辑器内置 ·")} {editorBuiltin.length}
            {builtinSummary ? ` · ${builtinSummary}` : ""}
          </summary>
          <ul>
            {editorBuiltin.map((item) => (
              <ContextItemRow
                key={`${item.layer}:${item.kind}:${item.id}`}
                item={item}
                source={source}
                sessionId={sessionId}
                volumeIsEstimate={volumeIsEstimate}
                highlightItemKey={highlightItemKey}
                linkage={linkage}
              />
            ))}
          </ul>
        </details>
      ) : null}
      {unusedInstalls.length > 0 ? (
        <div className="conversation-context-unused">
          <p>{t("白装了 ·")} {unusedInstalls.length}</p>
          <ul>
            {unusedInstalls.map((item) => (
              <ContextItemRow
                key={`${item.layer}:${item.kind}:${item.id}`}
                item={item}
                source={source}
                sessionId={sessionId}
                volumeIsEstimate={volumeIsEstimate}
                highlightItemKey={highlightItemKey}
                linkage={linkage}
              />
            ))}
          </ul>
        </div>
      ) : null}
      {disconnectedMcp.length > 0 ? (
        <div className="conversation-context-mcp-failed">
          <p className="muted">{t("未连上（不占 token，不是噪音）")}</p>
          <ul>
            {disconnectedMcp.map((item) => (
              <ContextItemRow
                key={`${item.layer}:${item.kind}:${item.id}`}
                item={item}
                source={source}
                sessionId={sessionId}
                volumeIsEstimate={volumeIsEstimate}
                highlightItemKey={highlightItemKey}
                linkage={linkage}
              />
            ))}
          </ul>
        </div>
      ) : null}
    </>
  );
}

function ContextItemRow({
  item,
  source,
  sessionId,
  volumeIsEstimate,
  highlightItemKey,
  linkage,
}: {
  item: ConversationContextItem;
  source: string;
  sessionId: string;
  volumeIsEstimate: boolean;
  highlightItemKey: string | null;
  linkage: ContextLinkage;
}) {
  const meta = contextItemMetaText(item, { volumeIsEstimate });
  const itemKey = contextItemKey(item.layer, item.kind, item.id);
  const focused = itemKey === highlightItemKey;
  const linkable = linkage.linkedKeys.has(itemKey);
  const linkedHovered = linkable && linkage.hoveredItemKey === itemKey;
  const linkedSelected = linkable && linkage.selectedItemKey === itemKey;
  const expandable = contextItemExpandable(item);
  const [content, setContent] = useState<string | null>(null);
  const loadedRef = useRef(false);
  const { states, errors, run } = useKeyedAsyncLoad<string>();
  const loadContent = useCallback(() => {
    if (!expandable || loadedRef.current) {
      return;
    }
    void run(
      itemKey,
      () =>
        invoke<ConversationContextItemContentDto>("get_conversation_context_item_content", {
          source,
          sessionId,
          itemId: item.id,
        }),
      (result) => {
        loadedRef.current = true;
        setContent(result.content);
      },
    );
  }, [expandable, item.id, itemKey, run, sessionId, source]);
  useEffect(() => {
    if (focused && expandable) {
      loadContent();
    }
  }, [expandable, focused, loadContent]);
  const heading = (
    <>
      <strong>{t(item.label)}</strong>
      {item.path ? <code>{item.path}</code> : null}
      {meta ? <span className="muted">{meta}</span> : null}
      {contextItemCharText(item) ? (
        <span className="muted">{contextItemCharText(item)}</span>
      ) : null}
    </>
  );
  const rowClass = [
    item.is_noise ? "is-noise" : "",
    focused ? "is-focus" : "",
    linkedSelected ? "is-selected" : "",
    linkedHovered ? "is-linked-hover" : "",
    linkable ? "is-linkable" : "",
  ]
    .filter(Boolean)
    .join(" ");
  return (
    <li
      className={rowClass || undefined}
      data-context-item-key={itemKey}
      onMouseEnter={linkable ? () => linkage.onHoverItem(itemKey) : undefined}
      onMouseLeave={linkable ? () => linkage.onHoverItem(null) : undefined}
      onClick={
        linkable
          ? (event) => {
              if (
                event.target instanceof HTMLElement &&
                event.target.closest(".conversation-context-item-body")
              ) {
                return;
              }
              linkage.onSelectItem(itemKey);
            }
          : undefined
      }
    >
      <span className="conversation-context-kind">{contextKindLabel(item.kind)}</span>
      <div>
        {expandable ? (
          <details
            className="conversation-context-item-details"
            {...(focused ? { open: true } : {})}
            onToggle={(event) => {
              if (event.currentTarget.open) {
                loadContent();
              }
            }}
          >
            <summary>{heading}</summary>
            {states[itemKey] === "loading" ? <Spinner size={14} /> : null}
            {errors[itemKey] ? (
              <p className="muted conversation-context-item-error">{errors[itemKey]}</p>
            ) : null}
            {content !== null ? (
              <pre className="conversation-context-item-body">{content}</pre>
            ) : null}
          </details>
        ) : (
          heading
        )}
      </div>
    </li>
  );
}
