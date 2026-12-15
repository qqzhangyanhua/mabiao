import { afterEach, describe, expect, it } from "vitest";
import { setActiveLocale } from "../i18n";
import {
  createEwmaByteRate,
  estimateRemainingSeconds,
  ETA_MIN_REMAINING_SECONDS,
  formatEtaRemaining,
  PROGRESS_REVEAL_DELAY_MS,
  progressPercent,
  recordByteProgress,
} from "./progressEta";

describe("progressEta", () => {
  afterEach(() => {
    setActiveLocale("zh-CN");
  });

  it("uses 700ms reveal delay and >3s ETA display threshold", () => {
    expect(PROGRESS_REVEAL_DELAY_MS).toBe(700);
    expect(ETA_MIN_REMAINING_SECONDS).toBe(3);
  });

  it("suppresses ETA before 700ms elapsed even when remaining work exceeds 3 seconds", () => {
    let state = createEwmaByteRate(1_000, 0);
    state = recordByteProgress(state, 1_000, 1_500);
    // 速率 2000 B/s，剩余 20000 B => 10s > 3s，但总耗时仅 500ms < 700ms，不得展示 ETA。
    expect(estimateRemainingSeconds(state, 1_000, 21_000, 1_500)).toBeNull();
    // 到达 700ms 阈值后展示 10s。
    expect(estimateRemainingSeconds(state, 1_000, 21_000, 1_700)).toBeCloseTo(10, 6);
  });

  it("smooths byte throughput with EWMA and hides ETA at or below 3 seconds", () => {
    let state = createEwmaByteRate(0, 0);
    // 样本 1：1000ms 处理 1000 B -> 1000 B/s
    state = recordByteProgress(state, 1_000, 1_000, 0.3);
    expect(state.ewmaBytesPerSecond).toBeCloseTo(1_000, 6);

    // 无新增字节的心跳不污染速率基准时间
    state = recordByteProgress(state, 1_000, 1_500, 0.3);
    expect(state.ewmaBytesPerSecond).toBeCloseTo(1_000, 6);

    // 样本 2：从 1000ms 到 2000ms 共 1000ms 处理 2000 B -> 瞬时 2000 B/s
    // EWMA = 0.3 * 2000 + 0.7 * 1000 = 1300 B/s
    state = recordByteProgress(state, 3_000, 2_000, 0.3);
    expect(state.ewmaBytesPerSecond).toBeCloseTo(1_300, 6);

    // 剩余 3900 B => 正好 3.0s，不超过 3 秒不展示
    expect(estimateRemainingSeconds(state, 3_000, 6_900, 2_000)).toBeNull();
    // 剩余 6500 B => 5.0s > 3s，展示 5s
    expect(estimateRemainingSeconds(state, 3_000, 9_500, 2_000)).toBeCloseTo(5, 6);
  });

  it("resets cleanly when a new batch starts from lower byte count", () => {
    let state = createEwmaByteRate(0, 0);
    state = recordByteProgress(state, 10_000, 1_000);
    expect(state.ewmaBytesPerSecond).toBeCloseTo(10_000, 6);

    state = recordByteProgress(state, 500, 2_000);
    expect(state.ewmaBytesPerSecond).toBeNull();
    expect(state.lastBytesDone).toBe(500);
    expect(state.startedAtMs).toBe(2_000);
  });

  it("formats remaining ETA in zh-CN and en", () => {
    expect(formatEtaRemaining(3.1)).toBe("预计剩余 4 秒");
    expect(formatEtaRemaining(60)).toBe("预计剩余 1 分");
    expect(formatEtaRemaining(125)).toBe("预计剩余 2 分 5 秒");
    expect(formatEtaRemaining(3_720)).toBe("预计剩余 1 小时 2 分");

    setActiveLocale("en");
    expect(formatEtaRemaining(3.1)).toBe("Est. 4s left");
    expect(formatEtaRemaining(60)).toBe("Est. 1m left");
    expect(formatEtaRemaining(125)).toBe("Est. 2m 5s left");
    expect(formatEtaRemaining(3_720)).toBe("Est. 1h 2m left");
  });

  it("computes progress percent preferring byte totals over item counts", () => {
    expect(progressPercent(250, 1_000, 1, 10)).toBe(25);
    expect(progressPercent(0, 0, 3, 10)).toBe(30);
    expect(progressPercent(0, 0, 0, 0)).toBeNull();
  });
});
