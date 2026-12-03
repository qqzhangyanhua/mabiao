import { useMemo, useState } from "react";
import { useAuth } from "../auth";
import { ErrorNote, Loading } from "../components/Feedback";
import { PageHeader } from "../components/PageHeader";
import { useAsync } from "../hooks";

const PROVIDERS = [
  { id: "feishu", label: "飞书" },
  { id: "wecom", label: "企业微信" },
  { id: "dingtalk", label: "钉钉" },
  { id: "slack", label: "Slack" },
] as const;

export function AlertsPage() {
  const { api } = useAuth();
  const load = useMemo(() => () => api.alertSettings(), [api]);
  const settings = useAsync(load);
  const [monthly, setMonthly] = useState("100");
  const [projectText, setProjectText] = useState("");
  const [provider, setProvider] = useState<(typeof PROVIDERS)[number]["id"]>("feishu");
  const [url, setUrl] = useState("");
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  function projectId(): number | undefined {
    const text = projectText.trim();
    if (!text) return undefined;
    const id = Number(text);
    if (!Number.isSafeInteger(id)) throw new Error("项目 ID 要是整数");
    return id;
  }

  async function saveBudget() {
    setError(null);
    try {
      await api.saveBudget(Number(monthly), projectId());
      setMessage(projectText.trim() ? "已保存项目月度预算" : "已保存团队月度预算");
      settings.reload();
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "保存失败");
    }
  }

  async function saveWebhook() {
    setError(null);
    try {
      await api.saveWebhook(provider, url);
      setMessage("已保存 Webhook");
      setUrl("");
      settings.reload();
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "保存失败");
    }
  }

  async function sendTest() {
    setError(null);
    try {
      await api.testAlert(provider, "http://127.0.0.1:9/mabiao-alert-stub", projectId());
      setMessage("测试桩已返回预算越线与周报通知");
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "测试发送失败");
    }
  }

  return (
    <div className="flex flex-col gap-4">
      <PageHeader
        title="预算告警"
        subtitle="团队或单个项目的月度预算，以及飞书、企业微信、钉钉、Slack 群机器人。通知只含聚合费用、Token 和管理页链接。"
      />
      {settings.loading && <Loading />}
      {error && <ErrorNote error={new Error(error)} />}
      {message && <p className="text-sm text-muted-foreground">{message}</p>}
      <form
        className="flex flex-wrap items-end gap-2"
        onSubmit={(event) => {
          event.preventDefault();
          void saveBudget();
        }}
      >
        <label className="grid gap-1 text-sm">
          月度预算（美元）
          <input
            aria-label="月度预算"
            className="rounded-md border bg-background px-2 py-1"
            value={monthly}
            onChange={(event) => setMonthly(event.target.value)}
          />
        </label>
        <label className="grid gap-1 text-sm">
          项目 ID（留空为团队合计）
          <input
            aria-label="项目 ID"
            className="w-40 rounded-md border bg-background px-2 py-1"
            value={projectText}
            onChange={(event) => setProjectText(event.target.value)}
          />
        </label>
        <button type="submit" className="rounded-md bg-primary px-3 py-1 text-sm text-primary-foreground">
          保存预算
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
          机器人
          <select
            aria-label="机器人"
            className="rounded-md border bg-background px-2 py-1"
            value={provider}
            onChange={(event) => setProvider(event.target.value as (typeof PROVIDERS)[number]["id"])}
          >
            {PROVIDERS.map((item) => (
              <option key={item.id} value={item.id}>
                {item.label}
              </option>
            ))}
          </select>
        </label>
        <label className="grid gap-1 text-sm">
          Webhook 地址
          <input
            aria-label="Webhook 地址"
            className="w-80 rounded-md border bg-background px-2 py-1"
            value={url}
            onChange={(event) => setUrl(event.target.value)}
            placeholder="https://"
          />
        </label>
        <button type="submit" className="rounded-md border px-3 py-1 text-sm">
          保存 Webhook
        </button>
        <button type="button" className="rounded-md border px-3 py-1 text-sm" onClick={() => void sendTest()}>
          测试发送
        </button>
      </form>
      {settings.data && (settings.data.budgets.length > 0 || settings.data.webhooks.length > 0) && (
        <ul className="divide-y rounded-lg border text-sm">
          {settings.data.budgets.map((budget) => (
            <li key={budget.id} className="px-3 py-2">
              {budget.project_id == null ? "团队合计" : `项目 ${budget.project_id}`} · {budget.monthly_usd} 美元
            </li>
          ))}
          {settings.data.webhooks.map((hook) => (
            <li key={hook.id} className="px-3 py-2">
              {hook.provider} · {hook.url}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
