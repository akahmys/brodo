//! A file's bytes read in order, each value refused where the file ends before it.

use super::*;

/// The bytes of a file, read from `at` on.
pub(super) struct Cursor<'a> {
    pub(super) bytes: &'a [u8],
    pub(super) at: usize,
}

impl<'a> Cursor<'a> {
    pub(super) fn take(&mut self, n: usize, what: &'static str) -> Result<&'a [u8], VdbError> {
        let end = self.at.checked_add(n).ok_or(VdbError::Malformed(what))?;
        let out = self.bytes.get(self.at..end).ok_or(VdbError::Malformed(what))?;
        self.at = end;
        Ok(out)
    }

    pub(super) fn array<const N: usize>(
        &mut self,
        what: &'static str,
    ) -> Result<[u8; N], VdbError> {
        self.take(N, what)?.try_into().map_err(|_| VdbError::Malformed(what))
    }

    pub(super) fn u8(&mut self, what: &'static str) -> Result<u8, VdbError> {
        Ok(u8::from_le_bytes(self.array(what)?))
    }

    pub(super) fn u32(&mut self, what: &'static str) -> Result<u32, VdbError> {
        Ok(u32::from_le_bytes(self.array(what)?))
    }

    pub(super) fn i32(&mut self, what: &'static str) -> Result<i32, VdbError> {
        Ok(i32::from_le_bytes(self.array(what)?))
    }

    pub(super) fn i64(&mut self, what: &'static str) -> Result<i64, VdbError> {
        Ok(i64::from_le_bytes(self.array(what)?))
    }

    pub(super) fn f64(&mut self, what: &'static str) -> Result<f64, VdbError> {
        Ok(f64::from_le_bytes(self.array(what)?))
    }

    pub(super) fn value<T: Value>(&mut self, what: &'static str) -> Result<T, VdbError> {
        T::get(self.take(T::SIZE, what)?).ok_or(VdbError::Malformed(what))
    }

    /// A string's bytes: a `u32` length and that many bytes.
    pub(super) fn string(&mut self, what: &'static str) -> Result<&'a [u8], VdbError> {
        let len = usize::try_from(self.u32(what)?).map_err(|_| VdbError::Malformed(what))?;
        self.take(len, what)
    }

    /// A mask of `places` places, as `u64` words.
    pub(super) fn mask(&mut self, places: usize, what: &'static str) -> Result<Vec<u64>, VdbError> {
        let bytes = self.take(places / 8, what)?;
        Ok(bytes.as_chunks::<8>().0.iter().map(|w| u64::from_le_bytes(*w)).collect())
    }
}

/// Whether place `p` of a mask is set.
pub(super) fn bit(mask: &[u64], p: usize) -> bool {
    mask.get(p / 64).is_some_and(|w| w >> (p % 64) & 1 == 1)
}

pub(super) fn utf8(bytes: &[u8], what: &'static str) -> Result<String, VdbError> {
    String::from_utf8(bytes.to_vec()).map_err(|_| VdbError::Malformed(what))
}
