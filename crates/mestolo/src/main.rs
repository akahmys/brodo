//! The `mestolo` program: runs the command its arguments give, and on an error writes it to
//! standard error and exits with status 2 for a command line refused, 1 otherwise. Standard
//! output closed by its reader, as by `head`, ends the program quietly with status 0.

#![expect(clippy::print_stderr, reason = "a program reports its error on standard error")]

use std::io::{ErrorKind, Write};
use std::process::ExitCode;

/// A writer that notes whether its reader closed it: a write refused as a broken pipe.
struct Watched<W> {
    inner: W,
    closed: bool,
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

fn main() -> ExitCode {
    let mut out = Watched { inner: std::io::stdout().lock(), closed: false };
    let done = mestolo::args::parse(std::env::args_os().skip(1))
        .and_then(|c| mestolo::run(&c, &mut out))
        .and_then(|()| Ok(out.flush()?));
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) if out.closed => ExitCode::SUCCESS,
        Err(e) if e.is_usage() => {
            eprintln!("mestolo: {e}\n\n{}", mestolo::USAGE);
            ExitCode::from(2)
        }
        Err(e) => {
            eprintln!("mestolo: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A writer refusing every write with `kind`.
    struct Refusing(ErrorKind);

    impl Write for Refusing {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(self.0.into())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Err(self.0.into())
        }
    }

    /// A broken pipe, written or flushed, is noted as the reader closing; another error is
    /// not, and every error is handed on.
    #[test]
    fn only_a_broken_pipe_is_taken_for_the_reader_closing() {
        for (kind, closed) in [(ErrorKind::BrokenPipe, true), (ErrorKind::Other, false)] {
            let mut w = Watched { inner: Refusing(kind), closed: false };
            assert!(w.write(b"x").is_err());
            assert_eq!(w.closed, closed, "{kind:?} written");
            let mut w = Watched { inner: Refusing(kind), closed: false };
            assert!(w.flush().is_err());
            assert_eq!(w.closed, closed, "{kind:?} flushed");
        }
        let mut w = Watched { inner: Vec::new(), closed: false };
        assert_eq!(w.write(b"ab").unwrap(), 2);
        w.flush().unwrap();
        assert_eq!((w.inner.as_slice(), w.closed), (&b"ab"[..], false));
    }
}
