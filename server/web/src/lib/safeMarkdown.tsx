import type { ReactNode } from "react";

/** 把一小段 Markdown 画成 React 节点。原始 HTML 和脚本只当文本，不会变成节点。 */
export function SafeMarkdown({ text }: { text: string }) {
  const blocks = text.replace(/\r\n/g, "\n").split(/\n{2,}/);
  return (
    <div className="grid gap-2">
      {blocks.map((block, index) => (
        <Block key={index} text={block} />
      ))}
    </div>
  );
}

function Block({ text }: { text: string }) {
  const lines = text.split("\n");
  if (lines.every((line) => line.startsWith("- "))) {
    return (
      <ul className="list-disc pl-5">
        {lines.map((line, index) => (
          <li key={index}>{inline(line.slice(2))}</li>
        ))}
      </ul>
    );
  }
  const heading = /^(#{1,3}) (.+)$/.exec(lines[0] ?? "");
  if (heading && lines.length === 1) {
    const level = heading[1]?.length ?? 1;
    const content = inline(heading[2] ?? "");
    if (level === 1) return <h2 className="text-base font-medium">{content}</h2>;
    return <h3 className="text-sm font-medium">{content}</h3>;
  }
  return <p className="whitespace-pre-wrap [overflow-wrap:anywhere]">{inline(text)}</p>;
}

function inline(text: string): ReactNode[] {
  const nodes: ReactNode[] = [];
  const pattern = /(`[^`]+`)|(\*\*[^*]+\*\*)|(\[[^\]]+\]\(https?:\/\/[^)\s]+\))/g;
  let cursor = 0;
  for (const match of text.matchAll(pattern)) {
    const index = match.index ?? 0;
    if (index > cursor) nodes.push(text.slice(cursor, index));
    const token = match[0];
    if (token.startsWith("`")) {
      nodes.push(<code key={index}>{token.slice(1, -1)}</code>);
    } else if (token.startsWith("**")) {
      nodes.push(<strong key={index}>{token.slice(2, -2)}</strong>);
    } else {
      const link = /^\[([^\]]+)\]\((https?:\/\/[^)\s]+)\)$/.exec(token);
      nodes.push(
        <a key={index} href={link?.[2]} rel="noreferrer">
          {link?.[1]}
        </a>,
      );
    }
    cursor = index + token.length;
  }
  if (cursor < text.length) nodes.push(text.slice(cursor));
  return nodes;
}
