use netstudio_core::ErrorDto;
use netstudio_platform::pktmon::{inventory, Inventory};
use tauri::State;

pub struct PktmonState(tokio::sync::Semaphore);

impl Default for PktmonState {
    fn default() -> Self {
        Self(tokio::sync::Semaphore::new(1))
    }
}

#[tauri::command]
pub async fn pktmon_inventory(state: State<'_, PktmonState>) -> Result<Inventory, ErrorDto> {
    let _permit = state.0.try_acquire().map_err(|_| ErrorDto {
        code: "conflict",
        message: "A Pktmon inventory request is already running",
        retryable: true,
    })?;
    Ok(inventory().await)
}
