//! Reader for Valve VPK packages (versions 1 and 2).
//!
//! A package is a `*_dir.vpk` file with the directory tree (and sometimes small files inline)
//! plus numbered archives `*_NNN.vpk` that hold the file data.
//! Format reference: ValveResourceFormat (`ValvePak`) and the Valve Developer Wiki.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use super::ExtractError;

const SIGNATURE: u32 = 0x55AA_1234;
/// Archive index meaning "the data follows the tree inside the `_dir.vpk` itself".
const DIR_ARCHIVE: u16 = 0x7FFF;
const ENTRY_TERMINATOR: u16 = 0xFFFF;

#[derive(Debug, Clone)]
struct Entry {
    crc: u32,
    preload: Vec<u8>,
    archive: u16,
    offset: u32,
    length: u32,
}

#[derive(Debug)]
pub struct Vpk {
    dir_path: PathBuf,
    /// Offset of the embedded data section inside the dir file (header + tree).
    data_start: u64,
    entries: HashMap<String, Entry>,
}

impl Vpk {
    pub fn open(dir_path: &Path) -> Result<Self, ExtractError> {
        let data = std::fs::read(dir_path)
            .map_err(|e| ExtractError::io(format!("reading {}", dir_path.display()), e))?;
        Self::parse(dir_path.to_path_buf(), &data)
    }

    fn parse(dir_path: PathBuf, data: &[u8]) -> Result<Self, ExtractError> {
        let mut r = Cursor { data, pos: 0 };
        if r.u32()? != SIGNATURE {
            return Err(ExtractError::format("VPK", "bad signature"));
        }
        let version = r.u32()?;
        let tree_size = r.u32()? as usize;
        let header_size = match version {
            1 => 12,
            2 => 28,
            v => {
                return Err(ExtractError::format(
                    "VPK",
                    format!("unsupported version {v}"),
                ));
            }
        };
        r.pos = header_size;
        let tree_end = header_size + tree_size;
        if tree_end > data.len() {
            return Err(ExtractError::format("VPK", "tree is larger than the file"));
        }

        let mut entries = HashMap::new();
        loop {
            let ext = r.cstr()?;
            if ext.is_empty() {
                break;
            }
            loop {
                let dir = r.cstr()?;
                if dir.is_empty() {
                    break;
                }
                loop {
                    let name = r.cstr()?;
                    if name.is_empty() {
                        break;
                    }
                    let crc = r.u32()?;
                    let preload_len = r.u16()? as usize;
                    let archive = r.u16()?;
                    let offset = r.u32()?;
                    let length = r.u32()?;
                    if r.u16()? != ENTRY_TERMINATOR {
                        return Err(ExtractError::format("VPK", "bad entry terminator"));
                    }
                    let preload = r.bytes(preload_len)?.to_vec();
                    // A single space stands for "no folder" / "no extension"
                    let mut path = String::new();
                    if dir != " " {
                        path.push_str(&dir);
                        path.push('/');
                    }
                    path.push_str(&name);
                    if ext != " " {
                        path.push('.');
                        path.push_str(&ext);
                    }
                    entries.insert(
                        path.to_ascii_lowercase(),
                        Entry {
                            crc,
                            preload,
                            archive,
                            offset,
                            length,
                        },
                    );
                }
            }
        }
        if r.pos > tree_end {
            return Err(ExtractError::format(
                "VPK",
                "tree overruns its declared size",
            ));
        }
        Ok(Self {
            dir_path,
            data_start: tree_end as u64,
            entries,
        })
    }

    pub fn contains(&self, path: &str) -> bool {
        self.entries.contains_key(&path.to_ascii_lowercase())
    }

    /// Reads a whole file and checks its CRC32.
    pub fn read(&self, path: &str) -> Result<Vec<u8>, ExtractError> {
        let entry = self
            .entries
            .get(&path.to_ascii_lowercase())
            .ok_or_else(|| ExtractError::Missing(path.to_owned()))?;
        let mut out = entry.preload.clone();
        if entry.length > 0 {
            let (file_path, offset) = if entry.archive == DIR_ARCHIVE {
                (
                    self.dir_path.clone(),
                    self.data_start + u64::from(entry.offset),
                )
            } else {
                (self.archive_path(entry.archive), u64::from(entry.offset))
            };
            let mut file = File::open(&file_path)
                .map_err(|e| ExtractError::io(format!("opening {}", file_path.display()), e))?;
            file.seek(SeekFrom::Start(offset))
                .and_then(|_| {
                    let start = out.len();
                    out.resize(start + entry.length as usize, 0);
                    file.read_exact(&mut out[start..])
                })
                .map_err(|e| ExtractError::io(format!("reading {path}"), e))?;
        }
        if crc32fast::hash(&out) != entry.crc {
            return Err(ExtractError::format(
                "VPK",
                format!("CRC mismatch for {path}"),
            ));
        }
        Ok(out)
    }

    fn archive_path(&self, index: u16) -> PathBuf {
        // pak01_dir.vpk -> pak01_005.vpk
        let name = self
            .dir_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        let stem = name.strip_suffix("_dir.vpk").unwrap_or(name);
        self.dir_path
            .with_file_name(format!("{stem}_{index:03}.vpk"))
    }
}

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn bytes(&mut self, n: usize) -> Result<&'a [u8], ExtractError> {
        let end = self
            .pos
            .checked_add(n)
            .filter(|e| *e <= self.data.len())
            .ok_or_else(|| ExtractError::format("VPK", "unexpected end of file"))?;
        let s = &self.data[self.pos..end];
        self.pos = end;
        Ok(s)
    }
    fn u16(&mut self) -> Result<u16, ExtractError> {
        Ok(u16::from_le_bytes(self.bytes(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Result<u32, ExtractError> {
        Ok(u32::from_le_bytes(self.bytes(4)?.try_into().unwrap()))
    }
    fn cstr(&mut self) -> Result<String, ExtractError> {
        let rest = &self.data[self.pos..];
        let len = rest
            .iter()
            .position(|b| *b == 0)
            .ok_or_else(|| ExtractError::format("VPK", "unterminated string"))?;
        let s = String::from_utf8_lossy(&rest[..len]).into_owned();
        self.pos += len + 1;
        Ok(s)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Builds a minimal VPK v2 dir file. Files with `inline = true` are stored after the
    /// tree in the dir file; the rest go into archive 0 (returned separately).
    pub fn build_vpk(files: &[(&str, &str, &str, &[u8], bool)]) -> (Vec<u8>, Vec<u8>) {
        let mut tree = Vec::new();
        let mut inline_data = Vec::new();
        let mut archive = Vec::new();
        let mut exts: Vec<&str> = files.iter().map(|f| f.0).collect();
        exts.dedup();
        for ext in exts {
            tree.extend_from_slice(ext.as_bytes());
            tree.push(0);
            for (e, dir, name, data, inline) in files {
                if *e != ext {
                    continue;
                }
                tree.extend_from_slice(dir.as_bytes());
                tree.push(0);
                tree.extend_from_slice(name.as_bytes());
                tree.push(0);
                tree.extend_from_slice(&crc32fast::hash(data).to_le_bytes());
                // Store the first 2 bytes as preload to exercise that path
                let pre = data.len().min(2);
                tree.extend_from_slice(&(pre as u16).to_le_bytes());
                let rest = &data[pre..];
                let (arc, off) = if *inline {
                    (DIR_ARCHIVE, inline_data.len())
                } else {
                    (0, archive.len())
                };
                tree.extend_from_slice(&arc.to_le_bytes());
                tree.extend_from_slice(&(off as u32).to_le_bytes());
                tree.extend_from_slice(&(rest.len() as u32).to_le_bytes());
                tree.extend_from_slice(&ENTRY_TERMINATOR.to_le_bytes());
                tree.extend_from_slice(&data[..pre]);
                if *inline {
                    inline_data.extend_from_slice(rest);
                } else {
                    archive.extend_from_slice(rest);
                }
                tree.push(0); // end of names in this dir
            }
            tree.push(0); // end of dirs in this extension
        }
        tree.push(0); // end of extensions
        let mut out = Vec::new();
        out.extend_from_slice(&SIGNATURE.to_le_bytes());
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&(tree.len() as u32).to_le_bytes());
        out.extend_from_slice(&[0u8; 16]);
        out.extend_from_slice(&tree);
        out.extend_from_slice(&inline_data);
        (out, archive)
    }

    #[test]
    fn reads_inline_and_archived_files() {
        let dir = std::env::temp_dir().join(format!("aes-vpk-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (dir_file, archive) = build_vpk(&[
            ("txt", "resource", "a", b"hello world", false),
            ("txt", " ", "root", b"x", true),
            ("vxml_c", "panorama/layout", "b", b"inline data", true),
        ]);
        std::fs::write(dir.join("pak01_dir.vpk"), dir_file).unwrap();
        std::fs::write(dir.join("pak01_000.vpk"), archive).unwrap();

        let vpk = Vpk::open(&dir.join("pak01_dir.vpk")).unwrap();
        assert_eq!(vpk.read("resource/a.txt").unwrap(), b"hello world");
        assert_eq!(vpk.read("root.txt").unwrap(), b"x");
        assert_eq!(
            vpk.read("PANORAMA/layout/b.vxml_c").unwrap(),
            b"inline data"
        );
        assert!(matches!(
            vpk.read("nope.txt"),
            Err(ExtractError::Missing(_))
        ));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rejects_bad_signature() {
        assert!(Vpk::parse(PathBuf::from("x_dir.vpk"), &[0u8; 32]).is_err());
    }
}
