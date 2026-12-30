//! Hermite data on levels made of a ball, for the tests of `HermiteLevels`: plain tables of
//! leaves, broken as a test likes, and their signs read as docs/formats.md §12.1 finds them.

use std::collections::BTreeMap;

use brodo::error::HermiteError;
use brodo::field::Field;
use brodo::hermite::{Crossing, Crossings, HermiteLevels};
use brodo::levels::Levels;
use brodo::topology::Topology;
use brodo::tree::{Coord, TileLevel};

/// A leaf's signs, its refined octants and its crossings by axis and place.
#[derive(Clone)]
pub struct Leaf {
    pub signs: [u8; 512],
    pub mask: u8,
    pub crossings: BTreeMap<(usize, usize), Crossing>,
}

/// One table of leaves a level, and level 0's lower tile inside the ball, if it has one.
#[derive(Clone)]
pub struct Stage {
    pub levels: Vec<BTreeMap<Coord, Leaf>>,
    pub tile: Option<Coord>,
}

/// A ball, its centre and radius in voxels of level 0.
#[derive(Clone, Copy, Debug)]
pub struct Ball {
    pub centre: [f64; 3],
    pub radius: f64,
}

impl Ball {
    /// The sign of point `v` of level `l`.
    fn sign(&self, l: usize, v: Coord) -> u8 {
        let h = 0.5_f64.powi(i32::try_from(l).unwrap());
        let d: f64 = v.iter().zip(self.centre).map(|(x, c)| (f64::from(*x) * h - c).powi(2)).sum();
        u8::from(d < self.radius * self.radius)
    }

    /// The leaf at `o` of level `l`, as the whole ball's Hermite data there has it.
    fn leaf(&self, l: usize, o: Coord) -> Leaf {
        let mut leaf = Leaf { signs: [0; 512], mask: 0, crossings: BTreeMap::new() };
        for place in 0..512 {
            let v = point(o, place);
            leaf.signs[place] = self.sign(l, v);
            for axis in 0..3 {
                if after(v, axis).map_or(0, |w| self.sign(l, w)) != leaf.signs[place] {
                    leaf.crossings.insert((axis, place), crossing(axis, leaf.signs[place]));
                }
            }
        }
        leaf
    }

    /// Whether level `l` needs its leaf at `o`: a surface crosses an edge it owns, or the
    /// level above does not give each of its signs.
    fn needs(&self, l: usize, o: Coord) -> bool {
        let differs = |v: Coord| self.sign(l, v) != self.sign(l - 1, v.map(|c| c >> 1));
        !self.leaf(l, o).crossings.is_empty() || (0..512).any(|p| differs(point(o, p)))
    }
}

pub fn point(o: Coord, place: usize) -> Coord {
    let p = i32::try_from(place).unwrap();
    [o[0] + p % 8, o[1] + p / 8 % 8, o[2] + p / 64]
}

/// The point after `v` along `axis`, none beyond the range of coordinates.
pub fn after(mut v: Coord, axis: usize) -> Option<Coord> {
    v[axis] = v[axis].checked_add(1)?;
    Some(v)
}

/// A crossing on an edge along `axis` whose lower end has the sign given.
pub fn crossing(axis: usize, lower: u8) -> Crossing {
    let mut normal = [0.0; 3];
    normal[axis] = if lower == 1 { 1.0 } else { -1.0 };
    Crossing::new(0.25, normal, 0)
}

/// The corner of the block over octant `k` of the leaf at `o`.
pub fn corner(o: Coord, k: usize) -> Coord {
    [0, 1, 2].map(|a| 2 * (o[a] + if k >> a & 1 == 1 { 4 } else { 0 }))
}

/// The leaf-sized regions a block's points lie in: its own and the seven past its upper sides.
fn regions(corner: Coord) -> impl Iterator<Item = Coord> {
    (0..8).map(move |k| [0, 1, 2].map(|a| corner[a] + if k >> a & 1 == 1 { 8 } else { 0 }))
}

impl Stage {
    /// `ball` on level 0's `leaves`, with a level more for each function of `marks`, which
    /// gives the octants to refine of the leaf at an origin; `extra` says whether to hold a
    /// leaf no surface asks for.
    pub fn of(
        ball: Ball,
        leaves: &[Coord],
        tile: Option<Coord>,
        marks: &[&dyn Fn(Coord) -> u8],
        extra: &dyn Fn(Coord) -> bool,
    ) -> Stage {
        let coarsest = leaves.iter().map(|o| (*o, ball.leaf(0, *o))).collect();
        let mut stage = Stage { levels: vec![coarsest], tile };
        for (l, marks) in (1..).zip(marks) {
            let blocks = stage.blocks(l - 1);
            let above = stage.levels.last_mut().unwrap();
            let mut fine = BTreeMap::new();
            for (o, leaf) in above.iter_mut() {
                // Only a leaf over a refined octant is refined itself.
                if l == 1 || blocks.contains(o) {
                    leaf.mask = marks(*o);
                }
                for k in (0..8).filter(|k| leaf.mask >> k & 1 == 1) {
                    for f in regions(corner(*o, k)) {
                        if ball.needs(l, f) || extra(f) {
                            fine.insert(f, ball.leaf(l, f));
                        }
                    }
                }
            }
            stage.levels.push(fine);
        }
        stage
    }

    /// The corners of the blocks level `l` has, over the refined octants of the one above.
    pub fn blocks(&self, l: usize) -> Vec<Coord> {
        let Some(above) = l.checked_sub(1) else { return Vec::new() };
        let marked = |(o, leaf): (&Coord, &Leaf)| {
            let (o, mask) = (*o, leaf.mask);
            (0..8).filter(move |k| mask >> k & 1 == 1).map(move |k| corner(o, k))
        };
        self.levels[above].iter().flat_map(marked).collect()
    }

    /// The sign level `l`'s leaves hold at `v`.
    pub fn held(&self, l: usize, v: Coord) -> Option<u8> {
        let leaf = self.levels[l].get(&v.map(|c| c & !7))?;
        let [x, y, z] = v.map(|c| usize::try_from(c & 7).unwrap());
        Some(leaf.signs[x + 8 * y + 64 * z])
    }

    /// Level `l`'s sign at `v`, as §12.1 finds it.
    pub fn sign(&self, l: usize, v: Coord) -> u8 {
        self.held(l, v).unwrap_or_else(|| match l {
            0 => u8::from(self.tile == Some(v.map(|c| c & !7))),
            _ => self.sign(l - 1, v.map(|c| c >> 1)),
        })
    }

    /// The sign at the upper end of level `l`'s edge along `axis` from the leaf point `v`,
    /// none where the edge is not judged: its end in no leaf, and it in none of the `blocks`.
    pub fn judged(&self, l: usize, blocks: &[Coord], v: Coord, axis: usize) -> Option<u8> {
        let Some(w) = after(v, axis) else { return Some(0) };
        let in_block = |b: &Coord| {
            (0..3).all(|a| (0..=if a == axis { 7 } else { 8 }).contains(&v[a].wrapping_sub(b[a])))
        };
        let judged = l == 0 || self.held(l, w).is_some() || blocks.iter().any(in_block);
        judged.then(|| self.sign(l, w))
    }

    /// Puts level `l`'s crossings right for its signs.
    pub fn cross_again(&mut self, l: usize) {
        let blocks = self.blocks(l);
        let mut put = Vec::new();
        for (o, leaf) in &self.levels[l] {
            for place in 0..512 {
                let v = point(*o, place);
                for axis in 0..3 {
                    let Some(sign) = self.judged(l, &blocks, v, axis) else { continue };
                    let here = leaf.signs[place];
                    let c = (sign != here).then(|| crossing(axis, here));
                    put.push((*o, (axis, place), c));
                }
            }
        }
        for (o, edge, c) in put {
            let held = &mut self.levels[l].get_mut(&o).unwrap().crossings;
            match c {
                Some(c) => held.insert(edge, c),
                None => held.remove(&edge),
            };
        }
    }

    /// Level `l`'s topology.
    pub fn topology(&self, l: usize) -> Topology {
        let empty = Topology::new();
        let mut e = empty.edit();
        for o in self.levels[l].keys() {
            e.activate(*o).unwrap();
        }
        if let Some(o) = self.tile.filter(|_| l == 0) {
            e.add_tile(TileLevel::Lower, o).unwrap();
        }
        e.commit().unwrap().0
    }

    /// Level `l`'s signs and crossings on its topology `t`.
    pub fn part(&self, l: usize, t: &Topology) -> (Field<u8>, Crossings) {
        let mut signs = Field::new(t, 0_u8);
        if self.tile.is_some() && l == 0 {
            let n = t.tile_numbers().next().unwrap();
            signs.set_tile(t, n, 1).unwrap();
        }
        let mut b = Crossings::builder(t);
        for n in t.leaf_numbers() {
            let leaf = &self.levels[l][&t.leaf_origin(n).unwrap()];
            *signs.leaf_mut(t, n).unwrap() = leaf.signs;
            let on = |axis: usize| -> Vec<(usize, Crossing)> {
                leaf.crossings.range((axis, 0)..(axis + 1, 0)).map(|((_, p), c)| (*p, *c)).collect()
            };
            b.leaf(n, [&on(0), &on(1), &on(2)]).unwrap();
        }
        (signs, b.build().unwrap())
    }

    /// The levels, refused where a leaf lies over nothing refined.
    pub fn levels(&self) -> Result<Levels, brodo::error::LevelsError> {
        let t: Vec<Topology> = (0..self.levels.len()).map(|l| self.topology(l)).collect();
        let masks = |(t, leaves): (&Topology, &BTreeMap<Coord, Leaf>)| {
            t.leaf_numbers().map(|n| leaves[&t.leaf_origin(n).unwrap()].mask).collect()
        };
        let mut masks: Vec<Vec<u8>> = t.iter().zip(&self.levels).map(masks).collect();
        masks.pop();
        Levels::new(t, masks)
    }

    /// The set on `levels`, this stage's own.
    pub fn make(&self, levels: Levels, names: Vec<String>) -> Result<HermiteLevels, HermiteError> {
        let parts = (0..levels.count()).map(|l| self.part(l, levels.topology(l).unwrap()));
        let parts = parts.collect();
        HermiteLevels::new(levels, parts, names)
    }
}
