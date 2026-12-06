//! 会话流转幂等防重与并发点击单飞缓存。
//!
//! 缓存键为 `((canonical_source_paths, size, mtime_ns), source_session_id, target_source)`：
//! - 源文件未变化时连续点击同一目标直接命中缓存，返回同一新会话 ID，不产生重复文件；
//! - 并发点击同一未变会话时，后发请求在条件变量上等待领跑请求完成并复用其结果；
//! - 领跑请求失败或 panic 时通过 RAII 守卫清理在途槽位并唤醒等待方，绝不死锁。

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};

use crate::domain::{SessionCarryStatsDto, Source};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CarryCacheKey {
    pub source_files: Vec<(PathBuf, u64, i64)>,
    pub source_session_id: String,
    pub target: &'static str,
}

impl CarryCacheKey {
    pub fn new(
        source_files: Vec<(PathBuf, u64, i64)>,
        source_session_id: String,
        target: Source,
    ) -> Self {
        Self {
            source_files,
            source_session_id,
            target: target.as_str(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedCarryOutcome {
    pub target_session_id: String,
    pub target_path: Option<PathBuf>,
    pub cwd: String,
    pub stats: SessionCarryStatsDto,
}

type InFlightSlot = Arc<(Mutex<Option<Result<CachedCarryOutcome, String>>>, Condvar)>;

enum CacheEntry {
    InFlight(InFlightSlot),
    Ready(CachedCarryOutcome),
}

#[derive(Default)]
pub struct SessionCarryCache {
    entries: Mutex<HashMap<CarryCacheKey, CacheEntry>>,
}

impl SessionCarryCache {
    /// 只读探测缓存是否已存在有效结果（纯文件目标额外校验落盘文件仍在）。
    pub fn peek(&self, key: &CarryCacheKey) -> Option<CachedCarryOutcome> {
        let entries = self.entries.lock().unwrap_or_else(|p| p.into_inner());
        match entries.get(key) {
            Some(CacheEntry::Ready(outcome)) if outcome_still_valid(outcome) => {
                Some(outcome.clone())
            }
            _ => None,
        }
    }

    /// 以单飞语义执行或复用缓存结果：返回 `(结果, 是否命中缓存/并发复用)`。
    pub fn get_or_try_insert_with(
        &self,
        key: CarryCacheKey,
        compute: impl FnOnce() -> Result<CachedCarryOutcome, String>,
    ) -> Result<(CachedCarryOutcome, bool), String> {
        enum LookupAction {
            Hit(CachedCarryOutcome),
            Wait(InFlightSlot),
            Lead(InFlightSlot),
        }

        let action = {
            let mut entries = self.entries.lock().unwrap_or_else(|p| p.into_inner());
            match entries.get(&key) {
                Some(CacheEntry::Ready(outcome)) if outcome_still_valid(outcome) => {
                    LookupAction::Hit(outcome.clone())
                }
                Some(CacheEntry::InFlight(slot)) => LookupAction::Wait(Arc::clone(slot)),
                Some(CacheEntry::Ready(_)) | None => {
                    entries.remove(&key);
                    let slot: InFlightSlot = Arc::new((Mutex::new(None), Condvar::new()));
                    entries.insert(key.clone(), CacheEntry::InFlight(Arc::clone(&slot)));
                    LookupAction::Lead(slot)
                }
            }
        };

        let waiter = match action {
            LookupAction::Hit(outcome) => return Ok((outcome, true)),
            LookupAction::Wait(slot) => return wait_for_slot(slot),
            LookupAction::Lead(slot) => slot,
        };

        let mut guard = InFlightGuard {
            cache: self,
            key,
            slot: waiter,
            settled: false,
        };
        let result = compute();
        guard.settle(&result);
        result.map(|outcome| (outcome, false))
    }
}

struct InFlightGuard<'a> {
    cache: &'a SessionCarryCache,
    key: CarryCacheKey,
    slot: InFlightSlot,
    settled: bool,
}

impl InFlightGuard<'_> {
    fn settle(&mut self, result: &Result<CachedCarryOutcome, String>) {
        if self.settled {
            return;
        }
        self.settled = true;
        {
            let mut entries = self.cache.entries.lock().unwrap_or_else(|p| p.into_inner());
            match result {
                Ok(outcome) => {
                    entries.insert(self.key.clone(), CacheEntry::Ready(outcome.clone()));
                }
                Err(_) => {
                    entries.remove(&self.key);
                }
            }
        }
        let (lock, cvar) = &*self.slot;
        let mut state = lock.lock().unwrap_or_else(|p| p.into_inner());
        *state = Some(result.clone());
        cvar.notify_all();
    }
}

impl Drop for InFlightGuard<'_> {
    fn drop(&mut self) {
        if !self.settled {
            self.settle(&Err("会话流转执行异常中止，请重试".to_string()));
        }
    }
}

fn wait_for_slot(slot: InFlightSlot) -> Result<(CachedCarryOutcome, bool), String> {
    let (lock, cvar) = &*slot;
    let mut state = lock.lock().unwrap_or_else(|p| p.into_inner());
    while state.is_none() {
        state = cvar.wait(state).unwrap_or_else(|p| p.into_inner());
    }
    match state.clone() {
        Some(Ok(outcome)) => Ok((outcome, true)),
        Some(Err(error)) => Err(error),
        None => Err("会话流转等待结果异常，请重试".to_string()),
    }
}

fn outcome_still_valid(outcome: &CachedCarryOutcome) -> bool {
    match &outcome.target_path {
        Some(path) => path.is_file(),
        None => true,
    }
}
