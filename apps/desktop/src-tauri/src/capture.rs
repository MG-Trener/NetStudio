use base64::{engine::general_purpose::STANDARD, Engine};
use netstudio_core::{capture::{parse, Capture, MAX_CAPTURE_BYTES}, ErrorDto};
use tauri::State;

pub struct CaptureState(tokio::sync::Semaphore);

impl Default for CaptureState {
    fn default() -> Self {
        Self(tokio::sync::Semaphore::new(1))
    }
}

#[tauri::command]
pub async fn capture_parse(data: String, state: State<'_, CaptureState>) -> Result<Capture, ErrorDto> {
    // Only explicitly selected bytes, never an arbitrary path or shell command.
    if data.len() > MAX_CAPTURE_BYTES.div_ceil(3) * 4 {
        return Err(ErrorDto::validation("Capture exceeds 8 MiB limit"));
    }
    let _permit = state.0.try_acquire().map_err(|_| ErrorDto {
        code: "conflict",
        message: "Capture import already running",
        retryable: true,
    })?;
    tokio::task::spawn_blocking(move || {
        let bytes = STANDARD.decode(data)
            .map_err(|_| ErrorDto::validation("Invalid capture encoding"))?;
        parse(&bytes).map_err(ErrorDto::validation)
    }).await.map_err(|_| ErrorDto {
        code: "internal",
        message: "Capture import worker failed",
        retryable: false,
    })?
}
