//! Spike for B-034 (ROADMAP.md §3): how Hermite data follow a shape through pentola's
//! operations. Modes: `cases`, each method's data and mesh against the closed form's;
//! `random`, Booleans of turned boxes at random; `robust`, badly made meshes;
//! `small`, openings by small radii; `time`, the
//! costs beside the SDF alone; `peak`, the most memory held beside the operands. `DEFECT=normal|pick|group` puts one defect in.

mod measure;
mod ops;
mod shapes;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::time::Instant;

use brodo::hermite::Hermite;
use colino::convert::{Options as Convert, Sign, convert};
use colino::hermite::hermite;
use colino::mesh::Mesh;
use measure::{Data, data, shape};
use ops::{How, Surface, combined, direct, exact_sdf, from_values};
use pentola::contour::{dual_contour, surface_nets};
use pentola::csg;
use pentola::offset as off;
use pentola::sdf::Sdf;
use shapes::{Frame, Join, Op, Solid, V, cuboid, ell};

pub type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// A solid as an operation takes it: its SDF and its Hermite data.
#[derive(Clone)]
struct Part {
    solid: Solid,
    sdf: Sdf,
    set: Hermite,
}

impl Part {
    /// A primitive on the conversion's topology of its mesh, its values and crossings the
    /// closed form's.
    fn new(solid: Solid) -> Result<Part> {
        let fine = if let Solid::Sphere(..) = solid { 5 } else { 512 };
        let c = convert(&solid.mesh(fine), &Convert::new(1.0))?;
        let set = direct(&c.topology, &solid)?;
        let sdf = exact_sdf(c.topology, c.field, c.meta, &solid)?;
        Ok(Part { solid, sdf, set })
    }
    fn surface(&self) -> Result<Surface> {
        Surface::new(&self.set, self.sdf.meta())
    }
}

fn options(how: Join) -> csg::Options {
    match how {
        Join::Hard => csg::Options::new(),
        Join::Round(r) => csg::Options::new().with_round(r),
        Join::Bevel(a, b) => csg::Options::new().with_bevel(a, b),
    }
}

fn boolean(op: Op, how: Join, a: &Sdf, b: &Sdf) -> Result<Sdf> {
    let (a, o) = (a.clone(), options(how));
    Ok(match op {
        Op::Union => csg::union(a, b, &o)?,
        Op::Difference => csg::difference(a, b, &o)?,
        Op::Intersection => csg::intersection(a, b, &o)?,
    })
}

/// A Boolean's result, its set by its operands' crossings.
fn joined(op: Op, how: Join, a: &Part, b: &Part) -> Result<Part> {
    let sdf = boolean(op, how, &a.sdf, &b.sdf)?;
    let t = sdf.grid().topology();
    let set = if how == Join::Hard {
        combined(t, op, how, (&a.set, &b.set), None)?
    } else {
        let (ma, mb) = (a.surface()?, b.surface()?);
        combined(t, op, how, (&a.set, &b.set), Some((&ma, &mb, &a.sdf, &b.sdf, &sdf)))?
    };
    let solid = Solid::Joined(op, how, Box::new(a.solid.clone()), Box::new(b.solid.clone()));
    Ok(Part { solid, sdf, set })
}

fn grown(a: &Part, r: f64, how: How) -> Result<Part> {
    let sdf = off::offset(a.sdf.clone(), Some(&a.set), r, &off::Options::new())?;
    let set = ops::offset(&sdf, &a.sdf, &a.set, &a.surface()?, r, how)?;
    Ok(Part { solid: Solid::Grown(Box::new(a.solid.clone()), r), sdf, set })
}

fn shelled(a: &Part, t: f64, keep: bool) -> Result<Part> {
    let sdf = off::shell(a.sdf.clone(), Some(&a.set), t, &off::Options::new())?;
    let set = ops::shell(&sdf, &a.set, &a.surface()?, t, keep)?;
    Ok(Part { solid: Solid::Shell(Box::new(a.solid.clone()), t), sdf, set })
}

const HEAD: &str = "case\tmethod\tcrossings\tsigns\tdepth\tapart_max\tapart_mean\tapart>0.01\tangle_max\tangle>5\tgroups\toff_max\toff_mean\tedge_max\tedge_mean\tedge_points\tcrossed";

fn cells(d: &Data) -> String {
    format!(
        "{}\t{}\t{:.4}\t{:.5}\t{:.6}\t{}\t{:.2}\t{}\t{}",
        d.crossings, d.signs, d.depth, d.apart, d.sum / d.both.max(1) as f64, d.far, d.angle, d.turned, d.groups
    )
}

/// The result `sdf` of `solid` by each of `methods`, beside the direct set and surface nets.
fn report(case: &str, solid: &Solid, sdf: &Sdf, methods: Vec<(&str, Result<Hermite>)>) -> Result {
    let truth = direct(sdf.grid().topology(), solid)?;
    let seeds = ops::contoured(&truth, sdf.meta())?.vertices;
    let edges = solid.edge_points(&seeds);
    let mesh = |m: &Mesh| -> Result<String> {
        let s = shape(m, solid, &edges)?;
        Ok(format!(
            "{:.4}\t{:.5}\t{:.4}\t{:.5}\t{}\t{}",
            s.off, s.mean, s.edge, s.edge_mean, s.edge_points, s.crossed
        ))
    };
    let own = data(&truth, &truth, solid)?;
    println!("{case}\tdirect\t{}\t{}", cells(&own), mesh(&dual_contour(&truth, sdf.meta())?)?);
    let values = ("values", from_values(sdf));
    for (name, set) in methods.into_iter().chain([values]) {
        match set {
            Ok(set) => {
                let d = data(&set, &truth, solid)?;
                println!("{case}\t{name}\t{}\t{}", cells(&d), mesh(&dual_contour(&set, sdf.meta())?)?);
            }
            Err(e) => println!("{case}\t{name}\trefused: {e}"),
        }
    }
    println!("{case}\tnets\t-\t-\t-\t-\t-\t-\t-\t-\t-\t{}", mesh(&surface_nets(sdf)?)?);
    Ok(())
}

fn cylinder(r: f64, half: f64, c: V, turn: V) -> Solid {
    Solid::Cylinder(r, half, Frame::new(c, turn))
}

fn cases() -> Result {
    println!("{HEAD}");
    let c = [0.31, 0.17, 0.43];
    for (pose, turn) in [("axis", [0.0; 3]), ("turned", [20.0, 30.0, 40.0])] {
        let block = Part::new(cuboid([12.0, 10.0, 8.0], c, turn))?;
        let f = Frame::new(c, turn);
        // A place in the block's own axes.
        let at = |q: V| [0, 1, 2].map(|k| c[k] + (0..3).map(|a| q[a] * f.axes[a][k]).sum::<f64>());
        let other = Part::new(cuboid([7.0, 6.0, 9.0], at([9.2, 6.1, 5.3]), turn))?;
        let skew = Part::new(cuboid([7.0, 6.0, 9.0], at([9.2, 6.1, 5.3]), [turn[0] + 25.0, 15.0, 50.0]))?;
        let bore = Part::new(cylinder(5.0, 14.0, at([1.1, -0.7, 0.0]), turn))?;
        let ball = Part::new(Solid::Sphere(7.0, at([10.0, 9.0, 7.0])))?;
        let thin = Part::new(cuboid([13.0, 11.0, 8.0], at([0.0, 0.0, 0.6]), turn))?;
        let near = Part::new(cuboid([12.0, 10.0, 5.0], at([0.0, 0.0, 13.6]), turn))?;
        for (name, op, a, b) in [
            ("box+box", Op::Union, &block, &other),
            ("box-box", Op::Difference, &block, &other),
            ("box&box", Op::Intersection, &block, &other),
            ("box+skew", Op::Union, &block, &skew),
            ("box-skew", Op::Difference, &block, &skew),
            ("box-bore", Op::Difference, &block, &bore),
            ("box+ball", Op::Union, &block, &ball),
            ("box-ball", Op::Difference, &block, &ball),
            ("wall0.6", Op::Difference, &block, &thin),
            ("gap0.6", Op::Union, &block, &near),
        ] {
            let r = joined(op, Join::Hard, a, b)?;
            report(&format!("{name} {pose}"), &r.solid, &r.sdf, vec![("combined", Ok(r.set))])?;
        }
        for (name, op, how, b) in [
            ("round+box", Op::Union, Join::Round(2.0), &other),
            ("round-box", Op::Difference, Join::Round(2.0), &other),
            ("round&box", Op::Intersection, Join::Round(2.0), &other),
            ("round-bore", Op::Difference, Join::Round(2.0), &bore),
            ("round+ball", Op::Union, Join::Round(2.0), &ball),
            ("bevel+box", Op::Union, Join::Bevel(2.0, 1.0), &other),
            ("bevel-box", Op::Difference, Join::Bevel(2.0, 1.0), &other),
        ] {
            let r = joined(op, how, &block, b)?;
            let hard = combined(r.sdf.grid().topology(), op, Join::Hard, (&block.set, &b.set), None);
            let methods = vec![("blended", Ok(r.set)), ("unblended", hard)];
            report(&format!("{name} {pose}"), &r.solid, &r.sdf, methods)?;
        }
        let angle = Part::new(ell(24.0, 9.0, 8.0, c, turn))?;
        let rod = Part::new(cylinder(8.0, 10.0, c, turn))?;
        for (name, a) in [("box", &block), ("ell", &angle), ("rod", &rod), ("ball", &ball)] {
            for r in [2.0, -2.0, 0.4, -0.4, 0.1, -0.1] {
                let sdf = off::offset(a.sdf.clone(), Some(&a.set), r, &off::Options::new())?;
                let near = a.surface()?;
                let methods = [("rebuilt", How::Rebuilt), ("sided", How::Sided), ("newton", How::Newton)]
                    .map(|(n, how)| (n, ops::offset(&sdf, &a.sdf, &a.set, &near, r, how)));
                let solid = Solid::Grown(Box::new(a.solid.clone()), r);
                report(&format!("{name}{r:+} {pose}"), &solid, &sdf, methods.into())?;
            }
            for t in [2.5, 0.6] {
                let kept = shelled(a, t, true)?;
                let far = ops::shell(&kept.sdf, &a.set, &a.surface()?, t, false);
                let methods = vec![("kept", Ok(kept.set)), ("distance", far)];
                report(&format!("{name} shell{t} {pose}"), &kept.solid, &kept.sdf, methods)?;
            }
        }
        // Chains whose result has a closed form.
        let more = grown(&angle, 2.0, How::Newton)?;
        let cut = joined(Op::Difference, Join::Hard, &more, &bore)?;
        report(&format!("ell+2-bore {pose}"), &cut.solid, &cut.sdf, vec![("chain", Ok(cut.set))])?;
        let less = grown(&angle, -1.5, How::Newton)?;
        let cut = joined(Op::Union, Join::Hard, &less, &other)?;
        report(&format!("ell-1.5+box {pose}"), &cut.solid, &cut.sdf, vec![("chain", Ok(cut.set))])?;
        let case = joined(Op::Difference, Join::Hard, &shelled(&grown(&block, 1.0, How::Newton)?, 2.0, true)?, &bore)?;
        report(&format!("box+1 shell2-bore {pose}"), &case.solid, &case.sdf, vec![("chain", Ok(case.set))])?;
        let small = Part::new(cuboid([10.0, 8.0, 6.0], c, turn))?;
        let once = grown(&block, -2.0, How::Newton)?;
        let again = grown(&once, 2.0, How::Newton)?;
        let solid = Solid::Named(Box::new(Solid::Grown(Box::new(small.solid), 2.0)), Box::new(block.solid.clone()));
        report(&format!("box opened2 {pose}"), &solid, &again.sdf, vec![("chain", Ok(again.set))])?;
    }
    // Faces on the lattice's points, and shared by the operands.
    let block = Part::new(cuboid([12.0, 10.0, 8.0], [0.0; 3], [0.0; 3]))?;
    let flush = Part::new(cuboid([6.0, 5.0, 4.0], [6.0, 0.0, 4.0], [0.0; 3]))?;
    let above = Part::new(cuboid([6.0, 5.0, 4.0], [0.0, 0.0, 12.0], [0.0; 3]))?;
    let c = [0.31, 0.17, 0.43];
    let off = |v: V| [0, 1, 2].map(|k| v[k] + c[k]);
    let block2 = Part::new(cuboid([12.0, 10.0, 8.0], c, [0.0; 3]))?;
    let flush2 = Part::new(cuboid([6.0, 5.0, 4.0], off([6.0, 0.0, 4.0]), [0.0; 3]))?;
    let above2 = Part::new(cuboid([6.0, 5.0, 4.0], off([0.0, 0.0, 12.0]), [0.0; 3]))?;
    for (name, op, a, b) in [
        ("flush- lattice", Op::Difference, &block, &flush),
        ("flush& lattice", Op::Intersection, &block, &flush),
        ("stacked+ lattice", Op::Union, &block, &above),
        ("flush- off", Op::Difference, &block2, &flush2),
        ("flush& off", Op::Intersection, &block2, &flush2),
        ("stacked+ off", Op::Union, &block2, &above2),
    ] {
        let r = joined(op, Join::Hard, a, b)?;
        report(name, &r.solid, &r.sdf, vec![("combined", Ok(r.set))])?;
    }
    for r in [2.0, -2.0] {
        let g = grown(&block, r, How::Newton)?;
        report(&format!("box{r:+} lattice"), &g.solid, &g.sdf, vec![("newton", Ok(g.set))])?;
    }
    Ok(())
}

/// A splitmix64 stream of numbers in [0, 1).
struct Random(u64);

impl Random {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
    }
    fn within(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.next()
    }
    fn three(&mut self, lo: f64, hi: f64) -> V {
        [0; 3].map(|_| self.within(lo, hi))
    }
}

fn random(n: u32) -> Result {
    let mut r = Random(34);
    let mut all: Vec<(String, Data, u32)> = Vec::new();
    let mut add = |key: String, p: Part| -> Result {
        let d = data(&p.set, &direct(p.sdf.grid().topology(), &p.solid)?, &p.solid)?;
        match all.iter_mut().find(|x| x.0 == key) {
            Some(x) => {
                x.1.join(d);
                x.2 += 1;
            }
            None => all.push((key, d, 1)),
        }
        Ok(())
    };
    for _ in 0..n {
        let a = Part::new(cuboid(r.three(4.0, 12.0), r.three(-1.0, 1.0), r.three(0.0, 90.0)))?;
        let b = Part::new(cuboid(r.three(3.0, 9.0), r.three(-9.0, 9.0), r.three(0.0, 90.0)))?;
        for (name, op) in [("union", Op::Union), ("difference", Op::Difference), ("intersection", Op::Intersection)] {
            for (kind, how) in [("hard", Join::Hard), ("round2", Join::Round(2.0)), ("bevel1.5", Join::Bevel(1.5, 1.5))] {
                add(format!("{name} {kind}"), joined(op, how, &a, &b)?)?;
            }
        }
        for (name, sign) in [("offset out", 1.0), ("offset in", -1.0)] {
            add(name.into(), grown(&a, sign * r.within(0.05, 3.5), How::Newton)?)?;
        }
        add("shell".into(), shelled(&a, r.within(0.5, 3.5), true)?)?;
    }
    println!("operation\tcases\tcrossings\tsigns\tdepth\tapart_max\tapart_mean\tapart>0.01\tangle_max\tangle>5\tgroups");
    for (key, d, n) in all {
        println!("{key}\t{n}\t{}", cells(&d));
    }
    Ok(())
}

/// A mesh's conversion and Hermite data, colino's own.
fn converted(mesh: &Mesh) -> Result<Part> {
    by(mesh, Sign::Winding, 3)
}

fn by(mesh: &Mesh, sign: Sign, band: u32) -> Result<Part> {
    let c = convert(mesh, &Convert::new(1.0).with_sign(sign).with_band(band))?;
    let set = hermite(mesh, &c)?.set;
    Ok(Part { solid: Solid::Sphere(1.0, [0.0; 3]), sdf: Sdf::from_converted(c)?, set })
}

/// Points of `p` whose sign lies apart from its SDF's, the mean of the eight values around
/// them more than 0.87 voxel from zero, and points looked at.
fn disagreeing(p: &Part) -> Result<(u64, u64)> {
    let t = p.sdf.grid().topology();
    let (mut bad, mut all) = (0, 0);
    for n in t.leaf_numbers() {
        for (v, s) in t.leaf_voxels(n)?.zip(p.set.signs().leaf(t, n)?) {
            let mut sum = 0.0;
            for k in 0..8 {
                sum += f64::from(p.sdf.grid().value_at([0, 1, 2].map(|a| v[a] - (k >> a & 1)))?);
            }
            let mean = sum / 8.0;
            if mean.abs() > 0.87 {
                all += 1;
                bad += u64::from((mean < 0.0) != (*s == 1));
            }
        }
    }
    Ok((bad, all))
}

fn robust() -> Result {
    println!("mesh\toperation\toutcome\tcrossings\tdisagreeing\tlooked_at");
    let c = [0.31, 0.17, 0.43];
    let solid = cuboid([12.0, 10.0, 8.0], c, [20.0, 30.0, 40.0]);
    let tool = cuboid([7.0, 6.0, 9.0], [9.2, 6.1, 5.3], [45.0, 15.0, 50.0]).mesh(0);
    let whole = solid.mesh(0);
    let without = |k: usize| {
        let mut m = whole.clone();
        m.triangles.remove(k);
        m.groups.remove(k);
        m
    };
    let mut turned = whole.clone();
    turned.triangles[0].swap(0, 1);
    turned.triangles[1].swap(0, 1);
    let mut degenerate = whole.clone();
    degenerate.triangles.extend([[0, 1, 1], [2, 2, 2]]);
    degenerate.groups.extend([0, 0]);
    let mut doubled = whole.clone();
    let (extra, groups) = (whole.triangles.clone(), whole.groups.clone());
    doubled.triangles.extend(extra);
    doubled.groups.extend(groups);
    // Faces turned are for the parity count: by the winding number colino refuses them.
    let winding = Sign::Winding;
    for (name, m, sign, band) in [
        ("whole", whole.clone(), winding, 3),
        ("whole, band 1", whole.clone(), winding, 1),
        ("holed", without(0), winding, 3),
        ("holed, parity", without(0), Sign::Parity, 3),
        ("turned, parity", turned, Sign::Parity, 3),
        ("degenerate", degenerate, winding, 3),
        ("doubled", doubled, winding, 3),
    ] {
        let a = by(&m, sign, band)?;
        let tool = by(&tool, Sign::Winding, band)?;
        let tries: Vec<(&str, Result<Part>)> = vec![
            ("as converted", Ok(a.clone())),
            ("union", joined(Op::Union, Join::Hard, &a, &tool)),
            ("difference", joined(Op::Difference, Join::Hard, &a, &tool)),
            ("taken from", joined(Op::Difference, Join::Hard, &tool, &a)),
            ("intersection", joined(Op::Intersection, Join::Hard, &a, &tool)),
            ("round union", joined(Op::Union, Join::Round(2.0), &a, &tool)),
            ("bevel difference", joined(Op::Difference, Join::Bevel(2.0, 1.0), &a, &tool)),
            ("offset +2", grown(&a, 2.0, How::Newton)),
            ("offset -2", grown(&a, -2.0, How::Newton)),
            ("shell 2", shelled(&a, 2.0, true)),
        ];
        for (what, r) in tries {
            match r {
                Ok(p) => {
                    let (bad, all) = disagreeing(&p)?;
                    println!("{name}\t{what}\taccepted\t{}\t{bad}\t{all}", p.set.crossings().len());
                }
                Err(e) => println!("{name}\t{what}\trefused: {e}"),
            }
        }
    }
    Ok(())
}

/// What the costs are taken on: a sphere of 131 072 triangles and one moved by half its
/// width, and a rod of slivers and a block through it.
struct Loads {
    ball: Part,
    moved: Part,
    rod: Part,
    block: Part,
}

impl Loads {
    fn new() -> Result<Loads> {
        let ball = Solid::Sphere(50.0, [0.3; 3]).mesh(7);
        let moved = Solid::Sphere(50.0, [50.3, 0.3, 0.3]).mesh(7);
        let rod = cylinder(10.0, 10.0, [0.3, 0.1, -0.2], [0.0; 3]).mesh(8192);
        let block = cuboid([14.0, 4.0, 5.0], [0.3, 0.1, 0.4], [0.0, 0.0, 30.0]).mesh(0);
        for (name, m) in [("ball", &ball), ("moved", &moved), ("rod", &rod), ("block", &block)] {
            eprintln!("{name}: {} triangles", m.triangles.len());
        }
        assert_eq!(ball.triangles.len(), 131_072);
        Ok(Loads { ball: converted(&ball)?, moved: converted(&moved)?, rod: converted(&rod)?, block: converted(&block)? })
    }
    fn pair(&self, name: &str) -> (&Part, &Part) {
        if name == "ball" { (&self.ball, &self.moved) } else { (&self.rod, &self.block) }
    }
}

fn median(mut x: Vec<f64>) -> (f64, f64) {
    x.sort_by(f64::total_cmp);
    (x[x.len() / 2], 100.0 * (x[x.len() - 1] - x[0]) / x[x.len() / 2])
}

/// The seconds `f` takes, nine runs, their median in ms and their spread in per cent.
fn timed<T>(f: impl Fn() -> Result<T>) -> Result<(f64, f64)> {
    // As many to a run as take 30 ms, dropping what each gives left out of the time.
    let start = Instant::now();
    drop(f()?);
    let once = start.elapsed().as_secs_f64();
    let n = (0.03 / once).clamp(1.0, 1000.0).ceil() as u32;
    let mut all = Vec::new();
    for _ in 0..9 {
        let mut sum = 0.0;
        for _ in 0..n {
            let start = Instant::now();
            let out = f()?;
            sum += start.elapsed().as_secs_f64() * 1e3;
            drop(out);
        }
        all.push(sum / f64::from(n));
    }
    Ok(median(all))
}

fn time() -> Result {
    let l = Loads::new()?;
    println!("load\toperation\tmethod\tsdf_ms\tsdf_spread_pct\tset_ms\tset_spread_pct\tset_over_sdf\tof_it_check_ms\tcrossings\tleaves\tsearches");
    let line = |load: &str, op: &str, how: &str, sdf: (f64, f64), f: &dyn Fn() -> Result<Hermite>| -> Result {
        ops::SEARCHES.store(0, Ordering::Relaxed);
        let set = f()?;
        let n = ops::SEARCHES.load(Ordering::Relaxed);
        assert!(!set.crossings().is_empty());
        let x = timed(f)?;
        // What `Hermite::new` takes of it, the parts copied beforehand outside the time.
        let t = set.topology();
        let mut check = Vec::new();
        for _ in 0..9 {
            let parts = (t.clone(), set.signs().clone(), set.crossings().clone(), set.group_names().to_vec());
            let start = Instant::now();
            let made = Hermite::new(parts.0, parts.1, parts.2, parts.3)?;
            check.push(start.elapsed().as_secs_f64() * 1e3);
            drop(made);
        }
        let check = median(check).0;
        println!(
            "{load}\t{op}\t{how}\t{:.2}\t{:.0}\t{:.2}\t{:.0}\t{:.2}\t{check:.2}\t{}\t{}\t{n}",
            sdf.0, sdf.1, x.0, x.1, x.0 / sdf.0, set.crossings().len(), t.leaf_count()
        );
        Ok(())
    };
    for load in ["ball", "rod"] {
        let (a, b) = l.pair(load);
        let (ma, mb) = (a.surface()?, b.surface()?);
        let made = timed(|| a.surface())?;
        println!("{load}\tsurface to search\t-\t{:.2}\t{:.0}", made.0, made.1);
        for (name, op) in [("union", Op::Union), ("difference", Op::Difference)] {
            for (kind, how) in [("hard", Join::Hard), ("round 2", Join::Round(2.0))] {
                let sdf = timed(|| boolean(op, how, &a.sdf, &b.sdf))?;
                let out = boolean(op, how, &a.sdf, &b.sdf)?;
                let t = out.grid().topology();
                let what = format!("{name} {kind}");
                if how == Join::Hard {
                    line(load, &what, "combined", sdf, &|| combined(t, op, how, (&a.set, &b.set), None))?;
                } else {
                    let near = Some((&ma, &mb, &a.sdf, &b.sdf, &out));
                    line(load, &what, "blended", sdf, &|| combined(t, op, how, (&a.set, &b.set), near))?;
                }
                line(load, &what, "values", sdf, &|| from_values(&out))?;
            }
        }
        for r in [4.0, -4.0] {
            let run = || Ok(off::offset(a.sdf.clone(), Some(&a.set), r, &off::Options::new())?);
            let (sdf, out) = (timed(run)?, run()?);
            for (name, how) in [("rebuilt", How::Rebuilt), ("sided", How::Sided), ("newton", How::Newton)] {
                line(load, &format!("offset {r:+}"), name, sdf, &|| ops::offset(&out, &a.sdf, &a.set, &ma, r, how))?;
            }
        }
        let run = || Ok(off::shell(a.sdf.clone(), Some(&a.set), 4.0, &off::Options::new())?);
        let (sdf, out) = (timed(run)?, run()?);
        for (name, keep) in [("kept", true), ("distance", false)] {
            line(load, "shell 4", name, sdf, &|| ops::shell(&out, &a.set, &ma, 4.0, keep))?;
        }
    }
    Ok(())
}

/// The system's allocator, counting the bytes held and the most held.
struct Counting;
static HELD: AtomicI64 = AtomicI64::new(0);
static MOST: AtomicI64 = AtomicI64::new(0);
/// Counted in `peak` alone, so that the counts slow no time taken.
static COUNTED: AtomicBool = AtomicBool::new(false);

// SAFETY: every call is the system allocator's own; only counts are kept beside it.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if COUNTED.load(Ordering::Relaxed) {
            let held = HELD.fetch_add(l.size() as i64, Ordering::Relaxed) + l.size() as i64;
            MOST.fetch_max(held, Ordering::Relaxed);
        }
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        if COUNTED.load(Ordering::Relaxed) {
            HELD.fetch_sub(l.size() as i64, Ordering::Relaxed);
        }
        unsafe { System.dealloc(p, l) }
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

/// The most memory an operation on the spheres holds beside its operands, alone and with its
/// set made after it, the surface searched made once for both.
fn peak() -> Result {
    COUNTED.store(true, Ordering::Relaxed);
    let l = Loads::new()?;
    let (a, b) = l.pair("ball");
    println!("operation\tsdf_peak_MiB\twith_set_peak_MiB\tsdf_held_MiB\tset_held_MiB");
    let mib = |x: i64| x as f64 / 1_048_576.0;
    let options = off::Options::new();
    type Both<'a> = (&'a str, Box<dyn Fn(bool) -> Result<(Sdf, Option<Hermite>)> + 'a>);
    let runs: Vec<Both> = vec![
        ("union hard", Box::new(|with| {
            let sdf = boolean(Op::Union, Join::Hard, &a.sdf, &b.sdf)?;
            let set = with.then(|| combined(sdf.grid().topology(), Op::Union, Join::Hard, (&a.set, &b.set), None));
            let set = set.transpose()?;
            Ok((sdf, set))
        })),
        ("offset +4", Box::new(|with| {
            let near = a.surface()?;
            let sdf = off::offset_from(a.sdf.clone(), near.search(), 4.0, &options)?;
            let set = with.then(|| ops::offset(&sdf, &a.sdf, &a.set, &near, 4.0, How::Newton)).transpose()?;
            Ok((sdf, set))
        })),
        ("shell 4", Box::new(|with| {
            let near = a.surface()?;
            let sdf = off::shell_from(a.sdf.clone(), near.search(), 4.0, &options)?;
            let set = with.then(|| ops::shell(&sdf, &a.set, &near, 4.0, true)).transpose()?;
            Ok((sdf, set))
        })),
    ];
    for (name, run) in runs {
        let mut most = [0; 2];
        let mut held = [0; 2];
        for with in [false, true] {
            let before = HELD.load(Ordering::Relaxed);
            MOST.store(before, Ordering::Relaxed);
            let out = run(with)?;
            most[usize::from(with)] = MOST.load(Ordering::Relaxed) - before;
            held[usize::from(with)] = HELD.load(Ordering::Relaxed) - before;
            drop(out);
        }
        println!("{name}\t{:.1}\t{:.1}\t{:.1}\t{:.1}", mib(most[0]), mib(most[1]), mib(held[0]), mib(held[1] - held[0]));
    }
    Ok(())
}

/// `pentola::offset::opening` itself, by small radii, of a box, against the closed form, and
/// the same opening with the middle surface's set found by `How::Newton`: how far the
/// values within a voxel of the surface lie off.
fn small() -> Result {
    println!("pose\tradius\topening_off_max\topening_off_mean\tnets_off_max\tnewton_off_max\tnewton_off_mean");
    for (pose, turn) in [("axis", [0.0; 3]), ("turned", [20.0, 30.0, 40.0])] {
        let (half, c) = ([12.0, 10.0, 8.0], [0.31, 0.17, 0.43]);
        let a = Part::new(cuboid(half, c, turn))?;
        for r in [0.05, 0.1, 0.15, 0.2, 0.25, 0.3, 0.4, 0.5, 0.75, 1.0, 2.0] {
            let solid = Solid::Grown(Box::new(cuboid(half.map(|x| x - r), c, turn)), r);
            let o = off::Options::new();
            let off_by = |s: &Sdf| -> Result<(f64, f64)> {
                let (t, mut most, mut sum, mut n) = (s.grid().topology(), 0.0_f64, 0.0, 0.0);
                for leaf in t.leaf_numbers() {
                    for v in t.leaf_voxels(leaf)? {
                        let d = solid.at(v.map(|x| f64::from(x) + 0.5)).d;
                        if d.abs() < 1.0 {
                            let e = (f64::from(s.grid().value_at(v)?) - d).abs();
                            most = most.max(e);
                            sum += e;
                            n += 1.0;
                        }
                    }
                }
                Ok((most, sum / n))
            };
            let (x, xm) = off_by(&off::opening(a.sdf.clone(), Some(&a.set), r, &o)?)?;
            let (y, _) = off_by(&off::opening(a.sdf.clone(), None, r, &o)?)?;
            let once = grown(&a, -r, How::Newton)?;
            let (z, zm) = off_by(&off::offset(once.sdf, Some(&once.set), r, &o)?)?;
            println!("{pose}\t{r}\t{x:.4}\t{xm:.5}\t{y:.4}\t{z:.4}\t{zm:.5}");
        }
    }
    Ok(())
}

fn main() -> Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["cases"] => cases(),
        ["random", n] => random(n.parse()?),
        ["robust"] => robust(),
        ["small"] => small(),
        ["time"] => time(),
        ["peak"] => peak(),
        _ => Err("a mode: cases, random N, robust, small, time or peak".into()),
    }
}
