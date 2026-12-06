import { t } from "../i18n/index";

/** 进度提示防闪烁延迟：耗时短于该阈值的快速刷新不展示进度卡片。 */
export const PROGRESS_REVEAL_DELAY_MS = 700;

/** 预计剩余时长展示门槛：仅在剩余严格大于 3 秒时显示 ETA。 */
export const ETA_MIN_REMAINING_SECONDS = 3;

/** 字节吞吐率 EWMA 平滑系数。 */
export const EWMA_ALPHA = 0.3;

export type EwmaByteRateState = {
  startedAtMs: number;
  lastSampleAtMs: number;
  lastBytesDone: number;
  ewmaBytesPerSecond: number | null;
};

export function createEwmaByteRate(nowMs: number, initialBytesDone = 0): EwmaByteRateState {
  const safeBytes = Math.max(0, initialBytesDone);
  return {
    startedAtMs: nowMs,
    lastSampleAtMs: nowMs,
    lastBytesDone: safeBytes,
    ewmaBytesPerSecond: null,
  };
}

export function recordByteProgress(
  state: EwmaByteRateState,
  bytesDone: number,
  nowMs: number,
  alpha = EWMA_ALPHA,
): EwmaByteRateState {
  const clamped = Math.max(0, bytesDone);
  if (clamped < state.lastBytesDone) {
    return createEwmaByteRate(nowMs, clamped);
  }
  const deltaBytes = clamped - state.lastBytesDone;
  const deltaMs = nowMs - state.lastSampleAtMs;
  if (deltaBytes <= 0 || deltaMs <= 0) {
    return state;
  }
  const instantRate = (deltaBytes * 1000) / deltaMs;
  const nextRate =
    state.ewmaBytesPerSecond === null
      ? instantRate
      : alpha * instantRate + (1 - alpha) * state.ewmaBytesPerSecond;
  return {
    startedAtMs: state.startedAtMs,
    lastSampleAtMs: nowMs,
    lastBytesDone: clamped,
    ewmaBytesPerSecond: nextRate,
  };
}

export function estimateRemainingSeconds(
  state: EwmaByteRateState,
  bytesDone: number,
  bytesTotal: number,
  nowMs: number,
): number | null {
  if (nowMs - state.startedAtMs < PROGRESS_REVEAL_DELAY_MS) {
    return null;
  }
  if (bytesTotal <= 0 || bytesDone <= 0 || bytesDone >= bytesTotal) {
    return null;
  }
  const rate = state.ewmaBytesPerSecond;
  if (rate === null || !Number.isFinite(rate) || rate <= 0) {
    return null;
  }
  const remainingSeconds = (bytesTotal - bytesDone) / rate;
  if (!Number.isFinite(remainingSeconds) || remainingSeconds <= ETA_MIN_REMAINING_SECONDS) {
    return null;
  }
  return remainingSeconds;
}

export function formatEtaRemaining(seconds: number): string {
  const rounded = Math.max(1, Math.ceil(seconds));
  if (rounded < 60) {
    return t("预计剩余 {v0} 秒", { v0: rounded });
  }
  const totalMinutes = Math.floor(rounded / 60);
  const remSeconds = rounded % 60;
  if (totalMinutes < 60) {
    return remSeconds === 0
      ? t("预计剩余 {v0} 分", { v0: totalMinutes })
      : t("预计剩余 {v0} 分 {v1} 秒", { v0: totalMinutes, v1: remSeconds });
  }
  const hours = Math.floor(totalMinutes / 60);
  const remMinutes = totalMinutes % 60;
  return t("预计剩余 {v0} 小时 {v1} 分", { v0: hours, v1: remMinutes });
}

export function progressPercent(
  bytesDone?: number,
  bytesTotal?: number,
  done?: number,
  total?: number,
): number | null {
  if (bytesTotal !== undefined && bytesTotal > 0 && bytesDone !== undefined) {
    return Math.min(100, Math.max(0, (bytesDone / bytesTotal) * 100));
  }
  if (total !== undefined && total > 0 && done !== undefined) {
    return Math.min(100, Math.max(0, (done / total) * 100));
  }
  return null;
}
