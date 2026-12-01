---
name: harness-plan
description: Use before edits spanning multiple modules or touching AGENTS.md Security boundaries.
---

# Plan

## Trigger

改动跨多个模块，或涉及 AGENTS.md Security 中的边界。

## Inputs

任务、预期修改路径、AGENTS.md、相关层清单与 ADR。

## Steps

1. 用一句话写目标，回答：是真实问题吗、有更简单的方法吗、哪些现有行为会受影响？
2. 列出预期修改文件；按 AGENTS.md Read 读取涉及层、术语及 ADR，直到每个修改路径都有对应依据。
3. 标明命中的 Security 类别，区分真实边界和扫描名称误报；风险路径清单以 AGENTS.md 为准。
4. 从 AGENTS.md Commands 选择根检查和受影响独立项目的检查，写出执行目录、前置条件及验证目标。
5. 写回滚方式，保留任务开始前已有的用户改动。

## Output

目标、文件、风险、验证、回滚均明确的最小改动计划。

## Verify

每个受影响模块都有验证命令；没有已确认命令时写 `Not configured` 并说明缺口，不猜 runner。

## Stop

按 AGENTS.md Security 处理风险边界；缺少对应授权时先提交计划请求审阅，收到授权再编辑。当前任务已有明确授权的范围继续执行。
