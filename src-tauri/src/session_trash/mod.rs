//! 会话回收站（Session Trash）与按低 Token 批量清理模块（#529 / ADR 0037 / ADR 0004）。
//!
//! 所有用户会话文件移动与恢复严格委托 `crate::user_files` 受控底座（#523）；
//! 本模块严禁执行任何永久删除用户会话文件（`rm`）操作。

mod ops;
mod targets;

pub const LOW_TOKEN_THRESHOLDS: &[i64] = &[10_000, 20_000, 50_000, 100_000];

#[cfg(test)]
pub(crate) use ops::move_to_trash_with_mover;
pub use ops::{
    ensure_trash_dir_for_open, inspect_sessions_with_env, list_trashed, move_to_trash_with_env,
    open_trash_dir, preview_move_to_trash_with_env, restore_from_trash_with_env,
    select_low_token_sessions_with_env,
};
pub use targets::{disabled_source_reasons, pure_file_source_slugs};
