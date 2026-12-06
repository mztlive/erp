//! 一次性或常驻共用的本地 MongoDB 7 单节点副本集夹具。
//!
//! 通过管道 EOF 守护子进程保证宿主收到 `SIGINT`、`SIGTERM` 甚至 `SIGKILL` 时自动回收容器或 `mongod` 进程。

use std::env;
use std::error::Error;
use std::ffi::OsString;
use std::fs::{self, DirBuilder, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

pub type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

pub const DEFAULT_MONGO_IMAGE: &str =
    "docker.io/library/mongo:7@sha256:41e8195b2791692695e1dc9bd21cd51d0a3af05fff8ace9304a5c1acf94f1ae1";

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

const WIREDTIGER_TEST_ARGS: &[&str] = &[
    "--syncdelay",
    "2",
    "--setParameter",
    "minSnapshotHistoryWindowInSeconds=5",
    "--wiredTigerEngineConfigString",
    "file_manager=(close_idle_time=1,close_scan_interval=1,close_handle_minimum=100)",
];

pub fn resolve_mongo_image() -> Result<String> {
    let image = env::var("ERP_IT_MONGO_IMAGE").unwrap_or_else(|_| DEFAULT_MONGO_IMAGE.to_owned());
    let valid = image.rsplit_once("@sha256:").is_some_and(|(name, digest)| {
        !name.is_empty() && digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit())
    });
    if !valid {
        return Err("ERP_IT_MONGO_IMAGE must specify an immutable @sha256:<64-hex> digest".into());
    }
    Ok(image)
}

pub fn mongo_identity(image: &str) -> Result<String> {
    let mut digest = Sha256::new();
    digest.update(include_bytes!("fixture.rs"));
    digest.update(env::consts::ARCH.as_bytes());
    if let Some(dir) = env::var_os("ERP_IT_MONGO_BIN_DIR").map(PathBuf::from) {
        digest.update(b"\0native\0");
        let mut buffer = [0_u8; 64 * 1024];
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
        digest.update(image.as_bytes());
        for key in ["ERP_IT_DOCKER_HOST", "DOCKER_DEFAULT_PLATFORM"] {
            digest.update(b"\0");
            if let Some(value) = env::var_os(key) {
                digest.update(value.as_encoded_bytes());
            }
        }
    }
    Ok(encode_hex(digest.finalize().as_slice()))
}

pub fn encode_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub struct Fixture {
    uri: String,
    temp: PathBuf,
    mongo: Option<Mongo>,
    _watchdog_pipe: Option<ChildStdin>,
}

enum Mongo {
    Container(String),
    Native(Child),
}

impl Fixture {
    pub fn start(image: &str) -> Result<Self> {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let name = format!("erp-it-{}-{nonce}", std::process::id());
        let temp = env::temp_dir().join(&name);
        DirBuilder::new().mode(0o700).create(&temp)?;
        let mut fixture = Self { uri: String::new(), temp, mongo: None, _watchdog_pipe: None };

        let start = match env::var_os("ERP_IT_MONGO_BIN_DIR") {
            Some(directory) => fixture.start_native_mongo(Path::new(&directory)),
            None => fixture.start_container_mongo(image, &name),
        };
        match start {
            Ok(port) => {
                fixture.uri = format!(
                    "mongodb://127.0.0.1:{port}/?replicaSet=erp-it&directConnection=true&serverSelectionTimeoutMS=5000"
                );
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

    fn start_container_mongo(&mut self, image: &str, name: &str) -> Result<u16> {
        let host = docker_host();
        if !host.to_string_lossy().starts_with("unix:///") {
            return Err("ERP_IT_DOCKER_HOST must identify a local Unix socket".into());
        }
        let output = docker(&host)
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
            .args(WIREDTIGER_TEST_ARGS)
            .output()?;
        let container = checked_text(output, "start MongoDB")?.trim().to_owned();
        self.mongo = Some(Mongo::Container(container.clone()));
        self._watchdog_pipe = Some(spawn_pipe_watchdog(
            "cat >/dev/null; DOCKER_CONTEXT= docker --host \"$1\" rm --force --volumes \"$2\" >/dev/null 2>&1",
            &[host.as_os_str(), container.as_ref()],
        )?);

        let port = checked_text(
            docker(&host).args(["port", &container, "27017/tcp"]).output()?,
            "obtain MongoDB port",
        )?;
        let mongo: SocketAddr = port.trim().parse()?;
        if !mongo.ip().is_loopback() {
            return Err("MongoDB fixture port is not bound to loopback".into());
        }

        wait_for_mongo(docker(&host).args(["exec", &container, "mongosh"]), 27017)?;
        Ok(mongo.port())
    }

    fn start_native_mongo(&mut self, directory: &Path) -> Result<u16> {
        let directory = directory.canonicalize()?;
        let db_path = self.temp.join("db");
        fs::create_dir(&db_path)?;
        let db_path = db_path.canonicalize()?;
        let log_path = self.temp.join("mongod.log");
        let log = File::create(&log_path)?;
        let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?.local_addr()?.port();
        let child = Command::new(directory.join("mongod"))
            .args(["--bind_ip", "127.0.0.1", "--port", &port.to_string()])
            .args(["--nounixsocket", "--replSet", "erp-it", "--oplogSize", "32"])
            .args(["--wiredTigerCacheSizeGB", "0.25", "--dbpath"])
            .arg(&db_path)
            .args(WIREDTIGER_TEST_ARGS)
            .stdout(log.try_clone()?)
            .stderr(log)
            .spawn()?;
        let pid_str = child.id().to_string();
        self.mongo = Some(Mongo::Native(child));
        self._watchdog_pipe = Some(spawn_pipe_watchdog(
            "cat >/dev/null; kill -TERM \"$1\" 2>/dev/null; sleep 1; kill -KILL \"$1\" 2>/dev/null; rm -rf \"$2\"",
            &[pid_str.as_ref(), self.temp.as_os_str()],
        )?);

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
        let host = docker_host();
        let stopped = match self.mongo.take() {
            Some(Mongo::Container(container)) => {
                let output = docker(&host).args(["rm", "--force", "--volumes", &container]).output()?;
                if output.status.success()
                    || String::from_utf8_lossy(&output.stderr).contains("No such container")
                {
                    Ok(())
                } else {
                    checked_text(output, "remove MongoDB fixture").map(|_| ())
                }
            },
            Some(Mongo::Native(mut process)) => {
                let log_path = self.temp.join("mongod.log");
                stop_mongo(&mut process).map_err(|error| native_error(error, &log_path))
            },
            None => Ok(()),
        };
        self._watchdog_pipe.take();
        let removed = match fs::remove_dir_all(&self.temp) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.into()),
        };
        stopped.and(removed)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = self.cleanup();
    }
}

fn spawn_pipe_watchdog(script: &str, args: &[&std::ffi::OsStr]) -> io::Result<ChildStdin> {
    let mut child = Command::new("sh")
        .arg("-c")
        .arg(script)
        .arg("erp-it-watchdog")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    child.stdin.take().ok_or_else(|| io::Error::other("missing watchdog stdin pipe"))
}

fn docker(host: &OsString) -> Command {
    let mut command = Command::new("docker");
    command.env_remove("DOCKER_CONTEXT").arg("--host").arg(host);
    command
}

fn docker_host() -> OsString {
    env::var_os("ERP_IT_DOCKER_HOST").unwrap_or_else(|| "unix:///var/run/docker.sock".into())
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
    if let Err(error) = child.kill()
        && child.try_wait()?.is_none()
    {
        return Err(error.into());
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
