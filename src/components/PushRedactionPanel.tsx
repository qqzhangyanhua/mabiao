import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { humanStatus } from "../lib/format";
import { t } from "../i18n/index";

type RedactionConfig = { pattern: string };

/** 自定义脱敏正则。不合法的正则在保存前就被拒绝，预览只数会打掉几处。 */
export function PushRedactionPanel() {
  const [pattern, setPattern] = useState("");
  const [sample, setSample] = useState("");
  const [preview, setPreview] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  useEffect(() => {
    let current = true;
    invoke<RedactionConfig>("get_push_redaction")
      .then((config) => current && setPattern(config.pattern))
      .catch((cause: unknown) => current && setError(humanStatus(cause)));
    return () => {
      current = false;
    };
  }, []);

  async function previewSpans() {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const count = await invoke<number>("preview_push_redaction", { pattern, sample });
      setPreview(t("这段样例会再打码 {v0} 处", { v0: count }));
    } catch (cause) {
      setPreview(null);
      setError(humanStatus(cause));
    } finally {
      setBusy(false);
    }
  }

  async function save() {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const saved = await invoke<RedactionConfig>("set_push_redaction", { pattern });
      setPattern(saved.pattern);
      setNotice(saved.pattern ? t("已保存，之后的预览和推送都会用这条正则") : t("已清掉自定义正则"));
    } catch (cause) {
      setError(humanStatus(cause));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="panel" id="settings-push-redaction">
      <div className="panel-head">
        <div>
          <h2>{t("推送脱敏")}</h2>
          <p className="panel-note">
            {t("内置规则会打码常见密钥、数据库连接串和主流令牌。这里可以再加一条正则，空着保存就是只用内置规则。不合法、能匹配空串、或二次打码还会改文本的正则不会保存。")}</p>
        </div>
      </div>
      <label className="stack">
        <span>{t("自定义正则")}</span>
        <textarea
          className="instruction-textarea"
          rows={3}
          value={pattern}
          spellCheck={false}
          onChange={(event) => setPattern(event.target.value)}
        />
      </label>
      <label className="stack">
        <span>{t("样例文本")}</span>
        <textarea
          className="instruction-textarea"
          rows={3}
          value={sample}
          onChange={(event) => setSample(event.target.value)}
        />
      </label>
      <div className="settings-row">
        <button type="button" className="ghost-btn" disabled={busy} onClick={() => void previewSpans()}>
          {t("预览打码处数")}</button>
        <button type="button" className="ghost-btn" disabled={busy} onClick={() => void save()}>
          {t("保存正则")}</button>
      </div>
      {preview ? <p className="panel-note">{preview}</p> : null}
      {notice ? <p className="panel-note">{notice}</p> : null}
      {error ? (
        <p className="panel-note tone-danger" role="alert">
          {error}
        </p>
      ) : null}
    </section>
  );
}
