import { useEffect } from "react";
import { viewForShortcutKey } from "../lib/nav";
import type { View } from "../types";

export function isMacPlatform(platform?: string): boolean {
  const value =
    platform ??
    (typeof navigator !== "undefined" ? `${navigator.platform} ${navigator.userAgent}` : "");
  return /mac|iphone|ipad|ipod/i.test(value);
}

export function primaryModifierLabel(isMac = isMacPlatform()): "⌘" | "Ctrl+" {
  return isMac ? "⌘" : "Ctrl+";
}

function hasPrimaryModifier(
  event: Pick<KeyboardEvent, "metaKey" | "ctrlKey" | "altKey">,
  isMac: boolean,
): boolean {
  if (event.altKey) {
    return false;
  }
  return isMac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
}

export function isTypingTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) {
    return false;
  }
  const tag = target.tagName;
  return tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || target.isContentEditable;
}

export function useKeyboardShortcuts({
  onNavigate,
  onOpenSettings,
  onToggleCommandPalette,
  onRefresh,
  onClearFilters,
  isMac,
}: {
  onNavigate: (view: View) => void;
  onOpenSettings?: () => void;
  onToggleCommandPalette?: () => void;
  onRefresh: () => void;
  onClearFilters: () => void;
  isMac?: boolean;
}): void {
  useEffect(() => {
    const mac = isMac ?? isMacPlatform();

    function onKeyDown(event: KeyboardEvent) {
      if (hasPrimaryModifier(event, mac) && !event.shiftKey) {
        if (event.key === "," || event.key === "，") {
          if (!event.defaultPrevented) {
            event.preventDefault();
            if (onOpenSettings) {
              onOpenSettings();
            } else {
              onNavigate("settings");
            }
          }
          return;
        }
        if (event.key.toLowerCase() === "k") {
          if (!event.defaultPrevented && onToggleCommandPalette) {
            event.preventDefault();
            onToggleCommandPalette();
          }
          return;
        }
      }
      if (event.metaKey || event.ctrlKey || event.altKey) {
        return;
      }
      if (isTypingTarget(event.target)) {
        return;
      }
      if (event.key === "r" || event.key === "R") {
        if (!event.defaultPrevented) {
          event.preventDefault();
          onRefresh();
        }
        return;
      }
      if (event.key === "Escape") {
        // 浮层（捕获）和对话详情会先消费 Escape。
        if (!event.defaultPrevented) {
          onClearFilters();
        }
        return;
      }
      const next = viewForShortcutKey(event.key);
      if (next && !event.defaultPrevented) {
        event.preventDefault();
        onNavigate(next);
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onNavigate, onOpenSettings, onToggleCommandPalette, onRefresh, onClearFilters, isMac]);
}
