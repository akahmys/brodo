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
