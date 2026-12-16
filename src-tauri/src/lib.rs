pub(crate) mod activity;
pub mod adapters;
#[cfg(test)]
pub mod aggregate;
pub mod backup;
pub(crate) mod behavior_health;
pub mod billing_window;
pub mod budget;
pub(crate) mod canonical_project;
pub(crate) mod ccusage_export;
pub mod claude_relocate;
pub mod cli;
pub mod clipboard;
mod commands;
pub(crate) mod commit_attribution;
pub mod conversation;
mod conversation_maintenance;
use conversation_maintenance::spawn_conversation_fts_maintenance;
pub mod cost;
pub mod cursor_account;
pub mod cursor_credentials;
pub(crate) mod cursor_overlay;
pub mod cursor_session;
pub mod cursor_session_detail;
pub mod cursor_session_query;
pub mod domain;
pub mod ingest;
pub(crate) mod ingest_schedule;
mod ingest_usage_batch;
pub mod instructions;
pub mod litellm;
pub mod memory;
pub mod model_family;
pub mod net;
pub mod official_quota;
pub mod paths;
pub(crate) mod proto_wire;
pub mod push;
pub mod query;
pub mod remote_server;
pub mod report;
pub mod rollup_source;
pub mod rollup_split;
pub mod scan_paths;
pub mod session_carry;
pub mod session_files;
pub mod session_trash;
pub mod shell;
pub(crate) mod source_sqlite;
pub(crate) mod staged;
pub mod store;
pub mod terminal;
pub mod tray;
pub mod tray_popup;
pub(crate) mod usage_json;
pub mod user_files;
pub mod vscode_state;
pub mod work_notes;
pub mod work_timeline;
pub(crate) mod wsl;

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use rusqlite::Connection;
use tauri::Manager;

use crate::domain::{PriceSnapshot, PriceSnapshotMeta, PriceTable};

/// 只读连接池。
///
/// 首屏一次要发 9 个查询，全走 `lock_read`；共用一把锁就是把它们排成队，而 WAL 本来就
/// 允许多读者并发。
///
/// 大小定在 3。这些查询是对十几万行的全表扫描，瓶颈是内存带宽而非 CPU，并发度拉高只会
/// 互相抢带宽：8 核机器上实测（动态取空闲连接，与本池行为一致）2 条 1.3x、3 条 1.43x、
/// 4 条 1.27x、6 条 1.07x、8 条 0.93x——8 条已经比串行还慢。池比并发请求数小时多出来的
/// 请求会排队，但带宽饱和的前提下排队本就比抢更快。
const READ_POOL_SIZE: usize = 3;

pub struct ReadPool {
    conns: Vec<Mutex<Connection>>,
    next: AtomicUsize,
}

impl ReadPool {
    fn open(path: &str, size: usize) -> Result<Self, String> {
        let conns = (0..size.max(1))
            .map(|_| store::open_readonly(path).map(Mutex::new))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            conns,
            next: AtomicUsize::new(0),
        })
    }

    /// 轮询找一条空闲连接；全忙就阻塞在轮到的那条上（阻塞等待也比多开连接抢带宽划算）。
    fn get(&self) -> Result<MutexGuard<'_, Connection>, String> {
        for _ in 0..self.conns.len() {
            let index = self.next.fetch_add(1, Ordering::Relaxed) % self.conns.len();
            if let Ok(guard) = self.conns[index].try_lock() {
                return Ok(guard);
            }
        }
        let index = self.next.fetch_add(1, Ordering::Relaxed) % self.conns.len();
        self.conns[index].lock().map_err(|e| e.to_string())
    }

    /// 换库时必须整池替换：漏掉任何一条，它的文件句柄还指向被覆盖前的旧库，
    /// 之后的查询会随机读到新旧两份数据。
    fn replace_all(
        &self,
        mut make: impl FnMut() -> Result<Connection, String>,
    ) -> Result<(), String> {
        for slot in &self.conns {
            let mut conn = slot.lock().map_err(|e| e.to_string())?;
            *conn = make()?;
        }
        Ok(())
    }

    fn shrink_memory(&self) {
        for slot in &self.conns {
            if let Ok(conn) = slot.lock() {
                let _ = store::shrink_memory(&conn);
            }
        }
    }

    pub(crate) fn try_shrink_memory(&self) {
        for slot in &self.conns {
            if let Ok(conn) = slot.try_lock() {
                let _ = store::shrink_memory(&conn);
            }
        }
    }
}

type FileStamp = Option<(u128, u64)>;

fn file_stamp(path: &std::path::Path) -> FileStamp {
    let meta = fs::metadata(path).ok()?;
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    Some((mtime_ns, meta.len()))
}

struct CachedPriceState {
    snapshot: Option<PriceSnapshot>,
    /// 缓存合并后的生效价表（按 `prices.json` 的 `(mtime_ns, len)` 与快照一致校验），
    /// 消除每次 IPC 查询重复读盘、JSON 解析和深拷贝 2,000+ 条 LiteLLM 单价。
    effective: Option<(FileStamp, Arc<PriceTable>)>,
}

/// 惰性可回收的 LiteLLM 价目快照与合并后生效价表内存缓存。
/// 窗口隐藏或闲置达到阈值时主动清空堆内存，下次查询按需从磁盘缓存或内置快照重建。
pub struct PriceSnapshotCache {
    path: PathBuf,
    cached: Mutex<CachedPriceState>,
}

impl PriceSnapshotCache {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            cached: Mutex::new(CachedPriceState {
                snapshot: None,
                effective: None,
            }),
        }
    }

    pub fn with_snapshot<R>(&self, f: impl FnOnce(&PriceSnapshot) -> R) -> R {
        let mut guard = self
            .cached
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let snapshot = guard
            .snapshot
            .get_or_insert_with(|| litellm::load_snapshot(&self.path).0);
        f(snapshot)
    }

    pub fn effective_prices(&self, prices_path: &PathBuf) -> Arc<PriceTable> {
        let stamp = file_stamp(prices_path);
        let mut guard = self
            .cached
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some((cached_stamp, ref table)) = guard.effective {
            if cached_stamp == stamp {
                return Arc::clone(table);
            }
        }
        let user = load_prices(prices_path);
        let snapshot = guard
            .snapshot
            .get_or_insert_with(|| litellm::load_snapshot(&self.path).0);
        let merged = Arc::new(litellm::merge(&user, snapshot));
        guard.effective = Some((stamp, Arc::clone(&merged)));
        merged
    }

    pub fn invalidate_effective(&self) {
        let mut guard = self
            .cached
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.effective = None;
    }

    pub fn replace(&self, snapshot: PriceSnapshot) {
        let mut guard = self
            .cached
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.snapshot = Some(snapshot);
        guard.effective = None;
    }

    /// 尝试回收常驻内存中的快照与合并价表；若正被查询持有则跳过不阻塞。
    pub fn evict(&self) -> bool {
        match self.cached.try_lock() {
            Ok(mut guard) => {
                let had_snapshot = guard.snapshot.take().is_some();
                let had_effective = guard.effective.take().is_some();
                had_snapshot || had_effective
            }
            Err(_) => false,
        }
    }

    #[cfg(test)]
    pub fn is_loaded(&self) -> bool {
        self.cached
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .snapshot
            .is_some()
    }
}

pub(crate) fn release_idle_memory(state: &AppState, write: &Connection) {
    let _ = store::shrink_memory(write);
    state.read_pool.shrink_memory();
    memory::release_idle();
}

pub struct AppState {
    pub db_path: PathBuf,
    pub prices_path: PathBuf,
    pub snapshot_path: PathBuf,
    pub budget_path: PathBuf,
    pub budget_notify_path: PathBuf,
    /// 官方额度全部应用数据文件路径（配置、告警去重、退避、Claude statusline 捕获、
    /// 自定义提供商配置/密钥、额度账号配置/密钥；密钥文件 0600 且不进备份）。
    pub quota_paths: official_quota::QuotaPaths,
    pub conn: Mutex<Connection>,
    pub read_pool: ReadPool,
    pub snapshot: PriceSnapshotCache,
    pub work_notes: work_notes::WorkNotesJob,
    pub report_semantic: report::ReportSemanticJob,
    pub report_narrative: report::ReportNarrativeJob,
    pub(crate) staged: staged::StagedState,
    pub pending_tray_navigation: tray::PendingTrayNavigation,
    pub session_carry_cache: session_carry::SessionCarryCache,
}

impl AppState {
    /// 生效单价表 = 用户配置的单价 + LiteLLM 快照兜底（用户已配置的模型不被兜底覆盖）。
    /// 返回共享 `Arc<PriceTable>`，所有涉及费用的查询共享零拷贝缓存。
    pub(crate) fn effective_prices(&self) -> Arc<PriceTable> {
        self.snapshot.effective_prices(&self.prices_path)
    }

    pub(crate) fn snapshot_entries(&self) -> Vec<crate::domain::PriceEntry> {
        self.snapshot
            .with_snapshot(|snapshot| snapshot.entries.clone())
    }

    /// 非阻塞回收 SQLite 页缓存与分配器空闲页（用于后台阶段收尾）。
    pub(crate) fn release_idle_memory_nonblocking(&self) {
        if let Ok(conn) = self.conn.try_lock() {
            let _ = store::shrink_memory(&conn);
        }
        self.read_pool.try_shrink_memory();
        memory::release_idle();
    }

    /// 窗口隐藏或闲置时主动回收瞬态派生缓存（价目快照堆缓存 + SQLite 页缓存 + 分配器空闲页）。
    pub(crate) fn reclaim_idle_caches(&self) {
        self.snapshot.evict();
        self.release_idle_memory_nonblocking();
    }

    /// 持锁线程 panic 只会毒化锁：事务在 unwind 时会回滚，连接本身仍然可用，
    /// 所以照常交出连接，不让一次 panic 把之后所有写入都挡死。
    pub(crate) fn lock_write(&self) -> Result<MutexGuard<'_, Connection>, String> {
        Ok(self
            .conn
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()))
    }

    /// 与 `lock_write` 相同，但等锁期间登记为「等待者」，目录阶段会在来源之间让它先拿。
    pub(crate) fn lock_write_priority(&self) -> Result<MutexGuard<'_, Connection>, String> {
        let _waiting = self.staged.write_waiters().enter();
        self.lock_write()
    }

    pub(crate) fn lock_read(&self) -> Result<MutexGuard<'_, Connection>, String> {
        self.read_pool.get()
    }

    fn snapshot_meta(&self) -> PriceSnapshotMeta {
        let bundled = !self.snapshot_path.exists();
        self.snapshot.with_snapshot(|snapshot| PriceSnapshotMeta {
            as_of: snapshot.as_of.clone(),
            source: snapshot.source.clone(),
            count: snapshot.entries.len(),
            bundled,
        })
    }
}

/// 共享连接来源：读走连接池，写走那把写锁。两者是不同的锁，因而工作纪要、推送与官方额度
/// 能在阻塞 IO / 外部调用前放开读连接而不堵住写路径（ADR 0021 / ADR 0026）。
impl store::ConnectionSource for AppState {
    fn read(&self) -> Result<MutexGuard<'_, Connection>, String> {
        self.lock_read()
    }

    fn write(&self) -> Result<MutexGuard<'_, Connection>, String> {
        self.lock_write()
    }
}

fn cache_dir() -> PathBuf {
    crate::paths::app_data_dir()
}

pub(crate) fn load_prices(path: &PathBuf) -> PriceTable {
    match fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str(&text) {
            Ok(table) => table,
            Err(error) => {
                eprintln!(
                    "解析自定义价目表 {} 失败，已回退默认价目：{error}",
                    path.display()
                );
                PriceTable::default()
            }
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => PriceTable::default(),
        Err(error) => {
            eprintln!(
                "读取自定义价目表 {} 失败，已回退默认价目：{error}",
                path.display()
            );
            PriceTable::default()
        }
    }
}

/// 老库首次升级、或从不含预聚合表的旧备份恢复后，把它在后台补建起来。
///
/// 350 万行要十几秒，放在 `setup` 里同步做会让应用启动像卡死。挪到后台线程之后：
/// 补建期间 `rollup_is_ready` 为假，查询自动回退原始表——慢，但数字是对的；
/// 摄取也会跳过增量重建，免得往空表里只写进一两天，让它「非空却残缺」。
/// 补建拿的是写锁，与摄取天然互斥；完成时置就绪位，之后的查询自然切到预聚合表。
fn spawn_rollup_backfill(app: &tauri::AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let needs = {
            let Ok(conn) = state.lock_read() else {
                return;
            };
            store::rollup_needs_backfill(&conn).unwrap_or(false)
        };
        if !needs {
            return;
        }
        let Ok(conn) = state.lock_write() else {
            return;
        };
        // 再查一次：等锁期间可能已经有别的路径把它建好了。
        if !store::rollup_needs_backfill(&conn).unwrap_or(false) {
            return;
        }
        if let Err(error) = store::backfill_rollup(&conn) {
            eprintln!("预聚合表补建失败，查询将继续走原始表：{error}");
        }
    });
}

/// 对话派生缓存的两处形态迁移，都只做一次：
///
/// - 事件表原先每行存整条源文件绝对路径、并且靠一条宽索引回答「用过哪个工具」。换成
///   `file_id` + 工具汇总表之后，真实库省下约 200MB。
/// - 正文倒排原先是 FTS5 默认的 `detail=full`，位置表占了整个缓存里最大的一块，而检索侧
///   从不读位置：片段是 Rust 自己从正文切的，排序键也是手写的。换成 `detail=none` 之后，
///   真实库的倒排从 2.7GB 降到 0.3GB。
/// - 倒排换成不存原文的形态，已有行的 `event_id` 改存推导形态，Codex / pi / omp 的会话交给
///   补建重写，重写时正文外置（ADR 0025）。
///
/// 两件事合计要几分钟（1.1GB 表整份复制 + 倒排重灌），放 `setup` 里同步做会让启动像卡死，
/// 所以和预聚合补建一样挪到后台线程、与摄取靠写锁互斥。期间不需要任何「未就绪」状态：
/// 形态迁移在同一个事务里连带重建倒排，提交之前读连接看到的仍是完整的旧快照。
fn spawn_conversation_cache_migration(app: &tauri::AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let (needs_vacuum_migration, needs_summary_backfill) = {
            let Ok(conn) = state.lock_read() else {
                return;
            };
            let heavy = store::conversation_events_needs_layout_migration(&conn).unwrap_or(false)
                || store::conversation_fts_needs_migration(&conn).unwrap_or(false);
            let summary =
                store::conversation_session_summary_needs_backfill(&conn).unwrap_or(false);
            (heavy, summary)
        };
        if !needs_vacuum_migration && !needs_summary_backfill {
            return;
        }
        let Ok(conn) = state.lock_write() else {
            return;
        };
        if let Err(error) = migrate_conversation_cache(&conn) {
            eprintln!("对话派生缓存形态迁移失败：{error}");
            return;
        }
        if needs_vacuum_migration {
            // 换表只是把旧结构的几 GB 页挂进 freelist，文件本身不会变小。新形态的稳态体积只有
            // 三分之一，这些页等不到被写入复用的那天，所以顺手还给文件系统——省磁盘正是这次
            // 改动要交付的东西。失败不回滚：迁移已经提交，空间晚点还不影响正确性。
            if let Err(error) = store::vacuum(&conn) {
                eprintln!("对话派生缓存迁移后回收磁盘空间失败：{error}");
            }
        }
        drop(conn);
        // 迁移把一批会话标成了待补建，启动时那轮补建可能已经跑完退出了。
        staged::resume_conversation_maintenance(&app);
    });
}

/// 换倒排形态（含 ADR 0038 分词器升级）与旧库接管外置正文（ADR 0025）放进同一个事务：
/// 中途失败时老形态原样留着，下次启动再来。
pub(crate) fn migrate_conversation_cache(conn: &rusqlite::Connection) -> Result<(), String> {
    let transaction = conn
        .unchecked_transaction()
        .map_err(|error| error.to_string())?;
    let needs_text_reference_adoption =
        store::conversation_events_needs_layout_migration(&transaction)?
            || !store::conversation_fts_is_contentless(&transaction)?;
    store::migrate_conversation_events_layout(&transaction)?;
    store::migrate_conversation_events_fts(&transaction)?;
    if needs_text_reference_adoption {
        conversation::adopt_text_references(&transaction)?;
    }
    store::backfill_conversation_session_summaries(&transaction)?;
    transaction.commit().map_err(|error| error.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // 单实例必须在打开数据库和创建托盘之前生效。第二个图形进程在插件初始化时退出。
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            shell::focus_existing(app, &args);
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let dir = cache_dir();
            let db_path = dir.join("usage.sqlite");
            let prices_path = dir.join("prices.json");
            let snapshot_path = dir.join("litellm_prices.json");
            let budget_path = dir.join("budget.json");
            let budget_notify_path = dir.join("budget_notify_state.json");
            let quota_paths = official_quota::QuotaPaths::in_dir(&dir);
            let db_path_str = db_path.to_string_lossy().to_string();
            let conn = store::open_db(&db_path_str).map_err(std::io::Error::other)?;
            // open_db 必须先跑：它建表建索引，只读连接开在空库上会查不到表。
            let read_pool =
                ReadPool::open(&db_path_str, READ_POOL_SIZE).map_err(std::io::Error::other)?;
            let snapshot = PriceSnapshotCache::new(snapshot_path.clone());
            let cli_gate = Arc::new(work_notes::CliGenerationGate::new());
            app.manage(AppState {
                db_path,
                prices_path,
                snapshot_path,
                budget_path,
                budget_notify_path,
                quota_paths,
                conn: Mutex::new(conn),
                read_pool,
                snapshot,
                work_notes: work_notes::WorkNotesJob::with_gate(Arc::clone(&cli_gate)),
                report_semantic: report::ReportSemanticJob::new(),
                report_narrative: report::ReportNarrativeJob::with_gate(cli_gate),
                staged: staged::StagedState::default(),
                pending_tray_navigation: tray::PendingTrayNavigation::default(),
                session_carry_cache: session_carry::SessionCarryCache::default(),
            });
            shell::apply_startup(app.handle());
            tray::setup(app.handle()).map_err(std::io::Error::other)?;
            shell::restore_main(app.handle());
            shell::spawn_update_check(app.handle());
            spawn_rollup_backfill(app.handle());
            staged::spawn_startup_fallback(app.handle());
            commands::spawn_auto_push(app.handle());
            #[cfg(desktop)]
            {
                use tauri_plugin_notification::NotificationExt;
                let _ = app.notification().request_permission();
            }
            Ok(())
        })
        .on_window_event(|window, event| match event {
            tauri::WindowEvent::CloseRequested { api, .. } => {
                if window.label() == tray_popup::LABEL {
                    api.prevent_close();
                    let _ = window.hide();
                    let app = window.app_handle().clone();
                    tauri::async_runtime::spawn_blocking(move || {
                        app.state::<AppState>().release_idle_memory_nonblocking();
                    });
                    return;
                }
                if window.label() == "main" {
                    shell::remember(window);
                    let app = window.app_handle().clone();
                    tauri::async_runtime::spawn_blocking(move || {
                        app.state::<AppState>().reclaim_idle_caches();
                    });
                }
            }
            tauri::WindowEvent::Destroyed if window.label() == "main" => {
                let app = window.app_handle().clone();
                tauri::async_runtime::spawn_blocking(move || {
                    app.state::<AppState>().reclaim_idle_caches();
                });
            }
            tauri::WindowEvent::Moved(_) | tauri::WindowEvent::Resized(_)
                if window.label() == "main" =>
            {
                shell::remember(window);
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            commands::ping,
            commands::ingest,
            commands::reclaim_idle_memory,
            commands::get_overview_bundle,
            commands::get_overview,
            commands::get_report,
            commands::start_report_semantic,
            commands::get_report_semantic_progress,
            commands::cancel_report_semantic,
            commands::preview_report_narrative,
            commands::start_report_narrative,
            commands::get_report_narrative_progress,
            commands::cancel_report_narrative,
            commands::preview_work_notes,
            commands::start_work_notes,
            commands::summarize_conversation_session,
            commands::get_work_notes_progress,
            commands::cancel_work_notes,
            commands::detect_work_note_engines,
            commands::list_work_notes_history,
            commands::get_work_notes_history_entry,
            commands::delete_work_notes_history_entry,
            commands::get_billing_windows,
            commands::get_trend,
            commands::get_ccusage_daily_json,
            commands::get_application_analytics,
            commands::get_behavior_portrait,
            commands::get_model_latency_benchmarks,
            commands::get_model_trend,
            commands::get_provider_analytics,
            commands::get_low_cache_hit_sessions,
            commands::get_breakdown,
            commands::get_usage_calls_page,
            commands::get_top_sessions,
            commands::get_sessions_page,
            commands::get_work_timeline,
            commands::get_filter_options,
            commands::get_unpriced_diagnosis,
            commands::get_prices,
            commands::save_price_table,
            commands::list_alias_targets,
            commands::get_budget_status,
            commands::save_budget,
            commands::get_tray_label_prefs,
            commands::save_tray_label_prefs,
            commands::get_terminal_prefs,
            commands::save_terminal_prefs,
            commands::open_session_in_terminal,
            commands::list_session_carry_targets,
            commands::preview_session_carry,
            commands::execute_session_carry,
            commands::get_global_instructions,
            commands::write_global_instruction,
            commands::list_global_instruction_backups,
            commands::read_global_instruction_backup,
            commands::rollback_global_instruction,
            commands::open_global_instruction,
            commands::open_cursor_instruction_settings,
            commands::get_official_quota,
            commands::refresh_official_quota,
            commands::refresh_official_quota_provider,
            commands::refresh_official_quota_provider_force,
            commands::get_official_quota_hook,
            commands::apply_official_quota_hook,
            commands::get_official_quota_config,
            commands::save_official_quota_config,
            commands::patch_official_quota_config,
            commands::list_custom_quota_providers,
            commands::save_custom_quota_provider,
            commands::delete_custom_quota_provider,
            commands::list_quota_accounts,
            commands::import_local_quota_account,
            commands::pick_quota_credential_file,
            commands::import_quota_account_path,
            commands::import_quota_account_json,
            commands::save_quota_account,
            commands::save_profile_dir_account,
            commands::delete_quota_account,
            commands::switch_quota_account,
            commands::launch_quota_account_instance,
            commands::start_copilot_device_login,
            commands::poll_copilot_device_login,
            commands::cancel_copilot_device_login,
            commands::open_copilot_device_verification,
            commands::start_codex_pkce_login,
            commands::poll_codex_pkce_login,
            commands::submit_codex_pkce_callback,
            commands::cancel_codex_pkce_login,
            commands::open_codex_pkce_login,
            commands::start_antigravity_oauth_login,
            commands::poll_antigravity_oauth_login,
            commands::submit_antigravity_oauth_callback,
            commands::cancel_antigravity_oauth_login,
            commands::open_antigravity_oauth_login,
            commands::preview_custom_quota_request,
            commands::test_custom_quota_provider,
            commands::get_price_snapshot,
            commands::get_price_snapshot_url,
            commands::refresh_price_snapshot,
            commands::reset_price_snapshot,
            commands::get_source_diagnostics,
            commands::get_conversation_catalog_issues,
            commands::get_remote_server,
            commands::validate_remote_server_url,
            commands::remote_server_login,
            commands::remote_server_logout,
            commands::rename_remote_device,
            commands::verify_remote_server,
            commands::preview_push,
            commands::run_push,
            commands::get_push_history,
            commands::get_auto_push,
            commands::set_auto_push,
            commands::set_auto_push_exclusions,
            commands::get_push_redaction,
            commands::preview_push_redaction,
            commands::set_push_redaction,
            commands::get_scan_path_config,
            commands::get_network_config,
            commands::save_network_config,
            commands::detect_source_presence,
            commands::save_scan_path_config,
            commands::pick_directory,
            commands::rebuild_cache,
            commands::purge_archived_records,
            commands::get_code_volume,
            commands::get_cursor_session_summary,
            commands::get_cursor_sessions_page,
            commands::get_cursor_session_detail,
            commands::get_conversation_sessions_page,
            commands::get_conversation_catalog_export,
            commands::get_session_checkup,
            commands::get_parameter_tuning_replay,
            commands::get_conversation_tool_names,
            commands::get_conversation_detail,
            commands::get_conversation_events,
            commands::search_conversation_events,
            commands::get_conversation_index_progress,
            commands::get_conversation_usage_records,
            commands::get_conversation_context_series,
            commands::get_conversation_detail_state,
            commands::get_conversation_context_item_content,
            commands::get_conversation_event_content,
            commands::get_conversation_attachment,
            commands::get_conversation_attachment_thumbnail,
            commands::export_conversation,
            commands::list_session_trash,
            commands::inspect_sessions_trash_eligibility,
            commands::select_low_token_sessions_for_trash,
            commands::preview_move_sessions_to_trash,
            commands::move_sessions_to_trash,
            commands::restore_session_from_trash,
            commands::open_session_trash_dir,
            commands::preview_relocate_claude_project,
            commands::relocate_claude_project,
            commands::get_session_commit_attribution,
            commands::get_commit_attribution_summary,
            commands::refresh_cursor_account_usage,
            commands::get_cursor_account_usage,
            commands::get_cursor_account_events_page,
            commands::has_cursor_session_token,
            commands::get_cursor_credential_status,
            commands::clear_cursor_account_usage,
            commands::export_csv,
            commands::export_json,
            commands::export_markdown,
            commands::copy_image_to_clipboard,
            shell::get_shell_prefs,
            shell::set_shell_prefs,
            shell::check_for_update,
            shell::last_update_check,
            commands::export_image,
            commands::export_svg,
            commands::export_report_png_batch,
            commands::backup_data,
            commands::restore_data,
            commands::refresh_tray,
            commands::take_pending_tray_navigation,
            commands::open_from_tray
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| match event {
            tauri::RunEvent::ExitRequested { api, code, .. }
                if code.is_none() && app.get_webview_window("main").is_none() =>
            {
                // None = 关最后一扇窗 / Cmd+Q 等用户交互。主窗口没了就留在托盘；
                // 主窗口还在（典型是 Cmd+Q）则放行，让应用退出。
                // 托盘菜单「退出」走 app.exit(0)，code 是 Some，不会进这里。
                api.prevent_exit();
            }
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { .. } => tray::show_main(app),
            _ => {}
        });
}

#[cfg(test)]
mod test_support;

#[cfg(test)]
mod tests;
