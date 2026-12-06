//! 基于 `libtest-mimic` 的统一 API 集成测试入口。
//!
//! 同时兼容 `cargo nextest run`（多进程隔离、JUnit 报告、分片与重试）与原生 `cargo test`（单进程多线程）：
//! - 已注册的用例作为默认启用的独立测试项（如 `access_control::TC_001`）执行；
//! - 尚未接入的 CSV 用例注册为 `ignored`，在显式传入 `--include-ignored` / `--run-ignored all` 做全量验收时报错提醒未实现。

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};

use erp_it::cases::ALL_REGISTERED;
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
}

impl SharedHarness {
    fn new(repo: PathBuf) -> Self {
        Self { repo, inner: Mutex::new(None) }
    }

    fn client(&self) -> Result<HostClient> {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(active) = guard.as_ref() {
            return Ok(match active {
                ActiveBackend::External(client) => client.clone(),
                ActiveBackend::Ephemeral(ephemeral) => ephemeral.client().clone(),
            });
        }

        if let Some(existing) = host::try_connect_existing(&self.repo)? {
            *guard = Some(ActiveBackend::External(existing.clone()));
            return Ok(existing);
        }

        if env::var_os("NEXTEST").is_some() {
            let resident = host::ensure_resident(&self.repo)?;
            *guard = Some(ActiveBackend::External(resident.clone()));
            return Ok(resident);
        }

        let ephemeral = EphemeralHost::start(&self.repo)?;
        let client = ephemeral.client().clone();
        *guard = Some(ActiveBackend::Ephemeral(ephemeral));
        Ok(client)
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
        let trial_name = format!("{}::{}", case.module, case.id);
        if let Some(&entry) = registry_map.get(case.id.as_str()) {
            let harness = Arc::clone(&harness);
            let entry_copy: RegisteredCase = *entry;
            trials.push(Trial::test(trial_name, move || run_registered_trial(&harness, &case, &entry_copy)));
        } else {
            let id = case.id;
            let module = case.module;
            trials.push(
                Trial::test(trial_name, move || {
                    Err(Failed::from(format!("{module}::{id} has no Rust implementation yet")))
                })
                .with_ignored_flag(true),
            );
        }
    }

    let conclusion = libtest_mimic::run(&args, trials);
    if let Err(error) = harness.shutdown() {
        eprintln!("erp-it host cleanup failed: {error}");
        return ExitCode::FAILURE;
    }
    conclusion.exit_code()
}

fn run_registered_trial(
    harness: &SharedHarness,
    case: &Case,
    entry: &RegisteredCase,
) -> std::result::Result<(), Failed> {
    let client = harness.client().map_err(|e| Failed::from(e.to_string()))?;
    let session = client.acquire_session().map_err(|e| Failed::from(e.to_string()))?;
    let exec_result = execute_case(case, entry, &session);
    let reset_result = session.finish();

    match (exec_result, reset_result) {
        (Ok(()), Ok(_)) => Ok(()),
        (Err(exec_err), Ok(_)) => Err(Failed::from(exec_err.to_string())),
        (Ok(()), Err(reset_err)) => Err(Failed::from(reset_err.to_string())),
        (Err(exec_err), Err(reset_err)) => {
            Err(Failed::from(format!("{exec_err}\nslot reset also failed: {reset_err}")))
        },
    }
}
