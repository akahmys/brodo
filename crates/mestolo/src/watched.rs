//! The program's standard output, watched for its reader closing it.

use std::io::{ErrorKind, Write};

/// A writer that notes whether its reader closed it: a write refused as a broken pipe.
pub(crate) struct Watched<W> {
    pub(crate) inner: W,
    pub(crate) closed: bool,
}

impl<W: Write> Write for Watched<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let written = self.inner.write(buf);
        self.note(written)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        let flushed = self.inner.flush();
        self.note(flushed)
    }
}

impl<W> Watched<W> {
    fn note<T>(&mut self, r: std::io::Result<T>) -> std::io::Result<T> {
        if r.as_ref().is_err_and(|e| e.kind() == ErrorKind::BrokenPipe) {
            self.closed = true;
        }
        r
    }
}

#[cfg(test)]
mod tests;
