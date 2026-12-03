use netstudio_core::ErrorDto;
use netstudio_platform::diagnostics::{snapshot, Snapshot, View};
use tauri::State;

pub struct DiagnosticsState(tokio::sync::Semaphore);

impl Default for DiagnosticsState {
    fn default() -> Self {
        Self(tokio::sync::Semaphore::new(1))
    }
}

#[tauri::command]
pub async fn diagnostics_read(
    view: View,
    state: State<'_, DiagnosticsState>,
) -> Result<Snapshot, ErrorDto> {
    let _permit = state.0.try_acquire().map_err(|_| ErrorDto {
        code: "conflict",
        message: "A diagnostics snapshot is already running",
        retryable: true,
    })?;
    snapshot(view).await.map_err(|error| ErrorDto {
        code: error.code(),
        message: "Unable to read local network inventory; check OS tools and permissions",
        retryable: true,
    })
}
