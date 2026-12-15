//! One region file of the chunk cache: 32×32 chunks, each a zlib-compressed record of a `LevelChunk`'s sub-chunk
//! count and payload, and its indexed blocks. File: magic, version, registry fingerprint (u64), chunk count (u32),
//! then per chunk its local x, z (u8 each), record length (u32), record, indexed-block count (u32) and per block
//! its runtime id and x, y, z (u32, i32 × 3); little-endian.

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::path::Path;

use acacia_physics::BlockPos;
use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;

const MAGIC: &[u8; 4] = b"ACRC";
const VERSION: u8 = 2;
const INDEXED_BYTES: usize = 16;
const HEADER: usize = MAGIC.len() + 1 + 8 + 4;
/// Chunks along a region's side.
const SIZE: i32 = 32;

pub(super) type ChunkPos = (i32, i32);
/// Indexed blocks of one chunk: runtime id and position.
pub(super) type Indexed = Vec<(u32, BlockPos)>;

#[derive(Debug, Default, Clone, PartialEq)]
pub(super) struct Region {
    /// Per chunk: its record ([`pack`]) and its indexed blocks.
    pub chunks: HashMap<(u8, u8), (Vec<u8>, Indexed)>,
}

pub(super) fn region_of((x, z): ChunkPos) -> ChunkPos {
    (x.div_euclid(SIZE), z.div_euclid(SIZE))
}

pub(super) fn local((x, z): ChunkPos) -> (u8, u8) {
    (x.rem_euclid(SIZE) as u8, z.rem_euclid(SIZE) as u8)
}

/// Regions holding any chunk within `radius` chunks (Chebyshev) of `centre`.
pub(super) fn regions_round((x, z): ChunkPos, radius: i32) -> impl Iterator<Item = ChunkPos> {
    let ((x0, z0), (x1, z1)) = (region_of((x - radius, z - radius)), region_of((x + radius, z + radius)));
    (x0..=x1).flat_map(move |rx| (z0..=z1).map(move |rz| (rx, rz)))
}

/// The chunk at `local` in region `r`.
pub(super) fn chunk_at((rx, rz): ChunkPos, (lx, lz): (u8, u8)) -> ChunkPos {
    (rx * SIZE + i32::from(lx), rz * SIZE + i32::from(lz))
}

/// A chunk's record: its sub-chunk count, then its payload, compressed.
pub(super) fn pack(sub_chunk_count: u32, payload: &[u8]) -> Vec<u8> {
    let mut e = ZlibEncoder::new(Vec::new(), Compression::fast());
    e.write_all(&sub_chunk_count.to_le_bytes()).and_then(|()| e.write_all(payload)).expect("writes to a Vec");
    e.finish().expect("writes to a Vec")
}

/// Inverse of [`pack`].
pub(super) fn unpack(record: &[u8]) -> io::Result<(u32, Vec<u8>)> {
    let mut out = Vec::new();
    ZlibDecoder::new(record).read_to_end(&mut out)?;
    if out.len() < 4 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let payload = out.split_off(4);
    Ok((u32::from_le_bytes(out.try_into().expect("4 bytes")), payload))
}

impl Region {
    /// The file at `path`: empty when missing, unreadable, or written for another registry.
    pub fn load(path: &Path, fingerprint: u64) -> Self {
        match std::fs::read(path) {
            Ok(bytes) => parse(&bytes, fingerprint).unwrap_or_else(|| {
                tracing::warn!(path = %path.display(), "chunk cache region unreadable or for another registry; starting it afresh");
                Self::default()
            }),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(e) => {
                tracing::warn!(path = %path.display(), %e, "chunk cache region unreadable");
                Self::default()
            }
        }
    }

    /// Writes the region whole, through a temporary file so a crash leaves the old one.
    pub fn write(&self, path: &Path, fingerprint: u64) -> io::Result<()> {
        let size = |(r, i): &(Vec<u8>, Indexed)| r.len() + 10 + i.len() * INDEXED_BYTES;
        let mut out = Vec::with_capacity(HEADER + self.chunks.values().map(size).sum::<usize>());
        out.extend_from_slice(MAGIC);
        out.push(VERSION);
        out.extend_from_slice(&fingerprint.to_le_bytes());
        out.extend_from_slice(&(self.chunks.len() as u32).to_le_bytes());
        for (&(x, z), (record, indexed)) in &self.chunks {
            out.extend_from_slice(&[x, z]);
            out.extend_from_slice(&(record.len() as u32).to_le_bytes());
            out.extend_from_slice(record);
            out.extend_from_slice(&(indexed.len() as u32).to_le_bytes());
            for &(id, [x, y, z]) in indexed {
                [id.to_le_bytes(), x.to_le_bytes(), y.to_le_bytes(), z.to_le_bytes()].iter().for_each(|b| out.extend_from_slice(b));
            }
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, &out)?;
        std::fs::rename(&tmp, path)
    }
}

fn parse(bytes: &[u8], fingerprint: u64) -> Option<Region> {
    let (head, mut rest) = bytes.split_at_checked(HEADER)?;
    let u32_at = |b: &[u8]| u32::from_le_bytes(b.try_into().expect("4 bytes"));
    let fits = &head[..4] == MAGIC && head[4] == VERSION && u64::from_le_bytes(head[5..13].try_into().expect("8 bytes")) == fingerprint;
    if !fits {
        return None;
    }
    let mut chunks = HashMap::new();
    for _ in 0..u32_at(&head[13..17]) {
        let (entry, tail) = rest.split_at_checked(6)?;
        let (record, tail) = tail.split_at_checked(u32_at(&entry[2..6]) as usize)?;
        let (count, tail) = tail.split_at_checked(4)?;
        let (blocks, tail) = tail.split_at_checked(u32_at(count) as usize * INDEXED_BYTES)?;
        let at = |b: &[u8], i: usize| u32_at(&b[i * 4..i * 4 + 4]);
        let indexed = blocks.chunks_exact(INDEXED_BYTES).map(|b| (at(b, 0), [1, 2, 3].map(|i| at(b, i) as i32))).collect();
        chunks.insert((entry[0], entry[1]), (record.to_vec(), indexed));
        rest = tail;
    }
    Some(Region { chunks })
}
