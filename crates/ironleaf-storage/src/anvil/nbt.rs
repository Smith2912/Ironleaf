//! Owned disk compounds. Validate the complete input before allocating the tree.
use super::{Error, MAX_BYTES, Result};
use ironleaf_nbt::{
    NbtLimits, RootMode,
    text::{Mutf8Limits, ValidationMode, validate_mutf8},
    text_write::{encode_prefixed_mutf8, encoded_length},
    views::{ValueView as V, view_exact},
};
use std::collections::BTreeMap;

const LIMITS: NbtLimits = NbtLimits {
    maximum_bytes: MAX_BYTES,
    maximum_depth: 48,
    maximum_tags: 262144,
    maximum_collection_length: MAX_BYTES,
    maximum_string_bytes: 65535,
};
const TEXT: Mutf8Limits = Mutf8Limits {
    maximum_bytes: 65535,
    maximum_utf16_units: 65535,
};

pub type Compound = BTreeMap<String, Tag>;

#[derive(Debug, Clone, PartialEq)]
pub enum Tag {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    Bytes(Vec<u8>),
    String(String),
    List(u8, Vec<Tag>),
    Compound(Compound),
    Ints(Vec<i32>),
    Longs(Vec<i64>),
}

fn string(bytes: &[u8]) -> Result<String> {
    validate_mutf8(bytes, TEXT, ValidationMode::DataInputCompatible)
        .map_err(|_| Error::Nbt)?
        .scalars()
        .collect::<std::result::Result<_, _>>()
        .map_err(|_| Error::Nbt)
}

impl Tag {
    fn from_view(v: V<'_>) -> Result<Self> {
        Ok(match v {
            V::Byte(v) => Self::Byte(v),
            V::Short(v) => Self::Short(v),
            V::Int(v) => Self::Int(v),
            V::Long(v) => Self::Long(v),
            V::FloatBits(v) => Self::Float(f32::from_bits(v)),
            V::DoubleBits(v) => Self::Double(f64::from_bits(v)),
            V::ByteArray(v) => Self::Bytes(v.to_vec()),
            V::String(v) => Self::String(string(v)?),
            V::IntArray(v) => Self::Ints(
                v.iter()
                    .collect::<std::result::Result<_, _>>()
                    .map_err(|_| Error::Nbt)?,
            ),
            V::LongArray(v) => Self::Longs(
                v.iter()
                    .collect::<std::result::Result<_, _>>()
                    .map_err(|_| Error::Nbt)?,
            ),
            V::List(v) => Self::List(
                v.element_tag(),
                v.iter()
                    .map(|e| Self::from_view(e.map_err(|_| Error::Nbt)?))
                    .collect::<Result<_>>()?,
            ),
            V::Compound(v) => {
                let mut map = Compound::new();
                for field in v.entries() {
                    let e = field.map_err(|_| Error::Nbt)?;
                    if map
                        .insert(string(e.name)?, Self::from_view(e.value)?)
                        .is_some()
                    {
                        return Err(Error::Nbt);
                    }
                }
                Self::Compound(map)
            }
        })
    }
    pub(super) fn id(&self) -> u8 {
        match self {
            Self::Byte(_) => 1,
            Self::Short(_) => 2,
            Self::Int(_) => 3,
            Self::Long(_) => 4,
            Self::Float(_) => 5,
            Self::Double(_) => 6,
            Self::Bytes(_) => 7,
            Self::String(_) => 8,
            Self::List(..) => 9,
            Self::Compound(_) => 10,
            Self::Ints(_) => 11,
            Self::Longs(_) => 12,
        }
    }
    pub fn compound(&self) -> Result<&Compound> {
        if let Self::Compound(v) = self {
            Ok(v)
        } else {
            Err(Error::Nbt)
        }
    }
    pub fn list(&self) -> Result<&[Tag]> {
        if let Self::List(_, v) = self {
            Ok(v)
        } else {
            Err(Error::Nbt)
        }
    }
    pub fn string(&self) -> Result<&str> {
        if let Self::String(v) = self {
            Ok(v)
        } else {
            Err(Error::Nbt)
        }
    }
    pub fn int(&self) -> Result<i32> {
        match self {
            Self::Byte(v) => Ok((*v).into()),
            Self::Short(v) => Ok((*v).into()),
            Self::Int(v) => Ok(*v),
            _ => Err(Error::Nbt),
        }
    }
    pub fn float(&self) -> Result<f32> {
        match self {
            Self::Float(v) if v.is_finite() => Ok(*v),
            _ => Err(Error::Nbt),
        }
    }
}

pub fn decode(bytes: &[u8], mode: RootMode) -> Result<Compound> {
    let root = view_exact(bytes, mode, LIMITS).map_err(|_| Error::Nbt)?;
    match Tag::from_view(root.value)? {
        Tag::Compound(c) => Ok(c),
        _ => Err(Error::Nbt),
    }
}

struct Encoder {
    out: Vec<u8>,
    tags: usize,
}
impl Encoder {
    fn reserve(&mut self, n: usize) -> Result<()> {
        if n > MAX_BYTES - self.out.len() {
            return Err(Error::Limit);
        }
        self.out.try_reserve(n).map_err(|_| Error::Limit)
    }
    fn put(&mut self, bytes: &[u8]) -> Result<()> {
        self.reserve(bytes.len())?;
        self.out.extend_from_slice(bytes);
        Ok(())
    }
    fn text(&mut self, s: &str) -> Result<()> {
        if s.len() > 65535 {
            return Err(Error::Limit);
        }
        let units: Vec<_> = s.encode_utf16().collect();
        let n = encoded_length(&units, TEXT).map_err(|_| Error::Limit)? + 2;
        self.reserve(n)?;
        let start = self.out.len();
        self.out.resize(start + n, 0);
        encode_prefixed_mutf8(&units, TEXT, &mut self.out[start..]).map_err(|_| Error::Nbt)?;
        Ok(())
    }
    fn len(&mut self, n: usize) -> Result<()> {
        if n > LIMITS.maximum_collection_length {
            return Err(Error::Limit);
        }
        self.put(&(n as i32).to_be_bytes())
    }
    fn compound(&mut self, c: &Compound, depth: usize) -> Result<()> {
        for (key, value) in c {
            self.put(&[value.id()])?;
            self.text(key)?;
            self.payload(value, depth + 1)?
        }
        self.put(&[0])
    }
    fn payload(&mut self, v: &Tag, depth: usize) -> Result<()> {
        self.tags += 1;
        if depth > LIMITS.maximum_depth || self.tags > LIMITS.maximum_tags {
            return Err(Error::Limit);
        }
        match v {
            Tag::Byte(v) => self.put(&v.to_be_bytes()),
            Tag::Short(v) => self.put(&v.to_be_bytes()),
            Tag::Int(v) => self.put(&v.to_be_bytes()),
            Tag::Long(v) => self.put(&v.to_be_bytes()),
            Tag::Float(v) => self.put(&v.to_be_bytes()),
            Tag::Double(v) => self.put(&v.to_be_bytes()),
            Tag::String(v) => self.text(v),
            Tag::Bytes(v) => {
                self.len(v.len())?;
                self.put(v)
            }
            Tag::Ints(v) => {
                self.len(v.len())?;
                for i in v {
                    self.put(&i.to_be_bytes())?
                }
                Ok(())
            }
            Tag::Longs(v) => {
                self.len(v.len())?;
                for i in v {
                    self.put(&i.to_be_bytes())?
                }
                Ok(())
            }
            Tag::Compound(v) => self.compound(v, depth),
            Tag::List(id, v) => {
                if *id > 12 {
                    return Err(Error::Nbt);
                }
                self.put(&[*id])?;
                self.len(v.len())?;
                for i in v {
                    if i.id() != *id {
                        return Err(Error::Nbt);
                    }
                    self.payload(i, depth + 1)?
                }
                Ok(())
            }
        }
    }
}

pub fn encode(c: &Compound, mode: RootMode) -> Result<Vec<u8>> {
    let mut e = Encoder {
        out: vec![10],
        tags: 1,
    };
    if mode == RootMode::NamedFile {
        e.put(&[0, 0])?
    }
    e.compound(c, 1)?;
    Ok(e.out)
}

pub(super) trait Fields {
    fn field(&self, k: &str) -> Result<&Tag>;
    fn number(&self, k: &str, default: i32) -> Result<i32>;
    fn real(&self, k: &str, default: f32) -> Result<f32>;
}
impl Fields for Compound {
    fn field(&self, k: &str) -> Result<&Tag> {
        self.get(k).ok_or(Error::Nbt)
    }
    fn number(&self, k: &str, default: i32) -> Result<i32> {
        self.get(k).map_or(Ok(default), Tag::int)
    }
    fn real(&self, k: &str, default: f32) -> Result<f32> {
        self.get(k).map_or(Ok(default), Tag::float)
    }
}
