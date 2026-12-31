//! Bytes aligned as a frozen grid's are, included by `#[path]` into the tests that read
//! frozen buffers.

use zerocopy::{FromBytes, Immutable, IntoBytes, KnownLayout};

/// 32 bytes, aligned to 32.
#[derive(FromBytes, IntoBytes, Immutable, KnownLayout, Clone, Copy)]
#[repr(C, align(32))]
pub struct Block(pub [u8; 32]);

/// A 32-byte aligned copy of some bytes, as a file read into memory would be.
pub fn aligned(bytes: &[u8]) -> Vec<Block> {
    let mut out = vec![Block([0; 32]); bytes.len().div_ceil(32)];
    out.as_mut_bytes()[..bytes.len()].copy_from_slice(bytes);
    out
}
