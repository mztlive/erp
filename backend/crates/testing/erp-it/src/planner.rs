use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, BufWriter, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::Command;

type Result<T> = std::result::Result<T, Box<dyn Error>>;
type Hash = [u8; 32];

const FORMAT: &str = "erp-it-ledger-v1";

pub struct CaseInput {
    pub id: String,
    pub catalog_row: Vec<u8>,
    /// Repository paths. Directories include Git-tracked and unignored files,
    /// except Markdown. Declare ignored files and Markdown inputs explicitly.
    pub paths: Vec<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Forced,
    New,
    Failed,
    Pending,
    Changed,
    Reused,
}

impl Reason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Forced => "forced",
            Self::New => "new",
            Self::Failed => "previous_failure",
            Self::Pending => "previous_incomplete",
            Self::Changed => "inputs_changed",
            Self::Reused => "unchanged_pass",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    pub id: String,
    pub reason: Reason,
    pub fingerprint: String,
}

impl Decision {
    pub fn selected(&self) -> bool {
        self.reason != Reason::Reused
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Passed,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Pending,
    Finished(Verdict),
}

impl State {
    fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Finished(Verdict::Passed) => "pass",
            Self::Finished(Verdict::Failed) => "fail",
        }
    }
}

#[derive(Clone)]
struct Record {
    fingerprint: String,
    state: State,
}

pub struct Planner {
    repo: PathBuf,
    ledger_dir: PathBuf,
    global_paths: Vec<PathBuf>,
    profile: String,
    records: BTreeMap<String, Record>,
    _lock: File,
}

impl Planner {
    pub fn open(repo: &Path, ledger_dir: &Path, global_paths: &[PathBuf], profile: &str) -> Result<Self> {
        let repo = repo.canonicalize()?;
        fs::create_dir_all(ledger_dir)?;
        let ledger_dir = ledger_dir.canonicalize()?;
        let lock =
            OpenOptions::new().create(true).truncate(false).write(true).open(ledger_dir.join("lock"))?;
        lock_exclusively(&lock)?;
        let path = ledger_dir.join("outcomes.tsv");
        let records = match load_records(&path) {
            Ok(records) => records,
            Err(error) if matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::InvalidData) => {
                if error.kind() == io::ErrorKind::InvalidData {
                    eprintln!("erp-it: ignoring invalid ledger {} ({error})", path.display());
                }
                BTreeMap::new()
            },
            Err(error) => return Err(error.into()),
        };

        Ok(Self {
            repo,
            ledger_dir,
            global_paths: global_paths.to_vec(),
            profile: profile.to_owned(),
            records,
            _lock: lock,
        })
    }

    pub fn plan(&self, cases: &[CaseInput], force: bool) -> Result<Vec<Decision>> {
        if cases.is_empty() {
            return Ok(Vec::new());
        }
        self.plan_with_global(cases, force).map(|(_, decisions)| decisions)
    }

    /// Return the shared input fingerprint and case decisions from one filesystem scan.
    /// The shared fingerprint can version fixtures independently of catalog rows and outcomes.
    pub fn plan_with_global(&self, cases: &[CaseInput], force: bool) -> Result<(String, Vec<Decision>)> {
        let mut inputs = Inputs::discover(&self.repo, &self.ledger_dir)?;
        let mut ids = BTreeSet::new();
        let mut decisions = Vec::with_capacity(cases.len());
        let global = inputs.hash_paths(&self.global_paths)?;
        let mut shared = Fingerprint::new();
        shared.field(b"erp-it-fixture-schema-v1");
        shared.field(self.profile.as_bytes());
        shared.field(&global);
        let shared = encode_hex(&shared.finish());
        for case in cases {
            if !valid_id(&case.id) || !ids.insert(case.id.as_str()) {
                return Err(format!("invalid or duplicate case ID {:?}", case.id).into());
            }

            let mut hash = Fingerprint::new();
            hash.field(FORMAT.as_bytes());
            hash.field(self.profile.as_bytes());
            hash.field(case.id.as_bytes());
            hash.field(&case.catalog_row);
            hash.field(&global);
            hash.field(&inputs.hash_paths(&case.paths)?);
            let fingerprint = encode_hex(&hash.finish());

            let reason = if force {
                Reason::Forced
            } else {
                match self.records.get(&case.id) {
                    None => Reason::New,
                    Some(record) if record.state == State::Pending => Reason::Pending,
                    Some(record) if record.state == State::Finished(Verdict::Failed) => Reason::Failed,
                    Some(record) if record.fingerprint != fingerprint => Reason::Changed,
                    Some(_) => Reason::Reused,
                }
            };
            decisions.push(Decision { id: case.id.clone(), reason, fingerprint });
        }
        Ok((shared, decisions))
    }

    pub fn begin(&mut self, decisions: &[Decision]) -> Result<()> {
        let mut records = self.records.clone();
        let mut changed = false;
        for decision in decisions.iter().filter(|decision| decision.selected()) {
            records.insert(
                decision.id.clone(),
                Record { fingerprint: decision.fingerprint.clone(), state: State::Pending },
            );
            changed = true;
        }
        if changed {
            self.replace(records)?;
        }
        Ok(())
    }

    /// Reconcile removals using the complete, unfiltered catalog.
    pub fn retain_catalog<'a>(&mut self, ids: impl IntoIterator<Item = &'a str>) -> Result<()> {
        let ids: BTreeSet<_> = ids.into_iter().collect();
        if self.records.keys().any(|id| !ids.contains(id.as_str())) {
            let mut records = self.records.clone();
            records.retain(|id, _| ids.contains(id.as_str()));
            self.replace(records)?;
        }
        Ok(())
    }

    pub fn record_many(&mut self, results: &[(&Decision, Verdict)]) -> Result<()> {
        if results.is_empty() {
            return Ok(());
        }
        let mut records = self.records.clone();
        for (decision, verdict) in results {
            let record = records.get_mut(&decision.id).ok_or("result has no pending attempt")?;
            if record.state != State::Pending || record.fingerprint != decision.fingerprint {
                return Err(format!("result for {} does not match a pending attempt", decision.id).into());
            }
            record.state = State::Finished(*verdict);
        }
        self.replace(records)
    }

    fn replace(&mut self, records: BTreeMap<String, Record>) -> Result<()> {
        let temp = self.ledger_dir.join("outcomes.pending.tsv");
        let persist = || -> io::Result<()> {
            match fs::remove_file(&temp) {
                Ok(()) => {},
                Err(error) if error.kind() == io::ErrorKind::NotFound => {},
                Err(error) => return Err(error),
            }
            let file = File::create_new(&temp)?;
            let mut writer = BufWriter::new(file);
            writeln!(writer, "{FORMAT}")?;
            for (id, record) in &records {
                writeln!(writer, "{id}\t{}\t{}", record.fingerprint, record.state.as_str())?;
            }
            writer.flush()?;
            writer.get_ref().sync_all()?;
            fs::rename(&temp, self.ledger_dir.join("outcomes.tsv"))?;
            File::open(&self.ledger_dir)?.sync_all()?;
            Ok(())
        };
        if let Err(error) = persist() {
            let _ = fs::remove_file(&temp);
            return Err(error.into());
        }
        self.records = records;
        Ok(())
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"_-.:".contains(&byte))
}

fn load_records(path: &Path) -> io::Result<BTreeMap<String, Record>> {
    let content = fs::read_to_string(path)?;
    let mut lines = content.lines();
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "invalid ledger format");
    if lines.next() != Some(FORMAT) {
        return Err(invalid());
    }
    let mut records = BTreeMap::new();
    for line in lines {
        let mut fields = line.split('\t');
        let id = fields.next().filter(|id| valid_id(id)).ok_or_else(invalid)?;
        let fingerprint = fields
            .next()
            .filter(|hash| hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .ok_or_else(invalid)?;
        let state = match fields.next() {
            Some("pending") => State::Pending,
            Some("pass") => State::Finished(Verdict::Passed),
            Some("fail") => State::Finished(Verdict::Failed),
            _ => return Err(invalid()),
        };
        if fields.next().is_some()
            || records.insert(id.to_owned(), Record { fingerprint: fingerprint.to_owned(), state }).is_some()
        {
            return Err(invalid());
        }
    }
    Ok(records)
}

fn lock_exclusively(file: &File) -> io::Result<()> {
    // The open file owns the lock until it is closed, including on process exit.
    match file.try_lock() {
        Ok(()) => Ok(()),
        Err(TryLockError::WouldBlock) => Err(io::Error::new(
            io::ErrorKind::WouldBlock,
            "another ERP integration run holds this result ledger",
        )),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

struct Inputs<'a> {
    repo: &'a Path,
    files: BTreeSet<PathBuf>,
    hashes: BTreeMap<PathBuf, Hash>,
    roots: BTreeMap<PathBuf, Hash>,
}

impl<'a> Inputs<'a> {
    fn discover(repo: &'a Path, ledger_dir: &Path) -> Result<Self> {
        let output = Command::new("git")
            .current_dir(repo)
            .args(["ls-files", "--cached", "--others", "--exclude-standard", "-z"])
            .output()?;
        if !output.status.success() {
            return Err(format!(
                "failed to list repository inputs: {}",
                String::from_utf8_lossy(&output.stderr)
            )
            .into());
        }

        let mut files = BTreeSet::new();
        for name in output.stdout.split(|byte| *byte == 0).filter(|name| !name.is_empty()) {
            #[cfg(unix)]
            let path = {
                use std::os::unix::ffi::OsStrExt;
                PathBuf::from(std::ffi::OsStr::from_bytes(name))
            };
            #[cfg(not(unix))]
            let path = PathBuf::from(std::str::from_utf8(name)?);

            if !repo.join(&path).starts_with(ledger_dir) {
                files.insert(path);
            }
        }

        Ok(Self { repo, files, hashes: BTreeMap::new(), roots: BTreeMap::new() })
    }

    fn hash_paths(&mut self, paths: &[PathBuf]) -> Result<Hash> {
        let mut hash = Fingerprint::new();
        for path in paths.iter().collect::<BTreeSet<_>>() {
            if path.as_os_str().is_empty()
                || path.components().any(|component| !matches!(component, Component::Normal(_)))
            {
                return Err(format!("expected repository-relative input path, got {}", path.display()).into());
            }
            let root_hash = self.hash_root(path)?;
            hash.field(path.as_os_str().as_encoded_bytes());
            hash.field(&root_hash);
        }
        Ok(hash.finish())
    }

    fn hash_root(&mut self, root: &Path) -> Result<Hash> {
        if let Some(hash) = self.roots.get(root) {
            return Ok(*hash);
        }
        // Include the declaration itself so missing, ignored, and tracked paths remain distinct.
        let mut hash = Fingerprint::new();
        hash.field(&self.hash_file(root)?);
        let files: Vec<_> = self
            .files
            .range(root.to_path_buf()..)
            .take_while(|path| path.starts_with(root))
            .filter(|path| path.as_path() != root && !path.extension().is_some_and(|ext| ext == "md"))
            .cloned()
            .collect();
        for path in files {
            hash.field(path.as_os_str().as_encoded_bytes());
            hash.field(&self.hash_file(&path)?);
        }
        let hash = hash.finish();
        self.roots.insert(root.to_path_buf(), hash);
        Ok(hash)
    }

    fn hash_file(&mut self, relative: &Path) -> Result<Hash> {
        if let Some(hash) = self.hashes.get(relative) {
            return Ok(*hash);
        }
        let mut hash = Fingerprint::new();
        let path = self.repo.join(relative);
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                hash.field(b"symlink");
                hash.field(fs::read_link(&path)?.as_os_str().as_encoded_bytes());
                match path.canonicalize() {
                    Ok(target) if target.starts_with(self.repo) && target.is_file() => {
                        hash_contents(&target, &mut hash)?
                    },
                    Err(error) if error.kind() == io::ErrorKind::NotFound => hash.field(b"missing-target"),
                    Ok(_) => {
                        return Err(
                            format!("input {} must resolve to a repository file", path.display()).into()
                        );
                    },
                    Err(error) => return Err(error.into()),
                }
            },
            Ok(metadata) if metadata.is_file() => hash_contents(&path, &mut hash)?,
            Ok(metadata) if metadata.is_dir() => {
                if path.join(".git").exists() {
                    return Err(format!(
                        "input {} contains a nested Git checkout; declare its inputs separately",
                        path.display()
                    )
                    .into());
                }
                hash.field(b"directory");
            },
            Ok(_) => return Err(format!("unsupported input file type: {}", path.display()).into()),
            Err(error) if matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => {
                hash.field(b"missing")
            },
            Err(error) => return Err(error.into()),
        }
        let hash = hash.finish();
        self.hashes.insert(relative.to_path_buf(), hash);
        Ok(hash)
    }
}

fn hash_contents(path: &Path, hash: &mut Fingerprint) -> io::Result<()> {
    let mut file = File::open(path)?;
    hash.field(b"file");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        hash.field(&(file.metadata()?.permissions().mode() & 0o111).to_le_bytes());
    }
    let mut buffer = [0; 64 * 1024];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            return Ok(());
        }
        hash.update(&buffer[..count]);
    }
}

fn encode_hex(bytes: &Hash) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(64);
    for byte in bytes {
        output.push(DIGITS[usize::from(byte >> 4)] as char);
        output.push(DIGITS[usize::from(byte & 0x0f)] as char);
    }
    output
}

struct Fingerprint(Sha256);

impl Fingerprint {
    fn new() -> Self {
        Self(Sha256::new())
    }

    fn field(&mut self, value: &[u8]) {
        self.update(&(value.len() as u64).to_le_bytes());
        self.update(value);
    }

    fn update(&mut self, value: &[u8]) {
        self.0.update(value);
    }

    fn finish(self) -> Hash {
        let mut result = [0; 32];
        result.copy_from_slice(&self.0.finalize());
        result
    }
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    #[test]
    fn reuse_survives_reopen_and_respects_dirty_inputs_failed_and_interrupted_runs() -> super::Result<()> {
        use super::{CaseInput, Planner, Reason, Verdict};
        use std::{fs, path::PathBuf, process::Command};

        struct Scratch(PathBuf);
        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        let temp = Scratch(std::env::temp_dir().join(format!("erp-it-planner-test-{}", std::process::id())));
        fs::create_dir(&temp.0)?;
        let repo = temp.0.join("repo");
        let ledger = temp.0.join("ledger");
        fs::create_dir(&repo)?;
        assert!(Command::new("git").args(["init", "-q"]).current_dir(&repo).status()?.success());
        fs::create_dir(repo.join("module"))?;
        fs::write(repo.join("shared"), "shared")?;
        fs::write(repo.join("module/a"), "original")?;
        assert!(
            Command::new("git").args(["add", "shared", "module/a"]).current_dir(&repo).status()?.success()
        );

        let global = [PathBuf::from("shared")];
        let cases = [
            CaseInput { id: "A".into(), catalog_row: b"row A".to_vec(), paths: vec!["module".into()] },
            CaseInput { id: "B".into(), catalog_row: b"row B".to_vec(), paths: vec![] },
        ];
        let open = || Planner::open(&repo, &ledger, &global, "unit-test");
        let mut planner = open()?;
        assert!(open().is_err());
        let (shared, specs) = planner.plan_with_global(&cases, false)?;
        assert_eq!(shared.len(), 64);
        assert_eq!(planner.plan_with_global(&[], false)?.0, shared);
        assert!(specs.iter().all(|decision| decision.reason == Reason::New));
        planner.begin(&specs)?;
        planner.record_many(&[(&specs[0], Verdict::Passed), (&specs[1], Verdict::Passed)])?;
        drop(planner);

        let mut planner = open()?;
        let (reopened_shared, specs) = planner.plan_with_global(&cases, false)?;
        assert_eq!(reopened_shared, shared);
        assert!(specs.iter().all(|decision| !decision.selected()));
        let other_profile = Planner::open(&repo, &temp.0.join("other-ledger"), &global, "different profile")?;
        assert_ne!(other_profile.plan_with_global(&[], false)?.0, shared);
        fs::write(repo.join("shared"), "different runtime inputs")?;
        let (changed_shared, specs) = planner.plan_with_global(&cases, false)?;
        assert_ne!(changed_shared, shared);
        assert!(specs.iter().all(|decision| decision.reason == Reason::Changed));
        fs::write(repo.join("shared"), "shared")?;
        fs::write(repo.join("unrelated"), "other")?;
        fs::write(repo.join("module/README.md"), "documentation")?;
        assert!(planner.plan(&cases, false)?.iter().all(|decision| !decision.selected()));
        for file in ["module/-new", "module/a"] {
            fs::write(repo.join(file), "dirty")?;
            let (unchanged_shared, specs) = planner.plan_with_global(&cases, false)?;
            assert_eq!(unchanged_shared, shared);
            assert_eq!(specs[0].reason, Reason::Changed);
            assert_eq!(specs[1].reason, Reason::Reused);
            fs::remove_file(repo.join(file))?;
        }
        assert_eq!(planner.plan(&cases, false)?[0].reason, Reason::Changed);
        fs::write(repo.join("module/a"), "original")?;

        let forced = planner.plan(&cases[..1], true)?;
        planner.begin(&forced)?;
        drop(planner);
        let mut planner = open()?;
        let specs = planner.plan(&cases, false)?;
        assert_eq!(specs[0].reason, Reason::Pending);
        assert_eq!(specs[1].reason, Reason::Reused);
        planner.record_many(&[(&forced[0], Verdict::Failed)])?;
        assert_eq!(planner.plan(&cases, false)?[0].reason, Reason::Failed);
        planner.retain_catalog(["B"])?;
        let specs = planner.plan(&cases, false)?;
        assert_eq!(specs[0].reason, Reason::New);
        assert_eq!(specs[1].reason, Reason::Reused);
        Ok(())
    }
}
