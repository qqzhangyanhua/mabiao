/** Claude Code 项目会话目录迁移（#530 / ADR 0037）界面词条。中文值与键相同。 */
export const ui15Zh = {
  "项目操作菜单": "项目操作菜单",
  "迁移项目会话": "迁移项目会话",
  "迁移 Claude Code 项目会话": "迁移 Claude Code 项目会话",
  "关闭迁移项目会话弹窗": "关闭迁移项目会话弹窗",
  "源项目路径": "源项目路径",
  "目标项目绝对路径": "目标项目绝对路径",
  "例如 /Users/name/new-project": "例如 /Users/name/new-project",
  "选择目录": "选择目录",
  "选择目标项目目录": "选择目标项目目录",
  "预览迁移": "预览迁移",
  "确认迁移": "确认迁移",
  "正在执行只读安全校验并生成 SHA-256 确认 Token…": "正在执行只读安全校验并生成 SHA-256 确认 Token…",
  "受影响会话": "受影响会话",
  "文件数": "文件数",
  "总体积": "总体积",
  "改键用量行": "改键用量行",
  "（含 {v0} 条已归档）": "（含 {v0} 条已归档）",
  "源会话目录": "源会话目录",
  "目标会话目录": "目标会话目录",
  "SHA-256 确认 Token": "SHA-256 确认 Token",
  "确认后将先留存字节级原件备份（排除在用户备份包外），重写顶层 cwd 与 sessions-index.json 并原子切换目录，随后在同一 SQLite 事务内原地改键 5 张缓存表并重建 usage_rollup（零双计）。":
    "确认后将先留存字节级原件备份（排除在用户备份包外），重写顶层 cwd 与 sessions-index.json 并原子切换目录，随后在同一 SQLite 事务内原地改键 5 张缓存表并重建 usage_rollup（零双计）。",
  "正在备份原件、原子切换目录并同步改键 SQLite 缓存…":
    "正在备份原件、原子切换目录并同步改键 SQLite 缓存…",
  "请输入目标项目绝对路径": "请输入目标项目绝对路径",
  "目标路径必须是绝对路径": "目标路径必须是绝对路径",
  "目标路径不能包含 .. 路径穿越片段": "目标路径不能包含 .. 路径穿越片段",
  "目标项目路径不能与源项目路径相同": "目标项目路径不能与源项目路径相同",
  "已迁移 Claude Code 项目会话至 {v0}（{v1} 场会话、{v2} 条用量记录已同步改键，原件已保留字节级备份）":
    "已迁移 Claude Code 项目会话至 {v0}（{v1} 场会话、{v2} 条用量记录已同步改键，原件已保留字节级备份）",
} as const;

export const ui15En: { [K in keyof typeof ui15Zh]: string } = {
  "项目操作菜单": "Project actions menu",
  "迁移项目会话": "Relocate project sessions",
  "迁移 Claude Code 项目会话": "Relocate Claude Code project sessions",
  "关闭迁移项目会话弹窗": "Close relocate project sessions dialog",
  "源项目路径": "Source project path",
  "目标项目绝对路径": "Target project absolute path",
  "例如 /Users/name/new-project": "e.g. /Users/name/new-project",
  "选择目录": "Choose folder",
  "选择目标项目目录": "Choose target project directory",
  "预览迁移": "Preview relocation",
  "确认迁移": "Confirm relocation",
  "正在执行只读安全校验并生成 SHA-256 确认 Token…":
    "Running read-only safety checks and computing SHA-256 confirmation token...",
  "受影响会话": "Affected sessions",
  "文件数": "Files",
  "总体积": "Total size",
  "改键用量行": "Usage rows re-keyed",
  "（含 {v0} 条已归档）": " (incl. {v0} archived)",
  "源会话目录": "Source session folder",
  "目标会话目录": "Target session folder",
  "SHA-256 确认 Token": "SHA-256 confirmation token",
  "确认后将先留存字节级原件备份（排除在用户备份包外），重写顶层 cwd 与 sessions-index.json 并原子切换目录，随后在同一 SQLite 事务内原地改键 5 张缓存表并重建 usage_rollup（零双计）。":
    "After confirmation, originals are backed up byte-for-byte (excluded from user backups), top-level cwd and sessions-index.json are rewritten, the folder switches atomically, and all 5 SQLite cache tables plus usage_rollup are re-keyed in one transaction with zero double-counting.",
  "正在备份原件、原子切换目录并同步改键 SQLite 缓存…":
    "Backing up originals, switching folders atomically, and re-keying SQLite cache...",
  "请输入目标项目绝对路径": "Enter the target project absolute path",
  "目标路径必须是绝对路径": "Target path must be an absolute path",
  "目标路径不能包含 .. 路径穿越片段": "Target path cannot contain .. traversal segments",
  "目标项目路径不能与源项目路径相同": "Target project path must differ from the source project path",
  "已迁移 Claude Code 项目会话至 {v0}（{v1} 场会话、{v2} 条用量记录已同步改键，原件已保留字节级备份）":
    "Relocated Claude Code project sessions to {v0} ({v1} sessions and {v2} usage rows re-keyed; byte-for-byte original backup preserved)",
};
