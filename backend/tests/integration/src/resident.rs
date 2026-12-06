//! Private Unix-socket service for a disposable, shared MongoDB instance.

use crate::fixture::Fixture;
use std::collections::VecDeque;
use std::error::Error;
use std::ffi::OsString;
use std::fs::{self, DirBuilder, File, Metadata, OpenOptions, Permissions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

const PROTOCOL: &[u8; 4] = b"ERI1";
const ACQUIRE: u8 = b'A';
const ACQUIRE_INDEXED: u8 = b'I';
const RELEASE: u8 = b'R';
const DISCARD: u8 = b'D';
const STOP: u8 = b'S';
const MAX_MESSAGE: usize = 4096;
const MAX_LEASES: usize = 64;
const MAX_IDLE_SLOTS: usize = 2;
// A retirement name is 24 bytes, leaving space for the other fields in the frame.
const MAX_RETIREMENTS: usize = 100;
const IO_TIMEOUT: Duration = Duration::from_secs(2);
const STOP_TIMEOUT: Duration = Duration::from_secs(30);
const POLL_INTERVAL: Duration = Duration::from_millis(10);

unsafe extern "C" {
    fn geteuid() -> u32;
}

/// Keeps the resident fixture from stopping while a driver owns its namespace.
///
/// A fresh lease is released after its databases have been dropped. An indexed lease
/// is released after the database has been prepared or reset for its schema, and all
/// assigned retirements have been dropped. Unconfirmed indexed slots are quarantined.
pub struct Lease {
    stream: UnixStream,
    mongo_uri: String,
    namespace: String,
    profile: String,
    preindexed: bool,
    retired: Vec<String>,
}

impl Lease {
    pub fn acquire(socket: &Path) -> Result<Self> {
        Self::read_grant(connect(socket, ACQUIRE, IO_TIMEOUT)?, false)
    }

    pub fn acquire_indexed(socket: &Path, schema: &str) -> Result<Self> {
        if !lower_hex(schema, 64) {
            return Err("indexed fixture schema must be 64 lowercase hexadecimal digits".into());
        }
        let mut stream = connect(socket, ACQUIRE_INDEXED, IO_TIMEOUT)?;
        stream.write_all(schema.as_bytes())?;
        Self::read_grant(stream, true)
    }

    fn read_grant(mut stream: UnixStream, indexed: bool) -> Result<Self> {
        let payload = read_reply(&mut stream)?;
        let body: serde_json::Value = serde_json::from_str(&payload)?;
        let mongo_uri = field(&body, "mongo_uri")?;
        let namespace = field(&body, "namespace")?;
        let profile = field(&body, "profile")?;
        if !valid_mongo_uri(&mongo_uri) || !lower_hex(&namespace, 24) || !lower_hex(&profile, 64) {
            return Err("invalid resident fixture lease".into());
        }
        let mut retired = Vec::new();
        let preindexed = if indexed {
            let names = body["retired"].as_array().ok_or("missing indexed fixture retirements")?;
            if names.len() > MAX_RETIREMENTS {
                return Err("too many indexed fixture retirements".into());
            }
            for name in names {
                let name = name.as_str().ok_or("invalid indexed fixture retirement")?;
                if !lower_hex(name, 24) || name == namespace || retired.iter().any(|old| old == name) {
                    return Err("invalid indexed fixture retirement namespace".into());
                }
                retired.push(name.to_owned());
            }
            body["preindexed"].as_bool().ok_or("missing indexed fixture slot state")?
        } else {
            false
        };
        Ok(Self { stream, mongo_uri, namespace, profile, preindexed, retired })
    }

    pub fn mongo_uri(&self) -> &str {
        &self.mongo_uri
    }

    pub fn namespace(&self) -> &str {
        &self.namespace
    }

    pub fn profile(&self) -> &str {
        &self.profile
    }

    pub fn preindexed(&self) -> bool {
        self.preindexed
    }

    pub fn retired(&self) -> &[String] {
        &self.retired
    }

    pub fn release(self) -> Result<()> {
        self.finish(RELEASE)
    }

    /// Confirms the caller dropped this slot and all assigned retirements. If any
    /// drop is unconfirmed, close the lease without acknowledging it.
    pub fn discard(self) -> Result<()> {
        self.finish(DISCARD)
    }

    fn finish(mut self, marker: u8) -> Result<()> {
        self.stream.write_all(&[marker])?;
        read_reply(&mut self.stream).map(drop)
    }
}

/// Reads the fixture profile even after a clean service stop, for plans that run zero cases.
pub fn profile(socket: &Path) -> Result<String> {
    let socket = socket_path(socket, false).map_err(|error| {
        format!("resident fixture profile unavailable: {error}; run erp-it mongo serve first")
    })?;
    let path = with_suffix(&socket, ".profile");
    let file = private_file(&path).map_err(|error| {
        format!("resident fixture profile unavailable: {error}; run erp-it mongo serve first")
    })?;
    let mut text = String::new();
    file.take(66).read_to_string(&mut text)?;
    let text = text.strip_suffix('\n').unwrap_or(&text);
    if !lower_hex(text, 64) {
        return Err("invalid resident fixture profile".into());
    }
    Ok(text.to_owned())
}

pub fn request_stop(socket: &Path) -> Result<()> {
    let mut stream = connect(socket, STOP, STOP_TIMEOUT)?;
    read_reply(&mut stream).map(drop)
}

/// Holds the local service lock until the listener and its MongoDB instance have shut down.
pub fn serve(socket: &Path, image: &str, profile: &str) -> Result<()> {
    if !lower_hex(profile, 64) {
        return Err("resident fixture profile must be 64 lowercase hexadecimal digits".into());
    }
    let path = socket_path(socket, true)?;
    let _lock = service_lock(&path)?;
    clear_stale_socket(&path)?;

    let mut fixture = Fixture::start_resident(image)?;
    let listener = UnixListener::bind(&path)?;
    let socket_file = SocketFile::new(path)?;
    fs::set_permissions(&socket_file.path, Permissions::from_mode(0o600))?;
    listener.set_nonblocking(true)?;
    publish_profile(&socket_file.path, profile)?;
    eprintln!("resident fixture ready at {}", socket_file.path.display());

    let stop = service_loop(&listener, &mut fixture, profile);
    drop(listener);
    let cleanup = fixture.stop().and(socket_file.remove().map_err(Into::into));
    let mut stop = stop?;
    match cleanup {
        Ok(()) => {
            write_reply(&mut stop, true, "")?;
            Ok(())
        },
        Err(error) => {
            let _ = write_reply(&mut stop, false, &error.to_string());
            Err(error)
        },
    }
}

struct ActiveLease {
    reservation: Reservation,
    stream: UnixStream,
}

impl ActiveLease {
    fn active(&mut self, slots: &mut SlotPool) -> bool {
        let mut marker = [0];
        let end = match self.stream.read(&mut marker) {
            Err(error) if matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted) => {
                return true;
            },
            Ok(1) if marker[0] == RELEASE => LeaseEnd::Released,
            Ok(1) if marker[0] == DISCARD => LeaseEnd::Discarded,
            _ => LeaseEnd::Abandoned,
        };
        if matches!(end, LeaseEnd::Abandoned) {
            eprintln!("resident fixture lease abandoned: {}", self.reservation.namespace);
        } else {
            let _ = write_reply(&mut self.stream, true, "");
        }
        slots.finish(&mut self.reservation, end);
        false
    }
}

enum LeaseEnd {
    Released,
    Discarded,
    Abandoned,
}

struct Reservation {
    namespace: String,
    schema: Option<String>,
    preindexed: bool,
    retired: Vec<String>,
}

struct IdleSlot {
    namespace: String,
    schema: String,
}

#[derive(Default)]
struct SlotPool {
    idle: VecDeque<IdleSlot>,
    retired: VecDeque<String>,
}

impl SlotPool {
    fn grant(&mut self, fresh_namespace: String, schema: Option<String>) -> Reservation {
        let mut reservation =
            Reservation { namespace: fresh_namespace, schema, preindexed: false, retired: Vec::new() };
        let Some(schema) = reservation.schema.as_deref() else {
            return reservation;
        };

        // Active leases are independent. Only idle slots of another schema may be retired.
        let retired = &mut self.retired;
        self.idle.retain_mut(|slot| {
            if slot.schema == schema {
                true
            } else {
                retired.push_back(std::mem::take(&mut slot.namespace));
                false
            }
        });
        if let Some(slot) = self.idle.pop_back() {
            reservation.namespace = slot.namespace;
            reservation.preindexed = true;
        }
        let count = self.retired.len().min(MAX_RETIREMENTS);
        reservation.retired = self.retired.drain(..count).collect();
        reservation
    }

    fn finish(&mut self, reservation: &mut Reservation, end: LeaseEnd) {
        let Some(schema) = reservation.schema.take() else {
            return;
        };
        match end {
            LeaseEnd::Released => {
                self.idle
                    .push_back(IdleSlot { namespace: std::mem::take(&mut reservation.namespace), schema });
                if self.idle.len() > MAX_IDLE_SLOTS
                    && let Some(slot) = self.idle.pop_front()
                {
                    self.retired.push_back(slot.namespace);
                }
            },
            LeaseEnd::Discarded => {},
            LeaseEnd::Abandoned => {
                self.retired.extend(reservation.retired.drain(..));
                self.retired.push_back(std::mem::take(&mut reservation.namespace));
            },
        }
    }
}

fn service_loop(listener: &UnixListener, fixture: &mut Fixture, profile: &str) -> Result<UnixStream> {
    let generation = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos() as u64;
    let mut serial = 0_u32;
    let mut leases: Vec<ActiveLease> = Vec::new();
    let mut slots = SlotPool::default();

    loop {
        leases.retain_mut(|lease| lease.active(&mut slots));
        let mut stream = match listener.accept() {
            Ok((stream, _)) => stream,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(POLL_INTERVAL);
                continue;
            },
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.into()),
        };
        stream.set_nonblocking(false)?;
        stream.set_read_timeout(Some(IO_TIMEOUT))?;
        stream.set_write_timeout(Some(IO_TIMEOUT))?;
        let mut request = [0; 5];
        if stream.read_exact(&mut request).is_err() {
            continue;
        }
        match (&request[..4], request[4]) {
            (version, command @ (ACQUIRE | ACQUIRE_INDEXED)) if version == PROTOCOL => {
                let schema = if command == ACQUIRE_INDEXED {
                    match read_schema(&mut stream) {
                        Ok(schema) => Some(schema),
                        Err(error) => {
                            let _ = write_reply(&mut stream, false, &error.to_string());
                            continue;
                        },
                    }
                } else {
                    None
                };

                if leases.len() == MAX_LEASES {
                    let _ = write_reply(&mut stream, false, "resident fixture has reached the lease limit");
                    continue;
                }
                if let Err(error) = fixture.check_running() {
                    let _ = write_reply(&mut stream, false, &error.to_string());
                    continue;
                }
                serial = serial.checked_add(1).ok_or("resident fixture exhausted lease namespace")?;
                let mut reservation = slots.grant(format!("{generation:016x}{serial:08x}"), schema);
                let payload = serde_json::json!({
                    "namespace": reservation.namespace,
                    "mongo_uri": fixture.mongo_uri(),
                    "profile": profile,
                    "preindexed": reservation.preindexed,
                    "retired": reservation.retired,
                });
                if stream
                    .set_nonblocking(true)
                    .and_then(|()| write_reply(&mut stream, true, &payload.to_string()))
                    .is_ok()
                {
                    leases.push(ActiveLease { reservation, stream });
                } else {
                    slots.finish(&mut reservation, LeaseEnd::Abandoned);
                }
            },
            (version, STOP) if version == PROTOCOL => {
                leases.retain_mut(|lease| lease.active(&mut slots));
                if leases.is_empty() {
                    return Ok(stream);
                }
                let message = format!("resident fixture has {} active lease(s)", leases.len());
                let _ = write_reply(&mut stream, false, &message);
            },
            _ => {
                let _ = write_reply(&mut stream, false, "unsupported resident fixture protocol");
            },
        }
    }
}

fn read_schema(stream: &mut UnixStream) -> Result<String> {
    let mut bytes = [0; 64];
    stream.read_exact(&mut bytes)?;
    let schema = String::from_utf8(bytes.to_vec())?;
    if !lower_hex(&schema, 64) {
        return Err("indexed fixture schema must be 64 lowercase hexadecimal digits".into());
    }
    Ok(schema)
}

fn field(body: &serde_json::Value, name: &str) -> Result<String> {
    body.get(name)
        .and_then(serde_json::Value::as_str)
        .map(ToOwned::to_owned)
        .ok_or_else(|| format!("missing resident lease field {name}").into())
}

fn valid_mongo_uri(uri: &str) -> bool {
    const PREFIX: &str = "mongodb://127.0.0.1:";
    const SUFFIX: &str = "/?replicaSet=erp-it&directConnection=true&serverSelectionTimeoutMS=5000";
    uri.strip_prefix(PREFIX)
        .and_then(|address| address.strip_suffix(SUFFIX))
        .and_then(|port| port.parse::<std::num::NonZeroU16>().ok())
        .is_some()
}

fn lower_hex(text: &str, count: usize) -> bool {
    text.len() == count && text.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn connect(socket: &Path, request: u8, timeout: Duration) -> Result<UnixStream> {
    let path = socket_path(socket, false)
        .map_err(|error| format!("resident fixture unavailable: {error}; run erp-it mongo serve first"))?;
    let metadata = fs::symlink_metadata(&path)
        .map_err(|error| format!("resident fixture unavailable: {error}; run erp-it mongo serve first"))?;
    if !metadata.file_type().is_socket() || !private_owner(&metadata) {
        return Err(format!("invalid resident socket {}", path.display()).into());
    }
    let mut stream = UnixStream::connect(&path)
        .map_err(|error| format!("resident fixture unavailable: {error}; run erp-it mongo serve first"))?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    let mut message = [0; 5];
    message[..4].copy_from_slice(PROTOCOL);
    message[4] = request;
    stream.write_all(&message)?;
    Ok(stream)
}

fn write_reply(stream: &mut UnixStream, success: bool, text: &str) -> io::Result<()> {
    let mut length = text.len().min(MAX_MESSAGE);
    while !text.is_char_boundary(length) {
        length -= 1;
    }
    let [high, low] = (length as u16).to_be_bytes();
    stream.write_all(&[u8::from(!success), high, low])?;
    stream.write_all(&text.as_bytes()[..length])
}

fn read_reply(stream: &mut UnixStream) -> Result<String> {
    let mut header = [0; 3];
    stream.read_exact(&mut header)?;
    let len = usize::from(u16::from_be_bytes([header[1], header[2]]));
    if len > MAX_MESSAGE || header[0] > 1 {
        return Err("invalid resident fixture response".into());
    }
    let mut response = vec![0; len];
    stream.read_exact(&mut response)?;
    let text = String::from_utf8(response)?;
    if header[0] == 0 { Ok(text) } else { Err(text.into()) }
}

fn private_owner(metadata: &Metadata) -> bool {
    // SAFETY: geteuid takes no pointer arguments and has no side effects.
    let uid = unsafe { geteuid() };
    metadata.uid() == uid && metadata.mode() & 0o077 == 0
}

fn socket_path(socket: &Path, create: bool) -> Result<PathBuf> {
    let name = socket.file_name().ok_or("resident socket path must have a file name")?;
    let parent = socket.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
    if create {
        DirBuilder::new().recursive(true).mode(0o700).create(parent)?;
    }
    let parent = parent.canonicalize()?;
    let metadata = fs::symlink_metadata(&parent)?;
    if !metadata.is_dir() || !private_owner(&metadata) {
        return Err(format!(
            "resident socket directory must be private and owned by this user: {}",
            parent.display()
        )
        .into());
    }
    Ok(parent.join(name))
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut extended = OsString::from(path.as_os_str());
    extended.push(suffix);
    PathBuf::from(extended)
}

fn private_file(path: &Path) -> Result<File> {
    let before = fs::symlink_metadata(path)?;
    if !before.is_file() || !private_owner(&before) {
        return Err(format!("invalid private resident file {}", path.display()).into());
    }
    let file = File::open(path)?;
    let after = file.metadata()?;
    if !after.is_file()
        || !private_owner(&after)
        || (before.dev(), before.ino()) != (after.dev(), after.ino())
    {
        return Err(format!("resident file changed while reading {}", path.display()).into());
    }
    Ok(file)
}

fn service_lock(socket: &Path) -> Result<File> {
    let path = with_suffix(socket, ".lock");
    let lock = match OpenOptions::new().read(true).write(true).create_new(true).mode(0o600).open(&path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => private_file(&path)?,
        Err(error) => return Err(error.into()),
    };
    lock.try_lock().map_err(|error| format!("resident fixture lock {}: {error}", path.display()))?;
    Ok(lock)
}

fn clear_stale_socket(path: &Path) -> Result<()> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    if !metadata.file_type().is_socket() || !private_owner(&metadata) {
        return Err(format!("cannot replace invalid resident socket {}", path.display()).into());
    }
    match UnixStream::connect(path) {
        Ok(_) => Err(format!("resident socket already has a listener: {}", path.display()).into()),
        Err(error) if matches!(error.kind(), io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound) => {
            fs::remove_file(path)?;
            Ok(())
        },
        Err(error) => Err(error.into()),
    }
}

fn publish_profile(socket: &Path, profile: &str) -> Result<()> {
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let path = with_suffix(socket, ".profile");
    let pending = with_suffix(socket, &format!(".profile.{}.{nonce}", std::process::id()));
    let publish = (|| -> io::Result<()> {
        let mut file = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&pending)?;
        writeln!(file, "{profile}")?;
        file.sync_all()?;
        fs::rename(&pending, &path)?;
        Ok(())
    })();
    if publish.is_err() {
        let _ = fs::remove_file(&pending);
    }
    publish?;
    Ok(())
}

struct SocketFile {
    path: PathBuf,
    device: u64,
    inode: u64,
}

impl SocketFile {
    fn new(path: PathBuf) -> io::Result<Self> {
        let metadata = fs::symlink_metadata(&path)?;
        Ok(Self { path, device: metadata.dev(), inode: metadata.ino() })
    }

    fn remove(&self) -> io::Result<()> {
        match fs::symlink_metadata(&self.path) {
            Ok(metadata) if (metadata.dev(), metadata.ino()) == (self.device, self.inode) => {
                fs::remove_file(&self.path)
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            _ => Err(io::Error::other("resident socket changed before cleanup")),
        }
    }
}

impl Drop for SocketFile {
    fn drop(&mut self) {
        let _ = self.remove();
    }
}
