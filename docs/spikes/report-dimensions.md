# 报告新增维度调研

2026-12-15（历史调研记录）。范围覆盖桌面端周报、月报、年报和自选区间。候选项按个人回顾价值、现有数据覆盖和实现成本排序。代码核对只使用仓库中的字段、查询和决策记录，实际数据覆盖随来源和本机留存情况变化。

> **进度注记（2026-12-17）**：下文「第二批」中的**费用与缓存**、**模型响应体验**、**工具与 Skill 使用变化**，以及「进一步丰富报告」中的**年报极值里程碑与月度主力轨迹**已随 ADR 0039 落地（口径以 [ADR 0039](../adr/0039-periodic-wrapped-reports.md) 为准）；其余维度（跨月项目轨迹/回访、会话深度与活跃时长分布、验证恢复摩擦、上下文噪音入报、触达文件语言）保留为后续候选项。

## 现状

报告已有消耗量、会话数、活跃天数、估算费用、来源占比、模型与项目排行，以及热力图、连击、作息和深夜时刻。年报已有季度用量和上年同期对比，覆盖总 Token、输出 Token、会话数和活跃天数。对话语义层已有高频词、编程语言提及、提问风格、主题演进、排障三幕剧和人类高光。编程人格已引用部分协作特质。新增维度优先回答主力模型何时变化、哪些项目持续投入、典型会话有多深，以及哪些开销或协作摩擦值得回看。[报告领域词条](../../CONTEXT.md) · [周期报告决策](../adr/0039-periodic-wrapped-reports.md) · [年报统计](../../src-tauri/src/report/annual.rs) · [对话语义字段](../../src-tauri/src/domain/report_semantic.rs)

## 同类产品的做法

- **Spotify Wrapped** 在 2025 年按月展示前五艺人的排名变化，并从中选出个人高光。2026 年提供逐月明细和首次收听时间。年报可用同样的结构呈现主力模型或项目的更替，并给转折点提供对应月份和用量。[2025 Top Artist Sprint](https://newsroom.spotify.com/2025-12-03/how-your-wrapped-is-made/) · [2026 Listening Receipts](https://newsroom.spotify.com/2026-12-02/wrapped-explained-listening-receipts/)
- **Spotify Listening Stats** 结合近四周榜单和每周一条里程碑、新发现或特别时刻。周报可以挑出一条有基线、有日期的变化，让短周期报告也有值得回看的内容。[Listening Stats](https://newsroom.spotify.com/2025-11-06/spotify-new-feature-listening-stats/)
- **Apple Music Replay** 把全年洞察下钻到每月榜单和里程碑，并提供往年回顾。码表可以让年报里的转折点打开相应的月报，再定位到项目或日期。[Apple Music Replay](https://support.apple.com/en-us/109356)
- **WakaTime** 用插件活动心跳记录编码活动，其年报有日均时长、最活跃日、编辑器和语言。码表可以借鉴时长和典型会话的呈现，并沿用自身的本机调用间隔口径。[WakaTime Wrapped](https://wakatime.com/wrapped) · [年报示例](https://wakatime.com/a-look-back-at-2025/be9b08b7-fde8-4036-845c-3f2a3b19521b/jtycmmsjkm) · [活动心跳](https://wakatime.com/developers#heartbeats)
- **AI Wrapped** 按 agent、模型和项目展示活动与估算费用，公开说明历史会话缺失时会显示受影响来源及记录起点。码表可以给每个新增洞察附上可回查的数据范围。[AI Wrapped 项目说明](https://github.com/gulivan/ai-wrapped#what-it-shows)
- **GitHub Copilot** 有模型与聊天模式的交叉统计，还使用至少两个独立使用日衡量功能参与。码表可以用已有的「项目 × 来源」回答工具分工，并区分初次观察与跨日复用。[Copilot 指标字典](https://docs.github.com/en/copilot/reference/copilot-usage-metrics/copilot-usage-metrics)
- **Claude Code Insights** 分析近期本机会话里的使用模式与摩擦。在另一项 Claude Code 研究中，Anthropic 用通过的测试、匹配的提交等证据辅助判断任务结果。码表可先展示可观察的验证和错误事件，用户可从本机报告回查对应会话。[Claude Code Insights](https://code.claude.com/docs/en/costs#analyze-your-usage-patterns) · [Anthropic 会话研究](https://www.anthropic.com/research/claude-code-expertise)

## 优先增加的六个维度

| 优先级 | 维度 | 报告可以展示 | 本机数据与口径 |
| --- | --- | --- | --- |
| 第一批 | 模型与来源演进 | 每月主力模型和来源、领先者更替、新模型从首见到跨日复用。年报标最多三个转折点，月报突出本月变化。 | 按本地月份或周聚合消耗记录。首版按 Token 占比画固定的周期前五，余量归入「其他」。复用按独立活跃日计算，首见表述为「本机记录中首次」。[消耗记录](../../CONTEXT.md) · [趋势与拆分查询](../../src-tauri/src/query/series.rs) |
| 第一批 | 项目轨迹 | 年内首次出现、一直活跃、沉寂后回访的项目，前三项目的投入集中度，以及同一项目用得最多的来源。 | 按规范项目统计每月活跃天数和 Token。历史不足时仅展示记录内首见，有可见间隔时再展示回访。按现有规则跳过占位项目，导出使用既有打码代号。[项目归并](../adr/0035-desktop-worktree-canonical-project.md) · [项目汇总与匿名代号](../../src-tauri/src/report/wrapped.rs) |
| 第一批 | 会话深度与活跃时长 | 典型会话与长尾会话的 Token 差距（P50 / P90）、短长会话分布、日均 AI 协作活跃时间。 | 已有会话分位数和活跃时长算法。时长以同一会话内相隔不超过五分钟的相邻调用估算，重叠区间取并集，单次调用不贡献时长。进入报告前需对齐周期边界和会话纳入范围。[活跃时长聚合](../../src-tauri/src/activity.rs) · [行为画像字段](../../src-tauri/src/domain/behavior.rs) |
| 第二批 | 费用与缓存 | 哪些模型和项目贡献了主要已计价费用、估算缓存节省、加速档溢价，以及本期多少记录缺少价格。 | 复用现有计价和价格覆盖字段。缓存命中率在同一来源内比较，费用注明来源自带或估算，已计价金额和未定价记录一起展示。[用量统计与缓存口径](../../src-tauri/src/domain/stats.rs) · [费用构成](../../src-tauri/src/domain/overview.rs) · [加速档计价](../adr/0036-service-tier-pricing-and-push-compatibility.md) |
| 第二批 | 模型响应体验 | 常用模型的典型首字等待（P50）、长尾等待（P95）、典型输出速度和各自的有效样本数。 | 已有模型耗时分位数查询。按来源筛选以保持统计口径一致，首字与输出速度各自使用有效样本。展示估算标识，低覆盖时减少对比。[模型耗时查询](../../src-tauri/src/query/series.rs) · [响应耗时口径](../adr/0031-local-response-timing-estimates.md) |
| 第二批 | 工具与 Skill 的使用变化 | 读取、搜索、编辑、命令、代理等调用构成，常用 Skill 的跨日复用，以及变化最明显的工具类别。 | 复用已就绪的会话统计、工具与 Skill 摘要。附已就绪会话数和本期纳入会话数。使用整场摘要时，标注「本期纳入会话」口径。两端都具备同一覆盖口径时再做跨期对比。[行为画像查询](../../src-tauri/src/query/behavior.rs) · [对话语义统计](../../src-tauri/src/domain/report_semantic.rs) |

## 进一步丰富报告的五个方向

| 维度 | 建议展示 | 数据条件 |
| --- | --- | --- |
| 周期转折和里程碑 | 周报挑一件高光，例如一个新来源跨两天复用。年报回看换主力、项目回访、第 100 个活跃日等发生日期。 | 先做固定、可解释的规则。周报可用前四个对应星期范围的个人中位数作参照，进行中周期对齐截止日。缺数据时缩减高光数量。[每周高光参考](https://newsroom.spotify.com/2025-11-06/spotify-new-feature-listening-stats/) · [本地每日活动](../../src-tauri/src/query/report_series.rs) |
| 任务组合 | 按季度展示排查、测试、架构等主题所覆盖的会话占比，给每条变化配代表项目或会话。 | 扩充现有「探索方向」卡即可。分母是纳入主题分析的会话，主题允许重叠时说明百分比的含义，沿用抽样标识和脱敏引用。[主题演进数据](../../src-tauri/src/domain/report_semantic.rs) |
| 协作摩擦与验证 | 有结构化结果的工具出错、同一验证命令随后通过、最常见的重复失败类型。月报优先展示可回查的一个例子。 | 工具失败可复用会话摘要。同一验证的恢复路径需要配对的工具与结果事件。只有明确的退出状态或其他结构化证据才标为「验证通过」。[会话事件](../../src-tauri/src/domain/conversation.rs) · [行为画像查询](../../src-tauri/src/query/behavior.rs) · [Anthropic 会话研究](https://www.anthropic.com/research/claude-code-expertise) |
| 上下文增长与噪音 | 上下文峰值分布、出现压缩的会话占比，以及注入后未调用的 MCP / Skill。 | 复用上下文健康指标和会话体检。展示按来源计算的单项指标、是否来自注入快照，以及有效样本数。[上下文健康字段](../../src-tauri/src/domain/behavior.rs) · [会话体检规则](../../src-tauri/src/conversation/session_checkup_rules.rs) |
| 触达文件语言 | 按语言展示 AI 读过或改过的文件类别，区分文档、测试和实现文件。 | 需要从能可靠解析文件路径与工具类型的已就绪事件聚合。按会话去重并隐藏原始路径。当前报告中的语言字段统计对话提及，两项用独立标签。[语言提及字段](../../src-tauri/src/domain/report_semantic.rs) · [会话事件](../../src-tauri/src/domain/conversation.rs) |

## 周期与展示

- **周报**优先保留一条高光和少量可复盘指标，例如首次跨日使用的模型、典型会话深度和验证摩擦。
- **月报**优先展示变化对照，例如来源迁移、项目分工、费用与缓存、工具使用变化。历史比较注明环比区间，进行中按同一日历截止口径对齐。
- **年报和长区间**适合按月讲主力如何变化、项目投入怎样分布，再挑最多三个有证据的转折。自然年使用现有同比，自选区间需要明确标明比较的起止日期。

预览里的证据钻取可以直达本机项目、日期或会话。分享卡适合保留结论、时间范围和简短样本说明。活动时长、模型耗时、语义样本分别用各自的统计口径。遇到首次导入或历史留存缺口，展示观察到的最早日期并谨慎选择「首见」和「回访」措辞。[分享边界与抽样规则](../adr/0039-periodic-wrapped-reports.md) · [AI Wrapped 的历史覆盖说明](https://github.com/gulivan/ai-wrapped)

涉及产出效率的指标需要直接结果证据和合理对照。合并 PR、生产交付、用户验收等应作为独立议题评估。现有报告边界以本机消耗记录和已就绪对话统计为准，Cursor 账号用量按独立分区展示。[报告决策](../adr/0039-periodic-wrapped-reports.md) · [SPACE 生产力研究](https://www.microsoft.com/en-us/research/publication/the-space-of-developer-productivity-theres-more-to-it-than-you-think/) · [DORA 交付指标](https://dora.dev/guides/dora-metrics/)
