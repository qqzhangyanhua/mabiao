import { describe, expect, it } from "vitest";
import { speedAbsentReasonText, speedDashTitle } from "./speedAbsent";

describe("speedAbsent", () => {
  it("maps each backend reason and falls back when the code is missing", () => {
    expect(speedAbsentReasonText("failed_or_cancelled")).toBe(
      "这次请求失败或已取消，没有可展示的出字速度",
    );
    expect(speedAbsentReasonText("source_without_first_token_anchor")).toBe(
      "这个来源没有首字锚点，不估算整轮出字速度",
    );
    expect(speedAbsentReasonText("missing_stream_anchors")).toBe(
      "这次调用没有首字或流式锚点，无法拆出出字速度",
    );
    expect(speedAbsentReasonText("decode_below_min")).toBe("流式时长不足 200ms，出字速度不展示");
    expect(speedAbsentReasonText("reasoning_only")).toBe("纯推理、没有可见正文，出字速度不展示");
    expect(speedAbsentReasonText("output_below_min")).toBe("输出不足 100 token，出字速度不展示");
    expect(speedAbsentReasonText("above_speed_cap")).toBe(
      "出字速度超过 10000 tok/s 防失真上限，不展示",
    );
    expect(speedAbsentReasonText(null)).toBe("缺少可展示的出字速度");
  });

  it("explains a dash, and uses the rounding note for a positive speed under 1 tok/s", () => {
    expect(speedDashTitle("≈100 tok/s", 100, "output_below_min")).toBeUndefined();
    expect(speedDashTitle("—", null, "decode_below_min")).toBe("流式时长不足 200ms，出字速度不展示");
    expect(speedDashTitle("—", 0.4, null)).toBe("出字速度低于 1 tok/s，四舍五入后不展示");
  });
});
