//! The 3DS Max export framing shared by [`crate::sgc`], [`crate::sgs`] and [`crate::sga`]: the 23-byte banner, then
//! records of `[u32 header_len = 12][u32 kind][u32 subtype][u32 1][u32 body_len][body]`, a bounds-checked cursor
//! over one record body, and the parts of a body the readers share (node, mesh geometry, inner header).
//!
//! The framing failures are one error type ([`Error`]), shared by the three readers: each keeps its variant paths
//! (`sgc::Error`, `sgs::Error` and `sga::Error` are aliases), and the banner text carries the file kind
//! ([`FileKind`]) because it differs per format. Variants a reader never constructs (the scenery trailing bytes,
//! the car unknown subtype, the animation unknown binding) exist for the readers that do.

use crate::le::{self, u32_at};
use crate::sgc::{Face, Node, Transform, Vertex};
use std::fmt::{self, Display, Formatter};

/// Banner at the start of every file: 22 characters and a NUL.
pub const BANNER: &[u8; 23] = b"|-|3<|&3|-|()& 5<3|\\|3\0";

/// Length of the record header words that precede each body.
pub(crate) const RECORD_HEADER_LEN: u32 = 12;

/// Vertex stream flags (`streamFlags`, the word after the vertex count).
pub const STREAM_VERTICES: u32 = 0x1;
pub const STREAM_UVS: u32 = 0x4;
pub const STREAM_AUX: u32 = 0x10;

/// Which file kind a framing error came from. Only the banner text differs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    /// Car models ([`crate::sgc`]).
    Sgc,
    /// Animated scenery models ([`crate::sgs`]).
    Sgs,
    /// Scenery animations ([`crate::sga`]).
    Sga,
}

/// One record: kind and subtype from its header, and its body bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Record<'a> {
    /// Offset of the record header in the file.
    pub offset: usize,
    pub kind: u32,
    pub subtype: u32,
    pub body: &'a [u8],
}

/// Failure to read a framed model or animation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The file does not start with [`BANNER`].
    BadBanner { kind: FileKind },
    /// A record header length other than 12.
    HeaderLength { offset: usize, length: u32 },
    /// A record header or body runs past the end of the file.
    Truncated { offset: usize },
    /// A body is shorter than its layout, or a count is negative.
    BadBody { offset: usize, what: &'static str },
    /// Non-record bytes after the last record: [`crate::sgs::parse`] keeps them, [`crate::sgs::records`] rejects
    /// them. Only two retail files have any.
    Trailing { offset: usize, len: usize },
    /// A body ends before its layout does.
    Leftover { offset: usize, unread: usize },
    /// A geometry, camera, helper, collision or shadow record with a subtype this reader does not know.
    UnknownSubtype { offset: usize, kind: u32, subtype: u32 },
    /// A 6/21 inner type, or a track type, the animation reader does not decode. Rotation, look-at, Euler,
    /// link-constraints and plain-PRS bindings never occur in retail files.
    UnknownBinding { offset: usize, controller: u32, subtype: u32 },
}

impl Display for Error {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Error::BadBanner { kind } => match kind {
                FileKind::Sgc => write!(f, "not an sgc model (banner mismatch)"),
                FileKind::Sgs => write!(f, "not a scenery model (banner mismatch)"),
                FileKind::Sga => write!(f, "not a scenery animation (banner mismatch)"),
            },
            Error::HeaderLength { offset, length } => {
                write!(f, "record at {offset:#x}: header length {length}, expected 12")
            }
            Error::Truncated { offset } => write!(f, "record at {offset:#x} runs past the file"),
            Error::BadBody { offset, what } => write!(f, "record at {offset:#x}: {what}"),
            Error::Trailing { offset, len } => {
                write!(f, "{len} trailing bytes at {offset:#x} past the last record")
            }
            Error::Leftover { offset, unread } => {
                write!(f, "record at {offset:#x}: {unread} bytes unread")
            }
            Error::UnknownSubtype { offset, kind, subtype } => {
                write!(f, "record at {offset:#x}: kind {kind}, unknown subtype {subtype}")
            }
            Error::UnknownBinding { offset, controller, subtype } => {
                write!(f, "record at {offset:#x}: unknown animation binding ({controller}, {subtype})")
            }
        }
    }
}

impl std::error::Error for Error {}

/// Walks the banner and the record list, returning the records and whatever bytes follow the last one. A short
/// header is corruption (`truncated`). A header length other than 12 is an error, except with `keep_trailing`,
/// where a full 20-byte prefix whose first word is not 12 starts the trailing run.
pub(crate) fn split_records(
    bytes: &[u8],
    keep_trailing: bool,
    file: FileKind,
) -> Result<(Vec<Record<'_>>, &[u8]), Error> {
    if bytes.get(..BANNER.len()) != Some(BANNER.as_slice()) {
        return Err(Error::BadBanner { kind: file });
    }
    let mut out = Vec::new();
    let mut pos = BANNER.len();
    while pos < bytes.len() {
        let header_len = u32_at(bytes, pos).ok_or(Error::Truncated { offset: pos })?;
        if header_len != RECORD_HEADER_LEN {
            if keep_trailing && bytes.len() - pos >= 20 {
                return Ok((out, &bytes[pos..]));
            }
            return Err(Error::HeaderLength { offset: pos, length: header_len });
        }
        let truncated = Error::Truncated { offset: pos };
        let kind = u32_at(bytes, pos + 4).ok_or_else(|| truncated.clone())?;
        let subtype = u32_at(bytes, pos + 8).ok_or_else(|| truncated.clone())?;
        let body_len = u32_at(bytes, pos + 16).ok_or_else(|| truncated.clone())?;
        let start = pos + 20;
        let end =
            start.checked_add(body_len as usize).filter(|&end| end <= bytes.len()).ok_or_else(|| truncated.clone())?;
        let body = bytes.get(start..end).ok_or(truncated)?;
        out.push(Record { offset: pos, kind, subtype, body });
        pos = end;
    }
    Ok((out, &bytes[bytes.len()..]))
}

/// Reads the banner and the record list. Records must tile the file exactly.
pub(crate) fn records(bytes: &[u8], file: FileKind) -> Result<Vec<Record<'_>>, Error> {
    split_records(bytes, false, file).map(|(out, _)| out)
}

/// Cursor over one record body: the shared bounds-checked one, its failures named by the record's file offset.
pub(crate) struct Reader<'a> {
    cursor: le::Reader<'a>,
    /// File offset of the record, for errors.
    offset: usize,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(rec: &Record<'a>) -> Self {
        Reader { cursor: le::Reader::new(rec.body), offset: rec.offset }
    }

    pub(crate) fn remaining(&self) -> usize {
        self.cursor.remaining()
    }

    /// The failure of this record's layout.
    pub(crate) fn bad(&self, what: &'static str) -> Error {
        Error::BadBody { offset: self.offset, what }
    }

    /// The failure of a controller or track type of this record the animation reader does not decode.
    pub(crate) fn unknown_binding(&self, controller: u32, subtype: u32) -> Error {
        Error::UnknownBinding { offset: self.offset, controller, subtype }
    }

    pub(crate) fn take(&mut self, n: usize) -> Result<&'a [u8], Error> {
        self.cursor.take(n).map_err(|_| self.bad("body ends early"))
    }

    pub(crate) fn skip(&mut self, n: usize) -> Result<(), Error> {
        self.take(n).map(|_| ())
    }

    fn require(&self, n: usize, size: usize) -> Result<(), Error> {
        self.cursor.require(n, size).map_err(|_| self.bad("body ends early"))
    }

    /// Skips `n` items of `size` bytes, checking the total against the body first.
    pub(crate) fn skip_items(&mut self, n: usize, size: usize) -> Result<(), Error> {
        self.require(n, size)?;
        self.skip(n * size)
    }

    /// Skips a zero word ending the body. Community models (the RSF cars' `evo_IX.sgc`) end every damageable mesh
    /// with one after the morph lists; GeomCar (`0x1000acf0`) reads the record through a cursor and never checks its
    /// end, so the game ignores it.
    pub(crate) fn skip_padding(&mut self) {
        let mut ahead = self.cursor.clone();
        if ahead.u32() == Ok(0) && ahead.is_empty() {
            self.cursor = ahead;
        }
    }

    /// Reads `n` items of `size` bytes, each decoded by `f`. The total is checked against the body
    /// before anything is allocated.
    pub(crate) fn items<T>(
        &mut self,
        n: usize,
        size: usize,
        mut f: impl FnMut(&mut Self) -> Result<T, Error>,
    ) -> Result<Vec<T>, Error> {
        self.require(n, size)?;
        let mut out = Vec::with_capacity(n.min(1 << 20));
        for _ in 0..n {
            out.push(f(self)?);
        }
        Ok(out)
    }

    pub(crate) fn cstr(&mut self) -> Result<String, Error> {
        let name = self.cursor.take_cstr().map_err(|_| self.bad("unterminated name"))?;
        Ok(String::from_utf8_lossy(name).into_owned())
    }

    pub(crate) fn array<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        self.cursor.array().map_err(|_| self.bad("body ends early"))
    }

    pub(crate) fn u8(&mut self) -> Result<u8, Error> {
        Ok(self.take(1)?[0])
    }

    pub(crate) fn u16(&mut self) -> Result<u16, Error> {
        self.array().map(u16::from_le_bytes)
    }

    pub(crate) fn u32(&mut self) -> Result<u32, Error> {
        self.array().map(u32::from_le_bytes)
    }

    pub(crate) fn i32(&mut self) -> Result<i32, Error> {
        self.array().map(i32::from_le_bytes)
    }

    pub(crate) fn f32(&mut self) -> Result<f32, Error> {
        self.array().map(f32::from_le_bytes)
    }

    /// An i32 count. Negative values are an error.
    pub(crate) fn count(&mut self) -> Result<usize, Error> {
        let n = self.i32()?;
        usize::try_from(n).map_err(|_| self.bad("negative count"))
    }

    /// An i32 that must be non-negative and fit in u32 (face ranges).
    pub(crate) fn count_u32(&mut self) -> Result<u32, Error> {
        let n = self.i32()?;
        u32::try_from(n).map_err(|_| self.bad("negative range"))
    }

    pub(crate) fn vec2(&mut self) -> Result<[f32; 2], Error> {
        Ok([self.f32()?, self.f32()?])
    }

    pub(crate) fn vec3(&mut self) -> Result<[f32; 3], Error> {
        Ok([self.f32()?, self.f32()?, self.f32()?])
    }

    pub(crate) fn vec4(&mut self) -> Result<[f32; 4], Error> {
        Ok([self.f32()?, self.f32()?, self.f32()?, self.f32()?])
    }

    /// A 3x4 matrix in file order.
    pub(crate) fn matrix(&mut self) -> Result<[[f32; 4]; 3], Error> {
        Ok([self.vec4()?, self.vec4()?, self.vec4()?])
    }

    /// The header of a part framed inside a body as the records are, `[u32 12][u32 type][u32 subtype][u32 1][u32
    /// length]`: its type, subtype and length.
    pub(crate) fn header(&mut self) -> Result<(u32, u32, usize), Error> {
        if self.u32()? != RECORD_HEADER_LEN {
            return Err(self.bad("an inner header is not 12 bytes"));
        }
        let (kind, subtype, _one, length) = (self.u32()?, self.u32()?, self.u32()?, self.u32()?);
        Ok((kind, subtype, length as usize))
    }

    pub(crate) fn transform(&mut self) -> Result<Transform, Error> {
        Ok(Transform {
            scale: self.vec3()?,
            axis: self.vec3()?,
            angle: self.f32()?,
            translation: self.vec3()?,
            axis2: self.vec3()?,
            angle2: self.f32()?,
        })
    }

    /// A node header: name, ids, transform and world matrix.
    pub(crate) fn node(&mut self) -> Result<Node, Error> {
        Ok(Node {
            name: self.cstr()?,
            id: self.i32()?,
            parent: self.i32()?,
            transform: self.transform()?,
            world: self.matrix()?,
        })
    }

    /// What every mesh body holds after its node.
    pub(crate) fn geometry(&mut self) -> Result<Geometry, Error> {
        let bounds = [self.vec3()?, self.vec3()?];
        let vertex_count = self.count()?;
        let stream_flags = self.u32()?;
        // A stream's vertices, none when its flag is clear.
        let of = |flag: u32| if stream_flags & flag != 0 { vertex_count } else { 0 };
        let vertices =
            self.items(of(STREAM_VERTICES), 24, |c| Ok(Vertex { position: c.vec3()?, normal: c.vec3()? }))?;
        let uvs = self.items(of(STREAM_UVS), 8, |c| c.vec2())?;
        let aux = self.items(of(STREAM_AUX), 4, |c| c.array())?;
        let triangle_count = self.count()?;
        let triangles = self.items(triangle_count, 6, |c| Ok([c.u16()?, c.u16()?, c.u16()?]))?;
        let mut faces = Vec::new();
        for _ in 0..self.count()? {
            faces.push(Face {
                name: self.cstr()?,
                prim_count: self.count_u32()?,
                min_vertex: self.count_u32()?,
                num_vertices: self.count_u32()?,
                start_index: self.count_u32()?,
            });
        }
        Ok(Geometry { bounds, stream_flags, vertices, uvs, aux, triangles, faces })
    }

    /// Fails if the body has bytes the layout did not read.
    pub(crate) fn finish(&self) -> Result<(), Error> {
        match self.remaining() {
            0 => Ok(()),
            unread => Err(Error::Leftover { offset: self.offset, unread }),
        }
    }
}

/// [`Reader::geometry`]: the two bounds vectors (centre and half-extent, or a skinned mesh's corners), the vertex
/// streams its flags name, the triangle list and the faces.
pub(crate) struct Geometry {
    pub bounds: [[f32; 3]; 2],
    pub stream_flags: u32,
    pub vertices: Vec<Vertex>,
    pub uvs: Vec<[f32; 2]>,
    pub aux: Vec<[u8; 4]>,
    pub triangles: Vec<[u16; 3]>,
    pub faces: Vec<Face>,
}

/// Builders of small files for the three readers' tests.
#[cfg(test)]
pub(crate) mod fixture {
    use super::{BANNER, RECORD_HEADER_LEN};

    /// A file from `(kind, subtype, body)` records.
    pub(crate) fn file(records: &[(u32, u32, Vec<u8>)]) -> Vec<u8> {
        let mut out = BANNER.to_vec();
        for (kind, subtype, body) in records {
            out.extend(framed(*kind, *subtype, body));
        }
        out
    }

    /// `body` after its 12-byte header, the word that is always 1 and its length.
    pub(crate) fn framed(kind: u32, subtype: u32, body: &[u8]) -> Vec<u8> {
        let words = [RECORD_HEADER_LEN, kind, subtype, 1, body.len() as u32];
        [words.map(u32::to_le_bytes).concat(), body.to_vec()].concat()
    }

    pub(crate) fn f32s(values: &[f32]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_le_bytes()).collect()
    }

    /// Name, ids, transform (14 floats) and world (12 floats).
    pub(crate) fn node_body(name: &str, id: i32, parent: i32) -> Vec<u8> {
        let mut b = name.as_bytes().to_vec();
        b.push(0);
        b.extend_from_slice(&id.to_le_bytes());
        b.extend_from_slice(&parent.to_le_bytes());
        b.extend(f32s(&[1.0, 2.0, 3.0, 0.0, 1.0, 0.0, 0.0, 4.0, 5.0, 6.0, 0.0, 1.0, 0.0, 0.0]));
        b.extend(f32s(&[1.0, 0.0, 0.0, 7.0, 0.0, 1.0, 0.0, 8.0, 0.0, 0.0, 1.0, 9.0]));
        b
    }
}
