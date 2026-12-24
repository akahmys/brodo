//! Solids known in closed form: a value whose zero set is the surface, its gradient and the
//! face it comes from, so that Hermite data of a result can be made directly.

use colino::mesh::Mesh;

pub type V = [f64; 3];

pub fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn add(a: V, b: V, s: f64) -> V {
    [0, 1, 2].map(|k| a[k] + s * b[k])
}
pub fn unit(a: V) -> V {
    let l = dot(a, a).sqrt();
    if l > 0.0 { a.map(|x| x / l) } else { a }
}

/// A value, negative inside, its gradient, its face, and whether another face is as near.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub d: f64,
    pub n: V,
    pub g: u32,
    pub tie: bool,
}

impl Hit {
    pub fn neg(self) -> Hit {
        Hit { d: -self.d, n: self.n.map(|x| -x), ..self }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Union,
    Difference,
    Intersection,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Join {
    Hard,
    Round(f64),
    Bevel(f64, f64),
}

impl Join {
    /// How far an operand's value matters, as pentola's `Join::reach`.
    pub fn reach(self) -> f64 {
        match self {
            Join::Hard => 0.0,
            Join::Round(r) => r,
            Join::Bevel(a, b) => (a + b + a.hypot(b)) / 2.0,
        }
    }
}

/// `a` and `b` joined as pentola's Booleans join values, `b`'s faces numbered from `from`;
/// also whether the blend's own term gave the value.
pub fn join(op: Op, how: Join, a: Hit, b: Hit, from: u32) -> (Hit, bool) {
    let b = Hit { g: if b.g == 0 { 0 } else { b.g + from }, ..b };
    let (x, y) = match op {
        Op::Union => (a, b),
        Op::Difference => (a.neg(), b),
        Op::Intersection => (a.neg(), b.neg()),
    };
    let tie = (x.d - y.d).abs() < 1e-6;
    let hard = if y.d < x.d { y } else { x };
    let hard = Hit { tie: hard.tie || tie, ..hard };
    let (m, blended) = match how {
        Join::Round(r) if x.d < r && y.d < r => {
            let (u, v) = (r - x.d, r - y.d);
            let l = u.hypot(v);
            let n = [0, 1, 2].map(|k| (u * x.n[k] + v * y.n[k]) / l);
            (Hit { d: r - l, n, ..hard }, true)
        }
        Join::Bevel(p, q) => {
            let s = 1.0 / p.hypot(q);
            let d = p * s * x.d + q * s * y.d - p * q * s;
            let n = [0, 1, 2].map(|k| s * (p * x.n[k] + q * y.n[k]));
            if d < hard.d { (Hit { d, n, ..hard }, true) } else { (hard, false) }
        }
        _ => (hard, false),
    };
    (if op == Op::Union { m } else { m.neg() }, blended)
}

/// A rotation's columns, the local axes, and a centre.
#[derive(Clone, Debug)]
pub struct Frame {
    pub axes: [V; 3],
    pub c: V,
}

impl Frame {
    /// Turned about z, then y, then x, by degrees.
    pub fn new(c: V, turn: V) -> Frame {
        let [(sx, cx), (sy, cy), (sz, cz)] = turn.map(|a| a.to_radians().sin_cos());
        let turned = |[x, y, z]: V| {
            let (x, y) = (cz * x - sz * y, sz * x + cz * y);
            let (x, z) = (cy * x + sy * z, -sy * x + cy * z);
            [x, cx * y - sx * z, sx * y + cx * z]
        };
        Frame { axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(turned), c }
    }
    fn local(&self, p: V) -> V {
        self.axes.map(|a| dot(a, add(p, self.c, -1.0)))
    }
    fn turn(&self, q: V) -> V {
        [0, 1, 2].map(|k| q[0] * self.axes[0][k] + q[1] * self.axes[1][k] + q[2] * self.axes[2][k])
    }
    fn world(&self, q: V) -> V {
        add(self.turn(q), self.c, 1.0)
    }
}

#[derive(Clone, Debug)]
pub enum Solid {
    /// A counter-clockwise polygon, star-shaped from its first corner, from −half to half.
    Prism(Vec<[f64; 2]>, f64, Frame),
    Cylinder(f64, f64, Frame),
    Sphere(f64, V),
    Grown(Box<Solid>, f64),
    Shell(Box<Solid>, f64),
    Joined(Op, Join, Box<Solid>, Box<Solid>),
    /// The first's shape, its faces named as the second's.
    Named(Box<Solid>, Box<Solid>),
}

pub fn cuboid(half: V, c: V, turn: V) -> Solid {
    let [x, y, z] = half;
    Solid::Prism(vec![[-x, -y], [x, -y], [x, y], [-x, y]], z, Frame::new(c, turn))
}

/// An L of arms `long` and width `wide`, its inner corner first.
pub fn ell(long: f64, wide: f64, half: f64, c: V, turn: V) -> Solid {
    let (l, w, m) = (long, wide, long / 2.0);
    let p = [[w, w], [0.0, l], [0.0, 0.0], [l, 0.0], [l, w]];
    // Corners in order: (w,w), (w,l), (0,l), (0,0), (l,0), (l,w).
    let p = [p[0], [w, l], p[1], p[2], p[3], p[4]];
    Solid::Prism(p.iter().map(|q| [q[0] - m, q[1] - m]).collect(), half, Frame::new(c, turn))
}

/// The extrusion of a signed plane distance `d` with normal `n` and face `g`: exact.
fn extruded(d: f64, n: [f64; 2], g: u32, tie: bool, z: f64, half: f64, caps: u32) -> Hit {
    let w = z.abs() - half;
    let nz = if z < 0.0 { -1.0 } else { 1.0 };
    let cap = if z < 0.0 { caps } else { caps + 1 };
    if d > 0.0 && w > 0.0 {
        let l = d.hypot(w);
        let g = if d >= w { g } else { cap };
        return Hit { d: l, n: [n[0] * d / l, n[1] * d / l, nz * w / l], g, tie: true };
    }
    // Level with an edge outside, both its faces are as near.
    let near = (d - w).abs() < 1e-6 || d.max(w) > 0.0 && d.min(w) > -1e-6;
    if d >= w {
        Hit { d, n: [n[0], n[1], 0.0], g, tie: tie || near }
    } else {
        Hit { d: w, n: [0.0, 0.0, nz], g: cap, tie: near }
    }
}

impl Solid {
    pub fn faces(&self) -> u32 {
        match self {
            Solid::Prism(p, ..) => p.len() as u32 + 2,
            Solid::Cylinder(..) => 3,
            Solid::Sphere(..) => 1,
            Solid::Grown(s, _) | Solid::Shell(s, _) => s.faces(),
            Solid::Joined(_, _, a, b) => a.faces() + b.faces(),
            Solid::Named(a, _) => a.faces(),
        }
    }

    /// The faces' group table, a joined solid's second operand's after its first's.
    pub fn names(&self) -> Vec<String> {
        match self {
            Solid::Grown(s, _) | Solid::Shell(s, _) => s.names(),
            Solid::Joined(_, _, a, b) => a.names().into_iter().chain(b.names().into_iter().skip(1)).collect(),
            Solid::Named(_, b) => b.names(),
            _ => names(self.faces(), &format!("{self:?}")),
        }
    }

    pub fn at(&self, p: V) -> Hit {
        match self {
            // Faces are numbered from 1, group 0 being the nameless one.
            Solid::Prism(poly, half, f) => {
                let [x, y, z] = f.local(p);
                let (mut best, mut n, mut g, mut tie, mut inside) = (f64::MAX, [0.0; 2], 0, false, false);
                for (i, a) in poly.iter().enumerate() {
                    let b = poly[(i + 1) % poly.len()];
                    let (ex, ey) = (b[0] - a[0], b[1] - a[1]);
                    let ll = ex * ex + ey * ey;
                    let t = (((x - a[0]) * ex + (y - a[1]) * ey) / ll).clamp(0.0, 1.0);
                    let (dx, dy) = (x - a[0] - t * ex, y - a[1] - t * ey);
                    let d = dx.hypot(dy);
                    if (d - best).abs() < 1e-6 {
                        tie = true;
                    } else if d < best {
                        tie = false;
                    }
                    if d < best {
                        best = d;
                        g = i as u32;
                        n = if d > 1e-7 { [dx / d, dy / d] } else { [ey / ll.sqrt(), -ex / ll.sqrt()] };
                    }
                    if (a[1] > y) != (b[1] > y) && x < (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0] {
                        inside = !inside;
                    }
                }
                let (d, n) = match inside {
                    true if best > 1e-7 => (-best, n.map(|x| -x)),
                    true => (-best, n),
                    false => (best, n),
                };
                let h = extruded(d, n, g, tie, z, *half, poly.len() as u32);
                Hit { n: f.turn(h.n), g: h.g + 1, ..h }
            }
            Solid::Cylinder(r, half, f) => {
                let [x, y, z] = f.local(p);
                let l = x.hypot(y);
                let n = if l > 0.0 { [x / l, y / l] } else { [1.0, 0.0] };
                let h = extruded(l - r, n, 0, false, z, *half, 1);
                Hit { n: f.turn(h.n), g: h.g + 1, ..h }
            }
            Solid::Sphere(r, c) => {
                let q = add(p, *c, -1.0);
                Hit { d: dot(q, q).sqrt() - r, n: unit(q), g: 1, tie: false }
            }
            Solid::Grown(s, r) => {
                let h = s.at(p);
                Hit { d: h.d - r, ..h }
            }
            Solid::Shell(s, t) => {
                let h = s.at(p);
                if h.d >= -h.d - t { h } else { Hit { d: -h.d - t, ..h.neg() } }
            }
            Solid::Named(a, _) => a.at(p),
            Solid::Joined(op, how, a, b) => join(*op, *how, a.at(p), b.at(p), a.faces()).0,
        }
    }

    /// Every face's own surface, unbounded, as a value and gradient at `p`.
    fn surfaces(&self, p: V) -> Vec<(f64, V)> {
        match self {
            Solid::Prism(poly, half, f) => {
                let [x, y, z] = f.local(p);
                let mut out = vec![
                    (z - half, f.turn([0.0, 0.0, 1.0])),
                    (-z - half, f.turn([0.0, 0.0, -1.0])),
                ];
                for (i, a) in poly.iter().enumerate() {
                    let b = poly[(i + 1) % poly.len()];
                    let l = (b[0] - a[0]).hypot(b[1] - a[1]);
                    let n = [(b[1] - a[1]) / l, -(b[0] - a[0]) / l];
                    out.push(((x - a[0]) * n[0] + (y - a[1]) * n[1], f.turn([n[0], n[1], 0.0])));
                }
                out
            }
            Solid::Cylinder(r, half, f) => {
                let [x, y, z] = f.local(p);
                let l = x.hypot(y).max(1e-12);
                vec![
                    (l - r, f.turn([x / l, y / l, 0.0])),
                    (z - half, f.turn([0.0, 0.0, 1.0])),
                    (-z - half, f.turn([0.0, 0.0, -1.0])),
                ]
            }
            Solid::Sphere(..) => {
                let h = self.at(p);
                vec![(h.d, h.n)]
            }
            Solid::Grown(s, r) => s.surfaces(p).into_iter().map(|(d, n)| (d - r, n)).collect(),
            Solid::Shell(s, t) => {
                let own = s.surfaces(p);
                own.iter().copied().chain(own.iter().map(|(d, n)| (d + t, *n))).collect()
            }
            Solid::Named(a, _) => a.surfaces(p),
            Solid::Joined(op, how, a, b) => {
                let mut out = a.surfaces(p);
                out.extend(b.surfaces(p));
                if let Join::Bevel(..) = how {
                    let (h, blended) = join(*op, *how, a.at(p), b.at(p), 0);
                    if blended {
                        out.push((h.d, h.n));
                    }
                }
                out
            }
        }
    }

    /// Whether the surface turns by more than 20° at `p`, which lies on it.
    fn sharp(&self, p: V) -> bool {
        let mut seen: Vec<V> = Vec::new();
        for i in 0..27 {
            let s = [i % 3, i / 3 % 3, i / 9].map(|x| f64::from(x) - 1.0);
            seen.push(self.at(add(p, [s[0] + 0.137, s[1] + 0.211, s[2] - 0.173], 1e-4)).n);
        }
        seen.iter().any(|a| seen.iter().any(|b| dot(*a, *b) < 20.0_f64.to_radians().cos()))
    }

    /// Points of the solid's sharp edges, found from `seeds` near them by Newton's method on
    /// each two faces near a seed that meet at more than 20°.
    pub fn edge_points(&self, seeds: &[V]) -> Vec<V> {
        let mut out = Vec::new();
        for &seed in seeds {
            let near = self.surfaces(seed);
            for i in 0..near.len() {
                for j in 0..i {
                    if near[i].0.abs() > 0.9 || near[j].0.abs() > 0.9 {
                        continue;
                    }
                    let mut p = seed;
                    for _ in 0..20 {
                        let s = self.surfaces(p);
                        let (Some(&(d, n)), Some(&(e, m))) = (s.get(i), s.get(j)) else { break };
                        let c = dot(n, m);
                        if c.abs() > 20.0_f64.to_radians().cos() {
                            break;
                        }
                        let det = 1.0 - c * c;
                        p = add(add(p, n, -(d - c * e) / det), m, -(e - c * d) / det);
                    }
                    let moved = add(p, seed, -1.0);
                    if dot(moved, moved) < 1.0 && self.at(p).d.abs() < 1e-8 && self.sharp(p) {
                        out.push(p);
                    }
                }
            }
        }
        out
    }

    /// A primitive's triangles, one group a face.
    pub fn mesh(&self, fine: u32) -> Mesh {
        let mesh = match self {
            Solid::Prism(poly, half, f) => prism(poly, *half, f, None),
            Solid::Cylinder(r, half, f) => {
                let ring: Vec<_> = (0..fine)
                    .map(|i| {
                        let a = std::f64::consts::TAU * f64::from(i) / f64::from(fine);
                        [r * a.cos(), r * a.sin()]
                    })
                    .collect();
                prism(&ring, *half, f, Some(()))
            }
            Solid::Sphere(r, c) => sphere(fine, *r, *c),
            _ => unreachable!("only a primitive has a mesh"),
        };
        let groups = mesh.groups.clone();
        if groups.is_empty() { mesh } else { mesh.with_groups(groups, self.names()) }
    }
}

/// A prism's triangles, its caps fans from the first corner, or from the middle when `one`,
/// whose sides are then one group.
fn prism(poly: &[[f64; 2]], half: f64, f: &Frame, one: Option<()>) -> Mesh {
    let n = poly.len() as u32;
    let mut vertices = Vec::new();
    for z in [-half, half] {
        vertices.extend(poly.iter().map(|q| f.world([q[0], q[1], z])));
    }
    let (mut triangles, mut groups) = (Vec::new(), Vec::new());
    let caps = if one.is_some() { 1 } else { n };
    for i in 0..n {
        let j = (i + 1) % n;
        triangles.extend([[i, j, n + j], [i, n + j, n + i]]);
        groups.extend([if one.is_some() { 1 } else { i + 1 }; 2]);
    }
    if one.is_some() {
        vertices.push(f.world([0.0, 0.0, -half]));
        vertices.push(f.world([0.0, 0.0, half]));
    }
    for i in 0..n {
        let j = (i + 1) % n;
        let (lo, hi) = if one.is_some() { (2 * n, 2 * n + 1) } else { (0, n) };
        if one.is_none() && (i == 0 || j == 0) {
            continue;
        }
        triangles.extend([[lo, j, i], [hi, n + i, n + j]]);
        groups.extend([caps + 1, caps + 2]);
    }
    Mesh::new(vertices, triangles).with_unit(Some("mm".into())).with_groups(groups, Vec::new())
}

fn sphere(levels: u32, r: f64, c: V) -> Mesh {
    let mut v: Vec<V> = vec![[1., 0., 0.], [-1., 0., 0.], [0., 1., 0.], [0., -1., 0.], [0., 0., 1.], [0., 0., -1.]];
    let mut t: Vec<[u32; 3]> =
        vec![[0, 2, 4], [2, 1, 4], [1, 3, 4], [3, 0, 4], [2, 0, 5], [1, 2, 5], [3, 1, 5], [0, 3, 5]];
    for _ in 0..levels {
        let mut mids = std::collections::BTreeMap::new();
        let mut next = Vec::with_capacity(t.len() * 4);
        for [a, b, d] in t {
            let mut mid = |i: u32, j: u32| {
                *mids.entry((i.min(j), i.max(j))).or_insert_with(|| {
                    v.push(unit(add(v[i as usize], v[j as usize], 1.0)));
                    v.len() as u32 - 1
                })
            };
            let (ab, bd, da) = (mid(a, b), mid(b, d), mid(d, a));
            next.extend([[a, ab, da], [ab, b, bd], [da, bd, d], [ab, bd, da]]);
        }
        t = next;
    }
    Mesh::new(v.into_iter().map(|p| add(c, p, r)).collect(), t).with_unit(Some("mm".into()))
}

/// The group table of a primitive's `n` faces, group 0 nameless, `of` telling it from
/// another's: a set's group names are each given once (docs/formats.md §4.2).
fn names(n: u32, of: &str) -> Vec<String> {
    let tag = of.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    (0..=n).map(|g| if g == 0 { String::new() } else { format!("{tag:x}/{g}") }).collect()
}
