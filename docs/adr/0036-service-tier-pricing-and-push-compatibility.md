# 加速档位计价与推送协议兼容策略

Codex（`service_tier`：`priority` / `fast` / `ultrafast` / `flex`）与 Claude Code（`usage.speed`：`fast`）支持加速或弹性服务档位，其真实费率可能显著高于标准档。但当前适配器未采集档位，签名匹配还将 `"fast"` 当作噪音词剥离；若无 `native_cost`，按标准档计价会系统性低估费用。

**决定**：消耗记录与共享计价库 `crates/pricing` 显式记录规范化加速档位（`""` 标准、`priority`、`fast`、`ultrafast`、`flex`），并纳入桌面 `usage_rollup` 主键。计价优先级维持不变：来源自带 `native_cost` 始终最高优先且不再二次加乘；推导计价优先查 LiteLLM 快照或用户价目中的对应档位费率（`fast` 缺独立费率时可回落查 `priority`），若仍无对应档位单价，**不写死硬编码倍率**，改为按标准档估算并显式标明加速档位未命中溢价单价。仅在非 `native_cost`、命中档位费率且高于标准基准价时将差额记为正的 `speed_premium_usd`（`flex` 折价不计负溢价，也不从 `native_cost` 倒扣）。同时将 `"fast"` 从签名匹配噪音词表中移除。

推送协议与远程服务沿用 ADR 0030 范式：`crates/push-protocol` 保持 `PROTOCOL_VERSION = 1`，新增可选 `service_tier` 字段且**不进入 `usage_fingerprint`**；省略字段代表旧客户端（插入默认标准档，冲突时不覆盖已存值）；显式传值（含标准档）在冲突时更新该列并重算团队统一费用，不覆盖本机费用快照。远程库通过新增迁移扩展列，不修改已有迁移。

## 考虑过的做法

- **内置硬编码倍率（如 priority 2×、Claude fast 6×）**：上游厂商调价或不同模型倍率分化时会静默算错，违背码表诚实性原则。
- **把 `service_tier` 放进 `usage_fingerprint`**：强制重推旧记录时会产生重复消耗记录。
- **在 `PriceEntry` 里平铺几十个档位列**：会大幅膨胀快照与 `prices.json`；改为轻量可选嵌套档位费率结构，并在 SQL 临时价目表按 `(model, provider, service_tier)` 展平。

## 后果

- 历史未重推的远程记录在强制重推前仍按标准档计算团队统一费用。
- 总览费用构成切面中，四档（输入 / 输出 / 缓存读 / 缓存写）按标准基准价汇总，加速溢价单列切片，与原生整笔费用相加正好等于已定价总费用，不重复计算。
- 以后不要把 `service_tier` 加入 `usage_fingerprint`。
