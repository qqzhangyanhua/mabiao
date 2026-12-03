import { useMemo, useState } from "react";
import { ApiError, clientFailure } from "../api/client";
import { useAuth } from "../auth";
import { ErrorNote, Loading } from "../components/Feedback";
import { PageHeader } from "../components/PageHeader";
import { useAsync } from "../hooks";
import { useI18n } from "../i18n/provider";

const PROVIDER_IDS = ["feishu", "wecom", "dingtalk", "slack"] as const;
type ProviderId = (typeof PROVIDER_IDS)[number];
type AlertNotice = "savedProject" | "savedTeam" | "savedHook" | "tested";

export function AlertsPage() {
  const { api } = useAuth();
  const { m } = useI18n();
  const a = m.alerts;
  const load = useMemo(() => () => api.alertSettings(), [api]);
  const settings = useAsync(load);
  const [monthly, setMonthly] = useState("100");
  const [projectText, setProjectText] = useState("");
  const [provider, setProvider] = useState<ProviderId>("feishu");
  const [url, setUrl] = useState("");
  const [notice, setNotice] = useState<AlertNotice | null>(null);
  const [error, setError] = useState<Error | null>(null);
  const providers = PROVIDER_IDS.map((id) => ({ id, label: a[id] }));

  function projectId(): number | undefined {
    const text = projectText.trim();
    if (!text) return undefined;
    const id = Number(text);
    if (!Number.isSafeInteger(id)) throw new ApiError(0, "project_id_integer", "项目 ID 要是整数");
    return id;
  }

  async function saveBudget() {
    setError(null);
    try {
      await api.saveBudget(Number(monthly), projectId());
      setNotice(projectText.trim() ? "savedProject" : "savedTeam");
      settings.reload();
    } catch (caught) {
      setError(clientFailure("save_failed", caught));
    }
  }

  async function saveWebhook() {
    setError(null);
    try {
      await api.saveWebhook(provider, url);
      setNotice("savedHook");
      setUrl("");
      settings.reload();
    } catch (caught) {
      setError(clientFailure("save_failed", caught));
    }
  }

  async function sendTest() {
    setError(null);
    try {
      await api.testAlert(provider, "http://127.0.0.1:9/mabiao-alert-stub", projectId());
      setNotice("tested");
    } catch (caught) {
      setError(clientFailure("test_send_failed", caught));
    }
  }

  const noticeText =
    notice === "savedProject" ? a.savedProject
    : notice === "savedTeam" ? a.savedTeam
    : notice === "savedHook" ? a.savedHook
    : notice === "tested" ? a.tested
    : null;

  return (
    <div className="flex flex-col gap-4">
      <PageHeader title={a.title} subtitle={a.subtitle} />
      {settings.loading && <Loading />}
      {error && <ErrorNote error={error} />}
      {noticeText && <p className="text-sm text-muted-foreground">{noticeText}</p>}
      <form
        className="flex flex-wrap items-end gap-2"
        onSubmit={(event) => {
          event.preventDefault();
          void saveBudget();
        }}
      >
        <label className="grid gap-1 text-sm">
          {a.monthly}
          <input
            aria-label={a.monthlyLabel}
            className="rounded-md border bg-background px-2 py-1"
            value={monthly}
            onChange={(event) => setMonthly(event.target.value)}
          />
        </label>
        <label className="grid gap-1 text-sm">
          {a.project}
          <input
            aria-label={a.projectLabel}
            className="w-40 rounded-md border bg-background px-2 py-1"
            value={projectText}
            onChange={(event) => setProjectText(event.target.value)}
          />
        </label>
        <button type="submit" className="rounded-md bg-primary px-3 py-1 text-sm text-primary-foreground">
          {a.saveBudget}
        </button>
      </form>
      <form
        className="flex flex-wrap items-end gap-2"
        onSubmit={(event) => {
          event.preventDefault();
          void saveWebhook();
        }}
      >
        <label className="grid gap-1 text-sm">
          {a.bot}
          <select
            aria-label={a.bot}
            className="rounded-md border bg-background px-2 py-1"
            value={provider}
            onChange={(event) => setProvider(event.target.value as ProviderId)}
          >
            {providers.map((item) => (
              <option key={item.id} value={item.id}>
                {item.label}
              </option>
            ))}
          </select>
        </label>
        <label className="grid gap-1 text-sm">
          {a.url}
          <input
            aria-label={a.url}
            className="w-80 rounded-md border bg-background px-2 py-1"
            value={url}
            onChange={(event) => setUrl(event.target.value)}
            placeholder="https://"
          />
        </label>
        <button type="submit" className="rounded-md border px-3 py-1 text-sm">
          {a.saveHook}
        </button>
        <button type="button" className="rounded-md border px-3 py-1 text-sm" onClick={() => void sendTest()}>
          {a.test}
        </button>
      </form>
      {settings.data && (settings.data.budgets.length > 0 || settings.data.webhooks.length > 0) && (
        <ul className="divide-y rounded-lg border text-sm">
          {settings.data.budgets.map((budget) => (
            <li key={budget.id} className="px-3 py-2">
              {budget.project_id == null ? a.teamTotal : a.projectLine(budget.project_id)} · {a.usd(budget.monthly_usd)}
            </li>
          ))}
          {settings.data.webhooks.map((hook) => (
            <li key={hook.id} className="px-3 py-2">
              {(providers.find((item) => item.id === hook.provider)?.label ?? hook.provider)} · {hook.url}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
