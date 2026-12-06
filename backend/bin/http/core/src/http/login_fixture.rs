//! A test-only checkpoint around the production login limiter and authentication call.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::Semaphore;

use super::rate_limit::{Error, RateLimiter};

#[derive(Clone)]
pub struct IntegrationLoginFixture(Arc<Mode>);

pub enum LoginFixtureMode {
    HoldAdmitted,
    FillGlobalWindow,
    TrackWindow,
}

enum Mode {
    Hold { arrived: AtomicUsize, release: Semaphore },
    Fill { armed: AtomicBool },
    Clock { limiter: Mutex<Option<RateLimiter>> },
}

impl IntegrationLoginFixture {
    pub fn new(mode: LoginFixtureMode) -> Self {
        let state = match mode {
            LoginFixtureMode::HoldAdmitted => {
                Mode::Hold { arrived: AtomicUsize::new(0), release: Semaphore::new(0) }
            },
            LoginFixtureMode::FillGlobalWindow => Mode::Fill { armed: AtomicBool::new(true) },
            LoginFixtureMode::TrackWindow => Mode::Clock { limiter: Mutex::new(None) },
        };
        Self(Arc::new(state))
    }

    pub fn before_admission(&self, limiter: &RateLimiter) -> Result<(), Error> {
        if let Mode::Fill { armed } = self.0.as_ref()
            && armed.swap(false, Ordering::AcqRel)
        {
            limiter.seed_global_login_window()?;
        }
        if let Mode::Clock { limiter: tracked } = self.0.as_ref() {
            let mut tracked = tracked.lock().map_err(|_| Error::Unavailable)?;
            tracked.get_or_insert_with(|| limiter.clone());
        }
        Ok(())
    }

    pub async fn before_authenticate(&self) -> Result<(), Error> {
        if let Mode::Hold { arrived, release } = self.0.as_ref() {
            arrived.fetch_add(1, Ordering::AcqRel);
            let _permit = tokio::time::timeout(Duration::from_secs(15), release.acquire())
                .await
                .map_err(|_| Error::Unavailable)?
                .ok();
        }
        Ok(())
    }

    pub fn arrived(&self) -> Option<usize> {
        match self.0.as_ref() {
            Mode::Hold { arrived, .. } => Some(arrived.load(Ordering::Acquire)),
            _ => None,
        }
    }

    pub fn release(&self) -> bool {
        match self.0.as_ref() {
            Mode::Hold { release, .. } => {
                release.close();
                true
            },
            _ => false,
        }
    }

    pub fn advance_window(&self) -> Result<(), Error> {
        let Mode::Clock { limiter } = self.0.as_ref() else {
            return Err(Error::Unavailable);
        };
        limiter
            .lock()
            .map_err(|_| Error::Unavailable)?
            .as_ref()
            .ok_or(Error::Unavailable)?
            .age_integration_window()
    }
}
