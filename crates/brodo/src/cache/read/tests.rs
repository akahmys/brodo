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
    assert_eq!(fill(&mut source, &mut blocks, usize::MAX).unwrap(), 32);
    assert_eq!(&blocks.as_bytes()[..32], [[1; 16], [2; 16]].concat());
    let mut source = Parts(vec![Ok(vec![1; 16]), Err(Other), Ok(vec![2; 16])]);
    assert_eq!(fill(&mut source, &mut blocks, usize::MAX).map_err(|e| e.kind()), Err(Other));
}

/// A source holding more than it reported grows the room it is read into no further than
/// the most it may give, so that the memory it makes stays near the limit.
#[test]
fn the_room_a_source_is_read_into_grows_no_further_than_it_may_give() {
    let many = |_: usize| std::io::repeat(7);
    let mut blocks = vec![Block::new_zeroed(); 1];
    assert_eq!(fill(&mut many(5).take(5 * 32), &mut blocks, 5).unwrap(), 5 * 32);
    assert_eq!(blocks.len(), 5);
    let mut blocks = vec![Block::new_zeroed(); 1];
    assert_eq!(fill(&mut many(9).take(6 * 32), &mut blocks, 6).unwrap(), 6 * 32);
    assert_eq!(blocks.len(), 6);
    let bytes = read_most(many(9).take(6 * 32 + 1), 32, 6 * 32 + 1).unwrap();
    assert_eq!((bytes.len(), bytes.capacity()), (6 * 32 + 1, 6 * 32 + 1));
    let bytes = read_most(
        Parts(vec![Ok(vec![1; 3]), Err(std::io::ErrorKind::Interrupted), Ok(vec![2; 3])]),
        0,
        100,
    )
    .unwrap();
    assert_eq!(bytes, [1, 1, 1, 2, 2, 2]);
}

/// Room is grown by doubling to the most a source may give, never past it, and not while
/// the bytes read fit; an error but an interruption ends the read.
#[test]
fn the_room_bytes_are_read_into_doubles_to_the_most() {
    let parts = |n: usize| Parts((0..n).map(|_| Ok(vec![5; 30])).collect());
    let bytes = read_most(parts(10), 0, 300).unwrap();
    assert_eq!((bytes.len(), bytes.capacity()), (300, 300));
    let bytes = read_most(parts(3), 0, 1000).unwrap();
    assert_eq!((bytes.len(), bytes.capacity()), (90, 120));
    let bytes = read_most(parts(2), 60, 1000).unwrap();
    assert_eq!((bytes.len(), bytes.capacity()), (60, 60));
    let mut source = parts(1);
    source.0.push(Err(std::io::ErrorKind::Other));
    source.0.push(Ok(vec![5; 30]));
    assert_eq!(read_most(source, 0, 100).map_err(|e| e.kind()), Err(std::io::ErrorKind::Other));
}

/// Blocks are added only once those held are full.
#[test]
fn blocks_are_added_once_those_held_are_full() {
    let mut blocks = vec![Block::new_zeroed(); 1];
    assert_eq!(fill(&mut Parts(vec![Ok(vec![3; 16])]), &mut blocks, 5).unwrap(), 16);
    assert_eq!(blocks.len(), 1);
}

/// Room is given back where a source grew it past the bytes, not for the block more a
/// file's own room holds.
#[test]
fn room_grown_past_the_bytes_is_given_back() {
    assert!(!grown_past(8, 9));
    assert!(!grown_past(5, 5));
    assert!(grown_past(5, 8));
    assert!(grown_past(1, 3));
}
