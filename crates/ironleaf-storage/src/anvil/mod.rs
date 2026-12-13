//! Opt-in 26.3 Anvil storage under a trusted local directory.
//! See docs/ANVIL.md for locking, commit boundaries and limits.
pub mod actors;
pub mod chunk;
mod compression;
mod extension;
pub mod furnace;
mod json;
mod lz4;
pub mod nbt;
mod region;
pub use compression::{gunzip, gzip};
use ironleaf_nbt::RootMode::NamedFile;
pub use nbt::{Compound, Tag};
pub use region::{RegionKind, read_terrain_snapshot};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

pub const DATA_VERSION: i32 = 5023;
pub const MAX_BYTES: usize = 16 * 1024 * 1024;
const MAX_FILE: usize = MAX_BYTES + 65536;

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Locked,
    Path,
    Limit,
    Compression,
    Nbt,
    Region,
    Coordinate,
    Palette,
    Actor,
    Json,
    Version,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "Anvil I/O error: {e}"),
            other => write!(f, "Anvil storage error: {other:?}"),
        }
    }
}
impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}
impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}
pub type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Copy, Debug)]
pub enum PlayerJson {
    Advancements,
    Stats,
}

#[derive(Debug)]
pub struct AnvilStore {
    root: PathBuf,
    _session: File,
}

fn regular(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_file() => Ok(true),
        Ok(_) => Err(Error::Path),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}
fn read(path: &Path) -> Result<Option<Vec<u8>>> {
    if !regular(path)? {
        return Ok(None);
    }
    let file = File::open(path)?;
    let size = file.metadata()?.len();
    if size > MAX_FILE as u64 {
        return Err(Error::Limit);
    }
    let mut bytes = Vec::with_capacity(size as usize);
    file.take(MAX_FILE as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > MAX_FILE {
        return Err(Error::Limit);
    }
    Ok(Some(bytes))
}

fn atomic(path: &Path, write: impl FnOnce(&mut File) -> Result<()>) -> Result<()> {
    regular(path)?;
    let mut name = path.as_os_str().to_owned();
    name.push(".tmp");
    let tmp = PathBuf::from(name);
    let mut file = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
    let result = write(&mut file).and_then(|_| Ok(file.sync_all()?));
    drop(file);
    if let Err(e) = result {
        let _ = fs::remove_file(tmp);
        return Err(e);
    }
    fs::rename(&tmp, path)?;
    #[cfg(unix)]
    File::open(path.parent().ok_or(Error::Path)?)?.sync_all()?;
    Ok(())
}
fn replace(path: &Path, bytes: &[u8]) -> Result<()> {
    if bytes.len() > MAX_FILE {
        return Err(Error::Limit);
    }
    atomic(path, |f| Ok(f.write_all(bytes)?))
}

fn resource(key: &str) -> Result<(&str, &str)> {
    let (ns, path) = key.split_once(':').ok_or(Error::Path)?;
    let valid = |s: &str| {
        !s.is_empty()
            && s.len() <= 128
            && s != "."
            && !s.ends_with('.')
            && s.bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"_.-".contains(&c))
    };
    if key.len() > 256 || !valid(ns) || !path.split('/').all(valid) || path.split('/').count() > 32
    {
        return Err(Error::Path);
    }
    Ok((ns, path))
}
fn uuid_name(id: [u8; 16]) -> String {
    let h = format!("{:032x}", u128::from_be_bytes(id));
    format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    )
}

impl AnvilStore {
    /// Acquire the Java session lock before modifying any world data.
    pub fn open(root: &Path) -> Result<Self> {
        if !fs::symlink_metadata(root)?.is_dir() {
            return Err(Error::Path);
        }
        let root = root.canonicalize()?;
        let path = root.join("session.lock");
        regular(&path)?;
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(0);
        }
        let mut file = options.open(&path)?;
        lock(&file)?;
        file.set_len(0)?;
        file.write_all("☃".as_bytes())?;
        file.sync_all()?;
        Ok(Self {
            root,
            _session: file,
        })
    }

    // Only internal literals and validated resource components reach this helper.
    fn dir(&self, parts: &[&str], create: bool) -> Result<PathBuf> {
        let mut path = self.root.clone();
        for component in parts.iter().flat_map(|p| p.split('/')) {
            path.push(component);
            match fs::symlink_metadata(&path) {
                Ok(m) if !m.is_dir() => return Err(Error::Path),
                Ok(_) => (),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    if create {
                        fs::create_dir(&path)?
                    }
                }
                Err(e) => return Err(e.into()),
            }
        }
        Ok(path)
    }

    pub fn read_level(&self) -> Result<Option<Compound>> {
        self.level("level.dat")
    }
    pub fn read_level_old(&self) -> Result<Option<Compound>> {
        self.level("level.dat_old")
    }
    fn level(&self, name: &str) -> Result<Option<Compound>> {
        let Some(mut root) = read_dat(&self.root.join(name))? else {
            return Ok(None);
        };
        match root.remove("Data") {
            Some(Tag::Compound(c)) => Ok(Some(c)),
            _ => Err(Error::Nbt),
        }
    }
    /// Accept the contents of Data. Keep the previous verified file byte-for-byte.
    pub fn write_level(&mut self, mut data: Compound) -> Result<()> {
        version(&mut data)?;
        let next = dat(&Compound::from([("Data".into(), Tag::Compound(data))]))?;
        let path = self.root.join("level.dat");
        if let Some(old) = read(&path)? {
            let root = nbt::decode(&gunzip(&old)?, NamedFile)?;
            if !matches!(root.get("Data"), Some(Tag::Compound(_))) {
                return Err(Error::Nbt);
            }
            replace(&self.root.join("level.dat_old"), &old)?;
        }
        replace(&path, &next)
    }
    fn saved_path(&self, key: &str, create: bool) -> Result<PathBuf> {
        let (ns, path) = resource(key)?;
        let (dir, file) = match path.rsplit_once('/') {
            Some((prefix, name)) => (self.dir(&["data", ns, prefix], create)?, name),
            None => (self.dir(&["data", ns], create)?, path),
        };
        Ok(dir.join(format!("{file}.dat")))
    }
    pub fn write_saved_data(&mut self, key: &str, data: Compound) -> Result<()> {
        let mut root = Compound::from([("data".into(), Tag::Compound(data))]);
        version(&mut root)?;
        replace(&self.saved_path(key, true)?, &dat(&root)?)
    }
    pub fn read_saved_data(&self, key: &str) -> Result<Option<Compound>> {
        let Some(mut root) = read_dat(&self.saved_path(key, false)?)? else {
            return Ok(None);
        };
        match root.remove("data") {
            Some(Tag::Compound(c)) => Ok(Some(c)),
            _ => Err(Error::Nbt),
        }
    }
    fn json_path(&self, id: [u8; 16], kind: PlayerJson, create: bool) -> Result<PathBuf> {
        let name = match kind {
            PlayerJson::Advancements => "advancements",
            PlayerJson::Stats => "stats",
        };
        Ok(self
            .dir(&["players", name], create)?
            .join(format!("{}.json", uuid_name(id))))
    }
    pub fn write_player_json(
        &mut self,
        id: [u8; 16],
        kind: PlayerJson,
        bytes: &[u8],
    ) -> Result<()> {
        json::validate(bytes)?;
        replace(&self.json_path(id, kind, true)?, bytes)
    }
    pub fn read_player_json(&self, id: [u8; 16], kind: PlayerJson) -> Result<Option<Vec<u8>>> {
        let bytes = read(&self.json_path(id, kind, false)?)?;
        if let Some(b) = &bytes {
            json::validate(b)?
        }
        Ok(bytes)
    }
}
fn read_dat(path: &Path) -> Result<Option<Compound>> {
    read(path)?
        .map(|b| nbt::decode(&gunzip(&b)?, NamedFile))
        .transpose()
}
fn dat(root: &Compound) -> Result<Vec<u8>> {
    gzip(&nbt::encode(root, NamedFile)?)
}
fn version(c: &mut Compound) -> Result<()> {
    if let Some(v) = c.get("DataVersion") {
        if *v != Tag::Int(DATA_VERSION) {
            return Err(Error::Version);
        }
    }
    c.insert("DataVersion".into(), Tag::Int(DATA_VERSION));
    Ok(())
}

// OFD locks conflict with Java FileChannel's POSIX record locks. A normal
// flock(2) lock does not. The inherited open file description stays with us.
#[cfg(target_os = "linux")]
fn lock(file: &File) -> Result<()> {
    use std::process::{Command, Stdio};
    let status = Command::new("/usr/bin/flock")
        .args(["--fcntl", "-n", "-E", "42", "0"])
        .stdin(file.try_clone()?)
        .stderr(Stdio::null())
        .status();
    match status {
        Ok(s) if s.success() => return Ok(()),
        Ok(s) if s.code() == Some(42) => return Err(Error::Locked),
        _ => (),
    }
    // Older util-linux (including Ubuntu 24.04) lacks --fcntl. On x86-64,
    // request the same OFD lock via the system Python standard library.
    #[cfg(target_arch = "x86_64")]
    {
        let result = Command::new("/usr/bin/python3")
            .args([
                "-I",
                "-S",
                "-c",
                r#"
import fcntl, struct
try:
    fcntl.fcntl(0, fcntl.F_OFD_SETLK, struct.pack('@hhqqi4x', fcntl.F_WRLCK, 0, 0, 0, 0))
except (BlockingIOError, PermissionError):
    raise SystemExit(42)
"#,
            ])
            .stdin(file.try_clone()?)
            .status()?;
        if result.success() {
            return Ok(());
        }
        if result.code() == Some(42) {
            return Err(Error::Locked);
        }
    }
    Err(io::Error::from(io::ErrorKind::Unsupported).into())
}
#[cfg(windows)]
fn lock(_: &File) -> Result<()> {
    Ok(())
} // exclusive sharing mode at open
#[cfg(not(any(windows, target_os = "linux")))]
fn lock(_: &File) -> Result<()> {
    Err(io::Error::from(io::ErrorKind::Unsupported).into())
}
