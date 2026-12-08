//! Source 2 compiled resource container (`*.vxml_c`, `*.vts_c`, ...).
//!
//! Layout: u32 file size, u16 header version, u16 type version, u32 block table offset
//! (relative to its own position), u32 block count. Each block table entry is a four
//! character type (`RED2`, `DATA`, `LaCo`, ...), a u32 offset relative to the offset field
//! itself and a u32 size.

use super::ExtractError;

#[derive(Debug, Clone, Copy)]
pub struct Block<'a> {
    pub kind: [u8; 4],
    pub data: &'a [u8],
}

pub fn blocks(data: &[u8]) -> Result<Vec<Block<'_>>, ExtractError> {
    let err = |m: &str| ExtractError::format("resource", m);
    let u32_at = |pos: usize| -> Result<u32, ExtractError> {
        data.get(pos..pos + 4)
            .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
            .ok_or_else(|| err("unexpected end of file"))
    };
    if data.len() < 16 {
        return Err(err("file too small"));
    }
    let table = 8 + u32_at(8)? as usize;
    let count = u32_at(12)? as usize;
    if count > 64 {
        return Err(err("implausible block count"));
    }
    (0..count)
        .map(|i| {
            let entry = table + i * 12;
            let kind: [u8; 4] = data
                .get(entry..entry + 4)
                .ok_or_else(|| err("block table out of range"))?
                .try_into()
                .unwrap();
            let start = entry + 4 + u32_at(entry + 4)? as usize;
            let size = u32_at(entry + 8)? as usize;
            let data = data
                .get(start..start + size)
                .ok_or_else(|| err("block out of range"))?;
            Ok(Block { kind, data })
        })
        .collect()
}

pub fn find_block<'a>(data: &'a [u8], kind: &[u8; 4]) -> Result<Option<&'a [u8]>, ExtractError> {
    Ok(blocks(data)?
        .into_iter()
        .find(|b| &b.kind == kind)
        .map(|b| b.data))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Wraps blocks into a resource file the same way the compiler lays it out.
    pub fn build_resource(blocks_in: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let table_start = 16;
        let data_start = table_start + blocks_in.len() * 12;
        let mut out = Vec::new();
        let mut body = Vec::new();
        out.extend_from_slice(&0u32.to_le_bytes()); // size, patched below
        out.extend_from_slice(&12u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&8u32.to_le_bytes());
        out.extend_from_slice(&(blocks_in.len() as u32).to_le_bytes());
        for (i, (kind, data)) in blocks_in.iter().enumerate() {
            let entry = table_start + i * 12;
            let start = data_start + body.len();
            out.extend_from_slice(*kind);
            out.extend_from_slice(&((start - (entry + 4)) as u32).to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            body.extend_from_slice(data);
        }
        out.extend_from_slice(&body);
        let len = out.len() as u32;
        out[..4].copy_from_slice(&len.to_le_bytes());
        out
    }

    #[test]
    fn reads_blocks() {
        let file = build_resource(&[(b"RED2", b"abc"), (b"LaCo", b"layout")]);
        let blocks = blocks(&file).unwrap();
        assert_eq!(blocks.len(), 2);
        assert_eq!(&blocks[1].kind, b"LaCo");
        assert_eq!(find_block(&file, b"LaCo").unwrap(), Some(&b"layout"[..]));
        assert_eq!(find_block(&file, b"DATA").unwrap(), None);
    }

    #[test]
    fn rejects_truncated_files() {
        let mut file = build_resource(&[(b"DATA", b"abcdef")]);
        file.truncate(file.len() - 2);
        assert!(blocks(&file).is_err());
    }
}
