//! The leaf manifest (ARCHITECTURE.md §4.3, ADR-0014): what lies one leaf away from each
//! leaf in each of the 26 directions, rebuilt with its topology at each commit. A row is 26
//! numbers and a `u64` of what each numbers, 112 bytes: a leaf, a tile, or the background,
//! whose number is never read. A tile's level is its topology's, so the topology makes a
//! row's `Location`s; the directions, `Offset`, are public as `topology::Offset`.

use crate::error::TreeError;
use crate::topology::{LeafNumber, Location};
use crate::tree::Coord;

/// Voxels along a leaf's edge: the step to a neighbouring leaf.
const LEAF_EDGE: i32 = 8;
/// The directions to a leaf's neighbours.
pub const DIRECTIONS: usize = 26;
/// The place of the centre among the 27 cells of a 3³ block, x fastest.
const CENTRE: u8 = 13;

/// One of the 26 directions from a leaf to a neighbour, numbered with x fastest over
/// (dx, dy, dz) in {-1, 0, 1}³, the centre left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Offset(u8);

impl Offset {
    /// Every direction, in order.
    pub fn all() -> impl Iterator<Item = Offset> {
        (0..26).map(Offset)
    }

    /// The direction's number, below 26.
    pub fn index(self) -> usize {
        usize::from(self.0)
    }

    /// The direction numbered `i`, as `index` gives it; none from 26 on.
    pub fn from_index(i: usize) -> Option<Offset> {
        u8::try_from(i).ok().filter(|&i| usize::from(i) < DIRECTIONS).map(Offset)
    }

    /// The direction of a step of `d` leaves along x, y and z, as `delta` gives it; none
    /// unless each is -1, 0 or 1, nor for the step of none.
    pub fn from_delta(d: [i32; 3]) -> Option<Offset> {
        let [x, y, z] =
            d.map(|k| k.checked_add(1).and_then(|k| u8::try_from(k).ok()).filter(|&k| k < 3));
        let c = x? + 3 * y? + 9 * z?;
        match c.cmp(&CENTRE) {
            std::cmp::Ordering::Less => Some(Offset(c)),
            std::cmp::Ordering::Equal => None,
            std::cmp::Ordering::Greater => Some(Offset(c - 1)),
        }
    }

    /// The direction's place among the 27 cells of a 3³ block.
    fn cell(self) -> u8 {
        if self.0 < CENTRE { self.0 } else { self.0 + 1 }
    }

    /// The step in leaves along x, y and z, each -1, 0 or 1.
    pub fn delta(self) -> [i32; 3] {
        let c = i32::from(self.cell());
        [c % 3 - 1, (c / 3) % 3 - 1, c / 9 - 1]
    }

    /// The direction back.
    pub fn opposite(self) -> Offset {
        let c = 26 - self.cell();
        Offset(if c < CENTRE { c } else { c - 1 })
    }
}

/// The origin of the leaf one step away, or nothing beyond the `i32` range.
fn step(origin: Coord, d: [i32; 3]) -> Option<Coord> {
    let mut out = origin;
    for (o, k) in out.iter_mut().zip(d) {
        *o = o.checked_add(k * LEAF_EDGE)?;
    }
    Some(out)
}

/// What lies one leaf away in one direction, as a row keeps it: a tile's level left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Neighbour {
    Leaf(u32),
    Tile(u32),
    Background,
}

/// A leaf's row: what lies in each direction, a number and what it numbers.
#[derive(Debug, Clone)]
pub(crate) struct Row {
    numbers: [u32; DIRECTIONS],
    /// Bit `d` set for a leaf in direction `d`, bit `TILES + d` for a tile; neither for the
    /// background.
    kinds: u64,
}

/// The first of the tiles' bits in `Row::kinds`.
const TILES: usize = 32;

impl Row {
    fn new(locations: impl Iterator<Item = Location>) -> Row {
        let mut row = Row { numbers: [0; DIRECTIONS], kinds: 0 };
        for ((number, d), l) in row.numbers.iter_mut().zip(0..DIRECTIONS).zip(locations) {
            match l {
                Location::Leaf(m) => {
                    *number = m.get();
                    row.kinds |= 1 << d;
                }
                Location::Tile(m, _) => {
                    *number = m.get();
                    row.kinds |= 1 << (TILES + d);
                }
                Location::Background => {}
            }
        }
        row
    }

    /// What lies in direction `d`.
    pub(crate) fn at(&self, d: Offset) -> Neighbour {
        let i = d.index();
        if self.kinds >> i & 1 == 1 {
            Neighbour::Leaf(self.numbers[i])
        } else if self.kinds >> (TILES + i) & 1 == 1 {
            Neighbour::Tile(self.numbers[i])
        } else {
            Neighbour::Background
        }
    }
}

/// What lies next to each leaf, in leaf-number order.
#[derive(Debug, Clone)]
pub(crate) struct LeafManifest {
    rows: Vec<Row>,
}

impl LeafManifest {
    /// The manifest of a topology of no leaves.
    pub(crate) const fn empty() -> Self {
        Self { rows: Vec::new() }
    }

    /// Builds the manifest of the leaves at `origins`, in leaf-number order, locating each
    /// neighbour with `locate`, in turn, so that it may keep the path of the last. A
    /// neighbour beyond the `i32` range is the background.
    pub(crate) fn build(origins: &[Coord], mut locate: impl FnMut(Coord) -> Location) -> Self {
        let rows = origins
            .iter()
            .map(|o| {
                Row::new(
                    Offset::all()
                        .map(|d| step(*o, d.delta()).map_or(Location::Background, &mut locate)),
                )
            })
            .collect();
        Self { rows }
    }

    /// A leaf's row.
    pub(crate) fn row(&self, n: LeafNumber) -> Result<&Row, TreeError> {
        self.rows.get(n.get() as usize).ok_or(TreeError::UnknownLeaf(n.get()))
    }
}

#[cfg(test)]
mod tests;
