import { memo } from "react";
import ReactMarkdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";

const SAFE_PROTOCOL = /^(https?:|mailto:)/i;
const REMARK_PLUGINS = [remarkGfm];
const MARKDOWN_COMPONENTS: Components = {
  a: ({ children, ...props }) => (
    <a {...props} target="_blank" rel="noreferrer noopener">
      {children}
    </a>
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
