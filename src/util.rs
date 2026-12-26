#[cfg(feature = "serde")]
use serde::de::{Error, Unexpected, Visitor};
#[cfg(feature = "serde")]
use serde::{Deserializer, Serializer};
use std::collections::{HashMap, hash_map};
use std::fmt::Debug;
use std::hash::Hash;
#[cfg(feature = "log")]
use std::time::Duration;

#[derive(Debug)]
pub enum Diff<T> {
    Same,
    Different { left: T, right: T },
}

impl<T: PartialEq> Diff<T> {
    pub fn new(left: T, right: T) -> Self {
        if left == right {
            Self::Same
        } else {
            Self::Different { left, right }
        }
    }
}

impl<T> Diff<T> {
    pub fn is_same(&self) -> bool {
        matches!(self, Self::Same)
    }

    pub fn map<U>(self, f: impl Fn(T) -> U) -> Diff<U> {
        match self {
            Diff::Same => Diff::Same,
            Diff::Different { left, right } => Diff::Different {
                left: f(left),
                right: f(right),
            },
        }
    }

    pub fn deeper<U>(self) -> DeepDiff<T, U> {
        match self {
            Diff::Same => DeepDiff::Same,
            Diff::Different { left, right } => DeepDiff::Different { left, right },
        }
    }
}

#[derive(Debug)]
#[expect(dead_code)]
pub enum DeepDiff<T, U> {
    Same,
    Different { left: T, right: T },
    Deeper(U),
}

impl<T, U> DeepDiff<T, U> {
    pub fn is_same(&self) -> bool {
        matches!(self, Self::Same)
    }
}

pub enum ZipMapValue<V> {
    Added(V),
    Removed(V),
    Both(V, V),
}

pub fn zip_map_ref<'a, K, V>(
    left: &'a HashMap<K, V>,
    right: &'a HashMap<K, V>,
) -> impl Iterator<Item = (&'a K, ZipMapValue<&'a V>)>
where
    K: Eq + Hash,
{
    ZipMapRef::Left {
        left,
        right,
        iter: left.iter(),
    }
}

enum ZipMapRef<'a, K, V> {
    Left {
        left: &'a HashMap<K, V>,
        right: &'a HashMap<K, V>,
        iter: hash_map::Iter<'a, K, V>,
    },
    Right {
        left: &'a HashMap<K, V>,
        iter: hash_map::Iter<'a, K, V>,
    },
}

impl<'a, K, V> Iterator for ZipMapRef<'a, K, V>
where
    K: Eq + Hash,
{
    type Item = (&'a K, ZipMapValue<&'a V>);

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            ZipMapRef::Left { left, right, iter } => match iter.next() {
                Some((k, v)) => {
                    let zipv = match right.get(k) {
                        None => ZipMapValue::Removed(v),
                        Some(w) => ZipMapValue::Both(v, w),
                    };
                    Some((k, zipv))
                }
                None => {
                    *self = ZipMapRef::Right {
                        left,
                        iter: right.iter(),
                    };
                    self.next()
                }
            },
            ZipMapRef::Right { left, iter } => {
                for (k, v) in iter {
                    match left.get(k) {
                        None => return Some((k, ZipMapValue::Added(v))),
                        Some(_) => continue,
                    }
                }
                None
            }
        }
    }
}

#[cfg(feature = "log")]
pub fn throughput(bytes: u64, duration: Duration) -> Bytes<u64> {
    Bytes((bytes as f64 / duration.as_secs_f64()) as u64)
}

#[cfg(any(feature = "log", feature = "tui"))]
pub struct Bytes<T>(pub T);

#[cfg(any(feature = "log", feature = "tui"))]
impl Debug for Bytes<u64> {
    #[expect(non_upper_case_globals)]
    fn fmt(&self, fmt: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        const KiB: u64 = 1024;
        const MiB: u64 = 1024 * KiB;
        const GiB: u64 = 1024 * MiB;
        const TiB: u64 = 1024 * GiB;
        const PiB: u64 = 1024 * TiB;
        const EiB: u64 = 1024 * PiB;

        if self.0 < 1000 {
            write!(fmt, "{} B", self.0)
        } else if self.0 < 10 * KiB {
            write!(fmt, "{:.2} KiB", self.0 as f64 / KiB as f64)
        } else if self.0 < 100 * KiB {
            write!(fmt, "{:.1} KiB", self.0 as f64 / KiB as f64)
        } else if self.0 < 1000 * KiB {
            write!(fmt, "{:.0} KiB", self.0 as f64 / KiB as f64)
        } else if self.0 < 10 * MiB {
            write!(fmt, "{:.2} MiB", self.0 as f64 / MiB as f64)
        } else if self.0 < 100 * MiB {
            write!(fmt, "{:.1} MiB", self.0 as f64 / MiB as f64)
        } else if self.0 < 1000 * MiB {
            write!(fmt, "{:.0} MiB", self.0 as f64 / MiB as f64)
        } else if self.0 < 10 * GiB {
            write!(fmt, "{:.2} GiB", self.0 as f64 / GiB as f64)
        } else if self.0 < 100 * GiB {
            write!(fmt, "{:.1} GiB", self.0 as f64 / GiB as f64)
        } else if self.0 < 1_000 * GiB {
            write!(fmt, "{:.0} GiB", self.0 as f64 / GiB as f64)
        } else if self.0 < 10 * TiB {
            write!(fmt, "{:.2} TiB", self.0 as f64 / TiB as f64)
        } else if self.0 < 100 * TiB {
            write!(fmt, "{:.1} TiB", self.0 as f64 / TiB as f64)
        } else if self.0 < 1_000 * TiB {
            write!(fmt, "{:.0} TiB", self.0 as f64 / TiB as f64)
        } else if self.0 < 10 * PiB {
            write!(fmt, "{:.2} PiB", self.0 as f64 / PiB as f64)
        } else if self.0 < 100 * PiB {
            write!(fmt, "{:.1} PiB", self.0 as f64 / PiB as f64)
        } else if self.0 < 1_000 * PiB {
            write!(fmt, "{:.0} PiB", self.0 as f64 / PiB as f64)
        } else if self.0 < 10 * EiB {
            write!(fmt, "{:.2} EiB", self.0 as f64 / EiB as f64)
        } else {
            write!(fmt, "{:.1} EiB", self.0 as f64 / EiB as f64)
        }
    }
}

#[cfg(feature = "serde")]
pub fn serialize_hash<S>(hash: &blake3::Hash, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    serializer.serialize_bytes(hash.as_bytes())
}

#[cfg(feature = "serde")]
pub fn deserialize_hash<'de, D>(deserializer: D) -> Result<blake3::Hash, D::Error>
where
    D: Deserializer<'de>,
{
    let bytes = deserializer.deserialize_bytes(HashBytesVisitor)?;
    Ok(blake3::Hash::from_bytes(bytes))
}

#[cfg(feature = "serde")]
struct HashBytesVisitor;

#[cfg(feature = "serde")]
impl<'de> Visitor<'de> for HashBytesVisitor {
    type Value = [u8; 32];

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("32 bytes")
    }

    fn visit_bytes<E>(self, v: &[u8]) -> Result<Self::Value, E>
    where
        E: Error,
    {
        v.try_into()
            .map_err(|_| Error::invalid_value(Unexpected::Bytes(v), &self))
    }
}
