use tauri::Manager;

use crate::domain::{ReportPeriod, ReportSemanticProgressDto};
use crate::report::semantic::SemanticRunContext;
use crate::{ingest, report, AppState};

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
