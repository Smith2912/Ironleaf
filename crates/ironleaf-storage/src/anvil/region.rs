//! Region header and sector framing. Rebuild into a sibling file so a torn
//! record or header write cannot damage a previously published region.
use super::*;
use ironleaf_model::ChunkPos;
use ironleaf_wire::zlib::compress_zlib;
use std::{
    io::{Seek, SeekFrom},
    time::{SystemTime, UNIX_EPOCH},
};

const SECTOR: usize = 4096;
const HEADER: usize = 2 * SECTOR;
const MAX_SECTORS: usize = 2 + 1024 * 255;

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum RegionKind {
    Terrain,
    Entities,
    Poi,
}

struct Region {
    path: PathBuf,
    external: PathBuf,
    slot: usize,
    header: [u8; HEADER],
    file: Option<File>,
}
impl Region {
    fn open(dir: PathBuf, pos: ChunkPos) -> Result<Self> {
        let path = dir.join(format!(
            "r.{}.{}.mca",
            pos.x.div_euclid(32),
            pos.z.div_euclid(32)
        ));
        let external = dir.join(format!("c.{}.{}.mcc", pos.x, pos.z));
        let slot = 4 * (pos.x.rem_euclid(32) + 32 * pos.z.rem_euclid(32)) as usize;
        let mut region = Self {
            path,
            external,
            slot,
            header: [0; HEADER],
            file: None,
        };
        if regular(&region.path)? {
            let mut file = File::open(&region.path)?;
            let len = file.metadata()?.len();
            if len < HEADER as u64
                || len > (MAX_SECTORS * SECTOR) as u64
                || len % SECTOR as u64 != 0
            {
                return Err(Error::Region);
            }
            file.read_exact(&mut region.header)?;
            let mut used = vec![false; len as usize / SECTOR];
            for i in (0..SECTOR).step_by(4) {
                let (start, n) = region.location(i);
                if (start, n) == (0, 0) {
                    continue;
                }
                if start < 2
                    || n == 0
                    || start + n > used.len()
                    || used[start..start + n].contains(&true)
                {
                    return Err(Error::Region);
                }
                used[start..start + n].fill(true);
            }
            region.file = Some(file);
        }
        Ok(region)
    }
    fn location(&self, i: usize) -> (usize, usize) {
        let h = &self.header[i..i + 4];
        (
            u32::from_be_bytes([0, h[0], h[1], h[2]]) as usize,
            h[3] as usize,
        )
    }
    fn record(&mut self) -> Result<Option<(u8, Vec<u8>)>> {
        let (start, n) = self.location(self.slot);
        if n == 0 {
            return Ok(None);
        }
        let file = self.file.as_mut().ok_or(Error::Region)?;
        file.seek(SeekFrom::Start((start * SECTOR) as u64))?;
        let mut len = [0; 4];
        file.read_exact(&mut len)?;
        let length = u32::from_be_bytes(len) as usize;
        if length == 0 || length > n * SECTOR - 4 {
            return Err(Error::Region);
        }
        let mut id = [0];
        file.read_exact(&mut id)?;
        let bytes = if id[0] & 128 != 0 {
            if length != 1 {
                return Err(Error::Region);
            }
            read(&self.external)?.ok_or(Error::Region)?
        } else {
            let mut bytes = vec![0; length - 1];
            file.read_exact(&mut bytes)?;
            bytes
        };
        Ok(Some((id[0], bytes)))
    }
    fn publish(mut self, kind: RegionKind, pos: ChunkPos, data: Option<&[u8]>) -> Result<()> {
        let old = self.record()?;
        if old.is_none() && data.is_none() {
            return Ok(());
        }
        if let Some((id, bytes)) = &old {
            let mut current = decode_record(kind, pos, *id, bytes)?;
            version(&mut current)?;
        }
        let was_external = old.as_ref().is_some_and(|(id, _)| id & 128 != 0);
        let external = data.is_some_and(|b| b.len() + 5 > 255 * SECTOR);
        if external
            && (!was_external && regular(&self.external)?
                || was_external && old.as_ref().is_some_and(|(id, _)| *id != 130))
        {
            // Never overwrite an orphan or change the codec under an existing pointer.
            return Err(Error::Region);
        }
        let mut header = self.header;
        let mut next = 2;
        atomic(&self.path.clone(), |out| {
            out.seek(SeekFrom::Start(HEADER as u64))?;
            for i in (0..SECTOR).step_by(4) {
                let (start, n) = self.location(i);
                if i == self.slot || n == 0 {
                    continue;
                }
                let file = self.file.as_mut().ok_or(Error::Region)?;
                file.seek(SeekFrom::Start((start * SECTOR) as u64))?;
                let size = (n * SECTOR) as u64;
                if io::copy(&mut file.take(size), out)? != size {
                    return Err(Error::Region);
                }
                header[i..i + 4].copy_from_slice(&(((next as u32) << 8) | n as u32).to_be_bytes());
                next += n;
            }
            let (location, time) = if let Some(bytes) = data {
                let (payload, id) = if external { (&[][..], 130) } else { (bytes, 2) };
                let sectors = (payload.len() + 5).div_ceil(SECTOR);
                out.write_all(&((payload.len() + 1) as u32).to_be_bytes())?;
                out.write_all(&[id])?;
                out.write_all(payload)?;
                out.set_len(((next + sectors) * SECTOR) as u64)?;
                let time = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_err(|_| Error::Region)?
                    .as_secs() as u32;
                (((next as u32) << 8) | sectors as u32, time)
            } else {
                (0, 0)
            };
            let i = self.slot;
            header[i..i + 4].copy_from_slice(&location.to_be_bytes());
            header[i + SECTOR..i + SECTOR + 4].copy_from_slice(&time.to_be_bytes());
            out.rewind()?;
            out.write_all(&header)?;
            if let Some(bytes) = data.filter(|_| external) {
                replace(&self.external, bytes)?
            }
            Ok(())
        })?;
        if was_external && !external {
            fs::remove_file(self.external)?
        }
        Ok(())
    }
}

fn identity(kind: RegionKind, pos: ChunkPos, c: &Compound) -> Result<()> {
    let valid = match kind {
        RegionKind::Terrain => {
            c.get("xPos") == Some(&Tag::Int(pos.x)) && c.get("zPos") == Some(&Tag::Int(pos.z))
        }
        RegionKind::Entities => matches!(c.get("Position"),Some(Tag::Ints(p)) if p==&[pos.x,pos.z]),
        RegionKind::Poi => true,
    };
    if !valid {
        return Err(Error::Coordinate);
    }
    Ok(())
}
fn decode_record(kind: RegionKind, pos: ChunkPos, id: u8, bytes: &[u8]) -> Result<Compound> {
    let root = nbt::decode(&compression::inflate(id & 127, bytes)?, NamedFile)?;
    identity(kind, pos, &root)?;
    Ok(root)
}

/// Read a terrain chunk from a trusted, immutable copy of a dimension's
/// region directory. No session lock is created. Never use on a live world.
pub fn read_terrain_snapshot(
    dir: &Path,
    pos: ChunkPos,
) -> Result<Option<chunk::SerializableChunkData>> {
    if !fs::symlink_metadata(dir)?.is_dir() {
        return Err(Error::Path);
    }
    let Some((id, bytes)) = Region::open(dir.to_owned(), pos)?.record()? else {
        return Ok(None);
    };
    let root = decode_record(RegionKind::Terrain, pos, id, &bytes)?;
    chunk::SerializableChunkData::from_nbt(root).map(Some)
}

impl AnvilStore {
    fn region(&self, dim: &str, kind: RegionKind, pos: ChunkPos, create: bool) -> Result<Region> {
        let (ns, path) = resource(dim)?;
        let dir = match kind {
            RegionKind::Terrain => "region",
            RegionKind::Entities => "entities",
            RegionKind::Poi => "poi",
        };
        Region::open(self.dir(&["dimensions", ns, path, dir], create)?, pos)
    }
    pub fn read_region(
        &self,
        dim: &str,
        kind: RegionKind,
        pos: ChunkPos,
    ) -> Result<Option<Compound>> {
        let Some((id, bytes)) = self.region(dim, kind, pos, false)?.record()? else {
            return Ok(None);
        };
        Ok(Some(decode_record(kind, pos, id, &bytes)?))
    }
    pub fn write_region(
        &mut self,
        dim: &str,
        kind: RegionKind,
        pos: ChunkPos,
        mut root: Compound,
    ) -> Result<()> {
        identity(kind, pos, &root)?;
        version(&mut root)?;
        let z = compress_zlib(&nbt::encode(&root, NamedFile)?).map_err(|_| Error::Compression)?;
        self.region(dim, kind, pos, true)?
            .publish(kind, pos, Some(&z))
    }
    pub fn delete_region_record(
        &mut self,
        dim: &str,
        kind: RegionKind,
        pos: ChunkPos,
    ) -> Result<()> {
        self.region(dim, kind, pos, false)?.publish(kind, pos, None)
    }
}
