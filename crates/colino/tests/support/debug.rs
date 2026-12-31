//! An error compared by its text, included by `#[path]` into the readers' tests.

/// An error's `Debug` text: `ReadError` holds an `io::Error`, and so has no `PartialEq`.
pub fn debug(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}
