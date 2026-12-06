//! Execute Rust cases against the production Axum router in this process.
//! Each batch owns its databases. The router needs no HTTP listener or API child process.

#[path = "../src/access_control.rs"]
mod access_control;

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::error::Error;
use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

use axum::Router;
use erp_it::access_control_catalog::supports;
use erp_it::catalog::{self, Case};
use erp_it::fixture::Fixture;
use erp_it::resident::Lease;
use mongodb::Client;
use mongodb::bson::{Document, doc};
use mongodb::options::WriteConcern;
use persistence_core::{DatabaseReset, ResetRetention, Transactional};
use serde_json::json;
use tokio::task::JoinSet;

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;
type IndexedCase = (usize, Case);

const USAGE: &str = "erp-it-router <catalog_dir> <image> [--mongo-socket <path> --mongo-profile <id> [--mongo-schema <digest>]] <case_id>...";
const READ_DB: &str = "erp_it";
const WRITE_DB: &str = "erp_it_write";

struct CaseOutcome {
    id: String,
    duration_seconds: f64,
    error: Option<String>,
}

enum MongoFixture {
    Disposable(Fixture),
    Resident(Lease),
    Indexed(IndexedLeases),
}

struct ResidentOptions {
    socket: PathBuf,
    profile: String,
    schema: Option<String>,
}

impl MongoFixture {
    fn open(image: &str, resident: Option<ResidentOptions>, read: bool, write: bool) -> Result<Self> {
        let Some(options) = resident else {
            return Ok(Self::Disposable(Fixture::start(image)?));
        };
        let started = Instant::now();
        let fixture = match options.schema.as_deref() {
            Some(schema) => Self::Indexed(IndexedLeases::acquire(&options, schema, read, write)?),
            None => Self::Resident(check_profile(Lease::acquire(&options.socket)?, &options.profile)?),
        };
        eprintln!("mongo_lease_seconds={:.3}", started.elapsed().as_secs_f64());
        Ok(fixture)
    }

    fn mongo_uri(&self) -> &str {
        match self {
            Self::Disposable(fixture) => fixture.mongo_uri(),
            Self::Resident(lease) => lease.mongo_uri(),
            Self::Indexed(leases) => &leases.uri,
        }
    }

    fn databases(&self, read: bool, write: bool) -> Result<Databases> {
        let (read_name, write_name) = match self {
            Self::Disposable(_) => (READ_DB.to_owned(), WRITE_DB.to_owned()),
            Self::Resident(lease) => {
                let namespace = lease.namespace();
                if namespace.is_empty()
                    || namespace.len() > 50
                    || !namespace.bytes().all(|byte| byte.is_ascii_alphanumeric())
                {
                    return Err("invalid resident MongoDB lease namespace".into());
                }
                (format!("erp_it_{namespace}_read"), format!("erp_it_{namespace}_write"))
            },
            Self::Indexed(leases) => {
                return Ok(Databases {
                    read: leases.read.as_ref().map(|lease| indexed_name(lease.namespace())).transpose()?,
                    write: leases.write.as_ref().map(|lease| indexed_name(lease.namespace())).transpose()?,
                });
            },
        };
        Ok(Databases { read: read.then_some(read_name), write: write.then_some(write_name) })
    }

    async fn prepare(&self, databases: &Databases) -> Result<()> {
        match self {
            Self::Indexed(leases) => leases.prune_retired(databases).await,
            _ => Ok(()),
        }
    }

    fn preindexed(&self) -> (bool, bool) {
        match self {
            Self::Indexed(leases) => (
                leases.read.as_ref().is_some_and(Lease::preindexed),
                leases.write.as_ref().is_some_and(Lease::preindexed),
            ),
            _ => (false, false),
        }
    }

    async fn cleanup(self, databases: &Databases, cases_completed: bool, retired_pruned: bool) -> Result<()> {
        match self {
            Self::Disposable(fixture) => fixture.stop(),
            Self::Resident(lease) => {
                let started = Instant::now();
                let dropped = databases.drop_from(lease.mongo_uri()).await;
                eprintln!("database_cleanup_seconds={:.3}", started.elapsed().as_secs_f64());
                dropped?;
                lease.release()
            },
            Self::Indexed(leases) => leases.cleanup(cases_completed, retired_pruned).await,
        }
    }
}

fn check_profile(lease: Lease, expected: &str) -> Result<Lease> {
    if lease.profile() != expected {
        return Err("resident MongoDB profile differs from the selected execution profile".into());
    }
    Ok(lease)
}

fn indexed_name(namespace: &str) -> Result<String> {
    if namespace.len() != 24
        || !namespace.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err("invalid indexed MongoDB namespace".into());
    }
    Ok(format!("erp_it_{namespace}"))
}

struct IndexedLeases {
    read: Option<Lease>,
    write: Option<Lease>,
    uri: String,
}

impl IndexedLeases {
    fn acquire(options: &ResidentOptions, schema: &str, read: bool, write: bool) -> Result<Self> {
        let acquire = || check_profile(Lease::acquire_indexed(&options.socket, schema)?, &options.profile);
        let read = read.then(acquire).transpose()?;
        let write = write.then(acquire).transpose()?;
        if let (Some(read), Some(write)) = (&read, &write)
            && (read.mongo_uri() != write.mongo_uri() || read.namespace() == write.namespace())
        {
            return Err("indexed MongoDB leases must use separate databases on the same replica set".into());
        }
        let uri = read
            .as_ref()
            .or(write.as_ref())
            .ok_or("no indexed database group selected")?
            .mongo_uri()
            .to_owned();
        Ok(Self { read, write, uri })
    }

    async fn prune_retired(&self, databases: &Databases) -> Result<()> {
        let started = Instant::now();
        let leases = self.read.iter().chain(&self.write);
        let retired = leases
            .clone()
            .flat_map(Lease::retired)
            .map(|namespace| indexed_name(namespace))
            .collect::<Result<BTreeSet<_>>>()?;
        if retired
            .iter()
            .any(|name| databases.read.as_ref() == Some(name) || databases.write.as_ref() == Some(name))
        {
            return Err("indexed MongoDB attempted to retire an active database".into());
        }
        if !retired.is_empty() {
            let client = Client::with_uri_str(&self.uri).await?;
            let drop = drop_databases(&client, retired.iter().map(String::as_str).collect()).await;
            client.shutdown().await;
            drop?;
        }
        eprintln!(
            "database_prune_seconds={:.3} indexed_fixture_hits={} indexed_fixture_misses={}",
            started.elapsed().as_secs_f64(),
            leases.clone().filter(|lease| lease.preindexed()).count(),
            leases.filter(|lease| !lease.preindexed()).count(),
        );
        Ok(())
    }

    async fn cleanup(self, cases_completed: bool, retired_pruned: bool) -> Result<()> {
        if !retired_pruned {
            // The fixture owner quarantines these slots and retries unverified retirements.
            return Ok(());
        }
        let started = Instant::now();
        let client = Client::with_uri_str(&self.uri).await?;
        let (read, write) = tokio::join!(
            clean_slot(&client, self.read, cases_completed),
            clean_slot(&client, self.write, cases_completed),
        );
        client.shutdown().await;
        eprintln!("database_cleanup_seconds={:.3}", started.elapsed().as_secs_f64());
        match (read, write) {
            (Ok(()), result) | (result, Ok(())) => result,
            (Err(read), Err(write)) => Err(format!("{read}\n{write}").into()),
        }
    }
}

async fn clean_slot(client: &Client, lease: Option<Lease>, cases_completed: bool) -> Result<()> {
    let Some(lease) = lease else {
        return Ok(());
    };
    let name = indexed_name(lease.namespace())?;
    if !cases_completed {
        return discard_slot(client, lease, &name).await;
    }
    match reset_database(client, &name).await {
        Ok(()) => lease.release(),
        Err(reset) => match discard_slot(client, lease, &name).await {
            Ok(()) => Err(format!("reset {name} failed with {reset}").into()),
            Err(discard) => {
                Err(format!("reset {name} failed with {reset}\nDiscard failed with {discard}").into())
            },
        },
    }
}

async fn discard_slot(client: &Client, lease: Lease, name: &str) -> Result<()> {
    drop_databases(client, vec![name]).await?;
    lease.discard()
}

async fn reset_database(client: &Client, name: &str) -> Result<()> {
    let db = client.database(name);
    let reset = DatabaseReset::prepare(db.clone()).await?;
    client
        .with_transaction(|executor| {
            Box::pin(async move { reset.execute(ResetRetention::default(), executor).await })
        })
        .await?;
    for collection in db.list_collection_names().await? {
        if db.collection::<Document>(&collection).find_one(doc! {}).await?.is_some() {
            return Err(format!("fixture documents still exist in {name}.{collection}").into());
        }
    }
    Ok(())
}

struct Databases {
    read: Option<String>,
    write: Option<String>,
}

impl Databases {
    async fn drop_from(&self, uri: &str) -> Result<()> {
        let client = Client::with_uri_str(uri).await?;
        let names: Vec<_> = self.read.iter().chain(&self.write).map(String::as_str).collect();
        let result = drop_databases(&client, names).await;
        client.shutdown().await;
        result
    }
}

async fn drop_databases(client: &Client, names: Vec<&str>) -> Result<()> {
    let mut errors = Vec::new();
    for name in &names {
        if let Err(error) = client.database(name).drop().write_concern(WriteConcern::majority()).await {
            errors.push(format!("drop {name}: {error}"));
        }
    }
    if errors.is_empty() {
        match client.list_database_names().filter(doc! { "name": { "$in": names } }).await {
            Ok(remaining) if remaining.is_empty() => {},
            Ok(remaining) => errors.push(format!("fixture databases still exist: {}", remaining.join(", "))),
            Err(error) => errors.push(format!("verify MongoDB cleanup: {error}")),
        }
    }
    if errors.is_empty() { Ok(()) } else { Err(errors.join("\n").into()) }
}

#[tokio::main]
async fn main() -> ExitCode {
    if let Err(error) = run().await {
        eprintln!("erp-it-router: {error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

async fn run() -> Result<()> {
    let mut args = env::args_os().skip(1).peekable();
    let directory = args.next().map(PathBuf::from).ok_or(USAGE)?;
    let image = args.next().and_then(|image| image.into_string().ok()).ok_or(USAGE)?;
    let resident = if args.next_if(|arg| arg == "--mongo-socket").is_some() {
        let socket = args.next().map(PathBuf::from).ok_or(USAGE)?;
        args.next_if(|arg| arg == "--mongo-profile").ok_or(USAGE)?;
        let profile = args
            .next()
            .and_then(|profile| profile.into_string().ok())
            .filter(|profile| !profile.is_empty())
            .ok_or(USAGE)?;
        let schema = if args.next_if(|arg| arg == "--mongo-schema").is_some() {
            Some(args.next().and_then(|schema| schema.into_string().ok()).ok_or(USAGE)?)
        } else {
            None
        };
        Some(ResidentOptions { socket, profile, schema })
    } else {
        None
    };
    let cases = select_cases(&directory, args)?;
    // TC_002 has its own database. TC_001 uses the other database after all read cases finish.
    let (write_cases, read_cases): (Vec<_>, Vec<_>) =
        cases.into_iter().partition(|(_, case)| case.id == "TC_002");
    let password = admin_password()?;
    let preparation = Instant::now();
    let fixture = MongoFixture::open(&image, resident, !read_cases.is_empty(), !write_cases.is_empty())?;
    let databases = fixture.databases(!read_cases.is_empty(), !write_cases.is_empty())?;
    let prepared = fixture.prepare(&databases).await;
    let retired_pruned = prepared.is_ok();
    let result = match prepared {
        Ok(()) => run_cases(&fixture, &databases, read_cases, write_cases, password, preparation).await,
        Err(error) => Err(error),
    };
    let cleanup_started = Instant::now();
    let cleanup = fixture.cleanup(&databases, result.is_ok(), retired_pruned).await;
    eprintln!("cleanup_seconds={:.3}", cleanup_started.elapsed().as_secs_f64());

    let mut outcomes = match (result, cleanup) {
        (Ok(outcomes), Ok(())) => outcomes,
        (Err(error), Ok(())) | (Ok(_), Err(error)) => return Err(error),
        (Err(error), Err(cleanup)) => {
            return Err(format!("{error}\nMongoDB cleanup failed with {cleanup}").into());
        },
    };
    outcomes.sort_unstable_by_key(|(index, _)| *index);
    let mut output = io::stdout().lock();
    for (_, outcome) in outcomes {
        serde_json::to_writer(
            &mut output,
            &json!({
                "id": outcome.id,
                "duration_seconds": outcome.duration_seconds,
                "error": outcome.error,
            }),
        )?;
        output.write_all(b"\n")?;
    }
    output.flush()?;
    Ok(())
}

fn select_cases(directory: &Path, ids: impl Iterator<Item = OsString>) -> Result<Vec<IndexedCase>> {
    let mut available: BTreeMap<_, _> =
        catalog::load(directory)?.into_iter().map(|case| (case.id.clone(), case)).collect();
    let mut cases = Vec::new();
    for (index, id) in ids.enumerate() {
        let id = id.into_string().map_err(|_| "case ID must be UTF-8")?;
        let case = available.remove(&id).ok_or_else(|| format!("unknown or repeated case ID {id}"))?;
        if !supports(&case) {
            return Err(format!("case {id} has no Rust adapter").into());
        }
        cases.push((index, case));
    }
    if cases.is_empty() {
        return Err(USAGE.into());
    }
    Ok(cases)
}

fn admin_password() -> io::Result<Arc<str>> {
    let mut bytes = [0; 12];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect::<String>().into())
}

async fn run_cases(
    fixture: &MongoFixture,
    databases: &Databases,
    read_cases: Vec<IndexedCase>,
    write_cases: Vec<IndexedCase>,
    password: Arc<str>,
    preparation: Instant,
) -> Result<Vec<(usize, CaseOutcome)>> {
    let database_started = Instant::now();
    let (read_preindexed, write_preindexed) = fixture.preindexed();
    let mongo_uri = fixture.mongo_uri();
    let (read_router, write_router) = tokio::join!(
        assemble(mongo_uri, databases.read.as_deref(), &password, read_preindexed),
        assemble(mongo_uri, databases.write.as_deref(), &password, write_preindexed),
    );
    eprintln!("database_prepare_seconds={:.3}", database_started.elapsed().as_secs_f64());
    eprintln!("prepare_seconds={:.3}", preparation.elapsed().as_secs_f64());
    let execution_started = Instant::now();
    let read_router = read_router?;
    let read_password = Arc::clone(&password);
    let (managed_scope, read_only): (Vec<_>, Vec<_>) =
        read_cases.into_iter().partition(|(_, case)| case.id == "TC_001");
    let (read, write) = tokio::join!(
        async move {
            let mut outcomes = execute(read_only, read_router.clone(), Arc::clone(&read_password)).await?;
            outcomes.extend(execute(managed_scope, read_router, read_password).await?);
            Result::Ok(outcomes)
        },
        execute(write_cases, write_router?, password),
    );
    eprintln!("execute_seconds={:.3}", execution_started.elapsed().as_secs_f64());
    let mut outcomes = read?;
    outcomes.extend(write?);
    Ok(outcomes)
}

async fn assemble(
    uri: &str,
    db_name: Option<&str>,
    password: &str,
    preindexed: bool,
) -> Result<Option<Router>> {
    match db_name {
        Some(db_name) if preindexed => {
            Ok(Some(erp_server::integration_router_preindexed(uri, db_name, password).await?))
        },
        Some(db_name) => Ok(Some(erp_server::integration_router(uri, db_name, password).await?)),
        None => Ok(None),
    }
}

async fn execute(
    cases: Vec<IndexedCase>,
    router: Option<Router>,
    password: Arc<str>,
) -> Result<Vec<(usize, CaseOutcome)>> {
    if cases.is_empty() {
        return Ok(Vec::new());
    }
    let router = router.ok_or("missing application router")?;
    let concurrency = std::thread::available_parallelism().map_or(1, usize::from).min(8);
    let run = |(index, case): IndexedCase| {
        let router = router.clone();
        let password = Arc::clone(&password);
        async move {
            let started = Instant::now();
            let error = access_control::run_with_fixture(&case, &router, &password)
                .await
                .err()
                .map(|error| error.to_string());
            (index, CaseOutcome { id: case.id, duration_seconds: started.elapsed().as_secs_f64(), error })
        }
    };

    let mut pending = cases.into_iter();
    let mut active = JoinSet::new();
    for case in pending.by_ref().take(concurrency) {
        active.spawn(run(case));
    }
    let mut outcomes = Vec::new();
    let mut task_error = None;
    while let Some(result) = active.join_next().await {
        match result {
            Ok(outcome) => outcomes.push(outcome),
            Err(error) => {
                task_error.get_or_insert(error);
            },
        }
        if let Some(case) = pending.next() {
            active.spawn(run(case));
        }
    }
    match task_error {
        Some(error) => Err(format!("case task ended unexpectedly: {error}").into()),
        None => Ok(outcomes),
    }
}
