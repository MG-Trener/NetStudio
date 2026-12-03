use netstudio_core::ErrorDto;
use netstudio_platform::dns::{lookup, query_name, Request, Response};
use std::net::IpAddr;
use tauri::State;

pub struct DnsState(tokio::sync::Semaphore);

impl Default for DnsState {
    fn default() -> Self {
        Self(tokio::sync::Semaphore::new(1))
    }
}

#[tauri::command]
pub async fn dns_lookup(
    request: Request,
    state: State<'_, DnsState>,
) -> Result<Response, ErrorDto> {
    if !request.authorized
        || request.server.is_unspecified()
        || request.server.is_multicast()
        || matches!(request.server, IpAddr::V4(ip) if ip.is_broadcast())
    {
        return Err(ErrorDto::validation(
            "Select an authorized unicast DNS server",
        ));
    }
    let name = query_name(&request.name, request.record_type)
        .ok_or(ErrorDto::validation("Invalid DNS name or reverse IP"))?;
    let _permit = state.0.try_acquire().map_err(|_| ErrorDto {
        code: "conflict",
        message: "A DNS lookup is already running",
        retryable: true,
    })?;
    lookup(request, name).await.map_err(|error| ErrorDto {
        code: error.code(),
        message: "DNS query failed; check resolver, adapter and connectivity",
        retryable: true,
    })
}
