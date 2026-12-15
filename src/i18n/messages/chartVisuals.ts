/** 图表视觉准确度、长尾折叠与小样本热力图词条。中文值与键相同。 */
export const chartVisualsZh = {
  "其他（{v0} 项）": "其他（{v0} 项）",
  "其他 {v0} 项": "其他 {v0} 项",
  "其他 {v0} 个来源": "其他 {v0} 个来源",
  "展开其他 {v0} 项": "展开其他 {v0} 项",
  "收起其他 {v0} 项": "收起其他 {v0} 项",
  "展开其他 {v0} 个接口": "展开其他 {v0} 个接口",
  "收起其他 {v0} 个接口": "收起其他 {v0} 个接口",
  "展开其他 {v0} 个来源": "展开其他 {v0} 个来源",
  "收起其他 {v0} 个来源": "收起其他 {v0} 个来源",
  "展开其他 {v0} 个模型": "展开其他 {v0} 个模型",
  "收起其他 {v0} 个模型": "收起其他 {v0} 个模型",
  "池化中位数 · 有效样本 {v0} 次": "池化中位数 · 有效样本 {v0} 次",
  "折叠行不合并首字分位数，展开可查看各项首字耗时":
    "折叠行不合并首字分位数，展开可查看各项首字耗时",
  "非零活跃天数不足 8 天，按线性比例分档": "非零活跃天数不足 8 天，按线性比例分档",
  "按非零活跃天分位数分档": "按非零活跃天分位数分档",
} as const;

export const chartVisualsEn: { [K in keyof typeof chartVisualsZh]: string } = {
  "其他（{v0} 项）": "Other ({v0})",
  "其他 {v0} 项": "Other ({v0})",
  "其他 {v0} 个来源": "Other {v0} sources",
  "展开其他 {v0} 项": "Expand {v0} other items",
  "收起其他 {v0} 项": "Collapse {v0} other items",
  "展开其他 {v0} 个接口": "Expand {v0} other providers",
  "收起其他 {v0} 个接口": "Collapse {v0} other providers",
  "展开其他 {v0} 个来源": "Expand {v0} other sources",
  "收起其他 {v0} 个来源": "Collapse {v0} other sources",
  "展开其他 {v0} 个模型": "Expand {v0} other models",
  "收起其他 {v0} 个模型": "Collapse {v0} other models",
  "池化中位数 · 有效样本 {v0} 次": "Pooled median · {v0} valid samples",
  "折叠行不合并首字分位数，展开可查看各项首字耗时":
    "TTFT quantiles are not pooled across folded rows; expand to view each item",
  "非零活跃天数不足 8 天，按线性比例分档":
    "Fewer than 8 active days; using linear proportional scale",
  "按非零活跃天分位数分档": "Using quantile scale across active days",
};
