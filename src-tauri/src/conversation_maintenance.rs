use std::sync::atomic::{AtomicBool, Ordering};

use tauri::Manager;

use crate::{store, AppState};

struct RunningGuard<'a>(&'a AtomicBool);

impl<'a> RunningGuard<'a> {
    fn acquire(flag: &'a AtomicBool) -> Option<Self> {
        if flag.swap(true, Ordering::AcqRel) {
            return None;
        }
        Some(Self(flag))
    }
}

impl Drop for RunningGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// 对话派生缓存的持续维护（ADR 0024）。
///
/// 用 `AtomicBool` 防重入：摄取、重建缓存、补建结束、启动后迁移都可能触发它，但同一时刻
/// 只跑一个。先在读锁下问 `conversation_fts_needs_optimize`——只读一行维护表，开销为零；
/// 需要时才拿写锁做倒排整份重灌 + 条件 `VACUUM` + 实测占用。
pub(crate) fn spawn_conversation_fts_maintenance(app: &tauri::AppHandle) {
    static RUNNING: AtomicBool = AtomicBool::new(false);
    let Some(running) = RunningGuard::acquire(&RUNNING) else {
        return;
    };
    let app = app.clone();
    std::thread::spawn(move || {
        let _running = running;
        let state = app.state::<AppState>();
        let needs = {
            let Ok(conn) = state.lock_read() else {
                return;
            };
            store::conversation_fts_needs_optimize(&conn).unwrap_or(false)
        };
        if !needs {
            return;
        }
        let Ok(conn) = state.lock_write() else {
            return;
        };
        // 再查一次：等锁期间可能已有别的路径做了。
        if !store::conversation_fts_needs_optimize(&conn).unwrap_or(false) {
            return;
        }
        if let Err(error) = store::compact_conversation_fts(&conn) {
            eprintln!("对话正文索引整理失败：{error}");
            return;
        }
        if store::database_vacuum_is_due(&conn).unwrap_or(false) {
            if let Err(error) = store::vacuum(&conn) {
                eprintln!("对话派生缓存整理后回收磁盘空间失败：{error}");
            }
        }
        let bytes = store::measure_conversation_index_bytes(&conn);
        if let Err(error) = store::store_conversation_index_bytes(&conn, bytes) {
            eprintln!("对话索引占用记录失败：{error}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maintenance_can_restart_after_an_early_return_or_panic() {
        let flag = AtomicBool::new(false);
        let no_work = || {
            let _running = RunningGuard::acquire(&flag).unwrap();
            assert!(RunningGuard::acquire(&flag).is_none());
        };
        no_work();
        let failure = std::panic::catch_unwind(|| {
            let _running = RunningGuard::acquire(&flag).unwrap();
            panic!("maintenance interrupted");
        });
        assert!(failure.is_err());
        no_work();
    }
}
