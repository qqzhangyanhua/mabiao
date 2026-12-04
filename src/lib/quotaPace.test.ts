import { describe, expect, it } from "vitest";
import { quotaPace, quotaPaceTitle } from "./quotaPace";

const NOW = Date.parse("2026-08-18T12:00:00Z");
const RESET = "2026-08-18T16:00:00Z";

describe("quotaPace", () => {
  it("maps a 5 hour window onto used and remaining ticks", () => {
    const used = quotaPace({
      usedPercent: 40,
      windowSeconds: 18_000,
      resetsAt: RESET,
      mode: "used",
      nowMs: NOW,
    });
    expect(used).toMatchObject({ shownPercent: 40, tickPercent: 20, verdict: "快于匀速" });
    expect(quotaPaceTitle(used!)).toBe("按时间匀速，此刻应已用 20%（实际 40%，快于匀速）");

    const remaining = quotaPace({
      usedPercent: 40,
      windowSeconds: 18_000,
      resetsAt: RESET,
      mode: "remaining",
      nowMs: NOW,
    });
    expect(remaining).toMatchObject({ shownPercent: 60, tickPercent: 80, verdict: "快于匀速" });
    expect(quotaPaceTitle(remaining!)).toBe("按时间匀速，此刻应剩余 80%（实际 60%，快于匀速）");
  });

  it("calls exact pace even and lower usage slow", () => {
    expect(
      quotaPace({
        usedPercent: 20,
        windowSeconds: 18_000,
        resetsAt: RESET,
        mode: "used",
        nowMs: NOW,
      })?.verdict,
    ).toBe("与匀速持平");
    expect(
      quotaPace({
        usedPercent: 10,
        windowSeconds: 18_000,
        resetsAt: RESET,
        mode: "used",
        nowMs: NOW,
      })?.verdict,
    ).toBe("慢于匀速");
  });

  it("skips the tick when the window length or reset is missing", () => {
    expect(
      quotaPace({
        usedPercent: 40,
        windowSeconds: null,
        resetsAt: RESET,
        mode: "used",
        nowMs: NOW,
      }),
    ).toBeNull();
    expect(
      quotaPace({
        usedPercent: 40,
        windowSeconds: 18_000,
        resetsAt: null,
        mode: "remaining",
        nowMs: NOW,
      }),
    ).toBeNull();
  });
});
