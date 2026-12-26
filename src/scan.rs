use crate::log::{debug, error, info, trace};
#[cfg(feature = "log")]
use crate::util::{Bytes, throughput};
use crate::util::{DeepDiff, Diff, ZipMapValue, zip_map_ref};
#[cfg(feature = "serde")]
use crate::util::{deserialize_hash, serialize_hash};
use blake3::Hasher;
#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::{self, DirEntry, File};
use std::io;
#[cfg(feature = "tui")]
use std::ops::AddAssign;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
#[cfg(feature = "log")]
use std::time::Instant;
use std::time::SystemTime;

pub type ResultStr<T> = Result<T, String>;

#[derive(Debug)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Scan {
    map: HashMap<OsString, ScanEntryWrapper>,
}

type ScanEntryWrapper = ResultStr<(Metadata, ResultStr<ScanEntry>)>;

#[derive(Debug)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
enum ScanEntry {
    Directory(Scan),
    File(ScanFile),
    Other,
}

#[derive(Debug, Clone, Copy)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Metadata {
    pub len: u64,
    pub mode: u32,
    symlink: bool,
    pub modified: Option<SystemTime>,
    pub accessed: Option<SystemTime>,
    pub created: Option<SystemTime>,
}

#[derive(Debug, Clone, Copy)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
struct ScanFile {
    #[cfg_attr(feature = "serde", serde(serialize_with = "serialize_hash"))]
    #[cfg_attr(feature = "serde", serde(deserialize_with = "deserialize_hash"))]
    blake3: blake3::Hash,
}

pub fn scan(dir: &Path) -> ResultStr<(u64, u64, Scan)> {
    #[cfg(feature = "log")]
    let start = Instant::now();

    info!("scanning directory: {dir:?}");
    let entries: Vec<DirEntry> = fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(|entry| match entry {
            Err(e) => {
                error!("failed to read a directory entry: {e:?}");
                None
            }
            Ok(entry) => Some(entry),
        })
        .collect();
    debug!("directory contains {} entries: {dir:?}", entries.len());

    let mut total_bytes = 0;
    let mut total_files = 0;
    let map = entries
        .into_iter()
        .map(|entry| {
            let name = entry.file_name();
            trace!("inspecting entry: {name:?}");
            let metadata = match entry.metadata() {
                Ok(metadata) => metadata,
                Err(e) => {
                    error!("failed to read metadata for entry: {name:?}");
                    return (name, Err(e.to_string()));
                }
            };

            let meta = Metadata {
                len: metadata.len(),
                mode: metadata.mode(),
                symlink: metadata.is_symlink(),
                modified: metadata.modified().ok(),
                accessed: metadata.accessed().ok(),
                created: metadata.created().ok(),
            };
            trace!("entry metadata: {meta:?}");

            let scan_entry = if metadata.is_dir() {
                scan(&entry.path()).map(|(bytes, files, d)| {
                    total_bytes += bytes;
                    total_files += files;
                    ScanEntry::Directory(d)
                })
            } else if metadata.is_file() {
                total_files += 1;
                hash_file(&entry.path()).map(|(bytes, blake3)| {
                    total_bytes += bytes;
                    ScanEntry::File(ScanFile { blake3 })
                })
            } else {
                Ok(ScanEntry::Other)
            };
            (name, Ok((meta, scan_entry)))
        })
        .collect();

    #[cfg(feature = "log")]
    let duration = start.elapsed();
    #[cfg(feature = "log")]
    let speed = throughput(total_bytes, duration);
    info!(
        "scanned directory of {:?} in {total_files} files in {duration:?} ({speed:?}/s): {dir:?}",
        Bytes(total_bytes)
    );
    Ok((total_bytes, total_files, Scan { map }))
}

fn hash_file(file: &Path) -> ResultStr<(u64, blake3::Hash)> {
    #[cfg(feature = "log")]
    let start = Instant::now();

    let mut f = File::open(file).map_err(|e| e.to_string())?;
    let mut hasher = Hasher::new();
    let bytes = io::copy(&mut f, &mut hasher).map_err(|e| e.to_string())?;
    let hash = hasher.finalize();

    #[cfg(feature = "log")]
    let duration = start.elapsed();
    #[cfg(feature = "log")]
    let speed = throughput(bytes, duration);
    trace!(
        "hashed file of {:?} in {duration:?} ({speed:?}/s): {file:?} -> h = {}",
        Bytes(bytes),
        hash.to_hex()
    );
    Ok((bytes, hash))
}

#[derive(Debug)]
pub struct DiffOptions {
    /// Compare modification times.
    pub modified: bool,
    /// Compare access times.
    pub accessed: bool,
    /// Compare creation times.
    pub created: bool,
    /// Compare lengths.
    pub lengths: bool,
}

#[derive(Debug)]
pub struct ScanDiff<'a> {
    added: HashMap<&'a OsString, &'a ScanEntryWrapper>,
    removed: HashMap<&'a OsString, &'a ScanEntryWrapper>,
    modified: HashMap<
        &'a OsString,
        DeepDiff<&'a ScanEntryWrapper, (MetadataDiff, ScanEntryDiffWrapper<'a>)>,
    >,
}

impl ScanDiff<'_> {
    fn is_same(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.modified.is_empty()
    }
}

impl Scan {
    pub fn diff<'a>(&'a self, other: &'a Self, options: &DiffOptions) -> ScanDiff<'a> {
        let mut added = HashMap::new();
        let mut removed = HashMap::new();
        let mut modified = HashMap::new();

        for (k, v) in zip_map_ref(&self.map, &other.map) {
            match v {
                ZipMapValue::Added(v) => {
                    added.insert(k, v);
                }
                ZipMapValue::Removed(v) => {
                    removed.insert(k, v);
                }
                ZipMapValue::Both(left, right) => {
                    let diff = match (left, right) {
                        (Ok(_), Err(_)) | (Err(_), Ok(_)) | (Err(_), Err(_)) => {
                            DeepDiff::Different { left, right }
                        }
                        (Ok(v), Ok(w)) => match (&v.1, &w.1) {
                            (Ok(_), Err(_)) | (Err(_), Ok(_)) | (Err(_), Err(_)) => {
                                DeepDiff::Different { left, right }
                            }
                            (Ok(a), Ok(b)) => {
                                let meta_diff = v.0.diff(w.0, options);
                                let entry_diff = a.diff(b, options);
                                if meta_diff.is_same() && entry_diff.is_same() {
                                    DeepDiff::Same
                                } else {
                                    DeepDiff::Deeper((meta_diff, entry_diff))
                                }
                            }
                        },
                    };
                    if !diff.is_same() {
                        modified.insert(k, diff);
                    }
                }
            }
        }

        ScanDiff {
            added,
            removed,
            modified,
        }
    }
}

#[derive(Debug)]
#[expect(dead_code)]
enum ScanEntryDiff<'a> {
    Directory(&'a Scan),
    File(ScanFile),
    Other,
}

type ScanEntryDiffWrapper<'a> = DeepDiff<ScanEntryDiff<'a>, ScanDiff<'a>>;

impl ScanEntry {
    fn diff<'a>(&'a self, other: &'a Self, options: &DiffOptions) -> ScanEntryDiffWrapper<'a> {
        match (self, other) {
            (ScanEntry::Other, ScanEntry::Other) => DeepDiff::Same,
            (ScanEntry::Other, ScanEntry::File(f)) => DeepDiff::Different {
                left: ScanEntryDiff::Other,
                right: ScanEntryDiff::File(*f),
            },
            (ScanEntry::File(f), ScanEntry::Other) => DeepDiff::Different {
                left: ScanEntryDiff::File(*f),
                right: ScanEntryDiff::Other,
            },
            (ScanEntry::Other, ScanEntry::Directory(d)) => DeepDiff::Different {
                left: ScanEntryDiff::Other,
                right: ScanEntryDiff::Directory(d),
            },
            (ScanEntry::Directory(d), ScanEntry::Other) => DeepDiff::Different {
                left: ScanEntryDiff::Directory(d),
                right: ScanEntryDiff::Other,
            },
            (ScanEntry::File(f), ScanEntry::File(g)) => f
                .diff(*g)
                .map(|blake3| ScanEntryDiff::File(ScanFile { blake3 }))
                .deeper(),
            (ScanEntry::File(f), ScanEntry::Directory(d)) => DeepDiff::Different {
                left: ScanEntryDiff::File(*f),
                right: ScanEntryDiff::Directory(d),
            },
            (ScanEntry::Directory(d), ScanEntry::File(f)) => DeepDiff::Different {
                left: ScanEntryDiff::Directory(d),
                right: ScanEntryDiff::File(*f),
            },
            (ScanEntry::Directory(d), ScanEntry::Directory(e)) => {
                let diff = d.diff(e, options);
                if diff.is_same() {
                    DeepDiff::Same
                } else {
                    DeepDiff::Deeper(diff)
                }
            }
        }
    }
}

#[derive(Debug)]
struct MetadataDiff {
    len: Diff<u64>,
    mode: Diff<u32>,
    symlink: Diff<bool>,
    modified: Diff<Option<SystemTime>>,
    accessed: Diff<Option<SystemTime>>,
    created: Diff<Option<SystemTime>>,
}

impl MetadataDiff {
    fn is_same(&self) -> bool {
        self.len.is_same()
            && self.mode.is_same()
            && self.symlink.is_same()
            && self.modified.is_same()
            && self.accessed.is_same()
            && self.created.is_same()
    }
}

impl Metadata {
    fn diff(self, other: Self, options: &DiffOptions) -> MetadataDiff {
        MetadataDiff {
            len: if options.lengths {
                Diff::new(self.len, other.len)
            } else {
                Diff::Same
            },
            mode: Diff::new(self.mode, other.mode),
            symlink: Diff::new(self.symlink, other.symlink),
            modified: if options.modified {
                Diff::new(self.modified, other.modified)
            } else {
                Diff::Same
            },
            accessed: if options.accessed {
                Diff::new(self.accessed, other.accessed)
            } else {
                Diff::Same
            },
            created: if options.created {
                Diff::new(self.created, other.created)
            } else {
                Diff::Same
            },
        }
    }
}

type ScanFileDiff = Diff<blake3::Hash>;

impl ScanFile {
    fn diff(self, other: Self) -> ScanFileDiff {
        Diff::new(self.blake3, other.blake3)
    }
}

#[cfg(feature = "tui")]
pub struct ExpandedScan {
    pub map: HashMap<OsString, ExpandedScanEntryWrapper>,
}

#[cfg(feature = "tui")]
type ExpandedScanEntryWrapper = ResultStr<(Metadata, Summary, ResultStr<ExpandedScanEntry>)>;

#[cfg(feature = "tui")]
pub enum ExpandedScanEntry {
    Directory(ExpandedScan),
    File,
    Other,
}

#[cfg(feature = "tui")]
#[derive(Default)]
pub struct Summary {
    pub total_bytes: u64,
    pub total_files: u64,
}

#[cfg(feature = "tui")]
impl From<&Metadata> for Summary {
    fn from(metadata: &Metadata) -> Self {
        Self {
            total_bytes: metadata.len,
            total_files: 1,
        }
    }
}

#[cfg(feature = "tui")]
impl AddAssign<&Self> for Summary {
    fn add_assign(&mut self, other: &Self) {
        self.total_bytes += other.total_bytes;
        self.total_files += other.total_files;
    }
}

#[cfg(feature = "tui")]
impl Scan {
    pub fn expand(&self) -> (ExpandedScan, Summary) {
        let mut total = Summary::default();
        let scan = ExpandedScan {
            map: self
                .map
                .iter()
                .map(|(k, v)| {
                    (
                        k.clone(),
                        match v {
                            Ok((metadata, entry)) => {
                                let (entry, summary) = match entry {
                                    Ok(entry) => {
                                        let (entry, summary) = entry.expand(metadata);
                                        (Ok(entry), summary)
                                    }
                                    Err(e) => (Err(e.clone()), Summary::default()),
                                };
                                total += &summary;
                                Ok((*metadata, summary, entry))
                            }
                            Err(e) => Err(e.clone()),
                        },
                    )
                })
                .collect(),
        };
        (scan, total)
    }
}

#[cfg(feature = "tui")]
impl ScanEntry {
    pub fn expand(&self, metadata: &Metadata) -> (ExpandedScanEntry, Summary) {
        match self {
            ScanEntry::Directory(scan) => {
                let (scan, summary) = scan.expand();
                (ExpandedScanEntry::Directory(scan), summary)
            }
            ScanEntry::File(_) => (ExpandedScanEntry::File, Summary::from(metadata)),
            ScanEntry::Other => (ExpandedScanEntry::Other, Summary::from(metadata)),
        }
    }
}
