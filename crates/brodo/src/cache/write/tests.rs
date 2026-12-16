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

/// `push`'s promise, at version 3: an entry leaving the last block no place a block number
/// names is refused before any of it is written, not at `finish` once all were.
#[test]
fn an_entry_leaving_the_last_block_no_place_is_refused_before_it_is_written() {
    let e = CacheEntry::bytes("b", BTreeMap::new(), vec![1; 64]).unwrap();
    let three = top(Version::Three, 0).unwrap();
    let mut sink = Sink::begin(Vec::new(), three, 0).unwrap();
    push_to(&mut sink, &e).unwrap();
    let blocks = sink.at - 1;
    let most = u32::MAX as usize;
    // The entry ends at the last block number, leaving none for the last block.
    let mut sink = Sink::begin(Vec::new(), three, 0).unwrap();
    sink.at = most - blocks;
    assert!(matches!(push_to(&mut sink, &e), Err(CacheError::TooLarge)));
    assert_eq!(sink.end().unwrap().len(), 2 * BLOCK);
    // One block earlier, the directory's one block and the last fit.
    let mut sink = Sink::begin(Vec::new(), three, 0).unwrap();
    sink.at = most - blocks - 1;
    push_to(&mut sink, &e).unwrap();
    assert!(sink.end().is_ok());
}

/// A hidden file's name holds the file's name while the whole is at most 255 bytes, the
/// longest a name may be, and holds the suffix alone past it.
#[test]
fn a_hidden_name_holds_the_files_name_while_it_fits() {
    let suffix = ".42.7.tmp";
    let fits = "n".repeat(NAME_MAX - 1 - suffix.len());
    let hidden = hidden_name(std::ffi::OsStr::new(&fits), suffix);
    assert_eq!(hidden.len(), NAME_MAX);
    assert_eq!(hidden, std::ffi::OsString::from(format!(".{fits}{suffix}")));
    let over = format!("{fits}n");
    assert_eq!(hidden_name(std::ffi::OsStr::new(&over), suffix), suffix);
    assert_eq!(hidden_name(std::ffi::OsStr::new("a"), suffix), ".a.42.7.tmp");
}
