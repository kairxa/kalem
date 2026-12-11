use tauri::AppHandle;

use super::assets::blocking;
use crate::core::IpcError;
use crate::core::report::{self, ReportDetails, ReportDraft, ReportResult};

pub fn install_panic_hook(app: &AppHandle) {
    let dir = super::update::dir(app);
    let version = app.package_info().version.to_string();
    report::install_panic_hook(dir, version);
}

#[tauri::command]
pub async fn report_details(app: AppHandle) -> Result<ReportDetails, IpcError> {
    let dir = super::update::dir(&app);
    let version = app.package_info().version.to_string();
    blocking(move || Ok(report::details(&dir, &version, crate::current_flavour()))).await
}

#[tauri::command]
pub async fn report_send(app: AppHandle, report: ReportDraft) -> Result<ReportResult, IpcError> {
    #[cfg(feature = "sync")]
    if crate::sync::preview_build() {
        return Ok(ReportResult::Failed {
            failure: report::ReportFailure::Unavailable,
        });
    }
    let dir = super::update::dir(&app);
    let version = app.package_info().version.to_string();
    blocking(move || {
        let body = report::payload(
            &report,
            &report::details(&dir, &version, crate::current_flavour()),
        )?;
        Ok(report::send(&report::endpoint(), &body, true))
    })
    .await
}
