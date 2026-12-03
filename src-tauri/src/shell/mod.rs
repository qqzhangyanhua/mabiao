//! 桌面壳体：单实例唤醒、窗口几何、开机自启、可选更新检查。
//!
//! 单实例插件只在 `run()` 里注册。CLI 子命令在进入 `run()` 之前就返回，
//! 所以不会被已打开的图形界面吞掉，也不会去抢数据库。

mod navigate;
mod prefs;
mod update;
mod window_state;

use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};
use tauri_plugin_autostart::ManagerExt;

use crate::domain::TrayNavigationTarget;
use crate::tray;

pub use navigate::{forwarded_open, parse_gui_open, GuiOpen};
pub use update::UpdateCheck;

const PREFS_NAME: &str = "shell_prefs.json";
const WINDOW_STATE_NAME: &str = "window_state.json";

static STARTUP_ARGS: Mutex<Vec<String>> = Mutex::new(Vec::new());

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellPrefs {
    pub autostart: bool,
    pub check_updates: bool,
}

pub fn arm_startup(args: &[String]) {
    let mut guard = STARTUP_ARGS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard = args.to_vec();
}

pub fn focus_existing(app: &AppHandle, args: &[String]) {
    let open = forwarded_open(args);
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || {
        tray::show_main(&app);
        if let Some(target) = open.and_then(|open| resolve_open(&app, open)) {
            tray::publish_navigation(&app, target);
        }
    });
}

pub fn apply_startup(app: &AppHandle) {
    let args = {
        let mut guard = STARTUP_ARGS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        std::mem::take(&mut *guard)
    };
    if let Some(target) = forwarded_open(&args).and_then(|open| resolve_open(app, open)) {
        tray::publish_navigation(app, target);
    }
}

pub fn restore_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        restore_window(app, &window);
    }
}

pub fn remember(window: &tauri::Window) {
    let Ok(position) = window.outer_position() else {
        return;
    };
    let Ok(size) = window.outer_size() else {
        return;
    };
    let frame = window_state::WindowFrame {
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
        maximized: window.is_maximized().unwrap_or(false),
    };
    let _ = window_state::save_frame(&state_path(), &frame);
}

pub fn spawn_update_check(app: &AppHandle) {
    if !prefs::load_check_updates(&prefs_path()) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || match update::fetch_latest_version() {
        Ok(latest) => {
            let view = update::check_against(&update::current_version(), &latest);
            if view.update_available {
                let _ = app.emit("shell-update", &view);
            }
        }
        Err(error) => eprintln!("检查更新失败：{error}"),
    });
}

#[tauri::command]
pub fn get_shell_prefs(app: AppHandle) -> Result<ShellPrefs, String> {
    Ok(ShellPrefs {
        autostart: app
            .autolaunch()
            .is_enabled()
            .map_err(|error| error.to_string())?,
        check_updates: prefs::load_check_updates(&prefs_path()),
    })
}

#[tauri::command]
pub fn set_shell_prefs(app: AppHandle, prefs: ShellPrefs) -> Result<ShellPrefs, String> {
    prefs::save_check_updates(&prefs_path(), prefs.check_updates)?;
    let launch = app.autolaunch();
    if prefs.autostart {
        launch.enable().map_err(|error| error.to_string())?;
    } else {
        launch.disable().map_err(|error| error.to_string())?;
    }
    get_shell_prefs(app)
}

#[tauri::command]
pub fn check_for_update() -> Result<UpdateCheck, String> {
    let latest = update::fetch_latest_version()?;
    Ok(update::check_against(&update::current_version(), &latest))
}

fn resolve_open(app: &AppHandle, open: GuiOpen) -> Option<TrayNavigationTarget> {
    match open {
        GuiOpen::Main => None,
        GuiOpen::Today => Some(tray::today_work_timeline_target(chrono::Local::now())),
        GuiOpen::Conversation => Some(conversation_target(app)),
    }
}

fn conversation_target(app: &AppHandle) -> TrayNavigationTarget {
    let state = app.state::<crate::AppState>();
    let target = match state.lock_read() {
        Ok(conn) => tray::resolve_recent_conversation_target(&conn)
            .unwrap_or(TrayNavigationTarget::ConversationCatalog),
        Err(_) => TrayNavigationTarget::ConversationCatalog,
    };
    target
}

fn restore_window(app: &AppHandle, window: &WebviewWindow) {
    let Some(saved) = window_state::load_frame(&state_path()) else {
        return;
    };
    let placed = window_state::place_window(saved, &work_areas(app));
    let _ = window.set_position(PhysicalPosition::new(placed.x, placed.y));
    let _ = window.set_size(PhysicalSize::new(placed.width, placed.height));
    if placed.maximized {
        let _ = window.maximize();
    } else {
        let _ = window.unmaximize();
    }
}

fn work_areas(app: &AppHandle) -> Vec<window_state::WorkArea> {
    let mut areas = Vec::new();
    if let Some(primary) = app.primary_monitor().ok().flatten() {
        areas.push(area_of(&primary));
    }
    if let Ok(monitors) = app.available_monitors() {
        for monitor in monitors {
            let area = area_of(&monitor);
            if !areas.contains(&area) {
                areas.push(area);
            }
        }
    }
    areas
}

fn area_of(monitor: &tauri::Monitor) -> window_state::WorkArea {
    let area = monitor.work_area();
    window_state::WorkArea {
        x: area.position.x,
        y: area.position.y,
        width: area.size.width,
        height: area.size.height,
    }
}

fn prefs_path() -> std::path::PathBuf {
    crate::paths::app_data_dir().join(PREFS_NAME)
}

fn state_path() -> std::path::PathBuf {
    crate::paths::app_data_dir().join(WINDOW_STATE_NAME)
}
