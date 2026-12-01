---
name: harness-debug
description: Use when scripts/check.sh or a documented check fails and the cause is not already explained by the current diff.
---

# Debug

## Trigger

根检查脚本或 AGENTS.md Commands 中的检查失败，当前 diff 不能直接解释原因。

## Inputs

完整失败命令、执行目录、输出、当前修改，以及环境前置条件。

## Steps

1. 找到第一处实际错误，区分源码失败、依赖/网络失败、权限限制和缺少测试前置条件。
2. 对照 AGENTS.md Commands 确认命令与目录；命中模块边界时读 ARCHITECTURE.md，命中业务层时读对应层清单和 ADR。
3. 使用已有 fixture 或临时目录复现；沿出错路径缩小原因，直到证据能解释失败。日志位置以实际命令输出为准。
4. 任务包含修复授权时，只修证据指向的最小原因；仅诊断任务输出结论和修复建议。

## Output

原因与证据、修改文件（如有）、复验命令及前置条件。

## Verify

重跑原失败命令；仍失败则如实标为 failed，无法执行则写明 blocked/skipped 原因。修复完成后补齐 AGENTS.md 要求的检查。

## Stop

触及 Security 边界且未获授权时按 AGENTS.md 请求审阅。无已确认命令时先检查配置与 CI，仍无法确认则标 `Needs human confirmation`。不得通过吞错或放宽断言伪造通过。
