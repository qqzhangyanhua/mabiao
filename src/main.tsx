import React from "react";
import ReactDOM from "react-dom/client";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { ToastProvider } from "./components/ui/Toast";
import { isMacPlatform } from "./hooks/useKeyboardShortcuts";
import { I18nProvider } from "./i18n";
import "./styles.css";

if (isMacPlatform()) {
  document.documentElement.classList.add("platform-macos");
}

function currentLabel(): string {
  try {
    return getCurrentWebviewWindow().label;
  } catch {
    return "main";
  }
}

function requireRoot(): HTMLElement {
  const root = document.getElementById("root");
  if (!root) {
    throw new Error("root element is missing");
  }
  return root;
}

async function boot() {
  const App =
    currentLabel() === "tray-quota"
      ? (await import("./TrayQuotaApp")).default
      : (await import("./App")).default;
  ReactDOM.createRoot(requireRoot()).render(
    <React.StrictMode>
      <I18nProvider>
        <ToastProvider>
          <ErrorBoundary>
            <App />
          </ErrorBoundary>
        </ToastProvider>
      </I18nProvider>
    </React.StrictMode>,
  );
}

void boot();
