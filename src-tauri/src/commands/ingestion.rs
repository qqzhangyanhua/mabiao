use crate::ingest_schedule::IngestPriority;
use crate::{ingest, staged, store};
use tauri::{ipc::Channel, Manager};

use crate::domain::{IngestIssue, IngestReport, Source, SourceDiagnostic, UsageIngestProgressDto};
use crate::{release_idle_memory, AppState};

/// 只覆盖用量阶段：返回时消耗记录与预聚合已提交。对话目录阶段在后台跑，进度走
/// `conversation-catalog-progress` 事件（ADR 0027）。
#[tauri::command]
pub async fn ingest(
    app: tauri::AppHandle,
    progress: Channel<UsageIngestProgressDto>,
    background: Option<bool>,
) -> Result<IngestReport, String> {
    let priority = if background.unwrap_or(false) {
        IngestPriority::Background
    } else {
        IngestPriority::Foreground
    };
    tauri::async_runtime::spawn_blocking(move || {
        staged::run_usage_then_catalog(&app, staged::CatalogRun::Background, priority, |step| {
            let _ = progress.send(step);
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// 窗口隐藏或闲置达到阈值后由前端主动触发，释放瞬态派生内存缓存与空闲页。
#[tauri::command]
pub async fn reclaim_idle_memory(app: tauri::AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<AppState>().reclaim_idle_caches();
    })
    .await
    .map_err(|e| e.to_string())
}

/// 最近一轮对话目录阶段的问题列表；还没跑过时为空。
#[tauri::command]
pub fn get_conversation_catalog_issues(app: tauri::AppHandle) -> Vec<IngestIssue> {
    app.state::<AppState>().staged.catalog_issues()
}

#[tauri::command]
pub async fn get_source_diagnostics(
    app: tauri::AppHandle,
) -> Result<Vec<SourceDiagnostic>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        ingest::source_diagnostics(&conn, &ingest::default_home())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn rebuild_cache(
    app: tauri::AppHandle,
    source: Option<String>,
) -> Result<IngestReport, String> {
    let source = source
        .as_deref()
        .map(|value| Source::parse(value).ok_or_else(|| format!("未知来源：{value}")))
        .transpose()?;
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_write()?;
        let report = ingest::rebuild_cache(&conn, &ingest::default_home(), source)?;
        release_idle_memory(&state, &conn);
        drop(conn);
        crate::spawn_conversation_fts_maintenance(&app);
        Ok(report)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// 永久删除某来源（或全部来源）已归档的记录，供用户在设置页显式清理旧数据。
#[tauri::command]
pub async fn purge_archived_records(
    app: tauri::AppHandle,
    source: Option<String>,
) -> Result<u64, String> {
    let source = source
        .as_deref()
        .map(|value| Source::parse(value).ok_or_else(|| format!("未知来源：{value}")))
        .transpose()?;
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_write()?;
        // 删记录和重建预聚合表要么一起生效要么都不生效，中间态被读到就是错的数字。
        let transaction = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        let removed = store::purge_archived(&transaction, source)?;
        if removed > 0 {
            store::rebuild_rollup(&transaction)?;
        }
        transaction.commit().map_err(|e| e.to_string())?;
        Ok(removed)
    })
    .await
    .map_err(|e| e.to_string())?
}
