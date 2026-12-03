//! 菜单栏今日花费：本地时区当天合计，关闭主窗口后继续刷新。
//! 左键打开自定义额度悬浮窗；打开主窗口 / 刷新 / 退出留在右键原生菜单。

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use chrono::{DateTime, Local, SecondsFormat, Utc};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, WebviewWindowBuilder};

use crate::domain::{
    BudgetConfig, Filter, OfficialQuotaDto, OverviewDto, PriceTable, TrayConfig,
    TrayNavigationTarget, TrayQuickAction, TraySummaryDto,
};
use crate::{budget, ingest, official_quota, query, staged, tray_popup, AppState};

const TRAY_ID: &str = "today-cost";
const REFRESH_INTERVAL: Duration = Duration::from_secs(300);

pub const CONFIG_NAME: &str = "tray.json";
pub const EVENT_NAVIGATE: &str = "tray-navigate";

pub fn config_path() -> PathBuf {
    crate::paths::app_data_dir().join(CONFIG_NAME)
}

pub fn load_config(path: &Path) -> TrayConfig {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save_config(path: &Path, config: &TrayConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(
        path,
        serde_json::to_string_pretty(config).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}

pub fn build_summary(
    conn: &rusqlite::Connection,
    prices: &PriceTable,
    budget_config: &BudgetConfig,
    now: DateTime<Local>,
) -> Result<TraySummaryDto, String> {
    let today = query::overview(conn, &local_day_filter(now), prices)?;
    let budget_status = budget::status(conn, prices, budget_config, now)?;
    Ok(TraySummaryDto {
        today_cost: today.cost,
        today_unpriced: today.unpriced,
        budget_status,
    })
}

#[derive(Default)]
struct PendingSlotState {
    sequence: u64,
    target: Option<TrayNavigationTarget>,
}

#[derive(Default)]
pub struct PendingTrayNavigation {
    state: Mutex<PendingSlotState>,
}

impl PendingTrayNavigation {
    pub fn set(&self, target: TrayNavigationTarget) {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.sequence += 1;
        guard.target = Some(target);
    }

    pub fn take(&self) -> Option<TrayNavigationTarget> {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.target.take()
    }

    pub fn begin_request(&self) -> u64 {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.sequence += 1;
        guard.target = None;
        guard.sequence
    }

    pub fn set_if_latest(&self, ticket: u64, target: TrayNavigationTarget) -> bool {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.sequence != ticket {
            return false;
        }
        guard.target = Some(target);
        true
    }
}

pub fn today_work_timeline_target(now: DateTime<Local>) -> TrayNavigationTarget {
    TrayNavigationTarget::WorkTimeline {
        day: now.date_naive().format("%Y-%m-%d").to_string(),
    }
}

pub fn resolve_recent_conversation_target(
    conn: &rusqlite::Connection,
) -> Result<TrayNavigationTarget, String> {
    Ok(match crate::conversation::latest_openable_session(conn)? {
        Some(session) => TrayNavigationTarget::ConversationDetail {
            source: session.source,
            session_id: session.session_id,
        },
        None => TrayNavigationTarget::ConversationCatalog,
    })
}

pub fn local_day_filter(now: DateTime<Local>) -> Filter {
    let date = now.date_naive();
    let start = date
        .and_hms_milli_opt(0, 0, 0, 0)
        .expect("local midnight is valid");
    let end = date
        .and_hms_milli_opt(23, 59, 59, 999)
        .expect("local end of day is valid");
    Filter {
        from: Some(to_utc_z(local_or_now(start, now))),
        to: Some(to_utc_z(local_or_now(end, now))),
        sources: Vec::new(),
        models: Vec::new(),
        projects: Vec::new(),
        providers: Vec::new(),
    }
}

fn local_or_now(naive: chrono::NaiveDateTime, now: DateTime<Local>) -> DateTime<Local> {
    naive
        .and_local_timezone(Local)
        .earliest()
        .or_else(|| naive.and_local_timezone(Local).latest())
        .unwrap_or(now)
}

fn to_utc_z(dt: DateTime<Local>) -> String {
    dt.with_timezone(&Utc)
        .to_rfc3339_opts(SecondsFormat::Millis, true)
}

pub fn format_title(cost: Option<f64>, unpriced: bool) -> String {
    format_title_with_quota(cost, unpriced, None)
}

pub fn format_title_with_quota(
    cost: Option<f64>,
    unpriced: bool,
    quota: Option<&official_quota::TightestQuota>,
) -> String {
    format_title_with_currency(cost, unpriced, quota, None, None)
}

pub fn format_title_with_currency(
    cost: Option<f64>,
    unpriced: bool,
    quota: Option<&official_quota::TightestQuota>,
    currency_symbol: Option<&str>,
    currency_rate: Option<f64>,
) -> String {
    let symbol = currency_symbol
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("$");
    let rate = currency_rate
        .filter(|r| r.is_finite() && *r > 0.0)
        .unwrap_or(1.0);
    let cost = match (cost, unpriced) {
        (None, true) => "—".to_string(),
        (None, false) => format!("{symbol}0.00"),
        (Some(amount), true) => format!("{symbol}{:.2}*", amount * rate),
        (Some(amount), false) => format!("{symbol}{:.2}", amount * rate),
    };
    match quota {
        Some(item) => {
            let mark = if item.stale { "*" } else { "" };
            format!(
                "{cost} · {} {} {:.0}%{mark}",
                item.provider, item.label, item.used_percent
            )
        }
        None => cost,
    }
}

pub fn setup(app: &AppHandle) -> Result<(), String> {
    app.manage(tray_popup::PopupGuard::default());

    let show = MenuItem::with_id(app, "show", "打开主窗口", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let today_worktime = MenuItem::with_id(
        app,
        "open-today-worktime",
        "打开今日工作时间线",
        true,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    let recent_conversation = MenuItem::with_id(
        app,
        "open-recent-conversation",
        "打开最近对话记录",
        true,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    let refresh_item =
        MenuItem::with_id(app, "refresh", "刷新", true, None::<&str>).map_err(|e| e.to_string())?;
    let quit =
        MenuItem::with_id(app, "quit", "退出", true, None::<&str>).map_err(|e| e.to_string())?;
    let sep = PredefinedMenuItem::separator(app).map_err(|e| e.to_string())?;
    let menu = Menu::with_items(
        app,
        &[
            &show,
            &today_worktime,
            &recent_conversation,
            &refresh_item,
            &sep,
            &quit,
        ],
    )
    .map_err(|e| e.to_string())?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        // Linux 托盘点按事件本身就不发，关掉左键菜单等于左键没反应。
        .show_menu_on_left_click(cfg!(target_os = "linux"))
        .tooltip("今日花费")
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => open_quick_action(app, TrayQuickAction::ShowMain),
            "open-today-worktime" => open_quick_action(app, TrayQuickAction::TodayWorkTimeline),
            "open-recent-conversation" => {
                open_quick_action(app, TrayQuickAction::RecentConversation)
            }
            "refresh" => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = tauri::async_runtime::spawn_blocking(move || {
                        refresh_usage_with_background_catalog(&app)
                    })
                    .await;
                });
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            tray_popup::on_tray_event(tray.app_handle(), &event);
        });

    // 彩色 app 图标不是做成 alpha 模板的单色图，`icon_as_template` 会把它按
    // 系统菜单栏配色抹成纯黑/白轮廓，颜色基本丢光——按用户要求走彩色原图。
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app).map_err(|e| e.to_string())?;

    if let Ok(overview) = query_today(app) {
        let quota = load_quota_dto(app).ok();
        let summary = load_summary_dto(app).ok();
        let tray_cfg = load_config(&config_path());
        let state = app.state::<AppState>();
        let budget_cfg = budget::load_config(&state.budget_path);
        apply_labels_now(
            app,
            &overview,
            quota.as_ref(),
            summary.as_ref(),
            &tray_cfg,
            &budget_cfg,
        );
    }

    let handle = app.clone();
    std::thread::spawn(move || {
        // 启动只刷菜单栏缓存，全量摄取交给主窗口。两边一起扫盘会把首屏查询拖死。
        let _ = refresh(&handle);
        loop {
            std::thread::sleep(REFRESH_INTERVAL);
            let _ = refresh_if_stale(&handle);
        }
    });

    Ok(())
}

pub fn open_quick_action(app: &AppHandle, action: TrayQuickAction) {
    match action {
        TrayQuickAction::ShowMain => {
            let state = app.state::<AppState>();
            state.pending_tray_navigation.begin_request();
            let app_main = app.clone();
            let _ = app.run_on_main_thread(move || {
                tray_popup::hide(&app_main);
                show_main(&app_main);
            });
        }
        TrayQuickAction::TodayWorkTimeline => {
            let target = today_work_timeline_target(Local::now());
            let state = app.state::<AppState>();
            state.pending_tray_navigation.set(target.clone());
            let app_main = app.clone();
            let _ = app.run_on_main_thread(move || {
                tray_popup::hide(&app_main);
                show_main(&app_main);
                emit_navigate(&app_main, &target);
            });
        }
        TrayQuickAction::RecentConversation => {
            let state = app.state::<AppState>();
            let ticket = state.pending_tray_navigation.begin_request();
            let app_hide = app.clone();
            let _ = app.run_on_main_thread(move || {
                tray_popup::hide(&app_hide);
            });
            let app_async = app.clone();
            tauri::async_runtime::spawn(async move {
                let app_query = app_async.clone();
                let target = tauri::async_runtime::spawn_blocking(move || {
                    let state = app_query.state::<AppState>();
                    let resolved = match state.lock_read() {
                        Ok(conn) => {
                            resolve_recent_conversation_target(&conn).unwrap_or_else(|error| {
                                eprintln!("查询最近对话记录失败，回退目录页：{error}");
                                TrayNavigationTarget::ConversationCatalog
                            })
                        }
                        Err(error) => {
                            eprintln!("获取只读连接失败，回退目录页：{error}");
                            TrayNavigationTarget::ConversationCatalog
                        }
                    };
                    resolved
                })
                .await
                .unwrap_or(TrayNavigationTarget::ConversationCatalog);

                let state = app_async.state::<AppState>();
                if !state
                    .pending_tray_navigation
                    .set_if_latest(ticket, target.clone())
                {
                    return;
                }
                let app_main = app_async.clone();
                let _ = app_async.run_on_main_thread(move || {
                    tray_popup::hide(&app_main);
                    show_main(&app_main);
                    emit_navigate(&app_main, &target);
                });
            });
        }
    }
}

fn emit_navigate(app: &AppHandle, target: &TrayNavigationTarget) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.emit(EVENT_NAVIGATE, target);
    }
}

pub fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }
    if let Err(error) = create_main_window(app) {
        eprintln!("打开主窗口失败：{error}");
    }
}

fn create_main_window(app: &AppHandle) -> Result<(), String> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == "main")
        .cloned()
        .ok_or_else(|| "缺少 main 窗口配置".to_string())?;
    WebviewWindowBuilder::from_config(app, &config)
        .map_err(|e| e.to_string())?
        .build()
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn refresh(app: &AppHandle) -> Result<(), String> {
    let overview = query_today(app)?;
    apply_labels(app, &overview)
}

/// 源文件元数据没变时只重算今日菜单栏，避免关闭主窗口后每 5 分钟全量扫盘。
pub fn refresh_if_stale(app: &AppHandle) -> Result<(), String> {
    refresh_if_stale_with(app, refresh_usage_with_background_catalog)
}

/// 自动推送的本机刷新：用量与对话目录两段都跑完再返回，但目录走待补建，不等事件补建。
pub fn refresh_awaiting_deferred_catalog(app: &AppHandle) -> Result<(), String> {
    refresh_if_stale_with(app, refresh_usage_and_await_deferred_catalog)
}

fn refresh_if_stale_with(
    app: &AppHandle,
    ingest_now: fn(&AppHandle) -> Result<(), String>,
) -> Result<(), String> {
    let cache = {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        ingest::load_scan_cache(&conn)?
    };
    if ingest::scan_is_stale_from_cache(&cache, &ingest::default_home())? {
        ingest_now(app)
    } else {
        let _ = sync_official_quota(app);
        refresh(app)
    }
}

/// 用量阶段同步，对话目录阶段交给后台，不让托盘线程等逐源提交。
pub fn refresh_usage_with_background_catalog(app: &AppHandle) -> Result<(), String> {
    staged::run_usage_then_catalog(app, staged::CatalogRun::Background)?;
    let _ = sync_official_quota(app);
    refresh(app)
}

/// 用量阶段之后在本线程把对话目录阶段也跑完（已有一轮在跑就等它），但目录走待补建，
/// 不等事件补建。
fn refresh_usage_and_await_deferred_catalog(app: &AppHandle) -> Result<(), String> {
    staged::run_usage_then_catalog(app, staged::CatalogRun::Await)?;
    let _ = sync_official_quota(app);
    refresh(app)
}

/// 联网拉一遍各家官方额度（受退避冷却约束，不会比主窗口的刷新更激进），
/// 落库、评估一次阈值告警并向打开的主窗口广播 `official-quota-updated`。
/// 取数与通知都在数据库锁外完成。
fn sync_official_quota(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let env = official_quota::QuotaEnv::live(state.quota_paths.clone());
    let on_alert = |_alert: &official_quota::notify::QuotaAlert, title: &str, body: &str| {
        official_quota::notify::send_notification(app, title, body);
    };
    let on_updated = |dto: &OfficialQuotaDto| {
        let _ = app.emit(official_quota::EVENT_UPDATED, dto);
    };
    official_quota::refresh_and_notify(
        &*state,
        &env,
        official_quota::RefreshOptions {
            notify: Some(&on_alert),
            on_updated: Some(&on_updated),
            stream_progress: false,
        },
    )
    .map(|_| ())
}

fn query_today(app: &AppHandle) -> Result<OverviewDto, String> {
    let state = app.state::<AppState>();
    let prices = state.effective_prices();
    let conn = state.lock_read()?;
    query::overview(&conn, &local_day_filter(Local::now()), &prices)
}

fn apply_labels(app: &AppHandle, overview: &OverviewDto) -> Result<(), String> {
    let quota = load_quota_dto(app).ok();
    let summary = load_summary_dto(app).ok();
    let tray_cfg = load_config(&config_path());
    let state = app.state::<AppState>();
    let budget_cfg = budget::load_config(&state.budget_path);
    let app = app.clone();
    let overview = overview.clone();
    app.clone()
        .run_on_main_thread(move || {
            apply_labels_now(
                &app,
                &overview,
                quota.as_ref(),
                summary.as_ref(),
                &tray_cfg,
                &budget_cfg,
            );
        })
        .map_err(|e| e.to_string())
}

pub fn load_summary_dto(app: &AppHandle) -> Result<TraySummaryDto, String> {
    let state = app.state::<AppState>();
    let prices = state.effective_prices();
    let budget_cfg = budget::load_config(&state.budget_path);
    let conn = state.lock_read()?;
    build_summary(&conn, &prices, &budget_cfg, Local::now())
}

/// 托盘专用：额度行按 `official_quota.json` 里 `hidden_providers` 过滤——
/// 那份配置就是主窗口「配置显示」写的那份，两边共用，改一处两边一起少一行。
/// 设置页/主窗口的官方额度请求都不走这里，所以隐藏账号仍能在那边看到状态。
pub fn load_quota_dto(app: &AppHandle) -> Result<OfficialQuotaDto, String> {
    let state = app.state::<AppState>();
    let env = official_quota::QuotaEnv::live(state.quota_paths.clone());
    let conn = state.lock_read()?;
    Ok(official_quota::snapshot_visible(&conn, &env))
}

fn apply_labels_now(
    app: &AppHandle,
    overview: &OverviewDto,
    quota: Option<&OfficialQuotaDto>,
    summary: Option<&TraySummaryDto>,
    tray_cfg: &TrayConfig,
    budget_cfg: &BudgetConfig,
) {
    let tightest = quota.and_then(official_quota::tightest_window);
    let title = format_title_with_currency(
        overview.cost,
        overview.unpriced,
        tightest.as_ref(),
        budget_cfg.display_currency_symbol.as_deref(),
        budget_cfg.display_currency_rate,
    );
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let title_arg = tray_cfg.show_tray_title.then_some(title.as_str());
        let _ = tray.set_title(title_arg);
        let _ = tray.set_tooltip(Some(format!("今日花费 {title}")));
    }
    if let Some(quota) = quota {
        tray_popup::notify_if_open(app, quota);
    }
    if let Some(summary) = summary {
        tray_popup::notify_summary_if_open(app, summary);
    }
}
