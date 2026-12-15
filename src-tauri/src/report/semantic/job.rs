//! Stage 2 本机对话语义分析的单飞异步任务状态机（挂在 `AppState` 上供前端轮询）。
//!
//! 关键不变量：
//! - 单飞运行：用户切换报告周期调用 `begin` 时，自动将上一轮取消标志置为 `true` 并立即启动新周期；
//! - 每次启动递增 `run_id`，旧线程退出或写进度时若 `run_id` 不匹配会被静默忽略，绝不污染新周期结果。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use crate::domain::{ReportSemanticDto, ReportSemanticProgressDto, ReportSemanticStatus};

use super::SemanticError;

struct JobInner {
    next_run_id: u64,
    active_cancel: Option<Arc<AtomicBool>>,
    state: ReportSemanticProgressDto,
}

impl Default for JobInner {
    fn default() -> Self {
        Self {
            next_run_id: 0,
            active_cancel: None,
            state: ReportSemanticProgressDto {
                run_id: 0,
                period_key: String::new(),
                status: ReportSemanticStatus::Idle,
                done: 0,
                total: 0,
                error: String::new(),
                result: None,
            },
        }
    }
}

pub struct ReportSemanticJob {
    inner: Mutex<JobInner>,
}

impl Default for ReportSemanticJob {
    fn default() -> Self {
        Self {
            inner: Mutex::new(JobInner::default()),
        }
    }
}

impl ReportSemanticJob {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock_inner(&self) -> MutexGuard<'_, JobInner> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// 取消任何在途旧周期扫描，并立即以新 `run_id` 启动下一轮。
    pub fn begin(&self, period_key: String) -> (u64, Arc<AtomicBool>, ReportSemanticProgressDto) {
        let mut guard = self.lock_inner();
        if let Some(prev_cancel) = guard.active_cancel.take() {
            prev_cancel.store(true, Ordering::SeqCst);
        }
        guard.next_run_id = guard.next_run_id.saturating_add(1);
        let run_id = guard.next_run_id;
        let cancel = Arc::new(AtomicBool::new(false));
        guard.active_cancel = Some(Arc::clone(&cancel));
        guard.state = ReportSemanticProgressDto {
            run_id,
            period_key,
            status: ReportSemanticStatus::Running,
            done: 0,
            total: 0,
            error: String::new(),
            result: None,
        };
        (run_id, cancel, guard.state.clone())
    }

    /// 主动取消当前扫描。
    pub fn cancel_current(&self) -> ReportSemanticProgressDto {
        let mut guard = self.lock_inner();
        if let Some(cancel) = guard.active_cancel.take() {
            cancel.store(true, Ordering::SeqCst);
        }
        if guard.state.status == ReportSemanticStatus::Running {
            guard.state.status = ReportSemanticStatus::Cancelled;
            guard.state.error.clear();
            guard.state.result = None;
        }
        guard.state.clone()
    }

    pub fn set_period_key(&self, run_id: u64, period_key: String) {
        let mut guard = self.lock_inner();
        if guard.state.run_id == run_id {
            guard.state.period_key = period_key;
        }
    }

    pub fn set_total(&self, run_id: u64, total: u32) {
        let mut guard = self.lock_inner();
        if guard.state.run_id == run_id && guard.state.status == ReportSemanticStatus::Running {
            guard.state.total = total;
        }
    }

    pub fn set_done(&self, run_id: u64, done: u32) {
        let mut guard = self.lock_inner();
        if guard.state.run_id == run_id && guard.state.status == ReportSemanticStatus::Running {
            guard.state.done = done;
        }
    }

    pub fn finish(&self, run_id: u64, outcome: Result<ReportSemanticDto, SemanticError>) {
        let mut guard = self.lock_inner();
        if guard.state.run_id != run_id {
            return;
        }
        guard.active_cancel = None;
        match outcome {
            Ok(dto) => {
                guard.state.period_key = dto.period_key.clone();
                guard.state.done = guard.state.total.max(dto.coverage.sampled_sessions);
                guard.state.total = guard.state.total.max(dto.coverage.sampled_sessions);
                guard.state.status = ReportSemanticStatus::Done;
                guard.state.error.clear();
                guard.state.result = Some(dto);
            }
            Err(SemanticError::Cancelled) => {
                guard.state.status = ReportSemanticStatus::Cancelled;
                guard.state.error.clear();
                guard.state.result = None;
            }
            Err(SemanticError::Failed(message)) => {
                guard.state.status = ReportSemanticStatus::Error;
                guard.state.error = message;
                guard.state.result = None;
            }
        }
    }

    pub fn run_task(
        &self,
        run_id: u64,
        task: impl FnOnce() -> Result<ReportSemanticDto, SemanticError>,
    ) {
        let outcome =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(task)).unwrap_or_else(|_| {
                Err(SemanticError::Failed(
                    "报告对话语义分析异常终止".to_string(),
                ))
            });
        self.finish(run_id, outcome);
    }

    pub fn snapshot(&self) -> ReportSemanticProgressDto {
        self.lock_inner().state.clone()
    }
}
