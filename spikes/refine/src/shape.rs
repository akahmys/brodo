//! Question 2 on Hermite data: what a refined region must hold so that every sign and crossing
//! on its closed lattice, the points and edges in its upper faces among them, is given.
use crate::levels::*;
use crate::meshes;
use crate::verify::{Stored, check};
use brodo::accessor::ValueAccessor;
use brodo::field::{Field, uniform};
use brodo::hermite::{Crossing, Crossings, Hermite};
use brodo::topology::{Location, Remap, Topology};
use brodo::tree::Axis;
use colino::convert::{Converted, Options, convert};
use colino::mesh::Mesh;

pub fn conv(m: &Mesh, h: f64) -> Converted { convert(m, &Options::new(h).with_unit(Some("mm".into()))).unwrap() }
pub fn place(v: V) -> usize { let p = v.map(|x| x.rem_euclid(8) as usize); p[0] + 8 * p[1] + 64 * p[2] }
fn crossing(s: &Hermite, v: V, a: Axis) -> Option<Crossing> {
    match s.topology().locate(v) { Location::Leaf(n) => s.crossings().get(n, a, place(v)), _ => None }
}
/// `s` on those of its leaves in `keep`: its topology, signs and crossings, as parts.
pub fn cut(s: &Hermite, keep: &Set) -> (Topology, Field<u8>, Crossings) {
    let t = topology(keep);
    let signs = s.signs().remap(&Remap::between(s.topology(), &t).unwrap(), &uniform).unwrap();
    let mut b = Crossings::builder(&t);
    for n in t.leaf_numbers() {
        let Location::Leaf(m) = s.topology().locate(t.leaf_origin(n).unwrap()) else { panic!("a leaf of s") };
        let c: Vec<Vec<_>> = Axis::ALL.into_iter().map(|a| (0..512).filter_map(|p| s.crossings().get(m, a, p).map(|c| (p, c))).collect()).collect();
        b.leaf(n, [&c[0], &c[1], &c[2]]).unwrap();
    }
    let c = b.build().unwrap();
    (t, signs, c)
}

fn case(name: &str, m: &Mesh, region: &str, inr: impl Fn(V, usize) -> bool, out: &mut Vec<String>) {
    let (c, f) = (conv(m, 1.0), conv(m, 0.5));
    let coarse = colino::hermite::hermite(m, &c).unwrap().set;
    let fine = colino::hermite::hermite(m, &f).unwrap().set;
    let ct = coarse.topology();
    let mask: Vec<u8> = ct.leaf_numbers().map(|n| { let o = ct.leaf_origin(n).unwrap(); (0..8).filter(|&k| inr(o, k)).fold(0, |m, k| m | 1 << k) }).collect();
    let marked = |q: V| { let (p, k) = parent_of(q); leaf(ct, p).is_some_and(|n| mask[n as usize] >> k & 1 == 1) };
    let all: Vec<V> = fine.topology().leaf_numbers().map(|n| fine.topology().leaf_origin(n).unwrap()).collect();
    let own: Set = all.iter().copied().filter(|o| marked(*o)).collect();
    let halo: Set = all.iter().copied().filter(|o| marked(*o) || (1..8).any(|k| marked(std::array::from_fn(|i| o[i] - 8 * ((k >> i) & 1))))).collect();
    assert!(!own.is_empty() && own.len() < all.len(), "{name}: the region holds some of the surface");
    for (what, keep) in [("marks alone", &own), ("marks and upper leaves", &halo)] {
        let (t, signs, cr) = cut(&fine, keep);
        let refused = Hermite::new(t.clone(), signs.clone(), cr.clone(), vec![]).is_err();
        let mut full = ValueAccessor::new(fine.topology(), fine.signs()).unwrap();
        let mut up = ValueAccessor::new(ct, coarse.signs()).unwrap();
        let mut held = ValueAccessor::new(&t, &signs).unwrap();
        // A lattice point: its leaf's sign, or the coarse point's at or below it.
        let mut wrong = 0u64;
        let (mut points, mut edges, mut lost) = (0u64, 0u64, 0u64);
        for n in ct.leaf_numbers() {
            let o = ct.leaf_origin(n).unwrap();
            for k in (0..8).filter(|k| mask[n.get() as usize] >> k & 1 == 1) {
                let b = child_of(o, k);
                for i in 0..729 {
                    let d = [i % 9, i / 9 % 9, i / 81];
                    let v = add(b, d);
                    points += 1;
                    let got = match held.locate(v) { Location::Leaf(_) => held.get(v), _ => up.get(v.map(|x| x.div_euclid(2))) };
                    if got != full.get(v) { wrong += 1; }
                    for (j, a) in Axis::ALL.into_iter().enumerate() {
                        if d[j] == 8 { continue; }
                        let Some(x) = crossing(&fine, v, a) else { continue };
                        edges += 1;
                        let got = match t.locate(v) { Location::Leaf(n) => cr.get(n, a, place(v)), _ => None };
                        if got != Some(x) { lost += 1; }
                    }
                }
            }
        }
        out.push(format!("{name}\t{region}\t{what}\t{}\t{}\t{points}\t{wrong}\t{edges}\t{lost}\t{}", keep.len(), all.len(), if refused { "refused" } else { "taken" }));
        if what != "marks alone" { defects(name, region, &c, &f, &t, &mask, out); }
    }
}
/// The check of question 2 takes the set, and refuses it broken in each way.
fn defects(name: &str, region: &str, c: &Converted, f: &Converted, t: &Topology, mask: &[u8], out: &mut Vec<String>) {
    let make = || Stored { meta: vec![c.meta.clone(), f.meta.clone()], t: vec![c.topology.clone(), t.clone()], mask: vec![mask.to_vec(), vec![0; t.leaf_count()]], full: false };
    let first = |s: &Stored| check(s).err().unwrap_or_else(|| "taken".into());
    assert_eq!(first(&make()), "taken", "{name} {region}");
    let mut s = make();
    for m in &mut s.mask[0] { *m = 0; }
    out.push(format!("check\t{name}, {region}\tmasks cleared\t{}", first(&s)));
    assert_ne!(first(&s), "taken");
}

pub fn run() {
    let mut out = vec!["shape\tregion\theld\tfine leaves\tof\tlattice points\tsigns wrong\tcrossed edges\tlost\tas a set of today's".to_owned()];
    let side = |o: V, _: usize| o[0] >= 0 && (o[1] == 0 || o[1] == -8);
    let half = |o: V, _: usize| o[0] < 8 && o[1] >= 0;
    let mixed = |o: V, k: usize| (o[0] / 8 * 73 + o[1] / 8 * 179 + o[2] / 8 * 283 + k as i32 * 37).rem_euclid(5) < 2;
    let torus = meshes::torus(20.0, 7.0, 256);
    let slit = |g: f64| meshes::boxes(&[([-9.7; 3], [0.3, 9.7, 9.7]), ([0.3 + g, -9.7, -9.7], [9.7; 3])]);
    let turned = meshes::turned(&meshes::boxes(&[([-12.3, -7.1, -9.4], [11.8, 8.6, 10.2])]));
    let list = [("torus", torus), ("slit 0.6h", slit(0.6)), ("slit 0.7h", slit(0.7)), ("slit 1.7h", slit(1.7)), ("turned box", turned), ("sliver rod", meshes::rod(10.0, 30.0, 8192))];
    for (name, m) in &list {
        case(name, m, "slab", side, &mut out);
        case(name, m, "quarter", half, &mut out);
        case(name, m, "scattered octants", mixed, &mut out);
    }
    for l in out { println!("{l}"); }
}
