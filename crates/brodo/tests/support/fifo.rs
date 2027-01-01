//! A named pipe to read from, included by `#[path]` into the tests of a reader's limit; the
//! file that includes it includes `scratch.rs` too.

use std::io::Write;
use std::path::Path;

use crate::scratch;

/// What `read_from` gives of a named pipe, which reports no length, written 1 MiB of zeros:
/// the reader stops at its limit and closes the pipe, and the rest is refused.
pub fn read_of_a_fifo<T>(name: &str, read_from: impl FnOnce(&Path) -> T) -> T {
    let path = scratch::dir().join(name);
    std::fs::remove_file(&path).unwrap_or(());
    let made = std::process::Command::new("mkfifo").arg(&path).status().unwrap();
    assert!(made.success());
    assert_eq!(std::fs::metadata(&path).unwrap().len(), 0);
    let writer = {
        let path = path.clone();
        std::thread::spawn(move || {
            let mut pipe = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
            pipe.write_all(&vec![0_u8; 1 << 20]).unwrap_or(());
        })
    };
    let read = read_from(&path);
    writer.join().unwrap();
    std::fs::remove_file(&path).unwrap_or(());
    read
}
