//! Per-request identity phase gates for concurrency contract tests.

use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use erp_identity::integration_gate::{IdentityTestGate, IdentityTestPhase};
use serde::Deserialize;
use serde_json::json;

use super::{HostState, Result, json_response};

#[derive(Deserialize)]
#[serde(tag = "command", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Command {
    Arm { key: String, phase: Phase },
    Wait { key: String },
    Release { key: String },
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Phase {
    ProfilePolicyRead,
    PasswordSecretPrepared,
}

pub(super) async fn change(
    State(state): State<Arc<HostState>>,
    Path(lease_id): Path<String>,
    headers: HeaderMap,
    Json(command): Json<Command>,
) -> Response {
    if let Err(response) = state.fixture_db_name(&headers, &lease_id) {
        return response;
    }
    match execute(&state, &lease_id, command).await {
        Ok(()) => json_response(StatusCode::OK, json!({"ok": true})),
        Err(error) => {
            json_response(StatusCode::UNPROCESSABLE_ENTITY, json!({"ok": false, "error": error.to_string()}))
        },
    }
}

async fn execute(state: &HostState, lease_id: &str, command: Command) -> Result<()> {
    let key = match &command {
        Command::Arm { key, .. } | Command::Wait { key } | Command::Release { key } => key,
    };
    if key.is_empty() || key.len() > 40 || !key.bytes().all(|ch| ch.is_ascii_alphanumeric() || ch == b'-') {
        return Err("expected a short identity gate key".into());
    }
    let gate = {
        let mut active = state.active_leases.lock().unwrap_or_else(|error| error.into_inner());
        let lease = active.get_mut(lease_id).ok_or("identity gate lease ended")?;
        if let Command::Arm { key, phase } = command {
            if lease.identity_test_gates.len() == 3 || lease.identity_test_gates.contains_key(&key) {
                return Err("identity gate key was already armed or the lease's capacity is exhausted".into());
            }
            let phase = match phase {
                Phase::ProfilePolicyRead => IdentityTestPhase::ProfilePolicyRead,
                Phase::PasswordSecretPrepared => IdentityTestPhase::PasswordSecretPrepared,
            };
            lease.identity_test_gates.insert(key, IdentityTestGate::new(phase));
            return Ok(());
        }
        lease.identity_test_gates.get(key).cloned().ok_or("identity gate has not been armed")?
    };
    match command {
        Command::Wait { .. } => {
            tokio::time::timeout(Duration::from_secs(10), gate.wait_reached())
                .await
                .map_err(|_| "identity gate did not reach its expected phase")?;
        },
        Command::Release { .. } if gate.release() => {},
        Command::Release { .. } => return Err("identity gate was not reached or was already released".into()),
        Command::Arm { .. } => unreachable!(),
    }
    Ok(())
}
