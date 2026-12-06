//! `erp-it` 辅助 CLI：
//! - `list [--module <name>]`：查看 CSV 目录总览与已注册用例进度；
//! - `host <start|ensure|stop|status>`：启停或确保本地常驻多槽位测试宿主（供开发热循环与 `cargo-nextest` setup script 共用）。

use std::collections::HashSet;
use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use erp_it::cases::ALL_REGISTERED;
use erp_it::cases::csv_http::{self, Coverage};
use erp_it::catalog;
use erp_it::client::HostClient;
use erp_it::fixture::Result;
use erp_it::host;
use erp_it::spec::validate_registry;

const USAGE: &str = "\
Usage:
  erp-it list [--module <MODULE>]
  erp-it host <start|ensure|stop|status>";

fn main() -> ExitCode {
    if matches!(env::args().nth(1).as_deref(), Some("-h" | "--help")) {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    if let Err(error) = dispatch(env::args().skip(1)) {
        eprintln!("erp-it: {error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn dispatch(mut args: impl Iterator<Item = String>) -> Result<()> {
    let Some(cmd) = args.next() else {
        return Err(USAGE.into());
    };
    match cmd.as_str() {
        "list" => run_list(args),
        "host" => run_host(args),
        _ => Err(format!("unknown subcommand {cmd:?}\n{USAGE}").into()),
    }
}

fn run_list(mut args: impl Iterator<Item = String>) -> Result<()> {
    let mut module_filter = None;
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--module" if module_filter.is_none() => {
                module_filter = Some(args.next().ok_or("--module requires a module name")?);
            },
            _ => return Err(format!("unknown or repeated option {flag:?}\n{USAGE}").into()),
        }
    }

    let repo = host::repo_root()?;
    let cases = catalog::load(&repo.join("docs/api-integration-cases"))?;
    let registered_map = validate_registry(&cases, &ALL_REGISTERED)?;
    let registered_ids: HashSet<&str> = registered_map.keys().copied().collect();

    let scope: Vec<_> =
        cases.iter().filter(|case| module_filter.as_ref().is_none_or(|m| m == &case.module)).collect();
    if scope.is_empty() {
        return Err("no catalog cases match this scope".into());
    }
    let status = |case: &catalog::Case| {
        if case.module == "worker_scheduler" {
            "worker"
        } else if registered_ids.contains(case.id.as_str()) {
            "registered"
        } else {
            match csv_http::coverage(case) {
                Coverage::Contract => "http-contract",
                Coverage::Request => "http-partial",
                Coverage::Blocked => "fixture-required",
            }
        }
    };
    let mut counts = std::collections::BTreeMap::<&str, usize>::new();
    for case in &scope {
        *counts.entry(status(case)).or_default() += 1;
    }
    print!("catalog={}", scope.len());
    for (category, count) in counts {
        print!(" {category}={count}");
    }
    println!();
    for case in scope {
        let status = status(case);
        println!("{} {} {status} {}", case.module, case.id, case.title);
    }
    Ok(())
}

fn run_host(mut args: impl Iterator<Item = String>) -> Result<()> {
    let sub = args.next().ok_or(USAGE)?;
    match sub.as_str() {
        "start" | "ensure" => {
            if args.next().is_some() {
                return Err(USAGE.into());
            }
            let repo = host::repo_root()?;
            let client = host::ensure_resident(&repo)?;
            let health = client.health()?;
            eprintln!(
                "erp-it host ready: url={} slots={} fingerprint={}",
                client.base_url(),
                health.slots,
                health.fingerprint
            );
            Ok(())
        },
        "stop" => {
            if args.next().is_some() {
                return Err(USAGE.into());
            }
            let repo = host::repo_root()?;
            if host::stop_resident(&repo)? {
                println!("resident host stopped");
            } else {
                println!("resident host is not running");
            }
            Ok(())
        },
        "status" => {
            if args.next().is_some() {
                return Err(USAGE.into());
            }
            let repo = host::repo_root()?;
            let state = host::state_dir(&repo)?;
            match host::read_saved_host(&state) {
                Some(saved) => {
                    let client = HostClient::new(&saved.base_url, &saved.control_token);
                    match client.health() {
                        Ok(health) => {
                            println!(
                                "running url={} slots={} active_leases={} fingerprint={}",
                                saved.base_url, health.slots, health.active_leases, health.fingerprint
                            );
                        },
                        Err(error) => {
                            println!("unreachable url={} ({error})", saved.base_url);
                        },
                    }
                },
                None => println!("stopped"),
            }
            Ok(())
        },
        "__supervise" => run_supervise_args(args),
        _ => Err(USAGE.into()),
    }
}

fn run_supervise_args(mut args: impl Iterator<Item = String>) -> Result<()> {
    let mut state_dir = None;
    let mut host_bin = None;
    let mut image = None;
    let mut fingerprint = None;

    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--state-dir" => state_dir = args.next().map(PathBuf::from),
            "--host-bin" => host_bin = args.next().map(PathBuf::from),
            "--image" => image = args.next(),
            "--fingerprint" => fingerprint = args.next(),
            other => return Err(format!("unknown supervisor flag {other}").into()),
        }
    }

    host::run_supervisor(
        &state_dir.ok_or("missing --state-dir")?,
        &host_bin.ok_or("missing --host-bin")?,
        &image.ok_or("missing --image")?,
        &fingerprint.ok_or("missing --fingerprint")?,
    )
}
