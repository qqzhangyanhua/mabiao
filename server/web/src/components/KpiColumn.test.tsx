import { cleanup, render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { I18nProvider } from "../i18n/provider";
import { KpiColumn } from "./KpiColumn";

function renderCacheHit(cacheHit: number) {
  render(
    <I18nProvider>
      <KpiColumn
        cost={1}
        tokens={10}
        sessions={1}
        cacheHit={cacheHit}
        unpriced={0}
        mode="unified"
        recordCount={1}
      />
    </I18nProvider>,
  );
}

describe("KpiColumn cache hit", () => {
  it("uses the cache-hit formatter on overview, member, and project KPIs", () => {
    renderCacheHit(0.995);
    expect(screen.getByText("99.9%")).toBeTruthy();
    cleanup();
    renderCacheHit(0.9996);
    expect(screen.getByText("99.9%")).toBeTruthy();
    cleanup();
    renderCacheHit(1);
    expect(screen.getByText("100.0%")).toBeTruthy();
  });
});
