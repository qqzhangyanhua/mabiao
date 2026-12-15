import type { View } from "../types";
import { t } from "../i18n/index";

const NAV_LABELS: Partial<Record<View, string>> = {
  overview: "概览",
  trend: "使用统计",
  model: "模型统计",
  project: "项目统计",
  application: "来源统计",
  provider: "接口统计",
  worktime: "工作时间线",
  report: "报告",
  conversations: "对话记录",
  "work-notes": "工作纪要",
  cursor: "代码量",
  "cursor-sessions": "会话",
  instructions: "全局指令",
  settings: "设置",
};

export function navLabel(view: View): string {
  const label = NAV_LABELS[view];
  if (!label) {
    throw new Error(`no nav label for view: ${view}`);
  }
  return t(label);
}

export function viewTitle(view: View): { title: string; subtitle: string } {
  switch (view) {
    case "overview":
      return { title: t("概览"), subtitle: t("全局 Token 使用概览") };
    case "trend":
      return { title: t("使用统计"), subtitle: t("按时间查看 Token 消耗") };
    case "conversations":
      return { title: t("对话记录"), subtitle: t("全来源正文；Cursor Agent 也在这里") };
    case "work-notes":
      return { title: t("工作纪要"), subtitle: t("按区间读对话正文，经本机 CLI 总结") };
    case "model":
      return { title: t("模型统计"), subtitle: t("按模型拆分 Token 与费用") };
    case "project":
      return { title: t("项目统计"), subtitle: t("按项目拆分 Token 与费用") };
    case "application":
      return { title: t("来源统计"), subtitle: t("按本地工具看趋势、交叉与效率") };
    case "provider":
      return { title: t("接口统计"), subtitle: t("按实际调用的 API 拆分，区分官方与中转") };
    case "worktime":
      return { title: t("工作时间线"), subtitle: t("单日会话区间；点横条打开同一条对话记录") };
    case "report":
      return {
        title: t("报告"),
        subtitle: t("周报、月报、年报与自定义区间回顾，支持海报复制与导出"),
      };
    case "cursor":
      return { title: t("Cursor 代码量"), subtitle: t("独立口径，不计入 Token") };
    case "cursor-sessions":
      return {
        title: t("Cursor 会话"),
        subtitle: t("跨会话行为聚合，不含正文；点行打开同一条对话记录"),
      };
    case "instructions":
      return { title: t("全局指令"), subtitle: t("跨来源的全局指令与体检") };
    case "settings":
      return { title: t("设置"), subtitle: t("外观、数据源与单价") };
  }
}
