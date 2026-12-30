//! Question 3: whether a point no fine leaf holds, read from the level above, has the sign the
//! finest grid everywhere gives it: for sound meshes and broken ones, and after Booleans and
//! offsets made on each level alone. The whole shape is refined.
use crate::levels::*;
use crate::meshes;
use brodo::accessor::ValueAccessor;
use brodo::grid::Grid;
use brodo::topology::Location;
use colino::convert::{Options, Sign, convert};
use colino::mesh::Mesh;
use pentola::csg::{self, Options as Join};
use pentola::offset::{self, Options as Reach};
use pentola::sdf::Sdf;
use rayon::prelude::*;

type P = [f64; 3];
/// The winding number is farther than this from an integer where inside is not settled; fixed
/// before the first run.
const UNSETTLED: f64 = 0.25;

/// The mesh's winding number at `p`, each triangle's solid angle by van Oosterom and Strackee.
fn winding(m: &Mesh, p: P) -> f64 {
    let dot = |a: P, b: P| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    m.triangles.iter().map(|t| {
        let [a, b, c]: [P; 3] = t.map(|i| { let q = m.vertices[i as usize]; std::array::from_fn(|k| q[k] - p[k]) });
        let [x, y, z] = [a, b, c].map(|v| dot(v, v).sqrt());
        let cross = [b[1] * c[2] - b[2] * c[1], b[2] * c[0] - b[0] * c[2], b[0] * c[1] - b[1] * c[0]];
        2.0 * dot(a, cross).atan2(x * y * z + dot(a, b) * z + dot(b, c) * x + dot(c, a) * y)
    }).sum::<f64>() / (4.0 * std::f64::consts::PI)
}

#[derive(Clone, Default)]
struct Found { read: u64, inside: u64, near: u64, linear: u64, least_near: f64, least: f64, at: Vec<(P, bool)> }
/// Compares every voxel of the finest level that no leaf of it holds; `slip` moves what is read
/// by voxels of the level read, for the defect.
fn compare(levels: &[Grid<f32>], slip: i32) -> Found {
    let top = levels.len() - 1;
    let fine = &levels[top];
    // Every leaf-sized region of level 0 within one of what any level holds.
    let (mut lo, mut hi) = ([i32::MAX; 3], [i32::MIN; 3]);
    for (l, g) in levels.iter().enumerate() {
        for n in g.topology().leaf_numbers() {
            let o = g.topology().leaf_origin(n).unwrap().map(|x| x.div_euclid(8 << l));
            for a in 0..3 { lo[a] = lo[a].min(o[a] - 1); hi[a] = hi[a].max(o[a] + 1); }
        }
    }
    assert!(lo[0] <= hi[0], "a surface");
    let size: V = std::array::from_fn(|a| hi[a] - lo[a] + 1);
    let k = 1i32 << top;
    (0..size[0] * size[1] * size[2]).into_par_iter().map(|i| {
        let r = [lo[0] + i % size[0], lo[1] + i / size[0] % size[1], lo[2] + i / size[0] / size[1]];
        let mut acc: Vec<_> = levels.iter().map(|g| ValueAccessor::new(g.topology(), g.field()).unwrap()).collect();
        let mut f = Found { least: f64::MAX, least_near: f64::MAX, ..Found::default() };
        for leaf in 0..k * k * k {
            let o: V = std::array::from_fn(|a| 8 * (r[a] * k + [leaf % k, leaf / k % k, leaf / k / k][a]));
            if matches!(fine.topology().locate(o), Location::Leaf(_)) { continue; }
            // One tile or the background over the whole: one sign.
            let inside = acc[top].get(o) < 0.0;
            // No level above holds a leaf in the 27 regions about this one, and level 0 has one
            // value over them all: every reading gives it.
            let round = |c: V| (0..27).map(move |n| add(c, [8 * (n % 3 - 1), 8 * (n / 3 % 3 - 1), 8 * (n / 9 - 1)]));
            let c = r.map(|x| 8 * x);
            let one = acc[0].get(c);
            if (one < 0.0) == inside && (0..top).all(|l| !round(leaf_of(o.map(|x| x.div_euclid(k >> l)))).any(|q| matches!(acc[l].locate(q), Location::Leaf(_)))) && round(c).all(|q| acc[0].get(q) == one) {
                f.read += 512;
                f.inside += if inside { 512 } else { 0 };
                f.least = f.least.min(f64::from(one.abs()));
                f.least_near = f.least_near.min(f64::from(one.abs()));
                continue;
            }
            for j in 0..512 {
                let v = add(o, [j % 8, j / 8 % 8, j / 64]);
                // The finest level above with a leaf there, else level 0's tile or background.
                let l = (0..top).rev().find(|l| matches!(acc[*l].locate(v.map(|x| x.div_euclid(k >> l))), Location::Leaf(_))).unwrap_or(0);
                let (s, h) = (k >> l, 0.5f64.powi(l as i32));
                let sign = if inside { -1.0 } else { 1.0 };
                let mut get = |q: V| f64::from(acc[l].get(add(q, [slip, 0, 0]))) / h * sign;
                let near = get(v.map(|x| x.div_euclid(s)));
                // The voxel's centre among the centres of the level read.
                let c = v.map(|x| (f64::from(x) + 0.5) / f64::from(s) - 0.5);
                let base = c.map(|x| x.floor());
                let mut linear = 0.0;
                for e in 0..8 {
                    let mut w = 1.0;
                    let q: V = std::array::from_fn(|a| { let t = c[a] - base[a]; let u = e >> a & 1; w *= if u == 1 { t } else { 1.0 - t }; base[a] as i32 + u });
                    linear += w * get(q);
                }
                // Inside is below zero; a zero is outside.
                let wrong = |x: f64| if inside { x <= 0.0 } else { x < 0.0 };
                f.read += 1;
                f.inside += u64::from(inside);
                f.near += u64::from(wrong(near));
                f.linear += u64::from(wrong(linear));
                f.least = f.least.min(linear);
                f.least_near = f.least_near.min(near);
                if (wrong(near) || wrong(linear)) && f.at.len() < 1 << 16 { f.at.push((v.map(|x| (f64::from(x) + 0.5) / f64::from(k)), inside)); }
            }
        }
        f
    }).reduce(|| Found { least: f64::MAX, least_near: f64::MAX, ..Found::default() }, |mut a, b| {
        a.read += b.read; a.inside += b.inside; a.near += b.near; a.linear += b.linear;
        a.least = a.least.min(b.least); a.least_near = a.least_near.min(b.least_near);
        a.at.extend(b.at);
        a
    })
}
fn sdf(m: &Mesh, l: usize, band: u32, sign: Sign) -> Sdf {
    let o = Options::new(0.5f64.powi(l as i32)).with_band(band).with_sign(sign).with_unit(Some("mm".into()));
    Sdf::from_converted(convert(m, &o).unwrap()).unwrap()
}
fn shifted(m: &Mesh, d: P) -> Mesh { Mesh::new(m.vertices.iter().map(|p| std::array::from_fn(|a| p[a] + d[a])).collect(), m.triangles.clone()) }
fn joined(ms: &[&Mesh]) -> Mesh {
    let (mut v, mut t) = (vec![], vec![]);
    for m in ms { let o = v.len() as u32; v.extend(m.vertices.iter().copied()); t.extend(m.triangles.iter().map(|x| x.map(|i| i + o))); }
    Mesh::new(v, t)
}
/// `m` with the triangles `pick` names turned over.
pub fn turned_over(m: &Mesh, pick: impl Fn(usize, P) -> bool) -> Mesh {
    let t = m.triangles.iter().enumerate().map(|(n, &[a, b, c])| if pick(n, m.vertices[a as usize]) { [a, c, b] } else { [a, b, c] }).collect();
    Mesh::new(m.vertices.clone(), t)
}
fn line(kind: &str, name: &str, band: u32, top: usize, f: &Found) {
    assert!(f.read > 0 && f.inside < f.read, "{name}: points read from a level above");
    println!("{kind}\t{name}\t{band}\th/{}\t{}\t{}\t{}\t{}\t{:.3}\t{:.3}", 1 << top, f.read, f.inside, f.near, f.linear, f.least_near, f.least);
}
fn head() { println!("kind\tcase\tband N\tfinest\tpoints read from above\tof them inside\twrong, nearest\twrong, trilinear\tleast on the right side, nearest\ttrilinear"); }
const SHIFTS: [P; 3] = [[0.0; 3], [0.31, 0.17, 0.43], [0.5, 0.25, 0.75]];

fn slit(g: f64) -> Mesh { meshes::boxes(&[([-9.7; 3], [0.3, 9.7, 9.7]), ([0.3 + g, -9.7, -9.7], [9.7; 3])]) }
fn turned() -> Mesh { meshes::turned(&meshes::boxes(&[([-12.3, -7.1, -9.4], [11.8, 8.6, 10.2])])) }
/// A solid with a hollow: the inner box turned over.
pub fn hollow() -> Mesh {
    let inner = turned_over(&meshes::boxes(&[([-7.3; 3], [7.4; 3])]), |_, _| true);
    joined(&[&meshes::boxes(&[([-13.2; 3], [13.1; 3])]), &inner])
}

pub fn sound() {
    head();
    let list: Vec<(&str, Mesh)> = vec![
        ("torus", meshes::torus(20.0, 7.0, 256)), ("slit 0.6h", slit(0.6)), ("slit 0.7h", slit(0.7)), ("slit 1.7h", slit(1.7)), ("turned box", turned()),
        ("box on lattice planes", meshes::boxes(&[([-16.0; 3], [16.0; 3])])), ("plate 0.3h thick", meshes::boxes(&[([-12.0, -12.0, 0.1], [12.0, 12.0, 0.4])])),
        ("hollow box", hollow()), ("sliver rod", meshes::rod(10.0, 30.0, 1024)),
    ];
    for (name, m) in &list { for band in 1..=3 { for top in 1..=2 {
        let mut all = Found { least: f64::MAX, least_near: f64::MAX, ..Found::default() };
        for d in SHIFTS {
            let m = shifted(m, d);
            let f = compare(&(0..=top).map(|l| sdf(&m, l, band, Sign::Winding).into_parts().0).collect::<Vec<_>>(), 0);
            all.read += f.read; all.inside += f.inside; all.near += f.near; all.linear += f.linear;
            all.least = all.least.min(f.least); all.least_near = all.least_near.min(f.least_near);
        }
        line("sound", name, band, top, &all);
    }}}
    // The check fires where the level above is read two voxels off.
    let g: Vec<_> = (0..=1).map(|l| sdf(&list[0].1, l, 1, Sign::Winding).into_parts().0).collect();
    let f = compare(&g, 2);
    println!("defect: the level above read two voxels off, torus, band 1\t{} wrong by nearest, {} by trilinear", f.near, f.linear);
    assert!(f.near > 0 && f.linear > 0);
}
pub fn broken() {
    println!("# inside is settled where the exact winding number is within {UNSETTLED} of an integer");
    println!("sign\tcase\tband N\tfinest\tpoints read from above\twrong, nearest\twrong, trilinear\tpoints wrong either way looked at\tleast distance of their winding numbers from an integer\tof them settled\tsettled, where the finest grid disagrees with the winding number there");
    let torus = meshes::torus(20.0, 7.0, 64);
    let cube = meshes::boxes(&[([-12.3; 3], [12.4; 3])]);
    let patch = |lo: P, hi: P| move |_: usize, p: P| (0..3).all(|a| p[a] > lo[a] && p[a] < hi[a]);
    let mut flat = torus.clone();
    let extra: Vec<[u32; 3]> = flat.triangles.iter().step_by(7).map(|t| [t[0], t[1], t[1]]).collect();
    flat.triangles.extend(extra);
    let less = |m: &Mesh, cut: usize| Mesh::new(m.vertices.clone(), m.triangles[cut..].to_vec());
    let list: Vec<(&str, Mesh)> = vec![
        ("torus, a small hole", meshes::holed(&torus, [24.0, -1.5, -1.5], [28.0, 1.5, 1.5])),
        ("torus, a wide hole", meshes::holed(&torus, [14.0, -8.0, 0.0], [28.0, 8.0, 9.0])),
        ("box without a side", less(&cube, 2)),
        ("torus, a patch turned over", turned_over(&torus, patch([24.0, -1.5, -1.5], [28.0, 1.5, 1.5]))),
        ("torus, a wide patch turned over", turned_over(&torus, patch([14.0, -8.0, 0.0], [28.0, 8.0, 9.0]))),
        ("box, a side turned over", turned_over(&cube, |n, _| n < 2)),
        ("torus, triangles of no area", flat),
        ("torus, every wall doubled", joined(&[&torus, &torus])),
        ("box, a second wall 0.2h in", joined(&[&cube, &meshes::boxes(&[([-12.1; 3], [12.2; 3])])])),
        ("two boxes through each other", joined(&[&cube, &shifted(&cube, [9.3, 8.1, 7.7])])),
    ];
    for (which, sign) in [("winding", Sign::Winding), ("parity", Sign::Parity)] { for (name, m) in &list { for band in [1, 3] { for top in 1..=2 {
        let f = compare(&(0..=top).map(|l| sdf(m, l, band, sign).into_parts().0).collect::<Vec<_>>(), 0);
        let step = f.at.len().div_ceil(4000).max(1);
        let seen: Vec<(f64, bool)> = f.at.par_iter().step_by(step).map(|(p, inside)| { let w = winding(m, *p); ((w - w.round()).abs(), *inside != (w >= 0.5)) }).collect();
        let far: Vec<f64> = seen.iter().map(|x| x.0).collect();
        let least = far.iter().copied().fold(f64::MAX, f64::min);
        println!("{which}\t{name}\t{band}\th/{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", 1 << top, f.read, f.near, f.linear, far.len(), if far.is_empty() { "-".into() } else { format!("{least:.3}") }, far.iter().filter(|x| **x < UNSETTLED).count(), seen.iter().filter(|x| x.0 < UNSETTLED && x.1).count());
    }}}}
}
pub fn combined() {
    head();
    let torus = meshes::torus(20.0, 7.0, 128);
    let pairs: Vec<(&str, Mesh, Mesh)> = vec![
        ("torus and turned box", torus.clone(), shifted(&turned(), [15.0, 3.0, 2.0])),
        ("boxes sharing a plane", meshes::boxes(&[([-12.3; 3], [8.1; 3])]), meshes::boxes(&[([-3.4, -5.2, -7.7], [17.3, 13.3, 8.1])])),
        ("boxes a slit of 0.6h apart", meshes::boxes(&[([-9.7; 3], [0.3, 9.7, 9.7])]), meshes::boxes(&[([0.9, -9.7, -9.7], [9.7; 3])])),
    ];
    for (name, a, b) in &pairs { for band in 1..=3u32 { for top in 1..=2usize {
        // The widest join the finest level's band allows, the same length on every level.
        let reach = f64::from(band) * 0.5f64.powi(top as i32);
        let bevel = reach / (1.0 + 0.5f64.sqrt()) * (1.0 - 1e-9);
        for (join, o) in [("hard", Join::new()), ("round", Join::new().with_round(reach)), ("bevel", Join::new().with_bevel(bevel, bevel))] {
            for (what, op) in [("union", csg::union as fn(Sdf, &Sdf, &Join) -> _), ("difference", csg::difference), ("intersection", csg::intersection)] {
                let g: Vec<_> = (0..=top).map(|l| op(sdf(a, l, band, Sign::Winding), &sdf(b, l, band, Sign::Winding), &o).unwrap().into_parts().0).collect();
                if g.iter().all(|g| g.topology().leaf_count() == 0) { continue; }
                line(join, &format!("{what}, {name}"), band, top, &compare(&g, 0));
            }
        }
    }}}
}
pub fn moved() {
    head();
    let list: Vec<(&str, Mesh)> = vec![("torus", meshes::torus(20.0, 7.0, 128)), ("slit 0.6h", slit(0.6)), ("slit 1.7h", slit(1.7)), ("turned box", turned()),
        // Between the centres level 0 samples at, so that it sees neither, and h/2 does.
        ("slit of 0.6h level 0 misses", meshes::boxes(&[([-9.7; 3], [0.6, 9.7, 9.7]), ([1.2, -9.7, -9.7], [9.7; 3])])),
        ("plate 0.3h thick level 0 misses", meshes::boxes(&[([-12.0, -12.0, 0.1], [12.0, 12.0, 0.4])]))];
    let side = |m: &Mesh, l: usize, v: V| sdf(m, l, 3, Sign::Winding).into_parts().0.value_at(v).unwrap() < 0.0;
    let (gap, plate) = (&list[4].1, &list[5].1);
    assert!((-2..3).all(|x| side(gap, 0, [x, 0, 0])) && !side(gap, 1, [1, 0, 0]) && (-2..3).all(|z| !side(plate, 0, [0, 0, z])) && side(plate, 1, [0, 0, 0]), "level 0 misses the slit and the plate, h/2 does not");
    let r = Reach::new();
    for (name, m) in &list { for band in [1u32, 3] { for top in 1..=2usize {
        let run = |what: String, op: &(dyn Fn(Sdf) -> Sdf + Sync)| {
            let g: Vec<_> = (0..=top).into_par_iter().map(|l| op(sdf(m, l, band, Sign::Winding)).into_parts().0).collect();
            if g.iter().all(|g| g.topology().leaf_count() == 0) { println!("moved\t{what}, {name}\t{band}\th/{}\tnothing left on any level", 1 << top); return; }
            line("moved", &format!("{what}, {name}"), band, top, &compare(&g, 0));
        };
        for d in [-4.0, -2.0, -0.5, 0.5, 2.0, 4.0] { run(format!("offset {d}h"), &|s| offset::offset(s, None, d, &r).unwrap()); }
        if name.starts_with("plate") { run("offset 8h".into(), &|s| offset::offset(s, None, 8.0, &r).unwrap()); }
        run("opening 2h".into(), &|s| offset::opening(s, None, 2.0, &r).unwrap());
        run("closing 2h".into(), &|s| offset::closing(s, None, 2.0, &r).unwrap());
        run("shell 2h".into(), &|s| offset::shell(s, None, 2.0, &r).unwrap());
    }}}
}
