//! What does not depend on load: the faces between levels, the sum kept, the check of a set
//! read as untrusted, the change of region, and each shown to catch a defect.
use crate::flow::*;
use crate::levels::*;
use crate::verify::{self, Stored, check, graded};
use brodo::cache::{CacheEntry, WriteOptions, to_bytes};
use brodo::topology::LeafNumber;
use std::collections::BTreeSet;

pub fn cube(n: i32) -> Set { (0..n * n * n).map(|i| [i % n, i / n % n, i / n / n].map(|c| 8 * c)).collect() }
/// All leaves of `level` under those of `domain` whose box, in level 0's voxels, meets `hit`.
pub fn under(domain: &Set, level: usize, hit: impl Fn([f64; 3], f64) -> bool) -> Set {
    let mut s = domain.clone();
    for l in 1..=level {
        let e = 8.0 * 0.5f64.powi(l as i32);
        s = s.iter().flat_map(|o| (0..8).map(|k| child_of(*o, k))).filter(|f| hit(f.map(|c| f64::from(c / 8) * e), e)).collect();
    }
    s
}
pub fn boxed(lo: [f64; 3], hi: [f64; 3]) -> impl Fn([f64; 3], f64) -> bool { move |a, e| (0..3).all(|i| a[i] < hi[i] && a[i] + e > lo[i]) }
/// Regions, each closed to steps of one level.
pub fn regions(n: i32) -> Vec<(&'static str, Vec<Set>)> {
    let d = cube(n);
    let w = f64::from(8 * n);
    let m = w / 2.0;
    let random = |seed: u64| move |a: [f64; 3], e: f64| {
        let mut x = seed ^ (a[0] as u64) << 40 ^ (a[1] as u64) << 20 ^ a[2] as u64 ^ (e as u64) << 60;
        for _ in 0..3 { x = (x ^ x >> 31).wrapping_mul(0x9e37_79b9_7f4a_7c15); }
        x >> 40 & 7 < 2 || e > 4.0
    };
    let shell = move |a: [f64; 3], e: f64| {
        let f = |c: f64| (c - m).abs();
        let (near, far): (f64, f64) = a.iter().fold((0.0, 0.0), |(n, x), &c| { let (p, q) = (f(c), f(c + e)); (n + if c <= m && c + e >= m { 0.0 } else { p.min(q).powi(2) }, x + p.max(q).powi(2)) });
        near.sqrt() <= m * 0.6 + e && far.sqrt() >= m * 0.6 - e
    };
    vec![
        ("none", vec![d.clone()]),
        ("a box, 2 levels", vec![d.clone(), under(&d, 1, boxed([m - 12.0; 3], [m + 8.0; 3]))]),
        ("a box at the wall, 3 levels", close(vec![d.clone(), Set::new(), under(&d, 2, boxed([0.0; 3], [10.0, 14.0, 6.0]))])),
        ("an L, 3 levels", close(vec![d.clone(), Set::new(), under(&d, 2, move |a, e| boxed([8.0, 8.0, 8.0], [m, 16.0, 16.0])(a, e) || boxed([8.0, 8.0, 8.0], [16.0, m, 16.0])(a, e))])),
        ("a sphere's shell, 3 levels", close(vec![d.clone(), Set::new(), under(&d, 2, shell)])),
        ("scattered leaves, 3 levels", close(vec![d.clone(), Set::new(), under(&d, 2, random(7))])),
        ("scattered leaves, 4 levels", close(vec![d.clone(), Set::new(), Set::new(), under(&d, 3, move |a, e| e > 1.0 && a.iter().all(|c| *c < 24.0) && random(3)(a, 0.0) || e < 2.0 && random(5)(a, 1.0))])),
    ]
}
fn build(s: &[Set], walls: bool) -> Levels { Levels::build(s.iter().map(topology).collect(), walls) }

type Face = (usize, V, usize, V);
/// The pairs of a coarse voxel's face and a fine voxel on it, from the coarse sides, from the
/// fine ones, and by looking voxel by voxel in the sets of leaves alone.
fn pairs<L: Look>(lv: &Levels, look: &L, sets: &[Set], wrong: bool) -> [Vec<Face>; 3] {
    let mut out = [vec![], vec![], vec![]];
    let origins: Vec<Vec<V>> = (0..lv.t.len()).map(|l| lv.origins(l)).collect();
    let at = |o: V, i: usize| add(o, [(i % 8) as i32, (i / 8 % 8) as i32, (i / 64) as i32]);
    for l in 0..lv.t.len() {
        for n in 0..origins[l].len() {
            if lv.rel[l].class[n] != Class::Interface { continue; }
            faces(lv, look, l, n, wrong, |i, d, what| match what {
                Meets::Fine(m, four) => for q in four { out[0].push((l, at(origins[l][n], i), d, at(origins[l + 1][m as usize], q))); },
                Meets::Coarse(m, q) => out[1].push((l - 1, at(origins[l - 1][m as usize], q), d ^ 1, at(origins[l][n], i))),
                Meets::Same(_) | Meets::Out(_) => {}
            });
        }
        let Some(fine) = sets.get(l + 1) else { continue };
        for o in &sets[l] { for i in 0..512 {
            let v = at(*o, i);
            if fine.contains(&leaf_of(v.map(|c| 2 * c))) { continue; }
            for d in 0..6 {
                let q = add(v, step_of(d));
                for k in 0..8 {
                    let f = [0, 1, 2].map(|a| 2 * q[a] + (k >> a & 1));
                    let touches = f[d / 2] == if d % 2 == 1 { 2 * q[d / 2] } else { 2 * q[d / 2] + 1 };
                    if touches && fine.contains(&leaf_of(f)) { out[2].push((l, v, d, f)); }
                }
            }
        }}
    }
    for x in &mut out { x.sort_unstable(); }
    out
}
fn gate_a() {
    println!("# faces between levels, 8³ leaves of level 0");
    println!("region\tleaves\tplain\tinterface\tcovered\tfine faces\tfrom coarse\tfrom fine\ttable\tsearch\ttwice\twrong layer");
    for (name, s) in regions(8) {
        let lv = build(&s, true);
        let [a, b, c] = pairs(&lv, &Table, &s, false);
        let [a2, b2, _] = pairs(&lv, &Search, &s, false);
        let twice = a.len() - a.iter().collect::<BTreeSet<_>>().len();
        let bad = pairs(&lv, &Table, &s, true)[0] != c;
        let same = |x: bool| if x { "same" } else { "DIFFERS" };
        let n = |k| (0..lv.t.len()).map(|l| lv.count(l, k)).sum::<usize>();
        println!("{name}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{twice}\t{}", lv.t.iter().map(|t| t.leaf_count().to_string()).collect::<Vec<_>>().join("+"), n(Class::Plain), n(Class::Interface), n(Class::Covered), c.len(), a.len(), b.len(), same(a == c && b == c), same(a2 == c && b2 == c), if bad { "caught" } else { "not caught" });
        assert!(a == c && b == c && a2 == c && b2 == c && twice == 0 && (bad || c.is_empty()));
        assert!(name == "none" || !c.is_empty(), "{name}: faces between levels");
    }
}
fn sums() {
    println!("# the sum kept over 100 steps, walls closed, a Gaussian across the levels' edges, f64 and f32");
    println!("region\tf64 drift\tf32 drift\tmoved\tthree of four\tcoefficient\twrong layer");
    let g = |p: [f64; 3]| (-(0..3).map(|i| (p[i] - [30.0, 34.0, 29.0][i]).powi(2)).sum::<f64>() / 72.0).exp();
    for (name, s) in regions(8) {
        let lv = build(&s, true);
        let run = |defect| {
            let mut now = fields::<f64>(&lv, g);
            let mut next = blank(&lv);
            let (first, before) = (total(&lv, &now), now[0].value_at(&lv.t[0], [30, 34, 29]).unwrap());
            for _ in 0..100 { step(&lv, &Table, &now, &mut next, 0.125, Pick::All, defect, Flux::Constant); std::mem::swap(&mut now, &mut next); }
            ((total(&lv, &now) - first) / first, before - now[0].value_at(&lv.t[0], [30, 34, 29]).unwrap())
        };
        let mut now = fields::<f32>(&lv, g);
        let mut next = blank(&lv);
        let first = total(&lv, &now);
        for _ in 0..100 { step(&lv, &Search, &now, &mut next, 0.125, Pick::All, Defect::None, Flux::Constant); std::mem::swap(&mut now, &mut next); }
        let single = (total(&lv, &now) - first) / first;
        let (d, moved) = run(Defect::None);
        assert!(d.abs() < 1e-12 && moved.abs() > 1e-3, "{name}: {d} {moved}");
        let bad = [Defect::ThreeOfFour, Defect::Coefficient, Defect::WrongLayer].map(|x| format!("{:.1e}", run(x).0));
        println!("{name}\t{d:.1e}\t{single:.1e}\t{moved:.3}\t{}", bad.join("\t"));
    }
}
fn errors() {
    println!("# error against the Gaussian after a time of 8 (level 0's voxel 1, D 1), the largest over the voxels");
    let sigma = 5.0f64;
    let mid = [56.0, 64.0, 64.0];
    let at = |t: f64| move |p: [f64; 3]| { let s = sigma * sigma + 2.0 * t; (sigma * sigma / s).powf(1.5) * (-(0..3).map(|i| (p[i] - mid[i]).powi(2)).sum::<f64>() / (2.0 * s)).exp() };
    let d = cube(16);
    let all = |l: usize| { let s = under(&d, l, |_, _| true); vec![s.iter().copied().collect::<Set>()] };
    let solve = |lv: &Levels, scale: f64, lam: f64, steps: usize, flux: Flux| {
        let f = |t: f64| move |p: [f64; 3]| at(t)(p.map(|c| c * scale));
        let mut now = fields::<f64>(lv, f(0.0));
        let mut next = blank(lv);
        for _ in 0..steps { step(lv, &Table, &now, &mut next, lam, Pick::All, Defect::None, flux); std::mem::swap(&mut now, &mut next); }
        assert!(total(lv, &now).is_finite());
        ((total(lv, &now) - total(lv, &fields::<f64>(lv, f(0.0)))) / total(lv, &now), error(lv, &now, f(8.0)))
    };
    let two = build(&[d.clone(), under(&d, 1, boxed([40.0, 48.0, 48.0], [72.0, 80.0, 80.0]))], true);
    let edge = build(&[d.clone(), under(&d, 1, boxed([56.0, 40.0, 40.0], [96.0, 88.0, 88.0]))], true);
    println!("grid\tflux between levels\terror\tdrift");
    let say = |name: &str, flux: &str, (drift, e): (f64, f64)| { println!("{name}\t{flux}\t{e:.2e}\t{drift:.1e}"); assert!(drift.abs() < 1e-12); };
    say("all coarse", "none", solve(&build(&all(0), true), 1.0, 0.125, 64, Flux::Constant));
    say("all fine", "none", solve(&build(&all(1), true), 0.5, 0.125, 256, Flux::Constant));
    for (name, lv) in [("fine round the centre", &two), ("a level's edge through the centre", &edge)] {
        say(name, "constant", solve(lv, 1.0, 0.125, 256, Flux::Constant));
        say(name, "sloped", solve(lv, 1.0, 0.125, 256, Flux::Sloped));
    }
}
/// Every leaf of `b` that `a` holds too has its bits.
fn kept(a: &Levels, fa: &[brodo::field::Field<f32>], b: &Levels, fb: &[brodo::field::Field<f32>]) -> (usize, usize, usize) {
    let (mut same, mut differ, mut new) = (0, 0, 0);
    for l in 0..b.t.len() { for n in b.t[l].leaf_numbers() {
        match leaf(&a.t[l], b.t[l].leaf_origin(n).unwrap()) {
            None => new += 1,
            Some(m) => if fa[l].leaf(&a.t[l], LeafNumber::new(m)).unwrap().iter().zip(fb[l].leaf(&b.t[l], n).unwrap()).all(|(x, y)| x.to_bits() == y.to_bits()) { same += 1 } else { differ += 1 },
        }
    }}
    (same, differ, new)
}
pub fn moving(n: i32, k: usize) -> Vec<Set> {
    let d = cube(n);
    let (x, m) = (12.0 + 2.0 * k as f64, f64::from(4 * n));
    close(vec![d.clone(), under(&d, 1, boxed([x - 4.0, m - 16.0, m - 16.0], [x + 28.0, m + 16.0, m + 16.0])), under(&d, 2, boxed([x + 2.0, m - 8.0, m - 8.0], [x + 18.0, m + 8.0, m + 8.0]))])
}
fn gate_b() {
    println!("# a region moved by a finest leaf after every 5 steps, 12 times, 10³ leaves of level 0");
    let g = |p: [f64; 3]| (-(0..3).map(|i| (p[i] - [24.0, 40.0, 42.0][i]).powi(2)).sum::<f64>() / 50.0).exp();
    let run = |threads: usize, print: bool, stale: bool| rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap().install(|| {
        let mut lv = build(&moving(10, 0), true);
        let mut now = fields::<f32>(&lv, g);
        let mut wide = fields::<f64>(&lv, g);
        let first = total(&lv, &wide);
        let (mut same, mut differ, mut new, mut gone) = (0, 0, 0, 0);
        for k in 1..=12 {
            let (mut next, mut other) = (blank(&lv), blank(&lv));
            for _ in 0..5 {
                step(&lv, &Table, &now, &mut next, 0.125, Pick::All, Defect::None, Flux::Constant);
                step(&lv, &Table, &wide, &mut other, 0.125, Pick::All, Defect::None, Flux::Constant);
                std::mem::swap(&mut now, &mut next);
                std::mem::swap(&mut wide, &mut other);
            }
            // The defect: covered voxels not averaged, so that a fine leaf removed leaves them old.
            if stale { wide = spoiled(&lv, wide); }
            let old = now.clone();
            let want = moving(10, k);
            let changed = regrid(&lv, &mut now, &want);
            let again = regrid(&lv, &mut wide, &want);
            let (a, b, c) = kept(&lv, &old, &changed, &now);
            gone += lv.t.iter().map(|t| t.leaf_count()).sum::<usize>() - a - b;
            (same, differ, new) = (same + a, differ + b, new + c);
            // A field takes the stamp of its topology, so each kind goes on its own levels' set;
            // both are the same leaves.
            wide = wide.iter().zip(again.t.iter().zip(&changed.t)).map(|(f, (from, to))| f.remap(&brodo::topology::Remap::between(from, to).unwrap(), &brodo::field::uniform).unwrap()).collect();
            lv = changed;
        }
        if print {
            println!("leaves kept with their bits\t{same}\nleaves kept and changed\t{differ}\nleaves made\t{new}\nleaves removed\t{gone}\nf64 drift\t{:.1e}", (total(&lv, &wide) - first) / first);
            assert!(differ == 0 && new > 0 && gone > 0);
        }
        if stale { println!("f64 drift, covered voxels never averaged\t{:.1e}", (total(&lv, &wide) - first) / first); }
        digest(&lv, &now) ^ digest(&lv, &wide).rotate_left(1)
    });
    let first = run(1, true, false);
    for t in [2, 3, 7, 10] { assert_eq!(run(t, false, false), first, "{t} threads"); }
    run(10, false, true);
    println!("the same bits on 1, 2, 3, 7 and 10 threads\tyes");
    let lv = build(&moving(10, 0), true);
    let other = build(&moving(10, 1), true);
    println!("a field left on the levels before a change\t{}", now_stale(&lv, &other));
}
/// `f` with every covered voxel at zero, as if no step had averaged it.
fn spoiled(lv: &Levels, mut f: Vec<brodo::field::Field<f64>>) -> Vec<brodo::field::Field<f64>> {
    for l in 0..f.len() {
        brodo::parallel::par_update(&lv.t[l], &mut f[l], |n, out| -> Result<(), brodo::error::FieldError> {
            let m = lv.rel[l].refined[n.get() as usize];
            for (i, x) in out.iter_mut().enumerate() { if m >> octant([(i % 8) as i32, (i / 8 % 8) as i32, (i / 64) as i32]) & 1 == 1 { *x = 0.0; } }
            Ok(())
        }).unwrap();
    }
    f
}
fn now_stale(a: &Levels, b: &Levels) -> String { blank::<f32>(a)[1].leaves(&b.t[1]).err().map_or("taken".into(), |e| format!("refused: {e}")) }
fn question_2() {
    println!("# a set of levels written to a cache file, read back and checked");
    let sets = regions(8).swap_remove(4).1;
    let lv = build(&sets, true);
    let f = fields::<f32>(&lv, |p| p[0] * 0.01 + p[1] * p[2] * 1e-4);
    let bytes = verify::write(&lv, &f);
    let (file, s, back) = verify::read(&bytes);
    println!("read as brodo reads any cache file\t{} grids, {} entries of bytes", file.grids().len(), file.bytes_entries().len());
    println!("checked\t{}", check(&s).map_or_else(|e| e, |()| "taken".into()));
    println!("graded\t{}", graded(&s.t, &s.mask));
    check(&s).unwrap();
    let again = Levels::build(s.t.clone(), true);
    assert_eq!(digest(&again, &back), digest(&lv, &f));
    // Each grid's part of the file is what brodo writes of that grid alone.
    for (g, l) in file.grids().into_iter().zip(0..) {
        let alone = to_bytes(&[CacheEntry::new(&verify::meta(l), &lv.t[l], &f[l]).unwrap()], &WriteOptions::default()).unwrap();
        let copied = to_bytes(&[CacheEntry::copy(g)], &WriteOptions::default()).unwrap();
        assert_eq!(alone, copied);
    }
    println!("each grid alone\tthe same bytes as without the levels");
    println!("masks\t{} bytes of {}", s.mask.iter().map(Vec::len).sum::<usize>(), bytes.len());
    let fresh = || { let r = verify::read(&bytes).1; Stored { full: true, ..r } };
    let bad = |name: &str, change: &dyn Fn(&mut Stored)| {
        let mut s = fresh();
        change(&mut s);
        let e = check(&s).expect_err(name);
        println!("broken: {name}\t{e}");
    };
    let less = |t: &brodo::topology::Topology| { let mut e = t.edit(); e.deactivate(t.leaf_origin(LeafNumber::new(5)).unwrap()).unwrap(); e.commit().unwrap().0 };
    bad("a fine leaf removed", &|s| { s.t[2] = less(&s.t[2]); s.mask[2].pop(); });
    bad("a coarse leaf under fine ones removed", &|s| { let n = s.mask[0].iter().position(|m| *m != 0).unwrap(); let t = &s.t[0]; let mut e = t.edit(); e.deactivate(t.leaf_origin(LeafNumber::new(n as u32)).unwrap()).unwrap(); s.t[0] = e.commit().unwrap().0; s.mask[0].remove(n); });
    bad("an octant marked with no leaf", &|s| { let n = s.mask[0].iter().position(|m| *m == 0).unwrap(); s.mask[0][n] = 4; });
    bad("an octant with a leaf not marked", &|s| { let n = s.mask[1].iter().position(|m| *m != 0).unwrap(); s.mask[1][n] &= s.mask[1][n] - 1; });
    bad("the finest level marked", &|s| s.mask[2][0] = 1);
    bad("masks short by one", &|s| { s.mask[1].pop(); });
    bad("a level left out", &|s| { s.t.remove(1); s.meta.remove(1); s.mask.remove(1); });
    bad("two levels exchanged", &|s| { s.t.swap(1, 2); s.mask.swap(1, 2); });
    bad("a voxel a third of the one above", &|s| for i in 0..3 { s.meta[1].transform[i][i] /= 1.5; });
    bad("a level shifted by an ulp", &|s| s.meta[2].transform[1][3] = f64::from_bits(1));
    bad("another unit", &|s| s.meta[1].unit = "mm".into());
    bad("a tile on a fine level", &|s| { let mut e = s.t[2].edit(); e.add_tile(brodo::tree::TileLevel::Lower, [4096, 0, 0]).unwrap(); s.t[2] = e.commit().unwrap().0; });
    // Levels that jump by two are taken, and found not graded.
    let d = cube(4);
    let jump = build(&[d.clone(), under(&d, 1, boxed([8.0; 3], [16.0; 3])), under(&d, 2, boxed([8.0; 3], [16.0; 3]))], true);
    println!("a jump of two levels: graded\t{}", graded(&jump.t, &jump.rel.iter().map(|r| r.refined.clone()).collect::<Vec<_>>()));
}
pub fn run(part: &str) {
    match part { "faces" => gate_a(), "sums" => sums(), "errors" => errors(), "region" => gate_b(), "file" => question_2(), _ => panic!("no such part") }
}
