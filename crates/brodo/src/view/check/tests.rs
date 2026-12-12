use super::*;
use crate::frozen::freeze;
use crate::view::tests::mixed;

/// The `u32` at byte `at` of `b`.
fn word(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// `mixed`'s frozen bytes with the second root entry of `kind` naming the first's index:
/// an upper node, or a tile value, two entries share.
fn shared(kind: u32) -> Vec<u8> {
    let t = mixed();
    let mut b = freeze(&t, &Field::new(&t, 0_u8)).unwrap().as_bytes().to_vec();
    let (count, roots) = (word(&b, 16) as usize, word(&b, 36) as usize * 32);
    let at: Vec<usize> =
        (0..count).map(|i| roots + 32 * i).filter(|e| word(&b, e + 12) == kind).collect();
    let index = word(&b, at[0] + 16).to_le_bytes();
    b[at[1] + 16..at[1] + 20].copy_from_slice(&index);
    b
}

#[test]
fn a_node_or_tile_value_two_root_entries_share_is_refused() {
    // Each entry names an index the counts allow, so the links pass (§2.5); the writer's
    // rules 9 and 11 refuse the sharing, so that no walk reaches one twice.
    for kind in [ROOT_NODE, ROOT_TILE] {
        refused("a shared root entry", &shared(kind), FormatError::Inconsistent("root"));
    }
    let t = mixed();
    let frozen = freeze(&t, &Field::new(&t, 0_u8)).unwrap();
    assert!(frozen.view::<u8>().unwrap().regions().is_ok());
}

/// Bytes with one writer rule broken refused for it (docs/formats.md §2.5, rules 7 to 11).
fn refused(what: &str, b: &[u8], expected: FormatError) {
    let at = GridView::<u8>::new(crate::frozen::aligned(b).as_bytes()).map(|_| ());
    assert_eq!(at, Err(expected), "{what}");
}

#[test]
fn each_writer_rule_broken_is_refused() {
    let t = mixed();
    let good = freeze(&t, &Field::new(&t, 0_u8)).unwrap().as_bytes().to_vec();
    assert_eq!(word(&good, 4), 2);
    assert!(GridView::<u8>::new(crate::frozen::aligned(&good).as_bytes()).is_ok());
    let section = |b: &[u8], i: usize| word(b, 36 + 4 * i) as usize * 32;
    let padding = FormatError::Inconsistent("padding");
    let mut damaged: Vec<(&str, Vec<u8>, FormatError)> = Vec::new();
    for (what, at) in [
        ("header padding", 90),
        ("background beyond its size", 61),
        ("root padding", section(&good, 0) + 24),
        ("upper padding", section(&good, 1) + 8200),
        ("lower padding", section(&good, 2) + 1032),
    ] {
        let mut b = good.clone();
        b[at] = 1;
        damaged.push((what, b, padding));
    }
    // A block after the last section, the header's length counting it.
    let mut b = good.clone();
    b.extend([0; 32]);
    let blocks = word(&b, 56) + 1;
    b[56..60].copy_from_slice(&blocks.to_le_bytes());
    damaged.push(("a block after the last section", b, FormatError::Inconsistent("header")));
    // The two root tiles' places swapped, and two upper nodes' root entries swapped.
    for (what, kind, error) in [
        ("root tiles out of table order", ROOT_TILE, FormatError::Inconsistent("root")),
        ("upper nodes out of Morton order", ROOT_NODE, FormatError::Inconsistent("upper node")),
    ] {
        let mut b = good.clone();
        let entries: Vec<usize> = (0..word(&b, 16) as usize)
            .map(|i| section(&b, 0) + 32 * i)
            .filter(|e| word(&b, e + 12) == kind)
            .collect();
        let (x, y) = (word(&b, entries[0] + 16), word(&b, entries[1] + 16));
        b[entries[0] + 16..entries[0] + 20].copy_from_slice(&y.to_le_bytes());
        b[entries[1] + 16..entries[1] + 20].copy_from_slice(&x.to_le_bytes());
        damaged.push((what, b, error));
    }
    // The second lower node's first child, 0 where its children follow the first's.
    let mut b = good.clone();
    let at = section(&b, 2) + 1056 + 1024;
    assert_ne!(word(&b, at), 0);
    b[at..at + 4].fill(0);
    damaged.push((
        "a first child not the count before it",
        b,
        FormatError::Inconsistent("lower node"),
    ));
    for (what, b, expected) in damaged {
        refused(what, &b, expected);
    }
}

/// A lower node holding neither child nor tile, its counts and links else consistent,
/// is refused (docs/formats.md §2.5, rule 11).
#[test]
fn an_empty_node_is_refused() {
    let empty = Topology::new();
    let mut e = empty.edit();
    e.activate([0, 0, 0]).unwrap();
    e.add_tile(TileLevel::Lower, [128, 0, 0]).unwrap();
    let t = e.commit().unwrap().0;
    let mut b = freeze(&t, &Field::new(&t, 0_u8)).unwrap().as_bytes().to_vec();
    assert_eq!((word(&b, 24), word(&b, 32)), (2, 1));
    // The second lower node's one tile cleared, and the tile values' block dropped.
    let tiles = word(&b, 44) as usize * 32 + 1056 + 512;
    b[tiles..tiles + 512].fill(0);
    b[32..36].fill(0);
    let blocks = word(&b, 56) - 1;
    b[56..60].copy_from_slice(&blocks.to_le_bytes());
    b.truncate(b.len() - 32);
    refused("an empty lower node", &b, FormatError::Inconsistent("lower node"));
}

/// A view of the nodes alone refuses a part off a 32-byte boundary, the other aligned,
/// and a head not of whole blocks.
#[cfg(feature = "archive")]
#[test]
fn a_view_of_the_nodes_refuses_parts_off_their_blocks() {
    let t = mixed();
    let frozen = freeze(&t, &Field::new(&t, 0_u8)).unwrap();
    let b = frozen.as_bytes();
    let len = b.len();
    for (head, tail) in [(&b[..64], &b[len - 31..]), (&b[..33], &b[len - 32..])] {
        assert_eq!(
            GridView::<u8>::nodes(head, tail, len).err(),
            Some(FormatError::Misaligned),
            "a head of {} bytes, a tail of {}",
            head.len(),
            tail.len()
        );
    }
}
