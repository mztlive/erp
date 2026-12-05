//! Disposable, transaction-capable MongoDB for ERP integration tests.

use std::error::Error;
use std::fs::{self, DirBuilder, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

const STARTUP_LIMIT: Duration = Duration::from_secs(45);
const SHUTDOWN_LIMIT: Duration = Duration::from_secs(5);
const POLL_INTERVAL: Duration = Duration::from_millis(25);
const MONGO_LOG_TAIL_BYTES: u64 = 16 * 1024;
const INIT_REPLICA_SET: &str = r#"
    const expectedPath = process.env.ERP_IT_NATIVE_DBPATH;
    if (expectedPath && db.adminCommand({getCmdLineOpts: 1}).parsed.storage?.dbPath !== expectedPath) quit(2);
    if (!db.hello().setName) {
        const result = rs.initiate({
            _id: "erp-it",
            members: [{_id: 0, host: "127.0.0.1:27017"}],
            settings: {electionTimeoutMillis: 1000}
        });
        if (!result.ok) quit(1);
    }
    const deadline = Date.now() + 10000;
    while (!db.hello().isWritablePrimary && Date.now() < deadline) sleep(50);
    if (!db.hello().isWritablePrimary) quit(1);
"#;

pub struct Fixture {
    uri: String,
    temp: PathBuf,
    mongo: Option<Mongo>,
}

enum Mongo {
    Container(String),
    Native(Child),
}

impl Fixture {
    pub fn start(image: &str) -> Result<Self> {
        Self::start_with(image, &[])
    }

    pub(crate) fn start_resident(image: &str) -> Result<Self> {
        // Fresh schemas churn through thousands of WiredTiger files per batch.
        // Use a short history window and let the local fixture close idle handles promptly.
        Self::start_with(
            image,
            &[
                "--syncdelay",
                "2",
                "--setParameter",
                "minSnapshotHistoryWindowInSeconds=5",
                "--wiredTigerEngineConfigString",
                "file_manager=(close_idle_time=1,close_scan_interval=1,close_handle_minimum=100)",
            ],
        )
    }

    fn start_with(image: &str, mongo_args: &[&str]) -> Result<Self> {
        let started = Instant::now();
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let name = format!("erp-it-{}-{nonce}", std::process::id());
        let temp = std::env::temp_dir().join(&name);
        DirBuilder::new().mode(0o700).create(&temp)?;
        let mut fixture = Self { uri: String::new(), temp, mongo: None };

        let start = match std::env::var_os("ERP_IT_MONGO_BIN_DIR") {
            Some(directory) => fixture.start_native_mongo(Path::new(&directory), mongo_args),
            None => fixture.start_container_mongo(image, &name, mongo_args),
        };
        match start {
            Ok(port) => {
                fixture.uri = format!(
                    "mongodb://127.0.0.1:{port}/?replicaSet=erp-it&directConnection=true&serverSelectionTimeoutMS=5000"
                );
                eprintln!("mongo_prepare_seconds={:.3}", started.elapsed().as_secs_f64());
                Ok(fixture)
            },
            Err(error) => match fixture.cleanup() {
                Ok(()) => Err(error),
                Err(cleanup) => Err(format!("{error}; fixture cleanup: {cleanup}").into()),
            },
        }
    }

    pub fn mongo_uri(&self) -> &str {
        &self.uri
    }

    pub fn stop(mut self) -> Result<()> {
        self.cleanup()
    }

    pub(crate) fn check_running(&mut self) -> Result<()> {
        if let Some(Mongo::Native(process)) = &mut self.mongo
            && let Some(status) = process.try_wait()?
        {
            let error = format!("MongoDB exited ({status})").into();
            return Err(native_error(error, &self.temp.join("mongod.log")));
        }
        Ok(())
    }

    fn start_container_mongo(&mut self, image: &str, name: &str, mongo_args: &[&str]) -> Result<u16> {
        if !docker_host().to_string_lossy().starts_with("unix:///") {
            return Err("ERP_IT_DOCKER_HOST must identify a local Unix socket".into());
        }
        let output = docker()
            .args([
                "run",
                "--detach",
                "--rm",
                "--name",
                name,
                "--label",
                "org.erp.integration.fixture=true",
                "--publish",
                "127.0.0.1::27017",
                "--ulimit",
                "nofile=16384:16384",
                "--tmpfs",
                "/data/db",
                "--tmpfs",
                "/data/configdb",
                "--",
                image,
                "--bind_ip_all",
                "--replSet",
                "erp-it",
                "--oplogSize",
                "32",
                "--wiredTigerCacheSizeGB",
                "0.25",
            ])
            .args(mongo_args)
            .output()?;
        let container = checked_text(output, "start MongoDB")?.trim().to_owned();
        self.mongo = Some(Mongo::Container(container.clone()));
        let port =
            checked_text(docker().args(["port", &container, "27017/tcp"]).output()?, "obtain MongoDB port")?;
        let mongo: SocketAddr = port.trim().parse()?;
        if !mongo.ip().is_loopback() {
            return Err("MongoDB fixture port is not bound to loopback".into());
        }

        wait_for_mongo(docker().args(["exec", &container, "mongosh"]), 27017)?;
        Ok(mongo.port())
    }

    fn start_native_mongo(&mut self, directory: &Path, mongo_args: &[&str]) -> Result<u16> {
        let directory = directory.canonicalize()?;
        let db_path = self.temp.join("db");
        fs::create_dir(&db_path)?;
        let db_path = db_path.canonicalize()?;
        let log_path = self.temp.join("mongod.log");
        let log = File::create(&log_path)?;
        let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?.local_addr()?.port();
        self.mongo = Some(Mongo::Native(
            Command::new(directory.join("mongod"))
                .args(["--bind_ip", "127.0.0.1", "--port", &port.to_string()])
                .args(["--nounixsocket", "--replSet", "erp-it", "--oplogSize", "32"])
                .args(["--wiredTigerCacheSizeGB", "0.25", "--dbpath"])
                .arg(&db_path)
                .args(mongo_args)
                .stdout(log.try_clone()?)
                .stderr(log)
                .spawn()?,
        ));
        wait_for_mongo(
            Command::new(directory.join("mongosh"))
                .env("MONGOSH_FORCE_DISABLE_TELEMETRY", "1")
                .env("ERP_IT_NATIVE_DBPATH", db_path),
            port,
        )
        .map_err(|error| native_error(error, &log_path))?;
        Ok(port)
    }

    fn cleanup(&mut self) -> Result<()> {
        let started = Instant::now();
        let stopped = match self.mongo.as_mut() {
            Some(Mongo::Container(container)) => {
                let output = docker().args(["rm", "--force", "--volumes", container]).output()?;
                checked_text(output, "remove MongoDB fixture")?;
                Ok(())
            },
            Some(Mongo::Native(process)) => {
                let log_path = self.temp.join("mongod.log");
                let result = stop_mongo(process).map_err(|error| native_error(error, &log_path));
                if result.is_err() && process.try_wait()?.is_none() {
                    return result;
                }
                result
            },
            None => Ok(()),
        };
        let removed = match fs::remove_dir_all(&self.temp) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.into()),
        };
        if self.mongo.take().is_some() {
            eprintln!("mongo_cleanup_seconds={:.3}", started.elapsed().as_secs_f64());
        }
        stopped.and(removed)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = self.cleanup();
    }
}

fn docker() -> Command {
    let mut command = Command::new("docker");
    command.env_remove("DOCKER_CONTEXT").arg("--host").arg(docker_host());
    command
}

fn docker_host() -> std::ffi::OsString {
    std::env::var_os("ERP_IT_DOCKER_HOST").unwrap_or_else(|| "unix:///var/run/docker.sock".into())
}

fn checked_text(output: Output, operation: &str) -> Result<String> {
    if output.status.success() {
        Ok(String::from_utf8(output.stdout)?)
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(format!("{operation} ({}): {}", output.status, stderr.trim()).into())
    }
}

fn wait_for_mongo(shell: &mut Command, port: u16) -> Result<()> {
    let url = format!("mongodb://127.0.0.1:{port}/admin?directConnection=true&serverSelectionTimeoutMS=1500");
    let init = INIT_REPLICA_SET.replace("127.0.0.1:27017", &format!("127.0.0.1:{port}"));
    shell.args(["--norc", "--quiet", &url, "--eval", &init]);
    let deadline = Instant::now() + STARTUP_LIMIT;
    loop {
        let output = shell.output()?;
        if output.status.success() {
            return Ok(());
        }
        if output.status.code() == Some(2) {
            return Err("MongoDB port belongs to a different database fixture".into());
        }
        if Instant::now() >= deadline {
            return checked_text(output, "initialize MongoDB replica set").map(|_| ());
        }
        thread::sleep(POLL_INTERVAL);
    }
}

fn stop_mongo(child: &mut Child) -> Result<()> {
    if let Some(status) = child.try_wait()? {
        return if status.success() { Ok(()) } else { Err(format!("MongoDB exited ({status})").into()) };
    }
    let signal_result = Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if signal_result.is_ok_and(|status| status.success()) {
        let deadline = Instant::now() + SHUTDOWN_LIMIT;
        while Instant::now() < deadline {
            if let Some(status) = child.try_wait()? {
                return if status.success() {
                    Ok(())
                } else {
                    Err(format!("MongoDB failed to drain ({status})").into())
                };
            }
            thread::sleep(POLL_INTERVAL);
        }
    }
    let kill = child.kill();
    if let Err(error) = kill {
        if child.try_wait()?.is_none() {
            return Err(error.into());
        }
    }
    child.wait()?;
    Err("MongoDB did not shut down gracefully".into())
}

fn native_error(error: Box<dyn Error + Send + Sync>, path: &Path) -> Box<dyn Error + Send + Sync> {
    let log = tail_log(path);
    format!("{error}\nNative MongoDB log tail:\n{log}").into()
}

fn tail_log(path: &Path) -> String {
    fn read(path: &Path) -> io::Result<String> {
        let mut file = File::open(path)?;
        let offset = file.metadata()?.len().saturating_sub(MONGO_LOG_TAIL_BYTES);
        file.seek(SeekFrom::Start(offset))?;
        let mut bytes = Vec::new();
        file.take(MONGO_LOG_TAIL_BYTES).read_to_end(&mut bytes)?;
        let start = if offset == 0 {
            0
        } else {
            bytes.iter().position(|byte| *byte == b'\n').map_or(0, |newline| newline + 1)
        };
        Ok(String::from_utf8_lossy(&bytes[start..]).into_owned())
    }
    read(path).unwrap_or_else(|error| error.to_string())
}
