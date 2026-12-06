//! 基于 `libtest-mimic` 的统一 API 集成测试入口。
//!
//! 同时兼容 `cargo nextest run`（多进程隔离、JUnit 报告、分片与重试）与原生 `cargo test`（单进程多线程）：
//! - 按 CSV 注册独立测试项，如 `access_control::TC_001`。
//! - Worker 调度用例通过 `erp-worker` 的独立测试入口运行。

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};

use erp_it::cases::ALL_REGISTERED;
use erp_it::cases::csv_http::{Coverage, HttpCase};
use erp_it::catalog::{self, Case};
use erp_it::client::HostClient;
use erp_it::fixture::Result;
use erp_it::host::{self, EphemeralHost};
use erp_it::spec::{RegisteredCase, execute_case, validate_registry};
use libtest_mimic::{Arguments, Failed, Trial};

// Ensure Cargo builds the `erp-it` CLI alongside the `api` test target (even under `--test api`)
// so `.config/nextest.toml` setup scripts can invoke it directly without nested `cargo run`.
const _: &str = env!("CARGO_BIN_EXE_erp-it");

struct SharedHarness {
    repo: PathBuf,
    inner: Mutex<Option<ActiveBackend>>,
}

enum ActiveBackend {
    External(HostClient),
    Ephemeral(EphemeralHost),
    Unavailable(String),
}

impl SharedHarness {
    fn new(repo: PathBuf) -> Self {
        Self { repo, inner: Mutex::new(None) }
    }

    fn client(&self) -> Result<HostClient> {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let active = guard.get_or_insert_with(|| match self.start() {
            Ok(active) => active,
            Err(error) => ActiveBackend::Unavailable(error.to_string()),
        });
        match active {
            ActiveBackend::External(client) => Ok(client.clone()),
            ActiveBackend::Ephemeral(ephemeral) => Ok(ephemeral.client().clone()),
            ActiveBackend::Unavailable(error) => Err(error.clone().into()),
        }
    }

    fn start(&self) -> Result<ActiveBackend> {
        if let Some(existing) = host::try_connect_existing(&self.repo)? {
            return Ok(ActiveBackend::External(existing));
        }

        if env::var_os("NEXTEST").is_some() {
            let resident = host::ensure_resident(&self.repo)?;
            return Ok(ActiveBackend::External(resident));
        }

        Ok(ActiveBackend::Ephemeral(EphemeralHost::start(&self.repo)?))
    }

    fn shutdown(&self) -> Result<()> {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(ActiveBackend::Ephemeral(mut ephemeral)) = guard.take() {
            ephemeral.shutdown()?;
        }
        Ok(())
    }
}

fn main() -> ExitCode {
    let args = Arguments::from_args();
    let repo = match host::repo_root() {
        Ok(repo) => repo,
        Err(error) => {
            eprintln!("erp-it: {error}");
            return ExitCode::FAILURE;
        },
    };
    let catalog_dir = repo.join("docs/api-integration-cases");
    let cases = match catalog::load(&catalog_dir) {
        Ok(cases) => cases,
        Err(error) => {
            eprintln!("erp-it catalog error: {error}");
            return ExitCode::FAILURE;
        },
    };
    let registry_map = match validate_registry(&cases, &ALL_REGISTERED) {
        Ok(map) => map,
        Err(error) => {
            eprintln!("erp-it registration error: {error}");
            return ExitCode::FAILURE;
        },
    };

    let harness = Arc::new(SharedHarness::new(repo));
    let mut trials = Vec::with_capacity(cases.len());

    for case in cases {
        if case.module == "worker_scheduler" {
            continue;
        }
        let trial_name = format!("{}::{}", case.module, case.id);
        let harness = Arc::clone(&harness);
        if let Some(&entry) = registry_map.get(case.id.as_str()) {
            let entry_copy: RegisteredCase = *entry;
            trials.push(Trial::test(trial_name, move || {
                with_session(&harness, |session| execute_case(&case, &entry_copy, session))
                    .map_err(Failed::from)
            }));
        } else {
            trials.push(Trial::test(trial_name, move || run_csv_trial(&harness, &case)));
        }
    }

    let conclusion = libtest_mimic::run(&args, trials);
    if let Err(error) = harness.shutdown() {
        eprintln!("erp-it host cleanup failed: {error}");
        return ExitCode::FAILURE;
    }
    conclusion.exit_code()
}

fn run_csv_trial(harness: &SharedHarness, case: &Case) -> std::result::Result<(), Failed> {
    let test = HttpCase::prepare(case).map_err(|reason| Failed::from(format!("CSV_BLOCKED {reason}")))?;
    let outcome = with_session(harness, |session| test.execute(session));
    if test.coverage() == Coverage::Contract {
        return outcome.map_err(Failed::from);
    }
    match outcome {
        Ok(()) => Err(Failed::from(format!(
            "CSV_PARTIAL request and response assertions matched; business contract needs an explicit scenario: {}",
            case.expected_result
        ))),
        Err(error) if error.starts_with("HARNESS_BLOCKED") => Err(Failed::from(error)),
        Err(error) => Err(Failed::from(format!(
            "CSV_PARTIAL_MISMATCH clean-lease request did not match: {error}\nCSV contract: {}",
            case.expected_result
        ))),
    }
}

fn with_session(
    harness: &SharedHarness,
    execute: impl FnOnce(&erp_it::client::TestSession) -> Result<()>,
) -> std::result::Result<(), String> {
    let client = harness.client().map_err(|e| format!("HARNESS_BLOCKED {e}"))?;
    let session = client.acquire_session().map_err(|e| format!("HARNESS_BLOCKED {e}"))?;
    let exec_result = execute(&session);
    let reset_result = session.finish();

    match (exec_result, reset_result) {
        (Ok(()), Ok(_)) => Ok(()),
        (Err(exec_err), Ok(_)) => Err(exec_err.to_string()),
        (Ok(()), Err(reset_err)) => Err(format!("HARNESS_BLOCKED slot reset failed: {reset_err}")),
        (Err(exec_err), Err(reset_err)) => Err(format!("{exec_err}\nslot reset also failed: {reset_err}")),
    }
}
