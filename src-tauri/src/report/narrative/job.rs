//! Stage 3 报告叙事增强后台任务状态与共享 CLI 互斥闸门（ADR 0039）。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::domain::{
    ReportNarrativeCallId, ReportNarrativeDto, ReportNarrativeProgressDto, ReportNarrativeStatus,
};
use crate::work_notes::{CliGateLease, CliGenerationGate, CliTaskKind, CANCELLED_MESSAGE};

pub(crate) const TOTAL_NARRATIVE_CALLS: u32 = 3;

struct NarrativeJobState {
    run_id: u64,
    period_key: String,
    status: ReportNarrativeStatus,
    completed_calls: u32,
    total_calls: u32,
    current_step: Option<ReportNarrativeCallId>,
    error: String,
    result: Option<ReportNarrativeDto>,
    lease: Option<CliGateLease>,
}

impl Default for NarrativeJobState {
    fn default() -> Self {
        Self {
            run_id: 0,
            period_key: String::new(),
            status: ReportNarrativeStatus::Idle,
            completed_calls: 0,
            total_calls: TOTAL_NARRATIVE_CALLS,
            current_step: None,
            error: String::new(),
            result: None,
            lease: None,
        }
    }
}

impl NarrativeJobState {
    fn snapshot(&self) -> ReportNarrativeProgressDto {
        ReportNarrativeProgressDto {
            run_id: self.run_id,
            period_key: self.period_key.clone(),
            status: self.status,
            completed_calls: self.completed_calls,
            total_calls: self.total_calls,
            current_step: self.current_step,
            error: self.error.clone(),
            result: self.result.clone(),
        }
    }
}

/// 报告 Stage 3 叙事增强后台任务句柄：与 `WorkNotesJob` 共享同一 `CliGenerationGate`。
pub struct ReportNarrativeJob {
    cancel: AtomicBool,
    gate: Arc<CliGenerationGate>,
    state: Mutex<NarrativeJobState>,
}

impl Default for ReportNarrativeJob {
    fn default() -> Self {
        Self::with_gate(Arc::new(CliGenerationGate::new()))
    }
}

impl ReportNarrativeJob {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_gate(gate: Arc<CliGenerationGate>) -> Self {
        Self {
            cancel: AtomicBool::new(false),
            gate,
            state: Mutex::new(NarrativeJobState::default()),
        }
    }

    pub fn cancel_flag(&self) -> &AtomicBool {
        &self.cancel
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    /// 同步获取共享 CLI 互斥闸门并登记新任务；另一项 CLI 总结运行中时同步返回清晰错误。
    pub fn begin(&self, period_key: String) -> Result<(u64, ReportNarrativeProgressDto), String> {
        let mut state = self.lock();
        if state.status == ReportNarrativeStatus::Running {
            return Err("正在生成报告叙事增强".to_string());
        }
        let lease = self.gate.try_acquire(CliTaskKind::ReportNarrative)?;
        state.run_id = state.run_id.saturating_add(1);
        state.period_key = period_key;
        state.status = ReportNarrativeStatus::Running;
        state.completed_calls = 0;
        state.total_calls = TOTAL_NARRATIVE_CALLS;
        state.current_step = Some(ReportNarrativeCallId::ThemesEvolution);
        state.error.clear();
        state.result = None;
        state.lease = Some(lease);
        self.cancel.store(false, Ordering::SeqCst);
        Ok((state.run_id, state.snapshot()))
    }

    pub fn set_period_key(&self, run_id: u64, period_key: String) {
        let mut state = self.lock();
        if state.run_id == run_id {
            state.period_key = period_key;
        }
    }

    pub fn set_current_step(&self, run_id: u64, step: ReportNarrativeCallId) {
        let mut state = self.lock();
        if state.run_id == run_id {
            state.current_step = Some(step);
        }
    }

    pub fn record_call_completed(&self, run_id: u64) {
        let mut state = self.lock();
        if state.run_id == run_id {
            state.completed_calls = state
                .completed_calls
                .saturating_add(1)
                .min(state.total_calls);
        }
    }

    pub fn run_generation(
        &self,
        run_id: u64,
        run: impl FnOnce() -> Result<ReportNarrativeDto, String>,
    ) {
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run))
            .unwrap_or_else(|_| Err("报告叙事增强后台任务异常终止，请重试".to_string()));
        self.finish(run_id, outcome);
    }

    pub fn finish(&self, run_id: u64, result: Result<ReportNarrativeDto, String>) {
        let cancelled = self.is_cancelled()
            || result
                .as_ref()
                .err()
                .is_some_and(|error| error == CANCELLED_MESSAGE);
        let mut state = self.lock();
        if state.run_id != run_id {
            return;
        }
        state.lease = None;
        state.current_step = None;
        if cancelled {
            state.status = ReportNarrativeStatus::Cancelled;
            state.error.clear();
            state.result = None;
            return;
        }
        match result {
            Ok(dto) => {
                state.status = ReportNarrativeStatus::Done;
                state.completed_calls = state.total_calls;
                state.error.clear();
                state.result = Some(dto);
            }
            Err(error) => {
                state.status = ReportNarrativeStatus::Error;
                state.error = error;
                state.result = None;
            }
        }
    }

    pub fn request_cancel(&self) -> ReportNarrativeProgressDto {
        self.cancel.store(true, Ordering::SeqCst);
        self.snapshot()
    }

    pub fn snapshot(&self) -> ReportNarrativeProgressDto {
        self.lock().snapshot()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, NarrativeJobState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}
