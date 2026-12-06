//! 摄取纯磁盘解析的 LFF（Largest-File-First）并发调度与前后台并发配额。
//!
//! 只把纯磁盘文件解析交给受配额限制的工作线程，SQLite 写入与报告更新始终留在调用线程的
//! 单个事务内按确定性顺序完成，避免数据竞态并严格保持 ADR 0003 / ADR 0027 语义。

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;

/// 摄取并发优先级：后台定时刷新保守限流，前台手动刷新放宽并发以缩短等待。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IngestPriority {
    #[default]
    Background,
    Foreground,
}

impl IngestPriority {
    /// 后台 `max(1, 逻辑核数 / 4)`，前台 `max(2, 逻辑核数 / 2)`。
    pub fn max_workers_for_cpus(self, logical_cpus: usize) -> usize {
        match self {
            Self::Background => (logical_cpus / 4).max(1),
            Self::Foreground => (logical_cpus / 2).max(2),
        }
    }

    pub fn max_workers(self) -> usize {
        let cpus = std::thread::available_parallelism()
            .map(usize::from)
            .unwrap_or(1);
        self.max_workers_for_cpus(cpus)
    }

    /// 合并多次并发请求：只要有一次前台请求，就保持前台配额，不被后台请求降级。
    pub fn merge(self, other: Self) -> Self {
        match (self, other) {
            (Self::Foreground, _) | (_, Self::Foreground) => Self::Foreground,
            (Self::Background, Self::Background) => Self::Background,
        }
    }
}

/// 按文件字节大小降序（Largest-File-First）排列，等大时按路径/键升序保证确定性。
pub fn sort_lff<T>(items: &mut [T], size_of: impl Fn(&T) -> u64, key_of: impl Fn(&T) -> &str) {
    items.sort_by(|left, right| {
        size_of(right)
            .cmp(&size_of(left))
            .then_with(|| key_of(left).cmp(key_of(right)))
    });
}

/// 按给定顺序（调用方应先过 [`sort_lff`]）并行执行纯磁盘解析，并把结果交回调用线程按原序落库。
///
/// - 最多只起 `max_workers.min(items.len())` 条工作线程；`items.len() <= 1 || max_workers <= 1`
///   直接在调用线程执行，避免无谓起线程并保持单文件测试注入兼容。
/// - 工作线程通过原子游标动态抢占下一个最大文件，避免大文件拖尾。
/// - 有界通道提供背压，避免大批量解析在内存中积压过多未落库结果。
/// - `on_parsed` 在任一文件解析完成后于调用线程触发（用于实时推进字节进度）；
///   `on_commit` 在调用线程严格按 `0..items.len()` 确定性顺序落库。
pub fn run_parallel_lff<T, R, E>(
    items: Vec<T>,
    max_workers: usize,
    parse: impl Fn(&T) -> R + Sync,
    mut on_parsed: impl FnMut(&T),
    mut on_commit: impl FnMut(&T, R) -> Result<(), E>,
) -> Result<(), E>
where
    T: Sync,
    R: Send,
{
    if items.is_empty() {
        return Ok(());
    }
    let worker_count = max_workers.max(1).min(items.len());
    if worker_count <= 1 {
        for item in &items {
            let parsed = parse(item);
            on_parsed(item);
            on_commit(item, parsed)?;
        }
        return Ok(());
    }

    let next_index = AtomicUsize::new(0);
    let cancelled = AtomicBool::new(false);
    let channel_bound = worker_count.saturating_mul(2).max(2);
    let mut commit_error: Option<E> = None;

    std::thread::scope(|scope| {
        let (tx, rx) = mpsc::sync_channel::<(usize, R)>(channel_bound);
        for _ in 0..worker_count {
            let worker_tx = tx.clone();
            let items_ref = &items;
            let parse_ref = &parse;
            let next_ref = &next_index;
            let cancelled_ref = &cancelled;
            scope.spawn(move || loop {
                if cancelled_ref.load(Ordering::Acquire) {
                    break;
                }
                let index = next_ref.fetch_add(1, Ordering::SeqCst);
                if index >= items_ref.len() {
                    break;
                }
                let parsed = parse_ref(&items_ref[index]);
                if worker_tx.send((index, parsed)).is_err() {
                    break;
                }
            });
        }
        drop(tx);

        let mut next_commit = 0usize;
        let mut ready = BTreeMap::<usize, R>::new();
        while let Ok((index, parsed)) = rx.recv() {
            on_parsed(&items[index]);
            ready.insert(index, parsed);
            while let Some(result) = ready.remove(&next_commit) {
                match on_commit(&items[next_commit], result) {
                    Ok(()) => next_commit += 1,
                    Err(error) => {
                        cancelled.store(true, Ordering::Release);
                        commit_error = Some(error);
                        break;
                    }
                }
            }
            if commit_error.is_some() {
                drop(rx);
                break;
            }
        }
    });

    if let Some(error) = commit_error {
        return Err(error);
    }
    Ok(())
}
