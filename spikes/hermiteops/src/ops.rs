//! The ways weighed of making an operation's Hermite data, each on the result's topology.
//! Lengths are in voxels: every lattice here is the world's, h = 1.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use brodo::field::{Field, uniform};
use brodo::grid::Grid;
use brodo::hermite::{Crossing, Crossings, Hermite};
use brodo::meta::GridMeta;
use brodo::parallel::par_update;
use brodo::topology::{LeafNumber, Location, Topology};
use brodo::tree::{Axis, Coord};
use colino::mesh::Mesh;
use pentola::contour::{Options, dual_contour_with};
use pentola::nearest::Nearest;
use pentola::sdf::Sdf;
use rayon::prelude::*;

use crate::Result;
use crate::shapes::{Hit, Join, Op, Solid, V, add, dot, join, unit};

/// A defect put in on purpose (`DEFECT`), to see the measures notice it.
pub fn defect(name: &str) -> bool {
    static D: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    D.get_or_init(|| std::env::var("DEFECT").unwrap_or_default()) == name
}

/// Searches for a nearest point made while finding crossings.
pub static SEARCHES: AtomicU64 = AtomicU64::new(0);

/// One operand's signs and crossings over a leaf-sized region.
enum Part<'a> {
    Leaf(LeafNumber, &'a [u8; 512]),
    All(u8),
}

fn part<'a>(set: &'a Hermite, o: Coord) -> Part<'a> {
    match set.topology().locate(o) {
        Location::Leaf(n) => Part::Leaf(n, set.signs().leaf(set.topology(), n).expect("a leaf")),
        Location::Tile(..) => Part::All(1),
        Location::Background => Part::All(0),
    }
}

impl Part<'_> {
    fn sign(&self, i: usize) -> bool {
        match self {
            Part::Leaf(_, s) => s[i] == 1,
            Part::All(x) => *x == 1,
        }
    }
    fn crossing(&self, set: &Hermite, axis: Axis, i: usize) -> Option<Crossing> {
        match self {
            Part::Leaf(n, _) => set.crossings().get(*n, axis, i),
            Part::All(_) => None,
        }
    }
}

/// A set on `t`: `sign` gives a leaf's points' signs, and `crossing` an edge's crossing from
/// its leaf's state, place, lower point, axis and whether the lower end is inside.
fn set<S>(
    t: &Topology,
    names: Vec<String>,
    state: impl Fn(Coord) -> S + Sync,
    sign: impl Fn(&S, usize, Coord) -> bool + Sync,
    crossing: impl Fn(&S, usize, Coord, usize, bool) -> (f64, V, u32) + Sync,
) -> Result<Hermite> {
    let mut signs = Field::new(t, 0_u8);
    par_update(t, &mut signs, |n, out| {
        let s = state(t.leaf_origin(n).expect("a leaf"));
        for (i, (v, x)) in t.leaf_voxels(n).expect("a leaf").zip(out.iter_mut()).enumerate() {
            *x = u8::from(sign(&s, i, v));
        }
        Ok::<(), brodo::error::FieldError>(())
    })?;
    for n in t.tile_numbers() {
        signs.set_tile(t, n, 1)?;
    }
    let numbers: Vec<LeafNumber> = t.leaf_numbers().collect();
    let leaves: Vec<[Vec<(usize, Crossing)>; 3]> = numbers
        .par_iter()
        .map(|&n| {
            let s = state(t.leaf_origin(n).expect("a leaf"));
            let own = signs.leaf(t, n).expect("a leaf");
            let mut out: [Vec<_>; 3] = Default::default();
            for (axis, list) in out.iter_mut().enumerate() {
                let step = [1, 8, 64][axis];
                for (i, v) in t.leaf_voxels(n).expect("a leaf").enumerate() {
                    let far = if v[axis] & 7 != 7 {
                        own[i + step]
                    } else {
                        let mut w = v;
                        w[axis] += 1;
                        signs.value_at(t, w).expect("a value")
                    };
                    let inside = own[i] == 1;
                    if (far == 1) == inside {
                        continue;
                    }
                    let (f, n, g) = crossing(&s, i, v, axis, inside);
                    let mut n = unit(n);
                    if dot(n, n) == 0.0 {
                        n[axis] = 1.0;
                    }
                    let inward = (inside && n[axis] < 0.0) || (!inside && n[axis] > 0.0);
                    // Left as it is with the defect in, which this would hide.
                    if inward && !defect("normal") {
                        n = n.map(|x| -x);
                    }
                    list.push((i, Crossing::new(f as f32, n.map(|x| x as f32), g)));
                }
            }
            out
        })
        .collect();
    let mut b = Crossings::builder(t);
    for (n, [x, y, z]) in numbers.iter().zip(&leaves) {
        b.leaf(*n, [x, y, z])?;
    }
    Ok(Hermite::new(t.clone(), signs, b.build()?, names)?)
}

fn corner(v: Coord) -> V {
    v.map(f64::from)
}
fn along(v: Coord, axis: usize, f: f64) -> V {
    let mut p = corner(v);
    p[axis] += f;
    p
}

/// The reference: Hermite data of `solid` made from its closed form.
pub fn direct(t: &Topology, solid: &Solid) -> Result<Hermite> {
    let names = solid.names();
    set(t, names, |_| (), |(), _, v| solid.at(corner(v)).d <= 0.0, |(), _, v, axis, inside| {
        let (mut lo, mut hi) = if inside { (0.0, 1.0) } else { (1.0, 0.0) };
        for _ in 0..60 {
            let m = 0.5 * (lo + hi);
            if solid.at(along(v, axis, m)).d <= 0.0 { lo = m } else { hi = m }
        }
        // The face the edge leaves through: just inside the crossing.
        let h = solid.at(along(v, axis, lo));
        (lo, h.n, h.g)
    })
}

/// Hermite data from the result's values alone: signs from the mean of the eight around a
/// point, crossings and normals from the values interpolated.
pub fn from_values(sdf: &Sdf) -> Result<Hermite> {
    let g = sdf.grid();
    let phi = |p: V| -> f64 {
        let q = p.map(|x| x - 0.5);
        let o = q.map(f64::floor);
        let mut sum = 0.0;
        for k in 0..8 {
            let mut w = 1.0;
            let mut v = [0; 3];
            for a in 0..3 {
                let up = k >> a & 1;
                let f = q[a] - o[a];
                w *= if up == 1 { f } else { 1.0 - f };
                v[a] = o[a] as i32 + up;
            }
            if w > 0.0 {
                sum += w * f64::from(g.value_at(v).expect("a value"));
            }
        }
        sum
    };
    set(g.topology(), Vec::new(), |_| (), |(), _, v| phi(corner(v)) < 0.0, |(), _, v, axis, inside| {
        let (mut lo, mut hi) = if inside { (0.0, 1.0) } else { (1.0, 0.0) };
        for _ in 0..24 {
            let m = 0.5 * (lo + hi);
            if phi(along(v, axis, m)) < 0.0 { lo = m } else { hi = m }
        }
        let p = along(v, axis, lo);
        let n = [0, 1, 2].map(|k| {
            let mut e = [0.0; 3];
            e[k] = 0.5;
            phi(add(p, e, 1.0)) - phi(add(p, e, -1.0))
        });
        (lo, n, 0)
    })
}

/// A set's surface, searched, with its triangles' normals and groups.
pub struct Surface {
    near: Nearest,
    normals: Vec<V>,
    groups: Vec<u32>,
}

pub fn contoured(set: &Hermite, meta: &GridMeta) -> Result<Mesh> {
    Ok(dual_contour_with(set, meta, &Options::new().with_repair(false))?)
}

impl Surface {
    pub fn new(set: &Hermite, meta: &GridMeta) -> Result<Surface> {
        let m = contoured(set, meta)?;
        let normals = m
            .triangles
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| m.vertices[i as usize]);
                let (u, v) = (add(b, a, -1.0), add(c, a, -1.0));
                unit([u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]])
            })
            .collect();
        let groups = (0..m.triangles.len()).map(|t| m.group(t)).collect();
        Ok(Surface { near: Nearest::new(&m)?, normals, groups })
    }

    pub fn search(&self) -> &Nearest {
        &self.near
    }

    /// The value at `p`, on the side `inside` says, as far as can be past `most`.
    fn hit(&self, p: V, inside: bool, most: f64) -> Hit {
        SEARCHES.fetch_add(1, Ordering::Relaxed);
        let s = if inside { -1.0 } else { 1.0 };
        let Some(f) = self.near.within(p, most) else {
            return Hit { d: s * 1e9, n: [0.0; 3], g: 0, tie: false };
        };
        let i = f.triangle as usize;
        let n = if f.distance > 1e-6 {
            add(p, f.point, -1.0).map(|x| s * x / f.distance)
        } else {
            self.normals[i]
        };
        Hit { d: s * f.distance, n, g: self.groups[i], tie: false }
    }
}

/// Whether the point at `f` of an edge is inside an operand: by its crossing there, or its
/// lower end's sign.
fn side(lower: bool, c: Option<Crossing>, f: f64) -> bool {
    match c {
        Some(c) => (f <= f64::from(c.fraction)) == lower,
        None => lower,
    }
}

/// A Boolean's set from its operands' crossings. A blend's crossings near the join are
/// found from the distance to the operands' meshes, given with the operands' SDFs and the
/// result's.
pub fn combined(
    t: &Topology,
    op: Op,
    how: Join,
    (a, b): (&Hermite, &Hermite),
    meshes: Option<(&Surface, &Surface, &Sdf, &Sdf, &Sdf)>,
) -> Result<Hermite> {
    let named = |s: &Hermite| -> Vec<String> {
        if s.group_names().is_empty() { vec![String::new()] } else { s.group_names().to_vec() }
    };
    let mut names = named(a);
    // A name both hold is one group, group 0, the nameless one, among them.
    let ids: Vec<u32> = named(b)
        .into_iter()
        .map(|name| match names.iter().position(|n| *n == name) {
            Some(i) => i as u32,
            None => {
                names.push(name);
                names.len() as u32 - 1
            }
        })
        .collect();
    let hard = |x: bool, y: bool| match op {
        Op::Union => x || y,
        Op::Difference => x && !y,
        Op::Intersection => x && y,
    };
    let reach = how.reach();
    // Whether the join may give the values on the edges from voxel `v`'s corner: all of them
    // lie within √3/2 of its centre, over which a distance changes by no more.
    let blends = |v: Coord| -> bool {
        let Some((_, _, sa, sb, _)) = meshes else { return false };
        let at = |s: &Sdf| f64::from(s.grid().value_at(v).expect("a value"));
        let (x, y) = (at(sa), at(sb));
        let (x, y) = match op {
            Op::Union => (x, y),
            Op::Difference => (-x, y),
            Op::Intersection => (-x, -y),
        };
        x.max(y) < reach + 0.87
    };
    let most = reach + 1.0;
    let blend = |p: V, x: bool, y: bool| {
        let (ma, mb, ..) = meshes.expect("meshes");
        let hb = mb.hit(p, y, most);
        join(op, how, ma.hit(p, x, most), Hit { g: ids[hb.g as usize], ..hb }, 0)
    };
    let pick = |pa: &Part, pb: &Part, i: usize, axis: usize, inside: bool| {
        let ax = Axis::ALL[axis];
        let (sa, sb) = (pa.sign(i), pb.sign(i));
        let mut out: Option<(f64, V, u32)> = None;
        for (which, c, lower) in [(0, pa.crossing(a, ax, i), sa), (1, pb.crossing(b, ax, i), sb)] {
            let Some(c) = c else { continue };
            let turned = which == 1 && op == Op::Difference;
            if (lower != turned) != inside {
                continue;
            }
            let f = f64::from(c.fraction);
            let mut n = c.normal.map(f64::from);
            if turned && !defect("normal") {
                n = n.map(|x| -x);
            }
            let g = if defect("group") { 0 } else { if which == 1 { ids[c.group as usize] } else { c.group } };
            // Out of the inside end, the union ends at the farther crossing, the others at
            // the nearer.
            let gone = |f: f64| if inside { f } else { 1.0 - f };
            let farther = (op == Op::Union) != defect("pick");
            let better = out.is_none_or(|(o, ..)| {
                if farther { gone(f) > gone(o) } else { gone(f) < gone(o) }
            });
            if better {
                out = Some((f, n, g));
            }
        }
        out
    };
    set(
        t,
        names,
        |o| (part(a, o), part(b, o)),
        |(pa, pb), i, v| {
            let (x, y) = (pa.sign(i), pb.sign(i));
            let Some((.., out)) = meshes.filter(|_| blends(v)) else { return hard(x, y) };
            // A blend's gradient is at most √2 long, two unit ones' mean by squares.
            let d = f64::from(out.grid().value_at(v).expect("a value"));
            if d.abs() > 1.23 { d < 0.0 } else { blend(corner(v), x, y).0.d <= 0.0 }
        },
        |(pa, pb), i, v, axis, inside| {
            let own = pick(pa, pb, i, axis, inside);
            if let Some(own) = own.filter(|_| !blends(v)) {
                return own;
            }
            let ax = Axis::ALL[axis];
            let (ca, cb) = (pa.crossing(a, ax, i), pb.crossing(b, ax, i));
            let at = |f: f64| {
                blend(along(v, axis, f), side(pa.sign(i), ca, f), side(pb.sign(i), cb, f))
            };
            let (f, (h, blended)) = root(inside, axis, 0.0, at, |x| x.0);
            match own {
                Some(own) if !blended => own,
                _ => (f, h.n, h.g),
            }
        },
    )
}

/// Where `at`'s value crosses zero on an edge, by Newton's method within the bracket and
/// halving where it leaves it, and what it gives there. The inside end's value is at most
/// zero; `start` moves the first guess.
fn root<T>(inside: bool, axis: usize, start: f64, at: impl Fn(f64) -> T, hit: impl Fn(&T) -> Hit) -> (f64, T) {
    let (mut lo, mut hi) = if inside { (0.0, 1.0) } else { (1.0, 0.0) };
    let mut f: f64 = 0.5 + start;
    let mut x = at(f);
    for step in 0..30 {
        let h = hit(&x);
        if h.d <= 0.0 { lo = f } else { hi = f }
        if h.d.abs() < 1e-8 || f64::abs(hi - lo) < 1e-8 {
            break;
        }
        let next = f - h.d / h.n[axis];
        let within = next > f64::min(lo, hi) && next < f64::max(lo, hi);
        // Every third step halves, so that a kink cannot hold it.
        f = if within && step % 3 != 2 { next } else { 0.5 * (lo + hi) };
        x = at(f);
    }
    (f, x)
}

/// How an offset's set is found: as pentola's `rebuilt` finds an opening's middle surface,
/// or by what is weighed against it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum How {
    /// Every point searched, its side the mean of the eight values around it, each crossing
    /// halved 24 times, no group.
    Rebuilt,
    /// The same, with the operand's set giving the side, and the nearest triangle the group.
    Sided,
    /// `Sided`, with only the points searched that the result's value leaves in doubt, and
    /// crossings found by Newton's method.
    Newton,
}

/// The set of `operand` offset by `r`, on the topology of `result`, the offset's SDF.
pub fn offset(result: &Sdf, operand: &Sdf, own: &Hermite, near: &Surface, r: f64, how: How) -> Result<Hermite> {
    let t = result.grid().topology();
    let names = if how == How::Rebuilt { Vec::new() } else { own.group_names().to_vec() };
    let around = |v: Coord| -> bool {
        let mut s: Vec<f64> = (0..8)
            .map(|k| {
                let w = [0, 1, 2].map(|a| v[a] - i32::from(k >> a & 1 == 0));
                f64::from(operand.grid().value_at(w).expect("a value"))
            })
            .collect();
        s.sort_by(f64::total_cmp);
        s.iter().sum::<f64>() < 0.0
    };
    let most = r.abs() + 1.8;
    let grown = |h: Hit| Hit { d: h.d - r, ..h };
    set(
        t,
        names,
        |o| part(own, o),
        |p, i, v| {
            if how == How::Newton {
                // A distance changes by no more than the way moved, √3/2 to the centre.
                let x = f64::from(result.grid().value_at(v).expect("a value"));
                if x.abs() > 0.87 {
                    return x < 0.0;
                }
            }
            let s = if how == How::Rebuilt { around(v) } else { p.sign(i) };
            grown(near.hit(corner(v), s, r.abs())).d <= 0.0
        },
        |p, i, v, axis, inside| {
            let c = p.crossing(own, Axis::ALL[axis], i);
            let lower = p.sign(i);
            if how == How::Newton {
                let at = |f| grown(near.hit(along(v, axis, f), side(lower, c, f), most));
                let (f, h) = root(inside, axis, 0.0, at, |h| *h);
                return (f, h.n, if defect("group") { 0 } else { h.g });
            }
            // As `rebuilt` has it, the side is the offset's own; `Sided` takes the set's.
            let s = |f: f64| if how == How::Rebuilt { r < 0.0 } else { side(lower, c, f) };
            let (mut lo, mut hi) = if inside { (0.0, 1.0) } else { (1.0, 0.0) };
            for _ in 0..24 {
                let m = 0.5 * (lo + hi);
                if grown(near.hit(along(v, axis, m), s(m), r.abs())).d <= 0.0 { lo = m } else { hi = m }
            }
            let f = 0.5 * (lo + hi);
            let h = near.hit(along(v, axis, f), s(f), f64::INFINITY);
            (f, h.n, if how == How::Rebuilt { 0 } else { h.g })
        },
    )
}

/// The set of a shell `thick` thick on the topology of `result`: the operand's own crossings
/// outside when `keep`, all from distance otherwise, the inner wall from distance.
pub fn shell(result: &Sdf, own: &Hermite, near: &Surface, thick: f64, keep: bool) -> Result<Hermite> {
    let t = result.grid().topology();
    let wall = |h: Hit| if h.d >= -h.d - thick { h } else { Hit { d: -h.d - thick, ..h.neg() } };
    set(
        t,
        own.group_names().to_vec(),
        |o| part(own, o),
        |p, i, v| {
            let x = f64::from(result.grid().value_at(v).expect("a value"));
            if !p.sign(i) || x.abs() > 0.87 {
                return p.sign(i) && x < 0.0;
            }
            near.hit(corner(v), true, thick).d >= -thick
        },
        |p, i, v, axis, inside| {
            let c = p.crossing(own, Axis::ALL[axis], i);
            if let (true, Some(c)) = (keep, c) {
                // The end outside the wall is outside the operand where the operand crosses.
                if p.sign(i) == inside {
                    let n = c.normal.map(f64::from);
                    return (f64::from(c.fraction), n, if defect("group") { 0 } else { c.group });
                }
            }
            let at = |f| wall(near.hit(along(v, axis, f), side(p.sign(i), c, f), thick + 1.8));
            let (f, h) = root(inside, axis, 0.0, at, |h| *h);
            let n = if defect("normal") { h.n.map(f64::abs) } else { h.n };
            (f, n, if defect("group") { 0 } else { h.g })
        },
    )
}

/// `field` given the closed form's values, clamped to the band: an SDF exact to `f32`.
pub fn exact_sdf(t: Topology, mut field: Field<f32>, meta: GridMeta, solid: &Solid) -> Result<Sdf> {
    let band = f64::from(field.background());
    par_update(&t, &mut field, |n, out| {
        for (v, x) in t.leaf_voxels(n).expect("a leaf").zip(out.iter_mut()) {
            *x = solid.at(v.map(|x| f64::from(x) + 0.5)).d.clamp(-band, band) as f32;
        }
        Ok::<(), brodo::error::FieldError>(())
    })?;
    Ok(Sdf::from_parts(Grid::from_parts(t, field, Arc::new(uniform))?, meta)?)
}
