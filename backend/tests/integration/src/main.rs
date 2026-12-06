mod planner;

use std::collections::BTreeMap;
use std::env;
use std::error::Error;
use std::ffi::OsString;
use std::fs::File;
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::Instant;

use erp_it::access_control_catalog;
use erp_it::catalog::{self, Case};
use erp_it::resident;
use serde_json::Value;
use sha2::{Digest, Sha256};

use planner::{CaseInput, Decision, Planner, Verdict};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const USAGE: &str = "erp-it <run|plan|list> [--module MODULE | --case ID] [--all] [--pilot] [--reuse-mongo|--reuse-indexes]\nerp-it mongo <serve|stop>";
const MONGO_IMAGE: &str =
    "docker.io/library/mongo:7@sha256:41e8195b2791692695e1dc9bd21cd51d0a3af05fff8ace9304a5c1acf94f1ae1";

const ROUTER_DRIVER: &str = "erp-it-router";

struct Options {
    command: String,
    module: Option<String>,
    case: Option<String>,
    all: bool,
    pilot: bool,
    reuse_mongo: bool,
    reuse_indexes: bool,
}

impl Options {
    fn parse(mut args: impl Iterator<Item = String>) -> Result<Self> {
        let command = args.next().ok_or(USAGE)?;
        if !matches!(command.as_str(), "run" | "plan" | "list") {
            return Err(USAGE.into());
        }
        let mut options = Self {
            command,
            module: None,
            case: None,
            all: false,
            pilot: false,
            reuse_mongo: false,
            reuse_indexes: false,
        };
        while let Some(flag) = args.next() {
            match flag.as_str() {
                "--module" if options.module.is_none() => options.module = Some(argument(&mut args, &flag)?),
                "--case" if options.case.is_none() => options.case = Some(argument(&mut args, &flag)?),
                "--all" if !options.all => options.all = true,
                "--pilot" if !options.pilot => options.pilot = true,
                "--reuse-mongo" if !options.reuse_mongo && options.command != "list" => {
                    options.reuse_mongo = true
                },
                "--reuse-indexes" if !options.reuse_indexes && options.command != "list" => {
                    options.reuse_indexes = true
                },
                "--explain" if options.command == "plan" => {},
                _ => return Err(format!("unknown or repeated option {flag}\n{USAGE}").into()),
            }
        }
        if options.module.is_some() && options.case.is_some() {
            return Err("choose either --module or --case".into());
        }
        Ok(options)
    }

    fn matches(&self, case: &Case) -> bool {
        self.module.as_ref().is_none_or(|module| module == &case.module)
            && self.case.as_ref().is_none_or(|id| id == &case.id)
    }
}

fn argument(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<String> {
    args.next()
        .filter(|value| !value.is_empty() && !value.starts_with('-'))
        .ok_or_else(|| format!("{flag} requires a value").into())
}

fn repo_root() -> Result<PathBuf> {
    let cwd = env::current_dir()?;
    cwd.ancestors()
        .find(|path| {
            path.join("backend/Cargo.toml").is_file() && path.join("docs/api-integration-cases").is_dir()
        })
        .map(Path::to_path_buf)
        .ok_or_else(|| "run from the ERP checkout containing docs/api-integration-cases".into())
}

fn mongo_image() -> Result<String> {
    let image = env::var("ERP_IT_MONGO_IMAGE").unwrap_or_else(|_| MONGO_IMAGE.to_owned());
    let valid = image.rsplit_once("@sha256:").is_some_and(|(name, digest)| {
        !name.is_empty() && digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit())
    });
    if !valid {
        return Err("ERP_IT_MONGO_IMAGE must specify an immutable sha256 digest".into());
    }
    Ok(image)
}

fn mongo_identity(image: &str) -> Result<String> {
    let mut digest = Sha256::new();
    digest.update(include_bytes!("fixture.rs"));
    digest.update(env::consts::ARCH);
    if let Some(dir) = env::var_os("ERP_IT_MONGO_BIN_DIR").map(PathBuf::from) {
        digest.update(b"\0native\0");
        let mut buffer = [0; 64 * 1024];
        for program in ["mongod", "mongosh"] {
            let mut file = File::open(dir.join(program))?;
            let mut hash = Sha256::new();
            loop {
                let read = file.read(&mut buffer)?;
                if read == 0 {
                    break;
                }
                hash.update(&buffer[..read]);
            }
            digest.update(hash.finalize());
        }
    } else {
        digest.update(b"\0docker\0");
        digest.update(image);
        for key in ["ERP_IT_DOCKER_HOST", "DOCKER_DEFAULT_PLATFORM"] {
            digest.update(b"\0");
            if let Some(value) = env::var_os(key) {
                digest.update(value.as_encoded_bytes());
            }
        }
    }
    Ok(hex(digest.finalize().as_slice()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn mongo_socket(repo: &Path) -> PathBuf {
    env::var_os("ERP_IT_MONGO_SOCKET")
        .map(PathBuf::from)
        .unwrap_or_else(|| repo.join("backend/target/erp-it/mongo/mongo.sock"))
}

struct Resident {
    socket: PathBuf,
    profile: String,
    schema: Option<String>,
}

fn mongo_command(mut args: impl Iterator<Item = String>) -> Result<()> {
    let subcommand = args.next().ok_or(USAGE)?;
    if args.next().is_some() {
        return Err(USAGE.into());
    }
    let socket = mongo_socket(&repo_root()?);
    match subcommand.as_str() {
        "serve" => {
            let image = mongo_image()?;
            let profile = mongo_identity(&image)?;
            resident::serve(&socket, &image, &profile).map_err(|error| error as Box<dyn Error>)
        },
        "stop" => resident::request_stop(&socket).map_err(|error| error as Box<dyn Error>),
        _ => Err(USAGE.into()),
    }
}

fn execution_profile(
    repo: &Path,
    mongo: &str,
    environment: impl Iterator<Item = (OsString, OsString)>,
) -> Result<String> {
    let rustc = env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let output = Command::new(rustc).arg("-vV").current_dir(repo).output()?;
    if !output.status.success() {
        return Err("could not identify the Rust toolchain with rustc -vV".into());
    }
    let mut build_env: Vec<_> = environment
        .filter(|(k, _)| {
            let key = k.to_string_lossy();
            key.starts_with("RUST")
                || key.starts_with("CARGO_PROFILE_")
                || key.starts_with("CARGO_BUILD_")
                || key.starts_with("CARGO_TARGET_")
                || key.starts_with("ERP_PERMISSION_")
                || matches!(key.as_ref(), "CARGO_ENCODED_RUSTFLAGS" | "CC" | "CXX" | "CFLAGS" | "CXXFLAGS")
        })
        .collect();
    build_env.sort();
    let mut cargo_dirs: Vec<_> = repo.ancestors().map(|path| path.join(".cargo")).collect();
    if let Some(home) = env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".cargo")))
    {
        cargo_dirs.push(home);
    }
    let mut config_hashes: Vec<Option<[u8; 32]>> = Vec::new();
    for dir in cargo_dirs {
        for name in ["config.toml", "config"] {
            match std::fs::read(dir.join(name)) {
                Ok(bytes) => config_hashes.push(Some(Sha256::digest(bytes).into())),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => config_hashes.push(None),
                Err(err) => return Err(err.into()),
            }
        }
    }
    Ok(format!("router-v2\n{mongo}\n{}\n{build_env:?}\n{config_hashes:?}", String::from_utf8(output.stdout)?))
}

fn build_router_driver(repo: &Path) -> Result<PathBuf> {
    let output = Command::new("cargo")
        .current_dir(repo)
        .args([
            "build",
            "--locked",
            "--manifest-path",
            "backend/Cargo.toml",
            "-p",
            "erp-server",
            "--example",
            ROUTER_DRIVER,
            "--features",
            "integration-test",
            "--message-format=json",
        ])
        .stderr(Stdio::inherit())
        .output()?;
    let mut executable = None;
    for line in String::from_utf8(output.stdout)?.lines() {
        let Ok(message) = serde_json::from_str::<Value>(line) else { continue };
        match message["reason"].as_str() {
            Some("compiler-artifact") if message["target"]["name"] == ROUTER_DRIVER => {
                executable = message["executable"].as_str().map(PathBuf::from);
            },
            Some("compiler-message") => {
                if let Some(rendered) = message["message"]["rendered"].as_str() {
                    eprint!("{rendered}");
                }
            },
            _ => {},
        }
    }
    if !output.status.success() {
        return Err(format!("building the production router test driver failed ({})", output.status).into());
    }
    executable.ok_or_else(|| "Cargo did not report an erp-it-router executable".into())
}

fn indexed_schema_key(global_key: &str, executable: &Path) -> Result<String> {
    let artifact = executable.metadata()?;
    // The binary identity also rotates slots if Cargo replaces the executable between plans.
    let input = format!(
        "erp-it-indexed-v1\n{global_key}\n{}:{}:{}:{}:{}",
        artifact.dev(),
        artifact.ino(),
        artifact.len(),
        artifact.mtime(),
        artifact.mtime_nsec()
    );
    Ok(hex(Sha256::digest(input).as_slice()))
}

struct CaseResult {
    error: Option<String>,
    seconds: f64,
}

fn execute_router(
    executable: &Path,
    catalog_dir: &Path,
    image: &str,
    resident: Option<&Resident>,
    selected: &[&Decision],
) -> Result<Vec<CaseResult>> {
    let mut command = Command::new(executable);
    command.arg(catalog_dir).arg(image);
    if let Some(resident) = resident {
        command.arg("--mongo-socket").arg(&resident.socket).arg("--mongo-profile").arg(&resident.profile);
        if let Some(schema) = &resident.schema {
            command.arg("--mongo-schema").arg(schema);
        }
    }
    let output =
        command.args(selected.iter().map(|decision| &decision.id)).stderr(Stdio::inherit()).output()?;
    if !output.status.success() {
        return Err(format!("router test driver failed ({})", output.status).into());
    }
    let mut results = BTreeMap::new();
    for line in std::str::from_utf8(&output.stdout)?.lines() {
        let record: Value = serde_json::from_str(line)?;
        let id = record["id"].as_str().ok_or("router result missing case ID")?;
        let seconds = record["duration_seconds"]
            .as_f64()
            .filter(|seconds| *seconds >= 0.0)
            .ok_or("router result missing duration")?;
        let error = match record.get("error") {
            Some(Value::Null) => None,
            Some(Value::String(error)) => Some(error.clone()),
            _ => return Err(format!("invalid router result for {id}").into()),
        };
        if results.insert(id.to_owned(), CaseResult { error, seconds }).is_some() {
            return Err(format!("duplicate router result for {id}").into());
        }
    }
    if results.len() != selected.len() {
        return Err("router result count differs from the plan".into());
    }
    selected
        .iter()
        .map(|case| {
            results
                .remove(case.id.as_str())
                .ok_or_else(|| format!("router result missing {}", case.id).into())
        })
        .collect()
}

fn run(options: Options, started: Instant) -> Result<()> {
    let repo = repo_root()?;
    let catalog_dir = repo.join("docs/api-integration-cases");
    let cases = catalog::load(&catalog_dir)?;
    access_control_catalog::validate(&cases)?;
    let scope: Vec<_> = cases.iter().filter(|case| options.matches(case)).collect();
    if scope.is_empty() {
        return Err("no catalog cases match this scope".into());
    }
    let registered: Vec<_> =
        scope.iter().copied().filter(|case| access_control_catalog::supports(case)).collect();
    let missing = scope.len() - registered.len();
    println!("catalog={} registered={} unimplemented={missing}", scope.len(), registered.len());
    if options.command == "list" {
        for case in scope {
            let status = if access_control_catalog::supports(case) { "registered" } else { "unimplemented" };
            println!("{} {} {status} {}", case.module, case.id, case.title);
        }
        return Ok(());
    }
    if registered.is_empty() || (missing > 0 && !options.pilot) {
        return Err(
            "scope contains cases without Rust implementations; use --pilot for the registered subset".into(),
        );
    }

    let mut resident = if options.reuse_mongo || options.reuse_indexes {
        let socket = mongo_socket(&repo);
        let profile = resident::profile(&socket).map_err(|error| {
            format!(
                "cannot read resident Mongo profile for {}: {error}. Start it with erp-it mongo serve",
                socket.display()
            )
        })?;
        Some(Resident { socket, profile, schema: None })
    } else {
        None
    };
    let (image, mongo) = match &resident {
        Some(resident) => {
            let mode = if options.reuse_indexes { "resident-indexed" } else { "resident" };
            (MONGO_IMAGE.to_owned(), format!("{mode}:{}", resident.profile))
        },
        None => {
            let image = mongo_image()?;
            let identity = mongo_identity(&image)?;
            (image, format!("disposable:{identity}"))
        },
    };
    let profile = execution_profile(&repo, &mongo, env::vars_os())?;
    let mut state = env::var_os("ERP_IT_STATE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| repo.join("backend/target/erp-it/ledger"));
    if options.reuse_indexes {
        state.push("resident-indexed");
    } else if options.reuse_mongo {
        state.push("resident");
    }
    let global_paths = [
        "backend/Cargo.toml",
        "backend/Cargo.lock",
        "backend/application",
        "backend/bin",
        "backend/config",
        "backend/crates",
        "backend/tests/integration",
        "backend/.cargo/config.toml",
        "backend/.cargo/config",
        "backend/rust-toolchain.toml",
        "rust-toolchain.toml",
        ".cargo/config.toml",
        ".cargo/config",
    ]
    .map(PathBuf::from);
    let mut planner = Planner::open(&repo, &state, &global_paths, &profile)?;
    if options.command == "run" {
        planner.retain_catalog(cases.iter().map(|case| case.id.as_str()))?;
    }
    let inputs: Vec<_> = registered
        .iter()
        .map(|case| CaseInput {
            id: case.id.clone(),
            catalog_row: case.fingerprint_bytes(),
            paths: Vec::new(),
        })
        .collect();
    let (global_key, decisions) = planner.plan_with_global(&inputs, options.all)?;
    let selected: Vec<_> = decisions.iter().filter(|decision| decision.selected()).collect();
    let reused = decisions.len() - selected.len();
    if options.command == "plan" {
        for decision in &decisions {
            println!("{} {} {}", decision.id, decision.reason.as_str(), decision.fingerprint);
        }
        println!("selected={} executed=0 reused={reused}", selected.len());
        return Ok(());
    }
    if selected.is_empty() {
        println!("selected=0 executed=0 reused={reused} passed=0 failed=0 blocked=0");
        return Ok(());
    }

    planner.begin(&decisions)?;
    let planning = started.elapsed().as_secs_f64();
    let stage = Instant::now();
    let router_driver = match build_router_driver(&repo) {
        Ok(driver) => driver,
        Err(err) => {
            println!(
                "selected={} executed=0 reused={reused} passed=0 failed=0 blocked={}",
                selected.len(),
                selected.len()
            );
            return Err(err);
        },
    };
    println!("plan_seconds={planning:.3} build_seconds={:.3}", stage.elapsed().as_secs_f64());

    if options.reuse_indexes
        && let Some(resident) = &mut resident
    {
        resident.schema = Some(indexed_schema_key(&global_key, &router_driver)?);
    }
    let results = match execute_router(&router_driver, &catalog_dir, &image, resident.as_ref(), &selected) {
        Ok(results) => results,
        Err(error) => {
            println!(
                "selected={} executed=unconfirmed reused={reused} pending={}",
                selected.len(),
                selected.len()
            );
            return Err(error);
        },
    };
    let mut failed = 0;
    let verdicts: Vec<_> = selected
        .iter()
        .copied()
        .zip(&results)
        .map(|(case, result)| {
            if let Some(error) = &result.error {
                println!("FAIL {} {:.3}s {error}", case.id, result.seconds);
                failed += 1;
                (case, Verdict::Failed)
            } else {
                println!("PASS {} {:.3}s", case.id, result.seconds);
                (case, Verdict::Passed)
            }
        })
        .collect();
    // Recheck the input snapshot after execution. The earlier pending entries prevent reusing stale results.
    let current_catalog = catalog::load(&catalog_dir)?;
    let prior_scope: Vec<_> =
        cases.iter().filter(|case| options.matches(case)).map(Case::fingerprint_bytes).collect();
    let current_scope: Vec<_> =
        current_catalog.iter().filter(|case| options.matches(case)).map(Case::fingerprint_bytes).collect();
    let latest = planner.plan(&inputs, true)?;
    if prior_scope != current_scope
        || decisions.iter().zip(&latest).any(|(before, after)| before.fingerprint != after.fingerprint)
    {
        return Err("inputs changed during the run; selected results remain pending".into());
    }
    planner.record_many(&verdicts)?;
    println!(
        "selected={} executed={} completed={} reused={reused} passed={} failed={failed} pending=0",
        selected.len(),
        results.len(),
        verdicts.len(),
        verdicts.len() - failed
    );
    if failed > 0 {
        return Err(format!("{failed} integration case(s) failed").into());
    }
    Ok(())
}

fn main() -> ExitCode {
    let started = Instant::now();
    if matches!(env::args().nth(1).as_deref(), Some("--help" | "-h")) {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let mut args = env::args().skip(1).peekable();
    let result = if args.peek().is_some_and(|command| command == "mongo") {
        args.next();
        mongo_command(args)
    } else {
        Options::parse(args).and_then(|options| run(options, started))
    };
    println!("elapsed_seconds={:.3}", started.elapsed().as_secs_f64());
    if let Err(err) = result {
        eprintln!("erp-it: {err}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn changing_encoded_rustflags_reruns_a_passing_case() -> Result<()> {
        struct Scratch(PathBuf);
        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        let directory = env::temp_dir().join(format!("erp-it-rustflags-test-{}", std::process::id()));
        fs::create_dir(&directory)?;
        let repo = Scratch(directory);
        assert!(Command::new("git").args(["init", "-q"]).current_dir(&repo.0).status()?.success());
        let ledger = repo.0.join("ledger");
        let open = |flags: &str| -> Result<Planner> {
            let environment = [(OsString::from("CARGO_ENCODED_RUSTFLAGS"), OsString::from(flags))];
            let profile = execution_profile(&repo.0, "test-mongo", environment.into_iter())?;
            Planner::open(&repo.0, &ledger, &[], &profile)
        };
        let cases = [CaseInput { id: "TC_001".into(), catalog_row: b"row".to_vec(), paths: vec![] }];
        let original = "--cfg\x1foriginal";
        let mut planner = open(original)?;
        let first = planner.plan(&cases, false)?;
        planner.begin(&first)?;
        planner.record_many(&[(&first[0], Verdict::Passed)])?;
        drop(planner);

        assert_eq!(open(original)?.plan(&cases, false)?[0].reason, planner::Reason::Reused);
        assert_eq!(open("--cfg\x1fchanged")?.plan(&cases, false)?[0].reason, planner::Reason::Changed);
        Ok(())
    }
}
