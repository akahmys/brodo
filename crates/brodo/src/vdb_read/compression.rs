//! A node's values as stored (docs/formats.md §9.7, §9.8): as they are, or a Blosc chunk of
//! LZ4 blocks, its streams split and its bytes shuffled or not, checked as it is decoded.

use super::*;

/// Blosc's flag bits (docs/formats.md §9.8).
const BLOSC_SHUFFLE: u8 = 1;
const BLOSC_MEMCPY: u8 = 2;
const BLOSC_BITSHUFFLE: u8 = 4;
const BLOSC_NO_SPLIT: u8 = 0x10;
const BLOSC_LZ4: u8 = 1;

/// The `raw` bytes of a node's values stored (docs/formats.md §9.8): as they are, or with
/// Blosc, after their `i64` count, a chunk or as they are.
pub(super) fn stored<'a>(
    c: &mut Cursor<'a>,
    raw: usize,
    flags: u32,
) -> Result<Cow<'a, [u8]>, VdbError> {
    if flags & BLOSC == 0 {
        return Ok(Cow::Borrowed(c.take(raw, "values")?));
    }
    let n = c.i64("values' byte count")?;
    if n > 0 {
        let len = usize::try_from(n).map_err(|_| VdbError::Malformed("values' byte count"))?;
        return blosc(c.take(len, "Blosc chunk")?, raw).map(Cow::Owned);
    }
    if n.checked_neg().and_then(|m| usize::try_from(m).ok()) != Some(raw) {
        return Err(VdbError::Malformed("values' byte count"));
    }
    Ok(Cow::Borrowed(c.take(raw, "values")?))
}

/// A Blosc chunk of `raw` bytes decoded (docs/formats.md §9.8).
fn blosc(chunk: &[u8], raw: usize) -> Result<Vec<u8>, VdbError> {
    let mut c = Cursor { bytes: chunk, at: 0 };
    let (version, _, flags, size) =
        (c.u8("Blosc")?, c.u8("Blosc")?, c.u8("Blosc")?, c.u8("Blosc")?);
    let mut word = || c.u32("Blosc").map(|w| usize::try_from(w).unwrap_or(usize::MAX));
    let (nbytes, block, cbytes) = (word()?, word()?, word()?);
    if version != 2 {
        return Err(VdbError::Unsupported("a Blosc chunk of another format version"));
    }
    if cbytes != chunk.len() || nbytes != raw {
        return Err(VdbError::Malformed("Blosc chunk"));
    }
    if flags & BLOSC_MEMCPY != 0 {
        let out = c.take(nbytes, "Blosc chunk")?;
        return if c.at == chunk.len() {
            Ok(out.to_vec())
        } else {
            Err(VdbError::Malformed("Blosc chunk"))
        };
    }
    if flags >> 5 != BLOSC_LZ4 || flags & BLOSC_BITSHUFFLE != 0 {
        return Err(VdbError::Unsupported("a Blosc codec other than LZ4 with byte shuffle"));
    }
    if nbytes == 0 {
        return Err(VdbError::Malformed("Blosc chunk"));
    }
    if nbytes > block {
        return Err(VdbError::Unsupported("a Blosc chunk of more than one block"));
    }
    let start = c.i32("Blosc block start")?;
    if usize::try_from(start).ok() != Some(c.at) {
        return Err(VdbError::Malformed("Blosc chunk"));
    }
    let splits = if flags & BLOSC_NO_SPLIT == 0 && nbytes == block { usize::from(size) } else { 1 };
    if splits == 0 || nbytes % splits != 0 {
        return Err(VdbError::Malformed("Blosc chunk"));
    }
    let out = streams(&mut c, splits, nbytes / splits)?;
    if c.at != chunk.len() {
        return Err(VdbError::Malformed("Blosc chunk"));
    }
    Ok(if flags & BLOSC_SHUFFLE != 0 { unshuffle(&out, usize::from(size)) } else { out })
}

/// A block's `splits` streams of `part` bytes each, each an `i32` length and that many
/// bytes, LZ4's block format or, of the stream's own length, as it is.
fn streams(c: &mut Cursor<'_>, splits: usize, part: usize) -> Result<Vec<u8>, VdbError> {
    let mut out = Vec::with_capacity(splits.saturating_mul(part));
    for _ in 0..splits {
        let len = usize::try_from(c.i32("Blosc split")?)
            .map_err(|_| VdbError::Malformed("Blosc split"))?;
        let bytes = c.take(len, "Blosc split")?;
        if len == part {
            out.extend_from_slice(bytes);
        } else {
            let mut buf = vec![0_u8; part];
            if lz4_flex::block::decompress_into(bytes, &mut buf).ok() != Some(part) {
                return Err(VdbError::Malformed("LZ4 block"));
            }
            out.extend(buf);
        }
    }
    Ok(out)
}

/// A block byte-shuffled by `size` restored: of its m whole values, byte b of value j is
/// at b × m + j; a remainder past them stays in place.
fn unshuffle(block: &[u8], size: usize) -> Vec<u8> {
    let mut out = block.to_vec();
    let m = block.len().checked_div(size).unwrap_or(0);
    if m == 0 || size < 2 {
        return out;
    }
    for (b, stream) in block.chunks_exact(m).take(size).enumerate() {
        for (j, byte) in stream.iter().enumerate() {
            if let Some(o) = out.get_mut(j * size + b) {
                *o = *byte;
            }
        }
    }
    out
}
