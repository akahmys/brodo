use super::*;

/// A sink that takes `room` bytes, then fails every write, as a pipe may; it cannot seek.
struct Full {
    room: usize,
}

impl std::io::Write for Full {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.room < buf.len() {
            return Err(std::io::ErrorKind::StorageFull.into());
        }
        self.room -= buf.len();
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// `Writer`'s promise, held by the sink it writes through: an entry whose writing
/// fails fails the writer, which refuses every later entry and its end.
#[test]
fn a_sink_whose_writing_failed_writes_no_more() {
    let e = CacheEntry::bytes("b", BTreeMap::new(), vec![1; 64]).unwrap();
    let three = top(Version::Three, 0).unwrap();
    let mut sink = Sink::begin(Full { room: 3 * BLOCK }, three, 0).unwrap();
    assert!(matches!(push_to(&mut sink, &e), Err(CacheError::Io(_))));
    assert!(matches!(push_to(&mut sink, &e), Err(CacheError::WriterFailed)));
    assert!(matches!(sink.end(), Err(CacheError::WriterFailed)));
    // The header, the entry's metadata and payload, its directory entry and the last block.
    let mut sink = Sink::begin(Full { room: 6 * BLOCK }, three, 0).unwrap();
    push_to(&mut sink, &e).unwrap();
    assert!(sink.end().is_ok());
}
