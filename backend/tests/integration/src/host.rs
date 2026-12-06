//! 测试宿主构建、指纹核验、一次性托管与常驻守护管理。

use std::env;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::client::HostClient;
use crate::fixture::{self, Fixture, Result, encode_hex};

const HOST_EXAMPLE: &str = "erp-test-host";
const READY_PREFIX: &str = "ERP_IT_HOST_READY ";
const HOST_STARTUP_TIMEOUT: Duration = Duration::from_secs(60);
const DEFAULT_IDLE_TIMEOUT_SECS: u64 = 900;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SavedHost {
    pub base_url: String,
    pub control_token: String,
    pub fingerprint: String,
    pub supervisor_pid: u32,
}

#[derive(Deserialize)]
struct ReadyPayload {
    base_url: String,
    control_token: String,
}

pub fn repo_root() -> Result<PathBuf> {
    if let Some(root) = env::var_os("ERP_IT_REPO_ROOT").map(PathBuf::from) {
        return Ok(root.canonicalize()?);
    }
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    if let Some(found) = find_repo_ancestor(manifest_dir) {
        return Ok(found);
    }
    let cwd = env::current_dir()?;
    find_repo_ancestor(&cwd).ok_or_else(|| {
        "run from the ERP repository containing backend/Cargo.toml and docs/api-integration-cases".into()
    })
}

fn find_repo_ancestor(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .find(|path| {
            path.join("backend/Cargo.toml").is_file() && path.join("docs/api-integration-cases").is_dir()
        })
        .and_then(|path| path.canonicalize().ok())
}

pub fn state_dir(repo: &Path) -> Result<PathBuf> {
    let dir = env::var_os("ERP_IT_STATE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| repo.join("backend/target/erp-it"));
    DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
    Ok(dir.canonicalize()?)
}

pub fn build_test_host(repo: &Path) -> Result<PathBuf> {
    let mut cmd = Command::new("cargo");
    cmd.current_dir(repo.join("backend")).args([
        "build",
        "--locked",
        "-p",
        "erp-server",
        "--example",
        HOST_EXAMPLE,
        "--features",
        "integration-test",
        "--message-format=json",
    ]);
    // Scrub outer `cargo run` / `cargo-nextest` dynamic library and package variables so
    // build scripts (e.g. ring/cc) see the exact same environment as normal `cd backend && cargo build`.
    cmd.env_remove("LD_LIBRARY_PATH")
        .env_remove("DYLD_LIBRARY_PATH")
        .env_remove("DYLD_FALLBACK_LIBRARY_PATH")
        .env_remove("OUT_DIR");
    for (key, _) in env::vars_os() {
        let name = key.to_string_lossy();
        if name.starts_with("CARGO_PKG_")
            || name.starts_with("CARGO_BIN_")
            || name.starts_with("NEXTEST")
            || matches!(
                name.as_ref(),
                "CARGO_MANIFEST_DIR" | "CARGO_MANIFEST_PATH" | "CARGO_CRATE_NAME" | "CARGO_PRIMARY_PACKAGE"
            )
        {
            cmd.env_remove(&key);
        }
    }

    let output = cmd.stderr(Stdio::inherit()).output()?;

    let mut executable = None;
    for line in String::from_utf8(output.stdout)?.lines() {
        let Ok(message) = serde_json::from_str::<Value>(line) else { continue };
        match message["reason"].as_str() {
            Some("compiler-artifact") if message["target"]["name"] == HOST_EXAMPLE => {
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
        return Err(format!("building erp-test-host failed ({})", output.status).into());
    }
    executable.ok_or_else(|| "Cargo did not report an erp-test-host executable".into())
}

pub fn compute_fingerprint(host_executable: &Path, mongo_image: &str) -> Result<String> {
    let meta = host_executable.metadata()?;
    let mongo_id = fixture::mongo_identity(mongo_image)?;
    let mut hasher = Sha256::new();
    hasher.update(b"erp-test-host-v1\n");
    hasher.update(mongo_id.as_bytes());
    hasher.update(
        format!("\n{}:{}:{}:{}:{}", meta.dev(), meta.ino(), meta.len(), meta.mtime(), meta.mtime_nsec())
            .as_bytes(),
    );
    Ok(encode_hex(hasher.finalize().as_slice()))
}

/// 进程内一次性托管宿主（供未启动常驻服务的 `cargo test` 使用，测试结束立即销毁容器与进程）。
pub struct EphemeralHost {
    client: HostClient,
    child: Option<Child>,
    fixture: Option<Fixture>,
}

impl EphemeralHost {
    pub fn start(repo: &Path) -> Result<Self> {
        let image = fixture::resolve_mongo_image()?;
        let host_bin = build_test_host(repo)?;
        let fingerprint = compute_fingerprint(&host_bin, &image)?;
        let fixture = Fixture::start(&image)?;
        match spawn_host_process(&host_bin, fixture.mongo_uri(), &fingerprint, None) {
            Ok((child, client)) => Ok(Self { client, child: Some(child), fixture: Some(fixture) }),
            Err(error) => {
                let _ = fixture.stop();
                Err(error)
            },
        }
    }

    pub fn client(&self) -> &HostClient {
        &self.client
    }

    pub fn shutdown(&mut self) -> Result<()> {
        if let Some(mut child) = self.child.take() {
            let _ = self.client.shutdown(true);
            let deadline = Instant::now() + Duration::from_secs(10);
            while Instant::now() < deadline {
                if child.try_wait()?.is_some() {
                    break;
                }
                thread::sleep(Duration::from_millis(25));
            }
            if child.try_wait()?.is_none() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
        if let Some(fixture) = self.fixture.take() {
            fixture.stop()?;
        }
        Ok(())
    }
}

impl Drop for EphemeralHost {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

fn spawn_host_process(
    host_bin: &Path,
    mongo_uri: &str,
    fingerprint: &str,
    idle_timeout_secs: Option<u64>,
) -> Result<(Child, HostClient)> {
    let mut cmd = Command::new(host_bin);
    cmd.args(["--mongo-uri", mongo_uri, "--fingerprint", fingerprint])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    if let Some(secs) = idle_timeout_secs {
        cmd.args(["--idle-timeout-secs", &secs.to_string()]);
    }
    if let Some(slots) = env::var_os("ERP_IT_SLOTS") {
        cmd.arg("--slots").arg(slots);
    }

    let mut child = cmd.spawn()?;
    let stdout = child.stdout.take().ok_or("missing erp-test-host stdout")?;
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) => {
                    let _ = tx.send(Err("erp-test-host exited before signaling readiness".to_owned()));
                    break;
                },
                Ok(_) => {
                    if let Some(rest) = line.trim().strip_prefix(READY_PREFIX) {
                        let parsed = serde_json::from_str::<ReadyPayload>(rest)
                            .map_err(|e| format!("invalid host ready payload: {e}"));
                        let _ = tx.send(parsed);
                        break;
                    }
                },
                Err(error) => {
                    let _ = tx.send(Err(format!("reading erp-test-host stdout failed: {error}")));
                    break;
                },
            }
        }
        // Keep draining stdout so child never blocks on pipe buffer.
        let mut sink = std::io::sink();
        let _ = std::io::copy(&mut reader, &mut sink);
    });

    match rx.recv_timeout(HOST_STARTUP_TIMEOUT) {
        Ok(Ok(ready)) => Ok((child, HostClient::new(ready.base_url, ready.control_token))),
        Ok(Err(message)) => {
            let _ = child.kill();
            let _ = child.wait();
            Err(message.into())
        },
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            Err("timed out waiting for erp-test-host readiness".into())
        },
    }
}

fn acquire_state_lock(state: &Path) -> Result<File> {
    let lock_file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .mode(0o600)
        .open(state.join("host.lock"))?;
    lock_file.lock()?;
    Ok(lock_file)
}

pub fn read_saved_host(state: &Path) -> Option<SavedHost> {
    let raw = fs::read_to_string(state.join("host.json")).ok()?;
    serde_json::from_str(&raw).ok()
}

/// 若已配置环境变量或存在指纹匹配的常驻宿主则直接复用，否则返回 `None`。
pub fn try_connect_existing(repo: &Path) -> Result<Option<HostClient>> {
    if let (Ok(url), Ok(token)) = (env::var("ERP_IT_HOST_URL"), env::var("ERP_IT_HOST_TOKEN"))
        && !url.is_empty()
        && !token.is_empty()
    {
        let client = HostClient::new(url, token);
        client.health()?;
        return Ok(Some(client));
    }

    let state = state_dir(repo)?;
    let Some(saved) = read_saved_host(&state) else {
        return Ok(None);
    };
    let image = fixture::resolve_mongo_image()?;
    let host_bin = build_test_host(repo)?;
    let expected_fp = compute_fingerprint(&host_bin, &image)?;

    let client = HostClient::new(&saved.base_url, &saved.control_token);
    match client.health() {
        Ok(health) if health.ok && health.fingerprint == expected_fp => Ok(Some(client)),
        _ => Ok(None),
    }
}

/// 确保常驻宿主已启动且与当前后端二进制及 MongoDB 配置指纹完全一致；若过期则自动重启。
pub fn ensure_resident(repo: &Path) -> Result<HostClient> {
    let state = state_dir(repo)?;
    let _lock = acquire_state_lock(&state)?;
    let image = fixture::resolve_mongo_image()?;
    let host_bin = build_test_host(repo)?;
    let fingerprint = compute_fingerprint(&host_bin, &image)?;

    if let Some(saved) = read_saved_host(&state) {
        let client = HostClient::new(&saved.base_url, &saved.control_token);
        match client.health() {
            Ok(health) if health.ok && health.fingerprint == fingerprint => {
                export_nextest_env(&client)?;
                return Ok(client);
            },
            Ok(_) => {
                eprintln!("erp-it: resident host fingerprint changed; restarting with fresh build...");
                stop_saved(&state, &saved);
            },
            Err(_) => {
                let _ = fs::remove_file(state.join("host.json"));
            },
        }
    }

    let host_json = state.join("host.json");
    let _ = fs::remove_file(&host_json);
    let log_file = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .mode(0o600)
        .open(state.join("host.log"))?;

    let self_exe = env::current_exe()?;
    let mut supervisor = Command::new(self_exe)
        .args([
            "host",
            "__supervise",
            "--state-dir",
            &state.to_string_lossy(),
            "--host-bin",
            &host_bin.to_string_lossy(),
            "--image",
            &image,
            "--fingerprint",
            &fingerprint,
        ])
        .stdin(Stdio::null())
        .stdout(log_file.try_clone()?)
        .stderr(log_file)
        .spawn()?;

    let deadline = Instant::now() + HOST_STARTUP_TIMEOUT;
    while Instant::now() < deadline {
        if let Some(status) = supervisor.try_wait()? {
            let log = fs::read_to_string(state.join("host.log")).unwrap_or_default();
            return Err(format!("resident host supervisor exited early ({status}):\n{log}").into());
        }
        if let Some(saved) = read_saved_host(&state)
            && saved.fingerprint == fingerprint
        {
            let client = HostClient::new(saved.base_url, saved.control_token);
            if client.health().is_ok() {
                export_nextest_env(&client)?;
                return Ok(client);
            }
        }
        thread::sleep(Duration::from_millis(40));
    }

    let _ = supervisor.kill();
    let log = fs::read_to_string(state.join("host.log")).unwrap_or_default();
    Err(format!("timed out starting resident host:\n{log}").into())
}

pub fn stop_resident(repo: &Path) -> Result<bool> {
    let state = state_dir(repo)?;
    let _lock = acquire_state_lock(&state)?;
    let Some(saved) = read_saved_host(&state) else {
        return Ok(false);
    };
    stop_saved(&state, &saved);
    Ok(true)
}

fn stop_saved(state: &Path, saved: &SavedHost) {
    let client = HostClient::new(&saved.base_url, &saved.control_token);
    let _ = client.shutdown(true);
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        let alive = Command::new("kill")
            .args(["-0", &saved.supervisor_pid.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if !alive {
            break;
        }
        thread::sleep(Duration::from_millis(40));
    }
    let _ = fs::remove_file(state.join("host.json"));
}

fn export_nextest_env(client: &HostClient) -> Result<()> {
    if let Some(env_path) = env::var_os("NEXTEST_ENV") {
        let mut file = OpenOptions::new().create(true).append(true).open(env_path)?;
        writeln!(file, "ERP_IT_HOST_URL={}", client.base_url())?;
        writeln!(file, "ERP_IT_HOST_TOKEN={}", client.control_token())?;
    }
    Ok(())
}

/// 内部后台守护入口：管理常驻 MongoDB 副本集与 `erp-test-host` 生命周期并在退出时确保回收。
pub fn run_supervisor(state: &Path, host_bin: &Path, image: &str, fingerprint: &str) -> Result<()> {
    let fixture = Fixture::start(image)?;
    let idle_secs = env::var("ERP_IT_IDLE_TIMEOUT_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(DEFAULT_IDLE_TIMEOUT_SECS);
    let (mut child, client) =
        match spawn_host_process(host_bin, fixture.mongo_uri(), fingerprint, Some(idle_secs)) {
            Ok(pair) => pair,
            Err(error) => {
                let _ = fixture.stop();
                return Err(error);
            },
        };

    let saved = SavedHost {
        base_url: client.base_url().to_owned(),
        control_token: client.control_token().to_owned(),
        fingerprint: fingerprint.to_owned(),
        supervisor_pid: std::process::id(),
    };
    let pending = state.join(format!("host.json.{}", std::process::id()));
    {
        let mut file =
            OpenOptions::new().create(true).truncate(true).write(true).mode(0o600).open(&pending)?;
        serde_json::to_writer(&mut file, &saved)?;
        file.flush()?;
        file.sync_all()?;
    }
    fs::rename(&pending, state.join("host.json"))?;
    eprintln!("erp-it resident host ready at {}", saved.base_url);

    let status = child.wait();
    if read_saved_host(state).is_some_and(|current| current.supervisor_pid == std::process::id()) {
        let _ = fs::remove_file(state.join("host.json"));
    }
    fixture.stop()?;
    status?;
    Ok(())
}
