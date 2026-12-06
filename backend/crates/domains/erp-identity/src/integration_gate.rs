//! One-request synchronization points for integration tests of concurrent identity writes.

use std::future::Future;
use std::time::Duration;

use tokio::sync::watch;
use tokio::time::timeout;

use crate::{Error, Result};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IdentityTestPhase {
    ProfilePolicyRead,
    PasswordSecretPrepared,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum GateState {
    Armed,
    Claimed,
    Reached,
    Released,
}

tokio::task_local! {
    static REQUEST_GATE: IdentityTestGate;
}

#[derive(Clone)]
pub struct IdentityTestGate {
    phase: IdentityTestPhase,
    state: watch::Sender<GateState>,
}

impl IdentityTestGate {
    pub fn new(phase: IdentityTestPhase) -> Self {
        Self { phase, state: watch::Sender::new(GateState::Armed) }
    }

    pub fn phase(&self) -> IdentityTestPhase {
        self.phase
    }

    pub fn claim(&self) -> bool {
        self.transition(GateState::Armed, GateState::Claimed)
    }

    pub async fn wait_reached(&self) {
        let mut receiver = self.state.subscribe();
        let _ = receiver.wait_for(|state| matches!(state, GateState::Reached | GateState::Released)).await;
    }

    pub fn release(&self) -> bool {
        self.transition(GateState::Reached, GateState::Released)
    }

    pub async fn scope<F: Future>(self, request: F) -> F::Output {
        REQUEST_GATE.scope(self, request).await
    }

    fn transition(&self, current: GateState, next: GateState) -> bool {
        self.state.send_if_modified(|state| {
            if *state != current {
                return false;
            }
            *state = next;
            true
        })
    }
}

pub(crate) async fn pause_at(phase: IdentityTestPhase) -> Result<()> {
    let Ok(gate) = REQUEST_GATE.try_with(Clone::clone) else {
        return Ok(());
    };
    if gate.phase != phase || !gate.transition(GateState::Claimed, GateState::Reached) {
        return Err(Error::ConflictError(
            "integration identity gate cannot reach the requested phase".into(),
        ));
    }
    let mut receiver = gate.state.subscribe();
    timeout(Duration::from_secs(30), receiver.wait_for(|state| *state == GateState::Released))
        .await
        .map_err(|_| Error::ConflictError("integration identity gate timed out before release".into()))?
        .map_err(|_| Error::ConflictError("integration identity gate was disconnected".into()))?;
    Ok(())
}
