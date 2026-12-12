use super::*;

/// A source that gives `parts` in turn, each bytes or an error of a kind, then its end.
struct Parts(Vec<Result<Vec<u8>, std::io::ErrorKind>>);

impl Read for Parts {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.0.is_empty() {
            return Ok(0);
        }
        match self.0.remove(0) {
            Ok(b) => {
                buf[..b.len()].copy_from_slice(&b);
                Ok(b.len())
            }
            Err(kind) => Err(kind.into()),
        }
    }
}

/// `read`'s promise, held through the loop it reads with: a read
/// interrupted is tried again, another error ends it.
#[test]
fn a_read_interrupted_is_tried_again_and_another_error_ends_it() {
    use std::io::ErrorKind::{Interrupted, Other};
    let mut blocks = vec![Block::new_zeroed(); 1];
    let mut source = Parts(vec![Ok(vec![1; 16]), Err(Interrupted), Ok(vec![2; 16])]);
    assert_eq!(fill(&mut source, &mut blocks).unwrap(), 32);
    assert_eq!(&blocks.as_bytes()[..32], [[1; 16], [2; 16]].concat());
    let mut source = Parts(vec![Ok(vec![1; 16]), Err(Other), Ok(vec![2; 16])]);
    assert_eq!(fill(&mut source, &mut blocks).map_err(|e| e.kind()), Err(Other));
}
