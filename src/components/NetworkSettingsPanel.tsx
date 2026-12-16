import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { humanStatus } from "../lib/format";
import type { NetworkConfig } from "../types";
import { Button } from "./ui/Button";
import { t } from "../i18n/index";

type ProxyMode = "environment" | "direct" | "custom";

export function NetworkSettingsPanel() {
  const [mode, setMode] = useState<ProxyMode>("environment");
  const [proxy, setProxy] = useState("");
  const [noProxy, setNoProxy] = useState<string | null>(null);
  const [certificate, setCertificate] = useState("");
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState<{ text: string; error?: boolean } | null>(null);

  useEffect(() => {
    let live = true;
    invoke<NetworkConfig>("get_network_config").then((config) => {
      if (!live) return;
      setMode(config.proxy == null ? "environment" : config.proxy.trim() ? "custom" : "direct");
      setProxy(config.proxy ?? "");
      setNoProxy(config.no_proxy);
      setCertificate(config.root_certificate ?? "");
      setLoading(false);
    }).catch((error: unknown) => {
      if (live) setStatus({ error: true, text: humanStatus(error) });
    });
    return () => { live = false; };
  }, []);

  async function save() {
    setBusy(true);
    setStatus(null);
    try {
      await invoke("save_network_config", { config: {
        proxy: mode === "environment" ? null : mode === "direct" ? "" : proxy.trim(),
        no_proxy: noProxy?.trim() ?? null,
        root_certificate: certificate.trim() || null,
      } satisfies NetworkConfig });
      setStatus({ text: t("网络设置已保存") });
    } catch (error) {
      setStatus({ error: true, text: humanStatus(error) });
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="panel stack" id="settings-network">
      <h2>{t("网络代理与证书")}</h2>
      <p>{t("供官方额度拉取和远程服务连接使用。")}</p>
      <form className="stack" onSubmit={(event) => { event.preventDefault(); void save(); }}>
        <label>
          {t("代理模式")}<select value={mode} disabled={loading || busy} onChange={(event) => {
            const value = event.target.value;
            if (value === "environment" || value === "direct" || value === "custom") setMode(value);
          }}>
            <option value="environment">{t("使用环境变量")}</option>
            <option value="direct">{t("始终直连")}</option>
            <option value="custom">{t("使用自定义代理")}</option>
          </select>
        </label>
        {mode === "custom" ? (
          <label>{t("代理地址")}<input type="password" autoComplete="off" required value={proxy}
            placeholder="http://127.0.0.1:7890" onChange={(event) => setProxy(event.target.value)} /></label>
        ) : null}
        <label>{t("免代理地址")}<input value={noProxy ?? ""} placeholder={t("使用 NO_PROXY 环境变量")}
          onChange={(event) => setNoProxy(event.target.value)} /></label>
        <small>{t("以逗号分隔域名、IP 地址或 CIDR 网段。")}</small>
        {noProxy != null ? <Button type="button" onClick={() => setNoProxy(null)}>{t("恢复环境变量免代理规则")}</Button> : null}
        <label>{t("自定义 PEM 根证书")}<input value={certificate} placeholder={t("证书文件的绝对路径")}
          onChange={(event) => setCertificate(event.target.value)} /></label>
        <div><Button type="submit" disabled={loading || busy || (mode === "custom" && !proxy.trim())}>{t("保存网络设置")}</Button></div>
      </form>
      {status ? <p role={status.error ? "alert" : "status"}>{status.text}</p> : null}
    </section>
  );
}
