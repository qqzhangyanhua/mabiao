import type { ReactNode } from "react";

export type HighlightParts = {
  before: string;
  match: string;
  after: string;
};

type OriginalSpan = {
  start: number;
  end: number;
};

function hexDigit(code: number): number {
  if (code >= 0x30 && code <= 0x39) return code - 0x30;
  if (code >= 0x41 && code <= 0x46) return code - 0x41 + 10;
  if (code >= 0x61 && code <= 0x66) return code - 0x61 + 10;
  return -1;
}

function readPercentByte(text: string, index: number): number {
  if (index + 2 >= text.length || text.charCodeAt(index) !== 0x25) {
    return -1;
  }
  const hi = hexDigit(text.charCodeAt(index + 1));
  const lo = hexDigit(text.charCodeAt(index + 2));
  return hi >= 0 && lo >= 0 ? (hi << 4) | lo : -1;
}

function decodeUtf8At(bytes: number[], pos: number): { cp: number; len: number } {
  const b0 = bytes[pos];
  if (b0 < 0x80) {
    return { cp: b0, len: 1 };
  }
  if (b0 >= 0xc2 && b0 <= 0xdf && pos + 1 < bytes.length) {
    const b1 = bytes[pos + 1];
    if ((b1 & 0xc0) === 0x80) {
      return { cp: ((b0 & 0x1f) << 6) | (b1 & 0x3f), len: 2 };
    }
  } else if (b0 >= 0xe0 && b0 <= 0xef && pos + 2 < bytes.length) {
    const b1 = bytes[pos + 1];
    const b2 = bytes[pos + 2];
    const validLead = !(b0 === 0xe0 && b1 < 0xa0) && !(b0 === 0xed && b1 >= 0xa0);
    if (validLead && (b1 & 0xc0) === 0x80 && (b2 & 0xc0) === 0x80) {
      return { cp: ((b0 & 0x0f) << 12) | ((b1 & 0x3f) << 6) | (b2 & 0x3f), len: 3 };
    }
  } else if (b0 >= 0xf0 && b0 <= 0xf4 && pos + 3 < bytes.length) {
    const b1 = bytes[pos + 1];
    const b2 = bytes[pos + 2];
    const b3 = bytes[pos + 3];
    const validLead = !(b0 === 0xf0 && b1 < 0x90) && !(b0 === 0xf4 && b1 >= 0x90);
    if (validLead && (b1 & 0xc0) === 0x80 && (b2 & 0xc0) === 0x80 && (b3 & 0xc0) === 0x80) {
      return {
        cp: ((b0 & 0x07) << 18) | ((b1 & 0x3f) << 12) | ((b2 & 0x3f) << 6) | (b3 & 0x3f),
        len: 4,
      };
    }
  }
  return { cp: 0xfffd, len: 1 };
}

function decodePercentWithSpans(
  text: string,
): { lowered: string; spans: OriginalSpan[]; changed: boolean } {
  let lowered = "";
  const spans: OriginalSpan[] = [];
  let changed = false;
  let i = 0;

  const pushChunk = (chunk: string, start: number, end: number) => {
    const folded = chunk.toLocaleLowerCase();
    lowered += folded;
    for (let k = 0; k < folded.length; k += 1) {
      spans.push({ start, end });
    }
  };

  while (i < text.length) {
    const firstByte = readPercentByte(text, i);
    if (firstByte >= 0) {
      changed = true;
      const bytes: number[] = [];
      const byteSpans: OriginalSpan[] = [];
      while (i < text.length) {
        const nextByte = readPercentByte(text, i);
        if (nextByte < 0) {
          break;
        }
        bytes.push(nextByte);
        byteSpans.push({ start: i, end: i + 3 });
        i += 3;
      }
      let pos = 0;
      while (pos < bytes.length) {
        const { cp, len } = decodeUtf8At(bytes, pos);
        const start = byteSpans[pos].start;
        const end = byteSpans[pos + len - 1].end;
        pushChunk(String.fromCodePoint(cp), start, end);
        pos += len;
      }
      continue;
    }
    const cp = text.codePointAt(i) ?? text.charCodeAt(i);
    const step = cp > 0xffff ? 2 : 1;
    pushChunk(text.slice(i, i + step), i, i + step);
    i += step;
  }

  return { lowered, spans, changed };
}

function directHighlight(text: string, needle: string): HighlightParts | null {
  const loweredNeedle = needle.toLocaleLowerCase();
  const at = text.toLocaleLowerCase().indexOf(loweredNeedle);
  if (at < 0) {
    return null;
  }
  return {
    before: text.slice(0, at),
    match: text.slice(at, at + needle.length),
    after: text.slice(at + needle.length),
  };
}

function matchInDecoded(
  text: string,
  decodedText: { lowered: string; spans: OriginalSpan[] },
  loweredNeedle: string,
): HighlightParts | null {
  if (!loweredNeedle) {
    return null;
  }
  const at = decodedText.lowered.indexOf(loweredNeedle);
  if (at < 0 || at + loweredNeedle.length > decodedText.spans.length) {
    return null;
  }
  const start = decodedText.spans[at].start;
  const end = decodedText.spans[at + loweredNeedle.length - 1].end;
  return {
    before: text.slice(0, start),
    match: text.slice(start, end),
    after: text.slice(end),
  };
}

export function splitHighlight(text: string, query: string): HighlightParts | null {
  const needle = query.trim();
  if (!text || !needle) {
    return null;
  }
  const direct = directHighlight(text, needle);
  if (direct) {
    return direct;
  }
  let decodedNeedleLower: string | null = null;
  if (needle.includes("%")) {
    const decodedNeedle = decodePercentWithSpans(needle);
    if (decodedNeedle.changed && decodedNeedle.lowered && !decodedNeedle.lowered.includes("\ufffd")) {
      decodedNeedleLower = decodedNeedle.lowered;
    }
  }
  if (text.includes("%")) {
    const decodedText = decodePercentWithSpans(text);
    if (decodedText.changed) {
      const fromRaw = matchInDecoded(text, decodedText, needle.toLocaleLowerCase());
      if (fromRaw) {
        return fromRaw;
      }
      if (decodedNeedleLower) {
        const fromDecoded = matchInDecoded(text, decodedText, decodedNeedleLower);
        if (fromDecoded) {
          return fromDecoded;
        }
      }
    }
  }
  if (decodedNeedleLower) {
    return directHighlight(text, decodedNeedleLower);
  }
  return null;
}

export function HighlightedSnippet({
  text,
  query,
  className,
}: {
  text: string;
  query: string;
  className?: string;
}): ReactNode {
  const parts = splitHighlight(text, query);
  if (!parts) {
    return className ? <span className={className}>{text}</span> : text;
  }
  const marked = (
    <>
      {parts.before}
      <mark>{parts.match}</mark>
      {parts.after}
    </>
  );
  return className ? <span className={className}>{marked}</span> : marked;
}
