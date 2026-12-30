//! A set of levels in a cache file, and its check as untrusted input: grids as any others, an
//! entry of bytes holding a mask of refined octants per leaf. Keys here are the spike's own.
use crate::levels::*;
use brodo::cache::{CacheEntry, CacheFile, WriteOptions, from_bytes, to_bytes};
use brodo::field::{AnyField, Field};
use brodo::meta::GridMeta;
use brodo::topology::{LeafNumber, Topology};
use brodo::Limits;
use rayon::prelude::*;
use std::collections::BTreeMap;

pub struct Stored { pub meta: Vec<GridMeta>, pub t: Vec<Topology>, pub mask: Vec<Vec<u8>>, pub full: bool }

/// The first rule broken, if any. `full`: every refined octant holds its leaf, as a flow
/// field's does; otherwise a leaf may be missing, and one may stand just past a refined
/// octant's upper side, for the lattice points and edges there.
pub fn check(s: &Stored) -> Result<(), String> {
    if s.meta.len() != s.t.len() || s.mask.len() != s.t.len() { return Err("a level missing".into()); }
    for l in 0..s.t.len() {
        if s.mask[l].len() != s.t[l].leaf_count() { return Err(format!("level {l}: masks of another count of leaves")); }
        if l + 1 == s.t.len() && s.mask[l].iter().any(|m| *m != 0) { return Err("the finest level refined".into()); }
        if l == 0 { continue; }
        let (a, b) = (&s.meta[l - 1], &s.meta[l]);
        let same = |x: f64, y: f64| x.to_bits() == y.to_bits();
        let ok = (0..3).all(|i| same(a.voxel_size[i] / 2.0, b.voxel_size[i]) && same(a.transform[i][3], b.transform[i][3])
            && (0..3).all(|j| same(a.transform[i][j] / 2.0, b.transform[i][j])));
        if !ok || a.unit != b.unit { return Err(format!("level {l}: not half the voxel of the one above, its corners aligned")); }
        if s.t[l].tile_count() != 0 { return Err(format!("level {l}: a tile")); }
    }
    for l in 1..s.t.len() {
        let (up, t, mask) = (&s.t[l - 1], &s.t[l], &s.mask[l - 1]);
        let marked = |f: V| { let (p, k) = parent_of(f); leaf(up, p).is_some_and(|n| mask[n as usize] >> k & 1 == 1) };
        let bad = (0..t.leaf_count()).into_par_iter().find_first(|&n| {
            let f = t.leaf_origin(LeafNumber::new(n as u32)).unwrap();
            if marked(f) { return false; }
            // Past an upper side: one of the seven leaves below it, by -1 or 0 along each axis.
            s.full || !(1..8).any(|k| f.iter().all(|c| *c > i32::MIN + 8) && marked(std::array::from_fn(|i| f[i] - 8 * ((k >> i) & 1))))
        });
        if let Some(n) = bad { return Err(format!("level {l}: leaf {n} refines nothing marked")); }
        let bad = (0..up.leaf_count()).into_par_iter().find_first(|&n| {
            let o = up.leaf_origin(LeafNumber::new(n as u32)).unwrap();
            mask[n] != 0 && (o.iter().any(|c| !(-(1 << 30)..1 << 30).contains(c))
                || s.full && (0..8).any(|k| mask[n] >> k & 1 == 1 && leaf(t, child_of(o, k)).is_none()))
        });
        if let Some(n) = bad { return Err(format!("level {}: leaf {n} marks an octant with no leaf, or past i32", l - 1)); }
    }
    Ok(())
}
/// Whether levels side by side, over a corner too, differ by one: a user's to ask.
pub fn graded(t: &[Topology], mask: &[Vec<u8>]) -> bool {
    (1..t.len().saturating_sub(1)).all(|l| (0..t[l].leaf_count()).into_par_iter().all(|n| {
        let o = t[l].leaf_origin(LeafNumber::new(n as u32)).unwrap();
        mask[l][n] == 0 || (0..8).filter(|k| mask[l][n] >> k & 1 == 1).all(|k| {
            let f = child_of(o, k);
            (0..27).all(|j| {
                let q = add(f, [8 * (j % 3 - 1), 8 * (j / 3 % 3 - 1), 8 * (j / 9 - 1)]);
                let (p, _) = parent_of(q);
                leaf(&t[l], p).is_some() || { let mut top = p; for _ in 0..l { top = parent_of(top).0; } leaf(&t[0], top).is_none() }
            })
        })
    }))
}

pub fn meta(l: usize) -> GridMeta {
    let h = 0.5f64.powi(l as i32);
    let mut m = GridMeta::new(&format!("level {l}"), [h; 3], "m").unwrap();
    m.extra.insert("spike.refine.level".into(), l.to_string());
    m
}
pub fn write(lv: &Levels, f: &[Field<f32>]) -> Vec<u8> {
    let mut e = vec![];
    for l in 0..lv.t.len() {
        e.push(CacheEntry::new(&meta(l), &lv.t[l], &f[l]).unwrap());
        // In the topology's order, which a thaw of the same tree gives again.
        e.push(CacheEntry::bytes("refined", BTreeMap::from([("spike.refine.level".into(), l.to_string())]), lv.rel[l].refined.clone()).unwrap());
    }
    to_bytes(&e, &WriteOptions::default()).unwrap()
}
pub fn read(bytes: &[u8]) -> (CacheFile, Stored, Vec<Field<f32>>) {
    let file = from_bytes(bytes).unwrap();
    let (mut s, mut fields) = (Stored { meta: vec![], t: vec![], mask: vec![], full: true }, vec![]);
    for g in file.grids() {
        let (t, f) = g.thaw(&Limits::new(1 << 34)).unwrap();
        s.meta.push(g.meta().clone());
        s.t.push(t);
        fields.push(match f { AnyField::F32(f) => f, _ => panic!("f32 written") });
    }
    s.mask = file.bytes_entries().iter().map(|b| b.bytes.to_vec()).collect();
    (file, s, fields)
}
