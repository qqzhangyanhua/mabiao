import { cleanup, render, screen } from "@testing-library/react";
import { useRef } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Filter, ProviderRow } from "../types";
import { ProviderDetailDrawer } from "./ProviderDetailDrawer";
import { ProviderTableRow } from "./ProviderAnalyticsParts";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(() => Promise.resolve({ rows: [], total: 0, total_tokens: 0, last_ended: null })),
}));

const FILTER: Filter = {
  from: null,
  to: null,
  sources: [],
  models: [],
  projects: [],
  providers: [],
};

function absentRow(): ProviderRow {
  return {
    provider: "openrouter",
    display_name: "openrouter",
    channel: "relay",
    call_count: 1,
    session_count: 1,
    model_count: 1,
    source_count: 1,
    input_tokens: 200,
    output_tokens: 200,
    cache_read_tokens: 0,
    cache_creation_tokens: 0,
    reasoning_tokens: 0,
    total_tokens: 400,
    share: 1,
    cost: null,
    cache_savings_usd: null,
    unpriced: true,
    cache_hit_rate: null,
    ttft_ms: null,
    tokens_per_second: null,
    speed_absent_reason: "decode_below_min",
    top_models: [],
    sources: ["opencode"],
  };
}

function Drawer() {
  const bodyRef = useRef<HTMLDivElement>(null);
  return (
    <ProviderDetailDrawer
      row={absentRow()}
      titleId="provider-speed-title"
      bodyRef={bodyRef}
      headerActions={null}
      filter={FILTER}
      revision="r1"
    />
  );
}

describe("provider speed dash", () => {
  afterEach(() => {
    cleanup();
  });

  it("explains a missing provider speed in the table and the drawer", () => {
    const { unmount } = render(
      <table>
        <tbody>
          <ProviderTableRow row={absentRow()} selected={false} onSelect={() => undefined} />
        </tbody>
      </table>,
    );
    const speed = document.querySelector("td.timing-col");
    expect(speed?.textContent).toBe("—");
    expect(speed?.getAttribute("title")).toBe("流式时长不足 200ms，出字速度不展示");
    unmount();

    render(<Drawer />);
    expect(screen.getByText("出字速度中位数 / 首字")).toBeTruthy();
    expect(screen.getByTitle("流式时长不足 200ms，出字速度不展示").textContent).toBe("—");
  });
});
