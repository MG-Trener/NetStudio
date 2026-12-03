//! Independent helper-side read-only preflight. No native create invocation.
//! A future trusted helper must acquire its own fresh inventory, not accept
//! an inventory supplied by the desktop or use this result as authorization.
use crate::Trial;
use netstudio_platform::{
    adapt::{
        self,
        trial::{self, Check},
    },
    diagnostics::ReadError,
};

pub async fn inspect_fresh(request: &Trial) -> Result<Check, ReadError> {
    if request.validate().is_err() {
        return Ok(Check {
            index: None,
            blockers: vec!["trial_scope"],
        });
    }
    let snapshot = adapt::inventory().await?;
    Ok(trial::check(
        &snapshot,
        request.adapter_guid,
        request.address,
        request.target,
        request.prefix,
    ))
}
