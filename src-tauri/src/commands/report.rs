use tauri::Manager;

use crate::domain::{
    ReportNarrativeParams, ReportNarrativePreviewDto, ReportNarrativeProgressDto, ReportPeriod,
    ReportSemanticProgressDto,
};
use crate::report::narrative::NarrativeRunContext;
use crate::report::semantic::SemanticRunContext;
use crate::work_notes::{self, ProcessRunner};
use crate::{ingest, paths, report, AppState};

#[tauri::command]
pub async fn start_report_semantic(
    app: tauri::AppHandle,
    period: ReportPeriod,
) -> Result<ReportSemanticProgressDto, String> {
    let state = app.state::<AppState>();
    // 同步取消上一周期并分配新 run_id，确保前端紧接着轮询不会看到旧周期残留状态。
    let (run_id, cancel, snapshot) = state.report_semantic.begin(String::new());
    let prices = state.effective_prices();
    let app_handle = app.clone();
    std::thread::spawn(move || {
        let state = app_handle.state::<AppState>();
        let home = ingest::default_home();
        state.report_semantic.run_task(run_id, || {
            report::semantic::analyze_with_source(
                &*state,
                SemanticRunContext {
                    home: &home,
                    prices: &prices,
                    period,
                    now: chrono::Local::now(),
                    run_id,
                    cancel: &cancel,
                    job: Some(&state.report_semantic),
                },
            )
        });
    });
    Ok(snapshot)
}

#[tauri::command]
pub async fn get_report_semantic_progress(
    app: tauri::AppHandle,
) -> Result<ReportSemanticProgressDto, String> {
    let state = app.state::<AppState>();
    Ok(state.report_semantic.snapshot())
}

#[tauri::command]
pub async fn cancel_report_semantic(
    app: tauri::AppHandle,
) -> Result<ReportSemanticProgressDto, String> {
    let state = app.state::<AppState>();
    Ok(state.report_semantic.cancel_current())
}

#[tauri::command]
pub async fn preview_report_narrative(
    app: tauri::AppHandle,
    params: ReportNarrativeParams,
) -> Result<ReportNarrativePreviewDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        let prices = state.effective_prices();
        report::narrative::preview(&conn, &prices, &params, chrono::Local::now())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn start_report_narrative(
    app: tauri::AppHandle,
    params: ReportNarrativeParams,
) -> Result<ReportNarrativeProgressDto, String> {
    work_notes::require_engine(params.engine_id())?;
    let state = app.state::<AppState>();
    // 同步获取共享 CLI 互斥闸门（与工作纪要互斥），冲突错误立刻回到前端。
    let (run_id, snapshot) = state.report_narrative.begin(String::new())?;
    let prices = state.effective_prices();
    let app_handle = app.clone();
    std::thread::spawn(move || {
        let state = app_handle.state::<AppState>();
        state.report_narrative.run_generation(run_id, || {
            report::narrative::generate(
                &*state,
                NarrativeRunContext {
                    prices: &prices,
                    params: &params,
                    now: chrono::Local::now(),
                    runner: &ProcessRunner,
                    app_data_dir: &paths::app_data_dir(),
                    job: &state.report_narrative,
                    run_id,
                },
            )
        });
    });
    Ok(snapshot)
}

#[tauri::command]
pub async fn get_report_narrative_progress(
    app: tauri::AppHandle,
) -> Result<ReportNarrativeProgressDto, String> {
    let state = app.state::<AppState>();
    Ok(state.report_narrative.snapshot())
}

#[tauri::command]
pub async fn cancel_report_narrative(
    app: tauri::AppHandle,
) -> Result<ReportNarrativeProgressDto, String> {
    let state = app.state::<AppState>();
    Ok(state.report_narrative.request_cancel())
}
