//! 分段摄取的后台编排（ADR 0027）：对话目录阶段、事件补建、启动延后。
//!
//! 线程与 Tauri 事件的胶水放在这里，能脱离运行时测试的状态（单飞加补跑、优先队列、
//! 只触发一次）是下面几个小类型。

use std::collections::BTreeSet;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use rusqlite::Connection;
use tauri::{AppHandle, Emitter, Manager};

use crate::domain::{
    ConversationCatalogProgressDto, IngestIssue, IngestReport, UsageIngestProgressDto,
};
use crate::ingest::{self, CatalogMode, CatalogProgress};
use crate::ingest_schedule::IngestPriority;
use crate::{conversation, store, AppState};

pub(crate) const CATALOG_PROGRESS_EVENT: &str = "conversation-catalog-progress";

/// 启动后没人触发过用量阶段（例如只开托盘）时，延后的启动任务最迟在这之后拉起。
const STARTUP_FALLBACK: Duration = Duration::from_secs(60);

/// 补建线程每处理一个会话后让出的间隔，避免和摄取的整份文件读取同时叠高内存峰值。
const BACKFILL_STEP_DELAY: Duration = Duration::from_millis(30);

/// 优先队列最多记住的会话数；用户来回翻阅时丢最旧的。
const PRIORITY_CAPACITY: usize = 32;

/// 目录阶段在两个来源之间最多为等锁的用量阶段让出多久。
const WAITER_YIELD_MAX: Duration = Duration::from_millis(500);
const WAITER_POLL: Duration = Duration::from_millis(5);

/// 全局单飞加一次补跑：运行中再请求只记一个「补跑」标记，不管请求多少次。
/// 补跑优先级只升不降：只要期间有一次前台请求，下一轮补跑就按前台并发配额执行。
#[derive(Debug, Default)]
pub(crate) struct SingleFlight {
    running: bool,
    rerun: Option<IngestPriority>,
}

impl SingleFlight {
    /// 返回 `true` 表示调用方应当启动一轮；`false` 表示已有一轮在跑，本次请求折成补跑标记。
    #[cfg(test)]
    pub(crate) fn request(&mut self) -> bool {
        self.request_with_priority(IngestPriority::Background)
    }

    pub(crate) fn request_with_priority(&mut self, priority: IngestPriority) -> bool {
        if self.running {
            self.rerun = Some(match self.rerun {
                Some(existing) => existing.merge(priority),
                None => priority,
            });
            false
        } else {
            self.running = true;
            true
        }
    }

    /// 一轮结束时调用。返回 `true` 表示要立即再跑一轮（仍视为在跑）；`false` 表示已空闲。
    #[cfg(test)]
    pub(crate) fn finish(&mut self) -> bool {
        self.finish_with_priority().is_some()
    }

    pub(crate) fn finish_with_priority(&mut self) -> Option<IngestPriority> {
        if let Some(next_priority) = self.rerun.take() {
            Some(next_priority)
        } else {
            self.running = false;
            None
        }
    }

    /// 执行线程异常退出：直接回到空闲，否则 `running` 永远为真，之后再也启动不了。
    fn abort(&mut self) {
        self.running = false;
        self.rerun = None;
    }
}

/// [`SingleFlight`] 加上「等到空闲」：托盘的阻塞刷新要等已在跑的那一轮结束。
#[derive(Default)]
pub(crate) struct Flight {
    state: Mutex<SingleFlight>,
    idle: Condvar,
}

/// 执行线程不论怎样离开（包括 panic）都要放开单飞位并唤醒等待者。
struct AbortOnDrop<'a> {
    flight: &'a Flight,
    armed: bool,
}

impl Drop for AbortOnDrop<'_> {
    fn drop(&mut self) {
        if self.armed {
            lock_ignoring_poison(&self.flight.state).abort();
            self.flight.idle.notify_all();
        }
    }
}

impl Flight {
    /// 见 [`SingleFlight::request`]。
    #[cfg(test)]
    pub(crate) fn request(&self) -> bool {
        self.request_with_priority(IngestPriority::Background)
    }

    pub(crate) fn request_with_priority(&self, priority: IngestPriority) -> bool {
        lock_ignoring_poison(&self.state).request_with_priority(priority)
    }

    fn finish_with_priority(&self) -> Option<IngestPriority> {
        let next = lock_ignoring_poison(&self.state).finish_with_priority();
        if next.is_none() {
            self.idle.notify_all();
        }
        next
    }

    /// 调用方刚拿到 `request() == true`：在当前线程反复跑 `round`，直到没有补跑为止。
    #[cfg(test)]
    pub(crate) fn run_rounds(&self, mut round: impl FnMut()) {
        self.run_rounds_with_priority(IngestPriority::Background, |_| round());
    }

    pub(crate) fn run_rounds_with_priority(
        &self,
        initial: IngestPriority,
        mut round: impl FnMut(IngestPriority),
    ) {
        let mut release = AbortOnDrop {
            flight: self,
            armed: true,
        };
        let mut current = initial;
        loop {
            round(current);
            match self.finish_with_priority() {
                Some(next_priority) => current = next_priority,
                None => {
                    release.armed = false;
                    return;
                }
            }
        }
    }

    /// 阻塞到当前没有任何一轮在跑。
    pub(crate) fn wait_idle(&self) {
        let guard = lock_ignoring_poison(&self.state);
        drop(
            self.idle
                .wait_while(guard, |flight| flight.running)
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        );
    }
}

/// 正在等写锁、不能被饿着的调用方数。目录阶段是逐源释放再抢锁的，普通互斥锁不保证
/// 等得最久的先拿到，所以每个来源之前先看一眼这里。
#[derive(Debug, Default)]
pub(crate) struct WriteWaiters(AtomicUsize);

pub(crate) struct WaitingForWrite<'a>(&'a WriteWaiters);

impl WriteWaiters {
    pub(crate) fn enter(&self) -> WaitingForWrite<'_> {
        self.0.fetch_add(1, Ordering::SeqCst);
        WaitingForWrite(self)
    }

    /// 有人在等就让出，最多等 `max`；返回时没人等或已超时。
    pub(crate) fn yield_to_waiters(&self, poll: Duration, max: Duration) {
        let started = Instant::now();
        while self.0.load(Ordering::SeqCst) > 0 && started.elapsed() < max {
            std::thread::sleep(poll);
        }
    }
}

impl Drop for WaitingForWrite<'_> {
    fn drop(&mut self) {
        self.0 .0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// 补建优先队列：最近请求的在最前，同一会话只留一份。
#[derive(Debug, Default)]
pub(crate) struct PriorityQueue {
    keys: Vec<(String, String)>,
}

impl PriorityQueue {
    pub(crate) fn push_front(&mut self, key: (String, String)) {
        self.keys.retain(|existing| existing != &key);
        self.keys.insert(0, key);
        self.keys.truncate(PRIORITY_CAPACITY);
    }

    pub(crate) fn remove(&mut self, key: &(String, String)) {
        self.keys.retain(|existing| existing != key);
    }

    pub(crate) fn snapshot(&self) -> Vec<(String, String)> {
        self.keys.clone()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }
}

/// 只触发一次的开关，供「首次用量阶段」与「启动 60 秒兜底」两条路径共用。
#[derive(Debug, Default)]
pub(crate) struct OneShot(AtomicBool);

impl OneShot {
    /// 第一次调用返回 `true`，之后都是 `false`。
    pub(crate) fn try_fire(&self) -> bool {
        !self.0.swap(true, Ordering::SeqCst)
    }
}

/// 分段摄取挂在 `AppState` 上的全部可变状态。
#[derive(Default)]
pub(crate) struct StagedState {
    catalog_flight: Flight,
    /// 本进程里是否已经请求过对话目录阶段；启动兜底据此决定要不要补一轮。
    catalog_requested: AtomicBool,
    write_waiters: WriteWaiters,
    backfill_running: AtomicBool,
    backfill_queue: Mutex<PriorityQueue>,
    /// 最近一轮对话目录阶段的问题，供设置页诊断读取。
    catalog_issues: Mutex<Vec<IngestIssue>>,
    deferred_startup: OneShot,
}

/// 持锁的临界区都只改几个字段，毒化后数据仍然可用。
fn lock_ignoring_poison<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl StagedState {
    pub(crate) fn write_waiters(&self) -> &WriteWaiters {
        &self.write_waiters
    }

    pub(crate) fn catalog_issues(&self) -> Vec<IngestIssue> {
        lock_ignoring_poison(&self.catalog_issues).clone()
    }

    fn store_catalog_issues(&self, issues: Vec<IngestIssue>) {
        *lock_ignoring_poison(&self.catalog_issues) = issues;
    }
}

pub(crate) fn catalog_progress_dto(
    step: &CatalogProgress,
    issue_count: usize,
) -> ConversationCatalogProgressDto {
    ConversationCatalogProgressDto {
        done: step.done as u32,
        total: step.total as u32,
        source: step.source.map(|source| source.as_str().to_string()),
        finished: step.finished,
        issue_count: issue_count as u32,
        bytes_done: step.bytes_done,
        bytes_total: step.bytes_total,
    }
}

/// 整个目录阶段失败（拿不到连接、线程异常）时记的那一条问题。
pub(crate) fn catalog_stage_failure(message: String) -> IngestIssue {
    IngestIssue {
        source: String::new(),
        path: String::new(),
        message,
        event_type: None,
        line: None,
    }
}

fn emit_progress(app: &AppHandle, dto: &ConversationCatalogProgressDto) {
    let _ = app.emit(CATALOG_PROGRESS_EVENT, dto);
}

/// 用量阶段提交之后的收尾：预算检查、归还空闲内存。
pub(crate) fn after_usage_stage(app: &AppHandle, state: &AppState, conn: &Connection) {
    let prices = state.effective_prices();
    let _ = crate::budget::check_and_notify(
        app,
        conn,
        &prices,
        &state.budget_path,
        &state.budget_notify_path,
    );
    crate::release_idle_memory(state, conn);
}

/// 用量阶段之后，对话目录阶段怎么接。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CatalogRun {
    /// 交给后台线程，立刻返回。
    Background,
    /// 在当前线程跑完（或等已在跑的那一轮跑完）再返回，但不等事件补建。
    Await,
}

/// 命令与托盘共用的一次摄取：用量阶段在一个事务里提交并收尾，写锁放开之后再接目录阶段。
/// 两个阶段不共用一次持锁，目录阶段逐源拿锁，别处最多等一个来源。
pub(crate) fn run_usage_then_catalog(
    app: &AppHandle,
    catalog: CatalogRun,
    priority: IngestPriority,
    on_progress: impl FnMut(UsageIngestProgressDto),
) -> Result<IngestReport, String> {
    let state = app.state::<AppState>();
    let report = {
        let conn = state.lock_write_priority()?;
        let report = ingest::ingest_usage_with_priority_and_progress(
            &conn,
            &ingest::default_home(),
            priority,
            on_progress,
        )?;
        after_usage_stage(app, &state, &conn);
        report
    };
    trigger_deferred_startup(app);
    match catalog {
        CatalogRun::Background => start_catalog_stage_with_priority(app, priority),
        CatalogRun::Await => run_catalog_stage_blocking_with_priority(app, priority),
    }
    Ok(report)
}

/// 后台启动对话目录阶段。已有一轮在跑时只记「补跑」，本轮结束后再跑一轮。
pub(crate) fn start_catalog_stage(app: &AppHandle) {
    start_catalog_stage_with_priority(app, IngestPriority::Background);
}

pub(crate) fn start_catalog_stage_with_priority(app: &AppHandle, priority: IngestPriority) {
    let staged = &app.state::<AppState>().staged;
    staged.catalog_requested.store(true, Ordering::SeqCst);
    if !staged.catalog_flight.request_with_priority(priority) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        state
            .staged
            .catalog_flight
            .run_rounds_with_priority(priority, |round_priority| {
                run_catalog_stage(&app, round_priority)
            });
    });
}

/// 同步版本：没有在跑的就在当前线程跑；已有一轮在跑时，请求已折成它的补跑，等它空闲即可，
/// 不并行再跑一份。返回时目录至少反映了调用时刻的源文件。
fn run_catalog_stage_blocking_with_priority(app: &AppHandle, priority: IngestPriority) {
    let state = app.state::<AppState>();
    state.staged.catalog_requested.store(true, Ordering::SeqCst);
    if state.staged.catalog_flight.request_with_priority(priority) {
        state
            .staged
            .catalog_flight
            .run_rounds_with_priority(priority, |round_priority| {
                run_catalog_stage(app, round_priority)
            });
    } else {
        state.staged.catalog_flight.wait_idle();
    }
}

fn run_catalog_stage(app: &AppHandle, priority: IngestPriority) {
    let state = app.state::<AppState>();
    let state: &AppState = &state;
    let home = ingest::default_home();
    let mut final_bytes_total = 0u64;
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        ingest::refresh_conversation_catalogs_with_priority(
            || {
                state
                    .staged
                    .write_waiters
                    .yield_to_waiters(WAITER_POLL, WAITER_YIELD_MAX);
                state.lock_write()
            },
            &home,
            CatalogMode::Deferred,
            priority,
            |step| {
                final_bytes_total = final_bytes_total.max(step.bytes_total);
                // 结束事件要带问题数，等返回后由下面统一发。
                if !step.finished {
                    emit_progress(app, &catalog_progress_dto(&step, 0));
                }
            },
        )
    }));
    let issues = match outcome {
        Ok(Ok(issues)) => issues,
        Ok(Err(error)) => vec![catalog_stage_failure(error)],
        Err(_) => vec![catalog_stage_failure("对话目录同步异常中断".to_string())],
    };
    let total = conversation::CONVERSATION_SOURCES.len();
    let finished = CatalogProgress {
        done: total,
        total,
        source: None,
        finished: true,
        bytes_done: final_bytes_total,
        bytes_total: final_bytes_total,
    };
    let dto = catalog_progress_dto(&finished, issues.len());
    state.staged.store_catalog_issues(issues);
    emit_progress(app, &dto);
    state.release_idle_memory_nonblocking();

    resume_conversation_maintenance(app);
}

/// 事件补建与正文倒排维护成对拉起：补建把待补建会话建回就绪，维护整理它留下的小段。
pub(crate) fn resume_conversation_maintenance(app: &AppHandle) {
    ensure_event_backfill(app);
    crate::spawn_conversation_fts_maintenance(app);
}

/// 确保事件补建线程在跑（单飞）。线程把所有未就绪会话补完后退出。
pub(crate) fn ensure_event_backfill(app: &AppHandle) {
    if app
        .state::<AppState>()
        .staged
        .backfill_running
        .swap(true, Ordering::SeqCst)
    {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let outcome = catch_unwind(AssertUnwindSafe(|| run_event_backfill(&app)));
        let staged = &app.state::<AppState>().staged;
        staged.backfill_running.store(false, Ordering::SeqCst);
        // 线程正准备退出时可能有会话刚入队，先放开单飞位再看一眼队列，不丢请求。
        if outcome.is_ok() && !lock_ignoring_poison(&staged.backfill_queue).is_empty() {
            ensure_event_backfill(&app);
        }
    });
}

/// 用户打开了一个事件未就绪的会话：插到补建队列最前，并确保补建线程在跑。
/// 详情本身照常走整份解析回退，这里只是让它尽快就绪。
pub(crate) fn prioritize_event_backfill(
    app: &AppHandle,
    conn: &Connection,
    source: &str,
    session_id: &str,
) {
    if !matches!(
        conversation::session_needs_event_backfill(conn, source, session_id),
        Ok(true)
    ) {
        return;
    }
    lock_ignoring_poison(&app.state::<AppState>().staged.backfill_queue)
        .push_front((source.to_string(), session_id.to_string()));
    ensure_event_backfill(app);
}

fn run_event_backfill(app: &AppHandle) {
    let state = app.state::<AppState>();
    let home = ingest::default_home();
    let mut skipped = BTreeSet::<(String, String)>::new();
    let mut processed_any = false;
    loop {
        let priority = lock_ignoring_poison(&state.staged.backfill_queue).snapshot();
        let progressed = {
            let Ok(conn) = state.lock_write() else {
                return;
            };
            let result = conversation::backfill_event_index_step_prioritized(
                &conn, &home, &skipped, &priority,
            );
            let progressed = match result {
                Ok(progressed) => {
                    processed_any |= progressed;
                    progressed
                }
                Err((key, error)) => {
                    // 空键是挑选下一个会话的查询本身失败，重试也不会变好。
                    if key.0.is_empty() {
                        eprintln!("对话事件索引补建取下一个会话失败：{error}");
                        return;
                    }
                    eprintln!("对话事件索引补建失败 {}/{}：{error}", key.0, key.1);
                    skipped.insert(key);
                    true
                }
            };
            prune_priority_queue(&state, &conn, &skipped);
            progressed
        };
        if !progressed {
            break;
        }
        std::thread::sleep(BACKFILL_STEP_DELAY);
    }
    // 补建结束：小步合并补建期间产生的小段，再触发全量整理兜底（ADR 0024）。
    if processed_any {
        if let Ok(conn) = state.lock_write() {
            if let Err(error) = store::merge_conversation_fts_step(&conn) {
                eprintln!("对话正文索引补建后小步合并失败：{error}");
            }
            let bytes = store::measure_conversation_index_bytes(&conn);
            let _ = store::store_conversation_index_bytes(&conn, bytes);
            crate::release_idle_memory(&state, &conn);
        }
        crate::spawn_conversation_fts_maintenance(app);
    }
}

/// 已就绪或补建失败的会话不再留在队列里，否则队列永远不空，线程会反复重启。
fn prune_priority_queue(state: &AppState, conn: &Connection, skipped: &BTreeSet<(String, String)>) {
    let queued = lock_ignoring_poison(&state.staged.backfill_queue).snapshot();
    for key in queued {
        let pending = !skipped.contains(&key)
            && matches!(
                conversation::session_needs_event_backfill(conn, &key.0, &key.1),
                Ok(true)
            );
        if !pending {
            lock_ignoring_poison(&state.staged.backfill_queue).remove(&key);
        }
    }
}

/// 事件补建、对话派生缓存迁移、正文倒排维护都要抢写锁，启动时先让用量阶段拿到锁。
/// 首次用量阶段完成或启动 `STARTUP_FALLBACK` 之后，取先到者，只触发一次。
pub(crate) fn trigger_deferred_startup(app: &AppHandle) {
    if !app.state::<AppState>().staged.deferred_startup.try_fire() {
        return;
    }
    crate::spawn_conversation_cache_migration(app);
    resume_conversation_maintenance(app);
}

pub(crate) fn spawn_startup_fallback(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(STARTUP_FALLBACK);
        trigger_deferred_startup(&app);
        // 只开托盘时可能一直没有用量阶段；上次退出时没跑完的对话目录要在这里接着补。
        if !app
            .state::<AppState>()
            .staged
            .catalog_requested
            .load(Ordering::SeqCst)
        {
            start_catalog_stage(&app);
        }
    });
}
