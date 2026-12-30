//! Gates A and B's times: each item once a round, in turn, from evicted caches, the fastest of
//! the rounds kept; run in two processes, which `judge` compares (TESTING.md T5).
use crate::exact::{boxed, cube, under};
use crate::flow::*;
use crate::levels::*;
use crate::verify::{self, check, graded};
use brodo::field::Field;
use std::collections::BTreeMap;
use std::hint::black_box;
use std::time::Instant;

const ROUNDS: usize = 25;
pub type Item<'a> = (String, usize, Box<dyn FnMut() -> f64 + 'a>);

pub fn timed(f: impl FnOnce()) -> f64 { let s = Instant::now(); f(); s.elapsed().as_secs_f64() }
/// Prints each item's fastest time and the count it is over.
pub fn bench(items: &mut [Item<'_>], rounds: usize) {
    let mut buffer = vec![0u8; 256 << 20];
    let mut best = vec![f64::MAX; items.len()];
    for r in 0..rounds { for k in 0..items.len() {
        let j = (r + k) % items.len();
        for b in buffer.iter_mut().step_by(64) { *b = b.wrapping_add(1); }
        black_box(&buffer);
        best[j] = best[j].min(items[j].2());
    }}
    for (i, b) in items.iter().zip(best) { println!("{}\t{}\t{b:.9}", i.0, i.1); }
}
/// A domain of n³ leaves, a box half as wide a level finer and one a quarter as wide two finer,
/// both `k` finest leaves along x.
pub fn nested(n: i32, k: i32) -> Vec<Set> {
    let d = cube(n);
    let (m, w, s) = (f64::from(4 * n), f64::from(2 * n), f64::from(2 * k));
    let at = |w: f64| boxed([m - w + s, m - w, m - w], [m + w + s, m + w, m + w]);
    close(vec![d.clone(), under(&d, 1, at(w)), under(&d, 2, at(w / 2.0))])
}
fn build(s: &[Set], walls: bool) -> Levels { Levels::build(s.iter().map(topology).collect(), walls) }

pub fn run() {
    let g = |p: [f64; 3]| (p[0] * 0.1).sin() + p[1] * 0.01 + p[2] * 0.02;
    for n in [10, 20] {
        let lone = build(&[cube(n)], false);
        let lone_now = fields::<f32>(&lone, g);
        let (mut lone_a, mut lone_b) = (blank(&lone), blank(&lone));
        plain_step(&lone.t[0], &lone_now[0], &mut lone_a[0], 0.125);
        step(&lone, &Table, &lone_now, &mut lone_b, 0.125, Pick::All, Defect::None, Flux::Constant);
        assert_eq!(digest(&lone, &lone_a), digest(&lone, &lone_b), "one level gives the plain kernel's bits");
        assert_eq!(lone.count(0, Class::Plain), lone.t[0].leaf_count());

        let (sets, moved) = (nested(n, 0), nested(n, 1));
        let lv = build(&sets, false);
        let count = |c| (0..3).map(|l| lv.count(l, c)).sum::<usize>();
        let (plain, inter, covered) = (count(Class::Plain), count(Class::Interface), count(Class::Covered));
        let leaves = plain + inter + covered;
        assert!(plain > 0 && inter > 0 && covered > 0 && graded(&lv.t, &lv.rel.iter().map(|r| r.refined.clone()).collect::<Vec<_>>()));
        let now = fields::<f32>(&lv, g);
        let (mut a, mut b, mut c, mut d, mut e, mut r) = (blank(&lv), blank(&lv), blank(&lv), blank(&lv), blank(&lv), now.clone());
        // The plain leaves alone, as grids of their own: the same work without the others.
        let alone: Vec<_> = (0..3).map(|l| topology(&lv.origins(l).into_iter().zip(&lv.rel[l].class).filter(|(_, c)| **c == Class::Plain).map(|(o, _)| o).collect())).collect();
        assert_eq!(alone.iter().map(|t| t.leaf_count()).sum::<usize>(), plain);
        let alone_now: Vec<Field<f32>> = alone.iter().map(|t| Field::new(t, 1.0)).collect();
        let mut alone_out = alone_now.clone();
        let mut again = blank(&lone);
        let differ = (1..3).map(|l| sets[l].symmetric_difference(&moved[l]).count()).sum::<usize>();
        assert!(differ > 0 && (1..3).all(|l| moved[l] != sets[l]));
        println!("# {n}³ leaves: levels {}, plain {plain}, interface {inter}, covered {covered}; leaves changed by the move {differ}; relation {} bytes; finest everywhere {} leaves",
            lv.t.iter().map(|t| t.leaf_count().to_string()).collect::<Vec<_>>().join("+"), lv.table_bytes(), sets[0].len() << 6);
        let bytes = verify::write(&lv, &now);
        let stored = verify::read(&bytes).1;
        check(&stored).unwrap();
        let name = |s: &str| format!("{n} {s}");
        let (lv, now, sets, moved) = (&lv, &now, &sets, &moved);
        let mut items: Vec<Item> = vec![
            (name("one grid, plain kernel"), lone.t[0].leaf_count(), Box::new(|| timed(|| plain_step(&lone.t[0], &lone_now[0], &mut lone_a[0], 0.125)))),
            (name("one grid, as levels"), lone.t[0].leaf_count(), Box::new(|| timed(|| step(&lone, &Table, &lone_now, &mut lone_b, 0.125, Pick::All, Defect::None, Flux::Constant)))),
            (name("levels, plain kernel on every leaf"), leaves, Box::new(|| timed(|| for l in 0..3 { plain_step(&lv.t[l], &now[l], &mut a[l], 0.125); }))),
            (name("levels, plain leaves"), plain, Box::new(|| timed(|| step(lv, &Table, now, &mut b, 0.125, Pick::Plain, Defect::None, Flux::Constant)))),
            (name("the plain leaves as grids of their own"), plain, Box::new(|| timed(|| for l in 0..3 { plain_step(&alone[l], &alone_now[l], &mut alone_out[l], 0.125); }))),
            (name("levels, interface leaves by table"), inter, Box::new(|| timed(|| step(lv, &Table, now, &mut c, 0.125, Pick::Interface, Defect::None, Flux::Constant)))),
            (name("levels, interface leaves by search"), inter, Box::new(|| timed(|| step(lv, &Search, now, &mut d, 0.125, Pick::Interface, Defect::None, Flux::Constant)))),
            (name("levels, a whole step"), leaves - covered, Box::new(|| timed(|| step(lv, &Table, now, &mut e, 0.125, Pick::All, Defect::None, Flux::Constant)))),
            (name("averaging up"), 1, Box::new(|| timed(|| restrict(lv, &mut r)))),
            (name("relation built"), leaves, Box::new(|| { let t = lv.t.clone(); timed(|| { black_box(Levels::build(t, false)); }) })),
            (name("change: the leaves chosen"), 1, Box::new(|| timed(|| { black_box(close(moved.clone())); }))),
            (name("change: made, one field"), differ, Box::new(|| { let mut f: Vec<Field<f32>> = now.clone(); timed(|| { black_box(regrid(lv, &mut f, moved)); }) })),
            (name("change: none, one field"), 1, Box::new(|| { let mut f: Vec<Field<f32>> = now.clone(); timed(|| { black_box(regrid(lv, &mut f, sets)); }) })),
            (name("one grid, plain kernel again"), lone.t[0].leaf_count(), Box::new(|| timed(|| plain_step(&lone.t[0], &lone_now[0], &mut again[0], 0.125)))),
            (name("set read back"), leaves, Box::new(|| timed(|| { black_box(brodo::cache::from_bytes(&bytes).unwrap()); }))),
            (name("set checked"), leaves, Box::new(|| timed(|| check(&stored).unwrap()))),
        ];
        bench(&mut items, ROUNDS);
    }
}

pub fn load(path: &str) -> (Vec<String>, BTreeMap<String, (f64, f64)>) {
    let (mut notes, mut m) = (vec![], BTreeMap::new());
    for l in std::fs::read_to_string(path).unwrap().lines() {
        if l.starts_with('#') { notes.push(l.to_owned()); continue; }
        let c: Vec<&str> = l.split('\t').collect();
        m.insert(c[0].to_owned(), (c[1].parse().unwrap(), c[2].parse().unwrap()));
    }
    (notes, m)
}
/// Both processes' times of every item.
pub fn table(a: &BTreeMap<String, (f64, f64)>, b: &BTreeMap<String, (f64, f64)>) {
    println!("item\tover\tfirst ms\tsecond ms\tapart\tµs each");
    let mut fits = true;
    for (k, (n, x)) in a {
        let y = b[k].1;
        let apart = (x - y).abs() / x.min(y);
        fits &= apart <= 0.10;
        println!("{k}\t{n}\t{:.3}\t{:.3}\t{:.1} %\t{:.3}", x * 1e3, y * 1e3, apart * 100.0, x.min(y) * 1e6 / n);
    }
    println!("every item within 10 %\t{}", if fits { "yes" } else { "NO: refused" });
}
/// Both processes' times, the most they disagree by, and the ratios the criteria are on.
pub fn judge(a: &str, b: &str) {
    let ((notes, a), (_, b)) = (load(a), load(b));
    for n in notes { println!("{n}"); }
    table(&a, &b);
    for n in ["10", "20"] {
        let r = |m: &BTreeMap<String, (f64, f64)>, k: &str| m[&format!("{n} {k}")];
        let both = |f: &dyn Fn(&BTreeMap<String, (f64, f64)>) -> f64| format!("{:.3} / {:.3}", f(&a), f(&b));
        let each = |x: (f64, f64)| x.1 / x.0;
        println!("# {n}³ leaves, first / second process");
        println!("one grid as levels, over the plain kernel\t{}", both(&|m| r(m, "one grid, as levels").1 / r(m, "one grid, plain kernel").1));
        println!("the plain kernel again, over itself\t{}", both(&|m| r(m, "one grid, plain kernel again").1 / r(m, "one grid, plain kernel").1));
        println!("the plain leaves among levels, over the same as grids of their own\t{}", both(&|m| r(m, "levels, plain leaves").1 / r(m, "the plain leaves as grids of their own").1));
        println!("a plain leaf among levels, over the plain kernel's\t{}", both(&|m| each(r(m, "levels, plain leaves")) / each(r(m, "levels, plain kernel on every leaf"))));
        println!("an interface leaf by table, over a plain one\t{}", both(&|m| each(r(m, "levels, interface leaves by table")) / each(r(m, "levels, plain kernel on every leaf"))));
        println!("an interface leaf by search, over by table\t{}", both(&|m| r(m, "levels, interface leaves by search").1 / r(m, "levels, interface leaves by table").1));
        println!("a whole step, over the plain kernel on every leaf\t{}", both(&|m| r(m, "levels, a whole step").1 / r(m, "levels, plain kernel on every leaf").1));
        println!("a change with its leaves chosen, in steps\t{}", both(&|m| (r(m, "change: made, one field").1 + r(m, "change: the leaves chosen").1) / r(m, "levels, a whole step").1));
        println!("a change with its leaves chosen, in plain kernel passes over every leaf\t{}", both(&|m| (r(m, "change: made, one field").1 + r(m, "change: the leaves chosen").1) / r(m, "levels, plain kernel on every leaf").1));
        println!("a change made, in steps\t{}", both(&|m| r(m, "change: made, one field").1 / r(m, "levels, a whole step").1));
        println!("a change of nothing, in steps\t{}", both(&|m| r(m, "change: none, one field").1 / r(m, "levels, a whole step").1));
        println!("a whole step, over the plain kernel on the finest everywhere, worked out from its time a leaf\t{}", both(&|m| r(m, "levels, a whole step").1 / (each(r(m, "one grid, plain kernel")) * r(m, "one grid, plain kernel").0 * 64.0)));
        println!("a set checked, over its reading\t{}", both(&|m| r(m, "set checked").1 / r(m, "set read back").1));
    }
}
