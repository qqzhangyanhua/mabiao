# 码表年报优化与扩展调研

2026-12-15 · 桌面端。按当前工作区静态核对，包含未提交的实现。下文数字均为示例，未读取个人记录。本文补充[报告新增维度调研](report-dimensions.md)，聚焦自然年回顾。

**优先改「年度变化」这张卡。** 让用户读完第一句话就知道今年的使用习惯有什么变化，再用一到三个日期帮他回想发生了什么。现有季度表和同比表可保留作明细。[当前卡片](../../src/report/wrapped/WrappedAnnualReviewCard.tsx) · [年报统计](../../src-tauri/src/report/annual.rs)

> **示例**　今年活跃了 150 天，比去年多 30 天。每个活跃日平均用量从 10 万增至 12 万 Token，全年总量增长 50%。
>
> 6 月 18 日是第 100 个活跃日。9 月 12 日，你在 23 场会话中使用了 AI，是今年会话最多的一天。

## 第一批建议

| 顺序 | 用户能看到什么 | 做法与边界 | 相对成本 |
| --- | --- | --- | --- |
| 1. 同比为什么变了 | 一句解释总量、活跃天数、活跃日均用量的变化 | 用总 Token 除以活跃天数，按原始值计算后再格式化。示例中天数增加 25%，日均增加 20%，两者相乘得到总量增加 50%。上年基数为零或历史稀疏时只给可确认的绝对值。[现有同比字段](../../src-tauri/src/domain/report.rs) | 低，复用两期汇总 |
| 2. 哪几天值得回看 | 从第 100 个活跃日、会话最多日、最长连击结束日中选最多三天。点击日期看当天记录，返回时保留原卡 | 从逐日数据取值，同一天合并，未达里程碑就跳过。并列注明「并列」，小样本不硬凑三条。按本地零点切日，跨日会话可在两天各出现一次，不能将日会话数相加作全年会话数。[节奏统计](../../src-tauri/src/report/temporal.rs) · [每日查询](../../src-tauri/src/query/report_series.rs) | 选日低，跳转中 |
| 3. 常用和用量最大的模型相同吗 | 「A 在 126 天出现，最常用。B 只用了 18 天，却占全年 Token 的 42%。」 | 按模型统计有正用量的本地日期数与 Token 总量。两榜第一相同时合并成一句，未标注模型不参选，份额分母仍为全年总量。现有模型趋势只返回每期模型数和汇总量，需要补按模型分组的统计。[模型查询](../../src-tauri/src/query/series.rs) | 中，新增聚合 |
| 4. 哪些内容适合发出去 | 卡片墙支持勾选导出，并提供「只分享统计」预览 | 现有打码会替换项目名，金额仍可见。建议该预设省略费用、项目、对话摘录、Skill 名和自由文本，检查封面及总览中的重复字段。用户确认后仅导出选中卡片，保留原有全部导出。[打码与金额](../../src/lib/wrappedCopy.ts) · [批量导出](../../src/components/ReportPage.tsx) | 中，需核对各导出格式 |

## 现有体验中值得先改的细节

| 静态检查发现 | 建议验收场景 |
| --- | --- |
| [同比计算](../../src-tauri/src/report/annual.rs)在上年同期有一场会话时就能展示变化率。用户可能只保留了上年 12 月的日志。 | 上年只有一天记录时，显示「上年同期仅有 1 个活跃日」，不突出增长率。两期分别列出有记录的月份数。首末记录仅说明可见范围，无法证明中间记录完整。 |
| [年热力图](../../src/lib/wrappedTemporalCopy.ts)将未来日期补为零并标在范围内，[月柱](../../src-tauri/src/report/temporal.rs)也预填全年。 | 截至 4 月 15 日，4 月标「截至 15 日」，16 日之后留空，5–12 月仅保留月份刻度。过去没有记录的日期用浅色，未来日期不参与比较。 |
| [预览](../../src/report/wrapped/WrappedTemporalCards.tsx)可以按主力来源着色，[SVG](../../src/report/wrapped/svg/primitives.ts)只按用量等级取色。 | 切到来源模式后导出同一张节奏卡，预览、PNG、SVG 使用相同的来源配色和图例。 |
| [故事流](../../src/components/ReportStoryDeck.tsx)按序号定位，[语义卡](../../src/lib/wrappedCopy.ts)异步插入到人格卡之前。 | 停在人格卡等待分析结束，当前卡和复制目标仍为人格卡，新增卡只更新进度和导航。 |
| [工具与 Skill](../../src/lib/wrappedMetricCopy.ts)对比前后段调用总次数，两段纳入的会话数可能相差很大。 | 早期 10 场调用 50 次，后期 100 场调用 200 次。并列展示每场 5 次和 2 次，保留样本数。未覆盖的记录不按零次处理。 |

## 后续扩展

- **项目年历**。前三个规范项目各画一行 12 个月的活跃天数。突出持续时间最长的项目和回访月份。年报内沿用同一项目代号，跨年按规范项目关联，不能拿每年重新排名的 Project-01 直接比较。[项目排名与代号](../../src-tauri/src/report/wrapped.rs)
- **主力模型更替**。用每月用量份额展示趋势。可先试「连续两个完整月领先」再标转折，避免一次大任务或进行中的月份触发结论。历史太短时只展示双榜。[Spotify 排名变化](https://newsroom.spotify.com/2025-12-03/how-your-wrapped-is-made/)
- **新用户的第一年**。没有上年数据时，用首个有记录的日期、活跃日用量中位数和个人峰值填补同比区域。仅一天时只讲当天，避免把本机首次记录写成首次使用。[现有空状态](../../src/lib/wrappedAnnualCopy.ts)

以上都可以用本机规则生成，沿用[周期报告决策](../adr/0039-periodic-wrapped-reports.md)。不把 Token 增长写成效率提升，不推算节省工时或全网排名。新增聚合需核对 SQL 与内存结果，分享内容需覆盖中英文、打码开关、单卡及长图。

## 外部参考

| 官方资料 | 产品做法 | 码表年报可借鉴的做法 |
| --- | --- | --- |
| [Spotify Wrapped · Listening Archive](https://newsroom.spotify.com/2025-12-03/how-your-wrapped-is-made/) | 先按发现新音乐、收听高峰等条件筛选特别日期，再从中精选最多五天。 | 从本机消耗记录挑出「用过最多种模型的一天」「涉及项目最多的一天」等，合并重复日期，附上具体数量。 |
| [Strava · Year in Sport](https://support.strava.com/en-us/articles/15401959-how-do-i-view-my-year-in-sport) | 按活跃天数排出最多五项常做运动，有上年记录时逐项同比。 | 对比「使用天数最多」与「Token 最多」的模型，两者不同时才突出差异，避免一次大任务主导对全年习惯的判断。 |
| [Apple Music · 音乐回忆](https://support.apple.com/zh-cn/109356) | 并列提供当年、往年和全部订阅历史的常听榜单，分享时可选择包含所需统计的图片。 | 有多年记录时标出连续几年进入年度前三的项目，注明本机可见年份。分享时可单独隐藏费用和项目，不影响本机复盘。 |
| [GitHub Copilot · 用量指标字段](https://docs.github.com/en/copilot/reference/copilot-usage-metrics/metrics-api-fields#aggregated-enterprise-and-organization-report-fields) | 对缺失客户端遥测的用户数，实测为零填 0，字段尚不可用时留空或省略。 | 年度工具或响应速度趋势区分「观测为零」和「无有效样本」。缺样本月份留空，不据此判断停用或提速。 |
| [Spotify Wrapped · Top Song Quiz](https://newsroom.spotify.com/2025-12-03/2025-wrapped-user-experience/) | 用户先猜年度最常听的歌，再揭晓结果。 | 故事流可选一道「哪个月活跃天数最多」的题目。并列时跳过，静态海报直接展示答案。 |
| [GitHub · 个人贡献日历](https://docs.github.com/en/account-and-profile/how-tos/contribution-settings/viewing-contributions-on-your-profile) | 点击日历格查看当天活动，按住 Shift 可选择时间段。 | 让热力图和精选日期共用查看当天记录的入口。静态导出只保留日期和数字。 |
| [Google Photos · 2025 Recap](https://blog.google/products-and-platforms/products/photos/google-photos-2025-recap/) | 支持隐藏指定人物或照片后重新生成回顾。 | 分享前允许去掉某条对话摘录，保留本机原始统计。 |
