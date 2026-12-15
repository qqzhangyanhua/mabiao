export const carryZh = {
  "在其他工具中继续": "在其他工具中继续",
  "跨工具会话流转": "跨工具会话流转",
  "把当前对话主干带到另一个 AI 工具继续工作；源会话全程只读零改动。":
    "把当前对话主干带到另一个 AI 工具继续工作；源会话全程只读零改动。",
  "选择目标工具": "选择目标工具",
  "正在检测可用目标工具…": "正在检测可用目标工具…",
  "当前来源暂无可用的流转目标": "当前来源暂无可用的流转目标",
  "纯文件新建": "纯文件新建",
  "CLI 导入": "CLI 导入",
  "不可用": "不可用",
  "正在分析会话并生成流转预览…": "正在分析会话并生成流转预览…",
  "流转预览": "流转预览",
  "消息": "消息",
  "Shell 调用": "Shell 调用",
  "工具笔记": "工具笔记",
  "图片": "图片",
  "截断结果": "截断结果",
  "丢弃思考块": "丢弃思考块",
  "工作目录": "工作目录",
  "写入目录": "写入目录",
  "导入方式": "导入方式",
  "通过官方 opencode session import 导入（不直写 SQLite）":
    "通过官方 opencode session import 导入（不直写 SQLite）",
  "原会话全程只读零改动；历史助手消息标记 <synthetic> 且不携带计费 token，下轮摄取绝不双计也不触发未定价诊断。":
    "原会话全程只读零改动；历史助手消息标记 <synthetic> 且不携带计费 token，下轮摄取绝不双计也不触发未定价诊断。",
  "源文件未变化，将直接复用已流转会话 {v0}，不重复创建文件。":
    "源文件未变化，将直接复用已流转会话 {v0}，不重复创建文件。",
  "正在流转…": "正在流转…",
  "确认流转": "确认流转",
  "确认通过 OpenCode CLI 导入": "确认通过 OpenCode CLI 导入",
  "复用已流转会话": "复用已流转会话",
  "流转完成": "流转完成",
  "已命中防重缓存": "已命中防重缓存",
  "已创建新会话，可立即复制恢复命令或在首选终端打开继续工作。":
    "已创建新会话，可立即复制恢复命令或在首选终端打开继续工作。",
  "源文件未变化，已直接返回之前创建的同一目标会话，未产生重复文件。":
    "源文件未变化，已直接返回之前创建的同一目标会话，未产生重复文件。",
  "目标会话 ID": "目标会话 ID",
  "目标文件": "目标文件",
  "流转到其他工具": "流转到其他工具",
  "重新预览": "重新预览",
  "原始会话文件当前不可用，无法流转": "原始会话文件当前不可用，无法流转",
} as const;

export const carryEn: { [K in keyof typeof carryZh]: string } = {
  "在其他工具中继续": "Continue in another agent",
  "跨工具会话流转": "Session Carry",
  "把当前对话主干带到另一个 AI 工具继续工作；源会话全程只读零改动。":
    "Carry this conversation trunk into another AI coding agent; the source session stays strictly read-only.",
  "选择目标工具": "Choose target agent",
  "正在检测可用目标工具…": "Checking available target agents…",
  "当前来源暂无可用的流转目标": "No carry targets are currently available for this source",
  "纯文件新建": "New file",
  "CLI 导入": "CLI import",
  "不可用": "Unavailable",
  "正在分析会话并生成流转预览…": "Analyzing conversation and building preview…",
  "流转预览": "Carry preview",
  "消息": "Messages",
  "Shell 调用": "Shell calls",
  "工具笔记": "Tool notes",
  "图片": "Images",
  "截断结果": "Truncated results",
  "丢弃思考块": "Dropped thinking",
  "工作目录": "Working directory",
  "写入目录": "Target directory",
  "导入方式": "Import method",
  "通过官方 opencode session import 导入（不直写 SQLite）":
    "Delegated via official opencode session import (never writes SQLite directly)",
  "原会话全程只读零改动；历史助手消息标记 <synthetic> 且不携带计费 token，下轮摄取绝不双计也不触发未定价诊断。":
    "Source files remain read-only; carried assistant messages are tagged <synthetic> with no billable tokens, avoiding double-counting and unpriced diagnostics.",
  "源文件未变化，将直接复用已流转会话 {v0}，不重复创建文件。":
    "Source is unchanged; confirming will reuse existing carried session {v0} without creating duplicate files.",
  "正在流转…": "Carrying…",
  "确认流转": "Confirm carry",
  "确认通过 OpenCode CLI 导入": "Confirm OpenCode CLI import",
  "复用已流转会话": "Reuse carried session",
  "流转完成": "Carry complete",
  "已命中防重缓存": "Cached",
  "已创建新会话，可立即复制恢复命令或在首选终端打开继续工作。":
    "New target session created. Copy the resume command or open it directly in your preferred terminal.",
  "源文件未变化，已直接返回之前创建的同一目标会话，未产生重复文件。":
    "Source was unchanged, so the previously carried session ID was reused with no duplicate file created.",
  "目标会话 ID": "Target session ID",
  "目标文件": "Target file",
  "流转到其他工具": "Carry to another agent",
  "重新预览": "Refresh preview",
  "原始会话文件当前不可用，无法流转": "Source session file is unavailable for carry",
};
