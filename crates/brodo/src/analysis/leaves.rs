//! Each leaf's components, found on a mask of its voxels, every leaf in parallel.

use rayon::prelude::*;

use super::units::Units;
use super::{EXCLUDED, forward};
use crate::field::{LEAF_VOXELS, Value};

/// The voxels of a leaf that meet the condition: bit `p % 64` of word `p / 64` for the voxel
/// at place `p`, x fastest.
type Mask = [u64; 8];

fn mask<T: Value>(leaf: &[T; LEAF_VOXELS], meets: &impl Fn(T) -> bool) -> Mask {
    let mut m = [0_u64; 8];
    for (p, v) in leaf.iter().enumerate() {
        m[p >> 6] |= u64::from(meets(*v)) << (p & 63);
    }
    m
}

/// The place of the voxel at `[x, y, z]` in a leaf, if it lies in it.
fn in_leaf(c: [i32; 3]) -> Option<usize> {
    let [x, y, z] = c.map(|k| usize::try_from(k).ok().filter(|k| *k < 8));
    Some(x? + 8 * y? + 64 * z?)
}

/// Finds the components of a leaf's voxels in `m`, joining each voxel meeting the condition
/// to its neighbours by `offsets` that do too, and writes each voxel's component to `out`,
/// numbered in the order of its first voxel, x fastest, or leaves `EXCLUDED` there; returns
/// how many there are. A join links the larger root under the smaller, so a component's
/// root is its first voxel, numbered before the voxels after it.
fn components(m: &Mask, offsets: &[[i32; 3]], out: &mut [u32]) -> u32 {
    let has = |p: usize| (m[p >> 6] >> (p & 63)) & 1 == 1;
    let mut parent: [u16; LEAF_VOXELS] = std::array::from_fn(|p| u16::try_from(p).unwrap_or(0));
    let find = |parent: &mut [u16; LEAF_VOXELS], mut x: usize| loop {
        let p = usize::from(parent[x]);
        if p == x {
            return x;
        }
        let grand = parent[p];
        parent[x] = grand;
        x = usize::from(grand);
    };
    for p in (0..LEAF_VOXELS).filter(|p| has(*p)) {
        let c = [p & 7, (p >> 3) & 7, p >> 6].map(|k| i32::try_from(k).unwrap_or(0));
        for e in offsets {
            let Some(q) = in_leaf([0, 1, 2].map(|k| c[k] + e[k])) else { continue };
            if has(q) {
                let (ra, rb) = (find(&mut parent, p), find(&mut parent, q));
                // The smaller root is its own parent.
                parent[ra.max(rb)] = parent[ra.min(rb)];
            }
        }
    }
    let mut count = 0;
    for p in (0..LEAF_VOXELS).filter(|p| has(*p)) {
        let r = find(&mut parent, p);
        out[p] = if r == p {
            count += 1;
            count - 1
        } else {
            out[r]
        };
    }
    count
}

/// Each leaf's components (`components`), found for every leaf in parallel, and each
/// leaf's first unit: a leaf's components are units in leaf order, so that a component's
/// first unit is that of its first voxel, as if each voxel were a unit.
pub(super) struct Leaves {
    /// Each voxel's component within its leaf, or `EXCLUDED`, by leaf number.
    local: Vec<u32>,
    first: Vec<u32>,
    /// The one unit of every voxel not meeting the condition.
    excluded: u32,
}

impl Leaves {
    pub(super) fn new<T: Value>(
        values: &[[T; LEAF_VOXELS]],
        meets: &impl Fn(T) -> bool,
        offsets: &[[i32; 3]],
        units: &mut Units,
    ) -> Self {
        let masks: Vec<Mask> = values.iter().map(|leaf| mask(leaf, meets)).collect();
        let forward: Vec<[i32; 3]> = forward(offsets).copied().collect();
        let mut local = vec![EXCLUDED; values.len() * LEAF_VOXELS];
        let counts: Vec<u32> = local
            .par_chunks_mut(LEAF_VOXELS)
            .zip(masks.par_iter())
            .map(|(out, m)| components(m, &forward, out))
            .collect();
        let excluded = units.add(false);
        let first = counts
            .iter()
            .map(|c| {
                let b = units.len();
                for _ in 0..*c {
                    units.add(true);
                }
                b
            })
            .collect();
        Self { local, first, excluded }
    }

    /// The unit of the voxel at `place` of the leaf numbered `n`.
    pub(super) fn unit(&self, n: usize, place: u32) -> u32 {
        match self.local[n * LEAF_VOXELS + place as usize] {
            EXCLUDED => self.excluded,
            c => self.first[n] + c,
        }
    }

    /// Each voxel's label, from each unit's.
    pub(super) fn labels(self, units: &[u32]) -> Vec<u32> {
        let Self { mut local, first, .. } = self;
        local.par_chunks_mut(LEAF_VOXELS).zip(first.par_iter()).for_each(|(out, b)| {
            for x in out.iter_mut().filter(|x| **x != EXCLUDED) {
                *x = units[(b + *x) as usize];
            }
        });
        local
    }
}
