//! Reader for binary KeyValues3 (KV3), as found in the `LaCo` block of compiled Panorama
//! layouts (`*.vxml_c`).
//!
//! Only format version 5 is implemented (the one CS2 uses). Format reference:
//! ValveResourceFormat `BinaryKV3.cs`. Layout of a v5 document:
//!
//! - u32 magic `0x4B563305`, 16 byte format GUID, u32 compression method (0 none, 1 LZ4),
//!   u16 dictionary id, u16 frame size, then a fixed list of counts and sizes (see [`Header`]).
//! - Buffer 1 (strings and "auxiliary" values) and buffer 2 (the main values), each compressed
//!   on its own. Every buffer holds four lanes of 1, 2, 4 and 8 byte values; a lane is aligned
//!   to its value size, but only when it is not empty.
//! - Buffer 2 starts with the object member counts and ends with one type byte per value,
//!   followed by the `0xFFEEDD00` trailer.

use super::ExtractError;

const MAGIC_V5: u32 = 0x4B56_3305;
const TRAILER: u32 = 0xFFEE_DD00;
const COMPRESSION_NONE: u32 = 0;
const COMPRESSION_LZ4: u32 = 1;

#[derive(Debug, Clone, PartialEq)]
pub enum Kv3 {
    Null,
    Bool(bool),
    Int(i64),
    UInt(u64),
    Double(f64),
    String(String),
    Array(Vec<Kv3>),
    Object(Vec<(String, Kv3)>),
}

impl Kv3 {
    pub fn get(&self, key: &str) -> Option<&Kv3> {
        match self {
            Kv3::Object(members) => members.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Kv3::String(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_array(&self) -> &[Kv3] {
        match self {
            Kv3::Array(items) => items,
            _ => &[],
        }
    }
}

/// Binary node types (ValveResourceFormat `KV3BinaryNodeType`).
mod node {
    pub const NULL: u8 = 1;
    pub const BOOLEAN: u8 = 2;
    pub const INT64: u8 = 3;
    pub const UINT64: u8 = 4;
    pub const DOUBLE: u8 = 5;
    pub const STRING: u8 = 6;
    pub const BINARY_BLOB: u8 = 7;
    pub const ARRAY: u8 = 8;
    pub const OBJECT: u8 = 9;
    pub const ARRAY_TYPED: u8 = 10;
    pub const INT32: u8 = 11;
    pub const UINT32: u8 = 12;
    pub const BOOLEAN_TRUE: u8 = 13;
    pub const BOOLEAN_FALSE: u8 = 14;
    pub const INT64_ZERO: u8 = 15;
    pub const INT64_ONE: u8 = 16;
    pub const DOUBLE_ZERO: u8 = 17;
    pub const DOUBLE_ONE: u8 = 18;
    pub const FLOAT: u8 = 19;
    pub const INT16: u8 = 20;
    pub const UINT16: u8 = 21;
    pub const INT8: u8 = 22;
    pub const UINT8: u8 = 23;
    pub const ARRAY_TYPE_BYTE_LENGTH: u8 = 24;
    pub const ARRAY_TYPE_AUXILIARY_BUFFER: u8 = 25;
    pub const UINT32_ZERO: u8 = 26;
    pub const UINT32_ONE: u8 = 27;
}

fn err(message: impl Into<String>) -> ExtractError {
    ExtractError::format("KV3", message)
}

#[derive(Debug, Default)]
struct Header {
    compression: u32,
    count_bytes1: usize,
    count_bytes4: usize,
    count_bytes8: usize,
    count_types: usize,
    count_blocks: usize,
    count_bytes2: usize,
    size_uncompressed_buffer1: usize,
    size_compressed_buffer1: usize,
    size_uncompressed_buffer2: usize,
    size_compressed_buffer2: usize,
    count_bytes1_buffer2: usize,
    count_bytes2_buffer2: usize,
    count_bytes4_buffer2: usize,
    count_bytes8_buffer2: usize,
    count_objects_buffer2: usize,
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], ExtractError> {
        let end = self
            .pos
            .checked_add(n)
            .filter(|e| *e <= self.data.len())
            .ok_or_else(|| err("unexpected end of data"))?;
        let s = &self.data[self.pos..end];
        self.pos = end;
        Ok(s)
    }
    fn u16(&mut self) -> Result<u16, ExtractError> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Result<u32, ExtractError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn count(&mut self) -> Result<usize, ExtractError> {
        let v = i32::from_le_bytes(self.take(4)?.try_into().unwrap());
        usize::try_from(v).map_err(|_| err("negative count in header"))
    }
}

fn read_header(r: &mut Reader) -> Result<Header, ExtractError> {
    let magic = r.u32()?;
    if magic & 0xFFFF_FF00 != 0x4B56_3300 {
        return Err(err("not a binary KV3 document"));
    }
    if magic != MAGIC_V5 {
        return Err(err(format!(
            "KV3 version {} is not supported (only 5)",
            magic & 0xFF
        )));
    }
    r.take(16)?; // format GUID
    let mut h = Header {
        compression: r.u32()?,
        ..Default::default()
    };
    let _dictionary_id = r.u16()?;
    let _frame_size = r.u16()?;
    h.count_bytes1 = r.count()?;
    h.count_bytes4 = r.count()?;
    h.count_bytes8 = r.count()?;
    h.count_types = r.count()?;
    let _count_objects = r.u16()?;
    let _count_arrays = r.u16()?;
    let _size_uncompressed_total = r.count()?;
    let _size_compressed_total = r.count()?;
    h.count_blocks = r.count()?;
    let _size_binary_blobs = r.count()?;
    h.count_bytes2 = r.count()?;
    let _size_block_compressed_sizes = r.count()?;
    h.size_uncompressed_buffer1 = r.count()?;
    h.size_compressed_buffer1 = r.count()?;
    h.size_uncompressed_buffer2 = r.count()?;
    h.size_compressed_buffer2 = r.count()?;
    h.count_bytes1_buffer2 = r.count()?;
    h.count_bytes2_buffer2 = r.count()?;
    h.count_bytes4_buffer2 = r.count()?;
    h.count_bytes8_buffer2 = r.count()?;
    let _count_nodes = r.count()?;
    h.count_objects_buffer2 = r.count()?;
    let _count_arrays_buffer2 = r.count()?;
    let _count_array_elements = r.count()?;
    Ok(h)
}

fn decompress(
    compression: u32,
    input: &[u8],
    uncompressed_size: usize,
) -> Result<Vec<u8>, ExtractError> {
    match compression {
        COMPRESSION_NONE => {
            if input.len() != uncompressed_size {
                return Err(err("uncompressed buffer has the wrong size"));
            }
            Ok(input.to_vec())
        }
        COMPRESSION_LZ4 => {
            let out = lz4_flex::block::decompress(input, uncompressed_size)
                .map_err(|e| err(format!("LZ4: {e}")))?;
            if out.len() != uncompressed_size {
                return Err(err("LZ4 buffer has the wrong size"));
            }
            Ok(out)
        }
        other => Err(err(format!("compression method {other} is not supported"))),
    }
}

/// The four value lanes of one buffer, with a read position each.
struct Lanes<'a> {
    b1: &'a [u8],
    b2: &'a [u8],
    b4: &'a [u8],
    b8: &'a [u8],
    p1: usize,
    p2: usize,
    p4: usize,
    p8: usize,
}

impl<'a> Lanes<'a> {
    /// Splits `buf[start..]` into lanes; returns them and the end offset.
    fn split(
        buf: &'a [u8],
        start: usize,
        counts: [usize; 4],
    ) -> Result<(Self, usize), ExtractError> {
        let mut pos = start;
        let mut lane = |count: usize, size: usize| -> Result<&'a [u8], ExtractError> {
            if count > 0 {
                pos = pos.div_ceil(size) * size;
            }
            let end = pos
                .checked_add(count * size)
                .filter(|e| *e <= buf.len())
                .ok_or_else(|| err("lane exceeds its buffer"))?;
            let s = &buf[pos..end];
            pos = end;
            Ok(s)
        };
        let b1 = lane(counts[0], 1)?;
        let b2 = lane(counts[1], 2)?;
        let b4 = lane(counts[2], 4)?;
        let b8 = lane(counts[3], 8)?;
        Ok((
            Self {
                b1,
                b2,
                b4,
                b8,
                p1: 0,
                p2: 0,
                p4: 0,
                p8: 0,
            },
            pos,
        ))
    }

    fn r1(&mut self) -> Result<u8, ExtractError> {
        let v = *self
            .b1
            .get(self.p1)
            .ok_or_else(|| err("1-byte lane exhausted"))?;
        self.p1 += 1;
        Ok(v)
    }
    fn r2(&mut self) -> Result<[u8; 2], ExtractError> {
        let v = self
            .b2
            .get(self.p2..self.p2 + 2)
            .ok_or_else(|| err("2-byte lane exhausted"))?;
        self.p2 += 2;
        Ok(v.try_into().unwrap())
    }
    fn r4(&mut self) -> Result<[u8; 4], ExtractError> {
        let v = self
            .b4
            .get(self.p4..self.p4 + 4)
            .ok_or_else(|| err("4-byte lane exhausted"))?;
        self.p4 += 4;
        Ok(v.try_into().unwrap())
    }
    fn r8(&mut self) -> Result<[u8; 8], ExtractError> {
        let v = self
            .b8
            .get(self.p8..self.p8 + 8)
            .ok_or_else(|| err("8-byte lane exhausted"))?;
        self.p8 += 8;
        Ok(v.try_into().unwrap())
    }
    fn i32(&mut self) -> Result<i32, ExtractError> {
        Ok(i32::from_le_bytes(self.r4()?))
    }
}

struct Context<'a> {
    strings: Vec<String>,
    types: &'a [u8],
    type_pos: usize,
    object_lengths: Vec<usize>,
    object_pos: usize,
    depth: usize,
}

impl Context<'_> {
    fn read_type(&mut self) -> Result<u8, ExtractError> {
        let mut next = || -> Result<u8, ExtractError> {
            let b = *self
                .types
                .get(self.type_pos)
                .ok_or_else(|| err("type stream exhausted"))?;
            self.type_pos += 1;
            Ok(b)
        };
        let t = next()?;
        if t & 0x80 != 0 {
            let _flag = next()?;
        }
        if t & 0x40 != 0 {
            let _unknown = next()?;
        }
        Ok(t & 0x3F)
    }

    fn string(&self, index: i32) -> String {
        usize::try_from(index)
            .ok()
            .and_then(|i| self.strings.get(i))
            .cloned()
            .unwrap_or_default()
    }

    /// Reads one value of type `t`. `lanes[0]` is the main buffer, `lanes[1]` the auxiliary
    /// one; `src` selects where this value's data comes from.
    fn value(&mut self, t: u8, lanes: &mut [Lanes; 2], src: usize) -> Result<Kv3, ExtractError> {
        use node::*;
        let main = &mut lanes[src];
        Ok(match t {
            NULL => Kv3::Null,
            BOOLEAN => Kv3::Bool(main.r1()? != 0),
            BOOLEAN_TRUE => Kv3::Bool(true),
            BOOLEAN_FALSE => Kv3::Bool(false),
            INT64 => Kv3::Int(i64::from_le_bytes(main.r8()?)),
            UINT64 => Kv3::UInt(u64::from_le_bytes(main.r8()?)),
            DOUBLE => Kv3::Double(f64::from_le_bytes(main.r8()?)),
            INT64_ZERO => Kv3::Int(0),
            INT64_ONE => Kv3::Int(1),
            DOUBLE_ZERO => Kv3::Double(0.0),
            DOUBLE_ONE => Kv3::Double(1.0),
            UINT32_ZERO => Kv3::UInt(0),
            UINT32_ONE => Kv3::UInt(1),
            INT32 => Kv3::Int(i64::from(main.i32()?)),
            UINT32 => Kv3::UInt(u64::from(u32::from_le_bytes(main.r4()?))),
            FLOAT => Kv3::Double(f64::from(f32::from_le_bytes(main.r4()?))),
            INT16 => Kv3::Int(i64::from(i16::from_le_bytes(main.r2()?))),
            UINT16 => Kv3::UInt(u64::from(u16::from_le_bytes(main.r2()?))),
            INT8 => Kv3::Int(i64::from(main.r1()? as i8)),
            UINT8 => Kv3::UInt(u64::from(main.r1()?)),
            STRING => {
                let i = main.i32()?;
                Kv3::String(self.string(i))
            }
            BINARY_BLOB => return Err(err("binary blobs are not supported")),
            ARRAY => {
                let n = self.len(main.i32()?)?;
                let mut items = Vec::with_capacity(n.min(4096));
                for _ in 0..n {
                    items.push(self.node(lanes, src)?);
                }
                Kv3::Array(items)
            }
            ARRAY_TYPED | ARRAY_TYPE_BYTE_LENGTH | ARRAY_TYPE_AUXILIARY_BUFFER => {
                let n = if t == ARRAY_TYPED {
                    self.len(main.i32()?)?
                } else {
                    usize::from(main.r1()?)
                };
                let element_type = self.read_type()?;
                // Elements of an auxiliary array live in buffer 1
                let element_src = if t == ARRAY_TYPE_AUXILIARY_BUFFER {
                    1
                } else {
                    src
                };
                let mut items = Vec::with_capacity(n.min(4096));
                self.enter()?;
                for _ in 0..n {
                    items.push(self.value(element_type, lanes, element_src)?);
                }
                self.depth -= 1;
                Kv3::Array(items)
            }
            OBJECT => {
                let n = *self
                    .object_lengths
                    .get(self.object_pos)
                    .ok_or_else(|| err("object length table exhausted"))?;
                self.object_pos += 1;
                let mut members = Vec::with_capacity(n.min(4096));
                self.enter()?;
                for _ in 0..n {
                    let key = lanes[src].i32()?;
                    let key = self.string(key);
                    let t = self.read_type()?;
                    let v = self.value(t, lanes, src)?;
                    members.push((key, v));
                }
                self.depth -= 1;
                Kv3::Object(members)
            }
            other => return Err(err(format!("unknown node type {other}"))),
        })
    }

    fn node(&mut self, lanes: &mut [Lanes; 2], src: usize) -> Result<Kv3, ExtractError> {
        self.enter()?;
        let t = self.read_type()?;
        let v = self.value(t, lanes, src);
        self.depth -= 1;
        v
    }

    fn enter(&mut self) -> Result<(), ExtractError> {
        self.depth += 1;
        if self.depth > 512 {
            return Err(err("nesting too deep"));
        }
        Ok(())
    }

    fn len(&self, n: i32) -> Result<usize, ExtractError> {
        usize::try_from(n).map_err(|_| err("negative array length"))
    }
}

/// Parses a binary KV3 v5 document.
pub fn parse(data: &[u8]) -> Result<Kv3, ExtractError> {
    let mut r = Reader { data, pos: 0 };
    let h = read_header(&mut r)?;
    if h.count_blocks != 0 {
        return Err(err("binary blobs are not supported"));
    }
    let c1 = r.take(h.size_compressed_buffer1)?;
    let c2 = r.take(h.size_compressed_buffer2)?;
    let buffer1 = decompress(h.compression, c1, h.size_uncompressed_buffer1)?;
    let buffer2 = decompress(h.compression, c2, h.size_uncompressed_buffer2)?;

    // Buffer 1: strings (count in the first 4-byte value, text in the 1-byte lane)
    let (mut aux, _) = Lanes::split(
        &buffer1,
        0,
        [
            h.count_bytes1,
            h.count_bytes2,
            h.count_bytes4,
            h.count_bytes8,
        ],
    )?;
    let string_count = usize::try_from(aux.i32()?).map_err(|_| err("negative string count"))?;
    let mut strings = Vec::with_capacity(string_count.min(1 << 16));
    for _ in 0..string_count {
        let rest = aux.b1.get(aux.p1..).unwrap_or_default();
        let len = rest
            .iter()
            .position(|b| *b == 0)
            .ok_or_else(|| err("unterminated string"))?;
        strings.push(String::from_utf8_lossy(&rest[..len]).into_owned());
        aux.p1 += len + 1;
    }

    // Buffer 2: object lengths, lanes, type bytes, trailer
    let objects_end = h.count_objects_buffer2 * 4;
    let object_lengths = buffer2
        .get(..objects_end)
        .ok_or_else(|| err("object table exceeds buffer"))?
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| usize::try_from(i32::from_le_bytes(*c)))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| err("negative object length"))?;
    let (main, lanes_end) = Lanes::split(
        &buffer2,
        objects_end,
        [
            h.count_bytes1_buffer2,
            h.count_bytes2_buffer2,
            h.count_bytes4_buffer2,
            h.count_bytes8_buffer2,
        ],
    )?;
    let types = buffer2
        .get(lanes_end..lanes_end + h.count_types)
        .ok_or_else(|| err("type stream exceeds buffer"))?;
    let trailer = buffer2
        .get(lanes_end + h.count_types..lanes_end + h.count_types + 4)
        .map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    if trailer != Some(TRAILER) {
        return Err(err("missing trailer after type stream"));
    }

    let mut ctx = Context {
        strings,
        types,
        type_pos: 0,
        object_lengths,
        object_pos: 0,
        depth: 0,
    };
    let mut lanes = [main, aux];
    let root = ctx.node(&mut lanes, 0)?;
    if ctx.type_pos != types.len() {
        return Err(err(format!(
            "{} of {} type bytes were not used",
            types.len() - ctx.type_pos,
            types.len()
        )));
    }
    Ok(root)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Minimal KV3 v5 writer for tests. Supports the node types the layouts use.
    #[derive(Default)]
    pub struct Writer {
        strings: Vec<String>,
        b1: Vec<u8>,
        b4: Vec<u8>,
        b8: Vec<u8>,
        types: Vec<u8>,
        objects: Vec<i32>,
    }

    impl Writer {
        fn string_id(&mut self, s: &str) -> i32 {
            if let Some(i) = self.strings.iter().position(|x| x == s) {
                return i as i32;
            }
            self.strings.push(s.to_owned());
            (self.strings.len() - 1) as i32
        }

        fn write(&mut self, v: &Kv3) {
            match v {
                Kv3::Null => self.types.push(node::NULL),
                Kv3::Bool(true) => self.types.push(node::BOOLEAN_TRUE),
                Kv3::Bool(false) => {
                    // Written with a flag byte to exercise that path
                    self.types.push(0x80 | node::BOOLEAN_FALSE);
                    self.types.push(1);
                }
                Kv3::Int(i) => {
                    self.types.push(node::INT64);
                    self.b8.extend_from_slice(&i.to_le_bytes());
                }
                Kv3::UInt(u) => {
                    self.types.push(node::UINT8);
                    self.b1.push(*u as u8);
                }
                Kv3::Double(d) => {
                    self.types.push(node::DOUBLE);
                    self.b8.extend_from_slice(&d.to_le_bytes());
                }
                Kv3::String(s) => {
                    self.types.push(node::STRING);
                    let id = self.string_id(s);
                    self.b4.extend_from_slice(&id.to_le_bytes());
                }
                Kv3::Array(items) => {
                    self.types.push(node::ARRAY);
                    self.b4
                        .extend_from_slice(&(items.len() as i32).to_le_bytes());
                    for item in items {
                        self.write(item);
                    }
                }
                Kv3::Object(members) => {
                    self.types.push(node::OBJECT);
                    self.objects.push(members.len() as i32);
                    for (k, v) in members {
                        let id = self.string_id(k);
                        self.b4.extend_from_slice(&id.to_le_bytes());
                        self.write(v);
                    }
                }
            }
        }

        fn lanes(b1: &[u8], b4: &[u8], b8: &[u8], start: usize) -> Vec<u8> {
            let mut out = Vec::new();
            out.extend_from_slice(b1);
            if !b4.is_empty() {
                while !(start + out.len()).is_multiple_of(4) {
                    out.push(0);
                }
                out.extend_from_slice(b4);
            }
            if !b8.is_empty() {
                while !(start + out.len()).is_multiple_of(8) {
                    out.push(0);
                }
                out.extend_from_slice(b8);
            }
            out
        }

        pub fn encode(root: &Kv3, compression: u32) -> Vec<u8> {
            let mut w = Writer::default();
            w.write(root);
            // Buffer 1: string count + string bytes
            let mut s1 = Vec::new();
            for s in &w.strings {
                s1.extend_from_slice(s.as_bytes());
                s1.push(0);
            }
            let s4 = (w.strings.len() as i32).to_le_bytes().to_vec();
            let buffer1 = Self::lanes(&s1, &s4, &[], 0);
            // Buffer 2
            let mut buffer2: Vec<u8> = w.objects.iter().flat_map(|o| o.to_le_bytes()).collect();
            let start = buffer2.len();
            buffer2.extend(Self::lanes(&w.b1, &w.b4, &w.b8, start));
            buffer2.extend_from_slice(&w.types);
            buffer2.extend_from_slice(&TRAILER.to_le_bytes());

            let compress = |b: &[u8]| match compression {
                COMPRESSION_LZ4 => lz4_flex::block::compress(b),
                _ => b.to_vec(),
            };
            let c1 = compress(&buffer1);
            let c2 = compress(&buffer2);
            let mut out = Vec::new();
            let i = |v: usize| (v as i32).to_le_bytes();
            out.extend_from_slice(&MAGIC_V5.to_le_bytes());
            out.extend_from_slice(&[0u8; 16]);
            out.extend_from_slice(&compression.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&16384u16.to_le_bytes());
            out.extend_from_slice(&i(s1.len())); // bytes1
            out.extend_from_slice(&i(1)); // bytes4
            out.extend_from_slice(&i(0)); // bytes8
            out.extend_from_slice(&i(w.types.len()));
            out.extend_from_slice(&(w.objects.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&i(buffer1.len() + buffer2.len()));
            out.extend_from_slice(&i(c1.len() + c2.len()));
            out.extend_from_slice(&i(0)); // blocks
            out.extend_from_slice(&i(0)); // blob bytes
            out.extend_from_slice(&i(0)); // bytes2
            out.extend_from_slice(&i(0)); // block compressed sizes
            out.extend_from_slice(&i(buffer1.len()));
            out.extend_from_slice(&i(c1.len()));
            out.extend_from_slice(&i(buffer2.len()));
            out.extend_from_slice(&i(c2.len()));
            out.extend_from_slice(&i(w.b1.len()));
            out.extend_from_slice(&i(0));
            out.extend_from_slice(&i(w.b4.len() / 4));
            out.extend_from_slice(&i(w.b8.len() / 8));
            out.extend_from_slice(&i(0)); // nodes
            out.extend_from_slice(&i(w.objects.len()));
            out.extend_from_slice(&i(0)); // arrays
            out.extend_from_slice(&i(0)); // array elements
            out.extend_from_slice(&c1);
            out.extend_from_slice(&c2);
            out
        }
    }

    pub fn obj(members: Vec<(&str, Kv3)>) -> Kv3 {
        Kv3::Object(
            members
                .into_iter()
                .map(|(k, v)| (k.to_owned(), v))
                .collect(),
        )
    }

    pub fn s(v: &str) -> Kv3 {
        Kv3::String(v.to_owned())
    }

    fn sample() -> Kv3 {
        obj(vec![
            ("name", s("CSGOSettingsSlider")),
            ("min", Kv3::Double(0.1)),
            ("count", Kv3::Int(-7)),
            ("small", Kv3::UInt(200)),
            ("on", Kv3::Bool(true)),
            ("off", Kv3::Bool(false)),
            ("nothing", Kv3::Null),
            (
                "children",
                Kv3::Array(vec![obj(vec![("name", s("Label"))]), s("x"), obj(vec![])]),
            ),
        ])
    }

    #[test]
    fn round_trips_lz4_document() {
        let doc = Writer::encode(&sample(), COMPRESSION_LZ4);
        assert_eq!(parse(&doc).unwrap(), sample());
    }

    #[test]
    fn round_trips_uncompressed_document() {
        let doc = Writer::encode(&sample(), COMPRESSION_NONE);
        assert_eq!(parse(&doc).unwrap(), sample());
    }

    #[test]
    fn rejects_other_versions_and_corruption() {
        let mut doc = Writer::encode(&sample(), COMPRESSION_LZ4);
        doc[0] = 4;
        assert!(parse(&doc).unwrap_err().to_string().contains("version 4"));
        let mut doc = Writer::encode(&sample(), COMPRESSION_NONE);
        let n = doc.len();
        doc[n - 1] ^= 0xFF; // break the trailer
        assert!(parse(&doc).is_err());
        assert!(parse(&[1, 2, 3]).is_err());
    }
}
