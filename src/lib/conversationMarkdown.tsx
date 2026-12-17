import {
  Children,
  isValidElement,
  memo,
  useEffect,
  useRef,
  useState,
  type ComponentPropsWithoutRef,
  type ReactNode,
} from "react";
import ReactMarkdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import { Icon } from "../icons";
import { t } from "../i18n/index";

const SAFE_PROTOCOL = /^(https?:|mailto:)/i;
const REMARK_PLUGINS = [remarkGfm];

function extractCodeText(node: ReactNode): string {
  if (typeof node === "string" || typeof node === "number") {
    return String(node);
  }
  if (Array.isArray(node)) {
    return node.map(extractCodeText).join("");
  }
  if (isValidElement<{ children?: ReactNode }>(node)) {
    return extractCodeText(node.props.children);
  }
  return "";
}

function extractCodeLanguage(children: ReactNode): string | null {
  const first = Children.toArray(children)[0];
  if (!isValidElement<{ className?: string }>(first)) {
    return null;
  }
  const className = first.props.className ?? "";
  const match = /\blanguage-([a-zA-Z0-9_+#.-]+)/.exec(className);
  return match?.[1] ?? null;
}

function ConversationCodeBlock({
  children,
  ...preProps
}: ComponentPropsWithoutRef<"pre">) {
  const [copied, setCopied] = useState(false);
  const timerRef = useRef<number | null>(null);
  const language = extractCodeLanguage(children);

  useEffect(
    () => () => {
      if (timerRef.current !== null) {
        window.clearTimeout(timerRef.current);
      }
    },
    [],
  );

  async function handleCopy() {
    const text = extractCodeText(children).replace(/\n$/, "");
    if (!text) {
      return;
    }
    try {
      await navigator.clipboard.writeText(text);
      setCopied(true);
      if (timerRef.current !== null) {
        window.clearTimeout(timerRef.current);
      }
      timerRef.current = window.setTimeout(() => setCopied(false), 1500);
    } catch {
      setCopied(false);
    }
  }

  return (
    <div className="conversation-code-block">
      <div className="conversation-code-head">
        <span className="conversation-code-lang">{language ?? t("代码块")}</span>
        <button
          type="button"
          className={copied ? "conversation-code-copy is-copied" : "conversation-code-copy"}
          aria-label={copied ? t("已复制") : t("复制代码")}
          onClick={() => void handleCopy()}
        >
          <Icon name={copied ? "check" : "copy"} size={11} />
          <span>{copied ? t("已复制") : t("复制")}</span>
        </button>
      </div>
      <pre {...preProps}>{children}</pre>
    </div>
  );
}

const MARKDOWN_COMPONENTS: Components = {
  a: ({ children, node: _node, ...props }) => (
    <a {...props} target="_blank" rel="noreferrer noopener">
      {children}
    </a>
  ),
  pre: ({ children, node: _node, ...props }) => (
    <ConversationCodeBlock {...props}>{children}</ConversationCodeBlock>
  ),
};

export function safeMarkdownUrl(url: string): string {
  const trimmed = url.trim();
  if (trimmed.startsWith("#") || SAFE_PROTOCOL.test(trimmed)) {
    return trimmed;
  }
  return "";
}

export const ConversationMarkdown = memo(function ConversationMarkdown({
  markdown,
}: {
  markdown: string;
}) {
  return (
    <div className="conversation-markdown">
      <ReactMarkdown
        remarkPlugins={REMARK_PLUGINS}
        skipHtml
        urlTransform={safeMarkdownUrl}
        components={MARKDOWN_COMPONENTS}
      >
        {markdown}
      </ReactMarkdown>
    </div>
  );
});
