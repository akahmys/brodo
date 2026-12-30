//! Leaves and bytes of the ways compared: A, levels of leaves; D, one tree whose leaves hold
//! 8³, 16³, 32³ or 64³ values; whole, the finest grid everywhere the coarse one is.
use crate::levels::*;
use crate::{live, meshes, shape::conv};
use brodo::field::Field;
use std::collections::BTreeMap;

/// Distances to a sphere of radius `r` at the origin over the box of a leaf at `f` of level
/// `l`: the least and the most.
fn span(f: V, l: usize, r: f64) -> (f64, f64) {
    let h = 0.5f64.powi(l as i32);
    let (mut near, mut far) = (0.0, 0.0);
    for c in f {
        let (a, b) = (f64::from(c) * h, f64::from(c + 8) * h);
        near += if a > 0.0 { a * a } else if b < 0.0 { b * b } else { 0.0 };
        far += (a * a).max(b * b);
    }
    (near.sqrt() - r, far.sqrt() - r)
}
/// The leaves of `top` levels under `domain` for which `want(leaf, level)`, asked down the tree.
fn grow(domain: &Set, top: usize, want: &dyn Fn(V, usize) -> bool) -> Vec<Set> {
    let mut out = vec![domain.clone()];
    for l in 1..=top {
        let next = out[l - 1].iter().flat_map(|o| (0..8).map(|k| child_of(*o, k))).filter(|f| want(*f, l)).collect();
        out.push(next);
    }
    out
}
fn cube(n: i32) -> Set { (0..n * n * n).map(|i| [i % n, i / n % n, i / n / n].map(|c| 8 * (c - n / 2))).collect() }

fn row(name: &str, sets: Vec<Set>, graded: bool) {
    let top = sets.len() - 1;
    let sets = if graded { close(sets) } else { sets };
    // Way D: a coarse leaf at the finest level any part of it asks for.
    let mut level: BTreeMap<V, usize> = sets[0].iter().map(|o| (*o, 0)).collect();
    for (l, s) in sets.iter().enumerate().skip(1) {
        for f in s { let mut o = *f; for _ in 0..l { o = parent_of(o).0; } let x = level.get_mut(&o).expect("nested"); *x = (*x).max(l); }
    }
    if graded {
        for l in (1..=top).rev() {
            let at: Vec<V> = level.iter().filter(|(_, x)| **x == l).map(|(o, _)| *o).collect();
            for o in at { for k in 0..27 {
                let q = add(o, [8 * (k % 3 - 1), 8 * (k / 3 % 3 - 1), 8 * (k / 9 - 1)]);
                if let Some(x) = level.get_mut(&q) { *x = (*x).max(l - 1); }
            }}
        }
    }
    let a: usize = sets.iter().map(Set::len).sum();
    let d: usize = level.values().map(|l| 1usize << (3 * l)).sum();
    let whole = sets[0].len() << (3 * top);
    // Held bytes, counted by the allocator: topologies, relation and one f32 field.
    let before = live();
    let lv = Levels::build(sets.iter().map(topology).collect(), false);
    let f: Vec<Field<f32>> = lv.t.iter().map(|t| Field::new(t, 0.0)).collect();
    let bytes_a = live() - before;
    drop((lv, f));
    let before = live();
    let t = topology(&sets[0]);
    let bytes_d = live() - before + d * 2048 + sets[0].len();
    drop(t);
    let per: Vec<String> = sets.iter().map(|s| s.len().to_string()).collect();
    println!("{name}\t{}\t{}\t{a}\t{d}\t{:.2}\t{whole}\t{:.1}\t{:.1}\t{:.2}", if graded { "yes" } else { "no" }, per.join("+"), d as f64 / a as f64, bytes_a as f64 / 1e6, bytes_d as f64 / 1e6, bytes_d as f64 / bytes_a as f64);
}
pub fn run() {
    println!("case\tgraded\tA's leaves by level\tA\tD\tD/A\twhole\tA MB\tD MB\tD/A bytes");
    let domain = cube(16);
    let near = |f: V, l: usize, r: f64, d: f64| { let (a, b) = span(f, l, r); a <= d && b >= -d };
    let within = |f: V, l: usize, lo: V, hi: V| { let h = 0.5f64.powi(l as i32); (0..3).all(|i| f64::from(f[i]) * h < f64::from(hi[i]) && f64::from(f[i] + 8) * h > f64::from(lo[i])) };
    for top in 1..=3 {
        for graded in [false, true] {
            let n = format!("h/{}", 1 << top);
            row(&format!("flow: box of 48³ on the leaves, {n}"), grow(&domain, top, &|f, l| within(f, l, [-24; 3], [24; 3])), graded);
            row(&format!("flow: box of 48³ off them by 4, {n}"), grow(&domain, top, &|f, l| within(f, l, [-20; 3], [28; 3])), graded);
            row(&format!("flow: boxes in boxes, 64³ 32³ 16³, {n}"), grow(&domain, top, &|f, l| { let r = 32 >> (l - 1); within(f, l, [-r; 3], [r; 3]) }), graded);
            row(&format!("flow: ball of radius 24, {n}"), grow(&domain, top, &|f, l| span(f, l, 24.0).0 <= 0.0), graded);
            row(&format!("flow: 8 voxels of each level round a sphere, {n}"), grow(&domain, top, &|f, l| near(f, l, 24.0, 8.0 * 0.5f64.powi(l as i32))), graded);
            row(&format!("flow: that and a wake at h/2, {n}"), grow(&domain, top, &|f, l| near(f, l, 16.0, 8.0 * 0.5f64.powi(l as i32)) || l == 1 && within(f, l, [0, -16, -16], [64, 16, 16])), graded);
        }
    }
    for (name, m) in [("torus", meshes::torus(20.0, 7.0, 256)), ("sliver rod", meshes::rod(10.0, 30.0, 8192))] {
        let sets: Vec<Set> = (0..4).map(|l| { let c = conv(&m, 0.5f64.powi(l)); c.topology.leaf_numbers().map(|n| c.topology.leaf_origin(n).unwrap()).collect() }).collect();
        for (region, all) in [("whole surface", true), ("x >= 0, |y| < 8h", false)] {
            for top in 1..=3usize {
                let cut: Vec<Set> = (0..=top).map(|l| sets[l].iter().copied().filter(|f| {
                    let mut o = *f;
                    for _ in 0..l { o = parent_of(o).0; }
                    l == 0 || sets[0].contains(&o) && (all || o[0] >= 0 && (o[1] == 0 || o[1] == -8))
                }).collect()).collect();
                row(&format!("shape: {name}, {} triangles, {region}, h/{}", m.triangles.len(), 1 << top), cut, false);
            }
        }
    }
}
