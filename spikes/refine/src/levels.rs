//! Levels of ordinary grids, each half the voxel size of the one before, corners aligned, a
//! coarse leaf kept under fine ones: voxel v of a level covers voxels 2v to 2v + 1 of the
//! next. An octant, 4³ voxels of a leaf, is what one leaf of the next level covers.
use brodo::field::{Field, uniform};
use brodo::topology::{LeafNumber, LeafSource, Location, Offset, Topology};
use rayon::prelude::*;
use std::collections::BTreeSet;

pub type V = [i32; 3];
pub type Set = BTreeSet<V>;
pub const NONE: u32 = u32::MAX;

/// The step of face `d`: −x, +x, −y, +y, −z, +z.
pub fn step_of(d: usize) -> V {
    let mut s = [0; 3];
    s[d / 2] = if d % 2 == 0 { -1 } else { 1 };
    s
}
pub fn add(a: V, b: V) -> V { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
pub fn leaf_of(v: V) -> V { v.map(|x| x.div_euclid(8) * 8) }
/// The leaf of the level above over fine leaf `f`, and the octant `f` covers of it.
pub fn parent_of(f: V) -> (V, usize) {
    let c = f.map(|x| x.div_euclid(2));
    (leaf_of(c), octant(c.map(|x| x.rem_euclid(8))))
}
pub fn octant(p: V) -> usize { ((p[0] / 4) + 2 * (p[1] / 4) + 4 * (p[2] / 4)) as usize }
/// The leaf of the next level covering octant `k` of leaf `o`.
pub fn child_of(o: V, k: usize) -> V {
    std::array::from_fn(|i| 2 * (o[i] + 4 * ((k >> i) & 1) as i32))
}
/// The octants of a leaf on its side towards face `d`.
pub fn side_mask(d: usize) -> u8 {
    (0..8usize).filter(|k| (k >> (d / 2)) & 1 == d % 2).fold(0, |m, k| m | 1 << k)
}

/// What lies past a leaf's face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side { Same(u32), Coarse(u32), Out }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Class { Plain, Interface, Covered }

/// One level's relation to its neighbours: the mask is what a file must hold where a fine leaf
/// may be missing; the rest is derived.
pub struct Rel {
    pub refined: Vec<u8>,
    pub class: Vec<Class>,
    pub child: Vec<[u32; 8]>,
    /// The row in `sides` of an interface leaf.
    pub row: Vec<u32>,
    pub sides: Vec<[Side; 6]>,
}
pub struct Levels { pub t: Vec<Topology>, pub rel: Vec<Rel>, pub walls: bool }

pub fn leaf(t: &Topology, v: V) -> Option<u32> {
    match t.locate(v) { Location::Leaf(n) => Some(n.get()), _ => None }
}
fn num(n: usize) -> LeafNumber { LeafNumber::new(n as u32) }

/// The side past face `d` of leaf `n` at `o` of level `l`, searched for.
pub fn find_side(t: &[Topology], l: usize, n: usize, o: V, d: usize) -> Side {
    let s = step_of(d);
    match t[l].neighbour(num(n), Offset::from_delta(s).unwrap()).unwrap() {
        Location::Leaf(m) => Side::Same(m.get()),
        _ if l == 0 => Side::Out,
        _ => leaf(&t[l - 1], parent_of(add(o, s.map(|x| 8 * x))).0).map_or(Side::Out, Side::Coarse),
    }
}
pub fn find_children(t: &[Topology], l: usize, o: V, mask: u8) -> [u32; 8] {
    std::array::from_fn(|k| if mask >> k & 1 == 1 { leaf(&t[l + 1], child_of(o, k)).unwrap_or(NONE) } else { NONE })
}

impl Levels {
    /// The relation of `t`, every fine leaf refining what it covers. With `walls`, a leaf
    /// beside nothing is an interface leaf, its outer faces closed to flux.
    pub fn build(t: Vec<Topology>, walls: bool) -> Levels {
        let masks: Vec<Vec<u8>> = (0..t.len()).map(|l| {
            let mut m = vec![0u8; t[l].leaf_count()];
            if let Some(f) = t.get(l + 1) {
                // In the fine leaves' order, Morton's, eight children of one leaf come together.
                let up: Vec<(u32, usize)> = (0..f.leaf_count()).into_par_iter().map(|n| {
                    let (p, k) = parent_of(f.leaf_origin(num(n)).unwrap());
                    (leaf(&t[l], p).expect("nested"), k)
                }).collect();
                for (p, k) in up { m[p as usize] |= 1 << k; }
            }
            m
        }).collect();
        let rel = (0..t.len()).map(|l| {
            let mask = &masks[l];
            let rows: Vec<(Class, [u32; 8], [Side; 6])> = (0..t[l].leaf_count()).into_par_iter().map(|n| {
                let o = t[l].leaf_origin(num(n)).unwrap();
                let kids = if mask[n] == 0 { [NONE; 8] } else { find_children(&t, l, o, mask[n]) };
                if mask[n] == 0xff { return (Class::Covered, kids, [Side::Out; 6]); }
                let sides: [Side; 6] = std::array::from_fn(|d| find_side(&t, l, n, o, d));
                let touched = (0..6).any(|d| match sides[d] {
                    Side::Same(m) => mask[m as usize] & side_mask(d ^ 1) != 0,
                    Side::Coarse(_) => true,
                    Side::Out => walls,
                });
                (if mask[n] != 0 || touched { Class::Interface } else { Class::Plain }, kids, sides)
            }).collect();
            let mut r = Rel { refined: mask.clone(), class: vec![], child: vec![], row: vec![], sides: vec![] };
            for (c, k, s) in rows {
                r.class.push(c);
                r.child.push(k);
                r.row.push(if c == Class::Interface { r.sides.push(s); r.sides.len() as u32 - 1 } else { NONE });
            }
            r
        }).collect();
        Levels { t, rel, walls }
    }
    pub fn count(&self, l: usize, c: Class) -> usize { self.rel[l].class.iter().filter(|x| **x == c).count() }
    pub fn origins(&self, l: usize) -> Vec<V> {
        self.t[l].leaf_numbers().map(|n| self.t[l].leaf_origin(n).unwrap()).collect()
    }
    pub fn table_bytes(&self) -> usize {
        self.rel.iter().map(|r| r.refined.len() * (1 + 1 + 32 + 4) + r.sides.len() * size_of::<[Side; 6]>()).sum()
    }
}

/// Fine leaves made to nest: each lies on a leaf of the level above, and so do its 26
/// neighbours within the domain, so that levels side by side differ by one. `want[0]` is the
/// domain and is not changed.
pub fn close(mut want: Vec<Set>) -> Vec<Set> {
    for l in (2..want.len()).rev() {
        let mut need = Set::new();
        for f in &want[l] {
            for k in 0..27 {
                let d = [k % 3 - 1, k / 3 % 3 - 1, k / 9 - 1];
                let q = [0, 1, 2].map(|i| f[i] + 8 * d[i]);
                let p = parent_of(q).0;
                let mut top = p;
                for _ in 1..l { top = parent_of(top).0; }
                if want[0].contains(&top) { need.insert(p); }
            }
        }
        want[l - 1].extend(need);
    }
    // A leaf of level 1 lies on the domain.
    let domain = want[0].clone();
    if let Some(one) = want.get_mut(1) { one.retain(|f| domain.contains(&parent_of(*f).0)); }
    want
}
pub fn topology(s: &Set) -> Topology {
    let empty = Topology::new();
    let mut e = empty.edit();
    for o in s { e.activate(*o).unwrap(); }
    e.commit().unwrap().0
}

/// `f`'s levels edited to `want` and `now` remapped with them, values of a new leaf taken by
/// `fill` from the level above; the whole set changes in one call.
pub fn regrid<R: crate::flow::Real>(old: &Levels, now: &mut Vec<Field<R>>, want: &[Set]) -> Levels {
    let mut t = vec![old.t[0].clone()];
    for l in 1..want.len() {
        let held: Set = old.origins(l).into_iter().collect();
        let mut e = old.t[l].edit();
        for o in held.difference(&want[l]) { e.deactivate(*o).unwrap(); }
        for o in want[l].difference(&held) { e.activate(*o).unwrap(); }
        let (new, remap) = e.commit().unwrap();
        let mut f = now[l].remap(&remap, &uniform).unwrap();
        let from = remap.leaf_sources();
        let (up, rest) = now.split_at_mut(l);
        let (above, coarse) = (&t[l - 1], &up[l - 1]);
        brodo::parallel::par_update(&new, &mut f, |n, out| -> Result<(), brodo::error::FieldError> {
            if from[n.get() as usize] != LeafSource::Background { return Ok(()); }
            let (p, k) = parent_of(new.leaf_origin(n).unwrap());
            let c = coarse.leaf(above, LeafNumber::new(leaf(above, p).expect("nested")))?;
            // Each fine voxel its coarse one's value, which keeps the sum: the user's choice.
            for (i, x) in out.iter_mut().enumerate() {
                let q = [i % 8, i / 8 % 8, i / 64];
                let q: [usize; 3] = std::array::from_fn(|a| q[a] / 2 + 4 * ((k >> a) & 1));
                *x = c[q[0] + 8 * q[1] + 64 * q[2]];
            }
            Ok(())
        }).unwrap();
        rest[0] = f;
        t.push(new);
    }
    Levels::build(t, old.walls)
}
