import { t } from "../i18n/index";
import type { SpeedAbsentReason } from "../types";

export function speedAbsentReasonText(reason: SpeedAbsentReason | null | undefined): string {
  switch (reason) {
    case "failed_or_cancelled":
      return t("这次请求失败或已取消，没有可展示的出字速度");
    case "source_without_first_token_anchor":
      return t("这个来源没有首字锚点，不估算整轮出字速度");
    case "missing_stream_anchors":
      return t("这次调用没有首字或流式锚点，无法拆出出字速度");
    case "decode_below_min":
      return t("流式时长不足 200ms，出字速度不展示");
    case "reasoning_only":
      return t("纯推理、没有可见正文，出字速度不展示");
    case "output_below_min":
      return t("输出不足 100 token，出字速度不展示");
    case "above_speed_cap":
      return t("出字速度超过 10000 tok/s 防失真上限，不展示");
    default:
      return t("缺少可展示的出字速度");
  }
}

/** 只在单元格渲染成「—」时给出原因。正速度被四舍五入掉时不套缺值原因。 */
export function speedDashTitle(
  text: string,
  rawSpeed: number | null | undefined,
  reason: SpeedAbsentReason | null | undefined,
): string | undefined {
  if (text !== "—") {
    return undefined;
  }
  if (rawSpeed != null && Number.isFinite(rawSpeed) && rawSpeed > 0) {
    return t("出字速度低于 1 tok/s，四舍五入后不展示");
  }
  return speedAbsentReasonText(reason);
}
