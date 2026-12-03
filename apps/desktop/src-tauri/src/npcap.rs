use netstudio_core::ErrorDto;
use netstudio_platform::{adapt, npcap};
use std::sync::{Arc, Mutex};
use tauri::State;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

type Active = Arc<Mutex<Option<(Uuid, CancellationToken)>>>;
#[derive(Default)]
pub struct NpcapState(Active);
impl NpcapState {
    pub fn stop_on_exit(&self) {
        if let Ok(guard) = self.0.lock() {
            if let Some((_, token)) = guard.as_ref() {
                token.cancel();
            }
        }
    }
}
struct Guard(Active, Uuid);
impl Drop for Guard {
    fn drop(&mut self) {
        if let Ok(mut active) = self.0.lock() {
            if active.as_ref().is_some_and(|(id, _)| *id == self.1) {
                *active = None;
            }
        }
    }
}
fn failure(message: &'static str) -> ErrorDto {
    ErrorDto { code: "diagnostics_failed", message, retryable: true }
}
#[tauri::command]
pub async fn npcap_status() -> Result<&'static str, ErrorDto> {
    tokio::task::spawn_blocking(npcap::status).await.map_err(|_| failure("Npcap check failed"))
}
#[tauri::command]
pub fn npcap_cancel(id: Uuid, state: State<'_, NpcapState>) -> Result<bool, ErrorDto> {
    let active = state.0.lock().map_err(|_| failure("Npcap state unavailable"))?;
    if let Some((_, token)) = active.as_ref().filter(|(current, _)| *current == id) {
        token.cancel();
        return Ok(true);
    }
    Ok(false)
}
#[tauri::command]
pub async fn npcap_observe(index: u32, adapter_guid: Uuid, id: Uuid, authorized: bool, state: State<'_, NpcapState>) -> Result<npcap::Report, ErrorDto> {
    if !authorized || index == 0 || id.is_nil() || adapter_guid.is_nil() {
        return Err(ErrorDto::validation("Select an authorized physical interface"));
    }
    let token = CancellationToken::new();
    let shared = state.0.clone();
    {
        let mut active = shared.lock().map_err(|_| failure("Npcap state unavailable"))?;
        if active.is_some() {
            return Err(failure("Npcap observation already running"));
        }
        *active = Some((id, token.clone()));
    }
    let guard = Guard(shared, id);
    let snapshot = adapt::inventory().await.map_err(|_| failure("Adapter inventory unavailable"))?;
    if snapshot.truncated {
        return Err(failure("Incomplete adapter inventory"));
    }
    let mut matching = snapshot.adapters.iter().filter(|a| a.index == index);
    let adapter = matching.next().filter(|a| a.physical && a.status.eq_ignore_ascii_case("up"))
        .ok_or_else(|| ErrorDto::validation("Select an active physical adapter"))?;
    if matching.next().is_some() {
        return Err(failure("Ambiguous adapter identity"));
    }
    let guid = Uuid::parse_str(&adapter.guid).map_err(|_| failure("Invalid adapter identity"))?;
    if guid != adapter_guid || snapshot.adapters.iter().filter(|a| Uuid::parse_str(&a.guid).ok() == Some(guid)).count() != 1 {
        return Err(failure("Ambiguous adapter GUID"));
    }
    if token.is_cancelled() {
        return Err(failure("Npcap observation cancelled before capture"));
    }
    tokio::task::spawn_blocking(move || {
        let _guard = guard;
        npcap::observe(guid, &token).map_err(failure)
    }).await.map_err(|_| failure("Npcap worker failed"))?
}
