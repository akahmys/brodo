//! The most a reader takes from an untrusted file or makes of it (ADR-0035): beyond it,
//! reading fails.

/// The most a reader takes from an untrusted file, or makes of one; beyond it, reading is
/// refused. It has no `Default`: how much a reader may take is the caller's to choose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Limits {
    /// The most bytes: a file's own, or what a reader makes of it, as each reader states.
    pub bytes: u64,
}

impl Limits {
    /// At most `bytes` bytes.
    pub const fn new(bytes: u64) -> Limits {
        Limits { bytes }
    }

    /// The same limits, with at most `bytes` bytes.
    #[must_use]
    pub const fn with_bytes(self, bytes: u64) -> Limits {
        Limits { bytes, ..self }
    }
}
