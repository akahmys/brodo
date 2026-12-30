//! Diffusion on levels: textbook material only (AGENTS.md S1). u_t = D ∇²u by finite volumes,
//! an explicit step of one length on every level, the flux through a face between levels that
//! of its four fine faces, each D (u_f − u_c) / (3/2 h_f), taken once from either side.
use crate::levels::*;
use brodo::error::FieldError;
use brodo::field::{Field, LEAF_VOXELS, Value};
use brodo::gather::{GATHER_VOXELS, gather};
use brodo::parallel::{par_reduce, par_update};
use brodo::topology::{LeafNumber, Topology};
use std::ops::{Add, Mul, Sub};

pub trait Real: Value + Copy + Send + Sync + From<f32> + Into<f64> + Add<Output = Self> + Sub<Output = Self> + Mul<Output = Self> + std::iter::Sum {
    fn of(x: f64) -> Self;
}
impl Real for f32 { fn of(x: f64) -> f32 { x as f32 } }
impl Real for f64 { fn of(x: f64) -> f64 { x } }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Defect { None, ThreeOfFour, Coefficient, WrongLayer }
#[derive(Clone, Copy, PartialEq)]
pub enum Pick { All, Plain, Interface }

/// How an interface leaf finds what lies across its faces: from the table, or each time.
pub trait Look: Sync {
    fn sides(&self, lv: &Levels, l: usize, n: usize, o: V) -> [Side; 6];
    fn children(&self, lv: &Levels, l: usize, n: usize) -> [u32; 8];
}
pub struct Table;
pub struct Search;
impl Look for Table {
    fn sides(&self, lv: &Levels, l: usize, n: usize, _: V) -> [Side; 6] { lv.rel[l].sides[lv.rel[l].row[n] as usize] }
    fn children(&self, lv: &Levels, l: usize, n: usize) -> [u32; 8] { lv.rel[l].child[n] }
}
impl Look for Search {
    fn sides(&self, lv: &Levels, l: usize, n: usize, o: V) -> [Side; 6] { std::array::from_fn(|d| find_side(&lv.t, l, n, o, d)) }
    fn children(&self, lv: &Levels, l: usize, n: usize) -> [u32; 8] {
        find_children(&lv.t, l, lv.t[l].leaf_origin(LeafNumber::new(n as u32)).unwrap(), lv.rel[l].refined[n])
    }
}

/// What a face of an uncovered voxel meets.
pub enum Meets {
    /// A voxel of the same level, by its place in the gathered block.
    Same(usize),
    /// Four voxels of a leaf of the next level.
    Fine(u32, [usize; 4]),
    /// A voxel of a leaf of the level above.
    Coarse(u32, usize),
    /// Nothing, past the domain's last leaf.
    Out(usize),
}
const STRIDE: [usize; 3] = [1, 10, 100];
/// The four voxels of the leaf over the octant holding `q`, a voxel of a leaf, that touch q's
/// face away from direction `d`.
#[inline]
fn four(q: V, d: usize, wrong: bool) -> [usize; 4] {
    let a = d / 2;
    let layer = if (d % 2 == 1) != wrong { 0 } else { 1 };
    std::array::from_fn(|k| {
        let mut off = [0; 3];
        off[a] = layer;
        off[(a + 1) % 3] = (k & 1) as i32;
        off[(a + 2) % 3] = (k >> 1) as i32;
        let f: V = std::array::from_fn(|i| (q[i] % 4) * 2 + off[i]);
        (f[0] + 8 * f[1] + 64 * f[2]) as usize
    })
}
/// Calls `visit(place, direction, what)` for each face of each uncovered voxel of leaf `n`.
#[inline]
pub fn faces<L: Look>(lv: &Levels, look: &L, l: usize, n: usize, wrong: bool, mut visit: impl FnMut(usize, usize, Meets)) {
    let rel = &lv.rel[l];
    let mask = rel.refined[n];
    let o = lv.t[l].leaf_origin(LeafNumber::new(n as u32)).unwrap();
    let sides = look.sides(lv, l, n, o);
    let own = if mask != 0 { look.children(lv, l, n) } else { [NONE; 8] };
    let kids: [[u32; 8]; 6] = std::array::from_fn(|d| match sides[d] {
        Side::Same(m) if rel.refined[m as usize] & side_mask(d ^ 1) != 0 => look.children(lv, l, m as usize),
        _ => [NONE; 8],
    });
    for i in 0..LEAF_VOXELS {
        let p = [(i % 8) as i32, (i / 8 % 8) as i32, (i / 64) as i32];
        if mask >> octant(p) & 1 == 1 { continue; }
        let c = (p[0] + 1 + 10 * (p[1] + 1) + 100 * (p[2] + 1)) as usize;
        for d in 0..6 {
            let a = d / 2;
            let mut q = p;
            q[a] += if d % 2 == 0 { -1 } else { 1 };
            let g = if d % 2 == 0 { c - STRIDE[a] } else { c + STRIDE[a] };
            let inside = (0..8).contains(&q[a]);
            let what = if inside {
                let k = octant(q);
                if mask >> k & 1 == 1 { Meets::Fine(own[k], four(q, d, wrong)) } else { Meets::Same(g) }
            } else {
                match sides[d] {
                    Side::Same(m) => {
                        let w = q.map(|x| x.rem_euclid(8));
                        let k = octant(w);
                        if rel.refined[m as usize] >> k & 1 == 1 { Meets::Fine(kids[d][k], four(w, d, wrong)) } else { Meets::Same(g) }
                    }
                    Side::Coarse(m) => {
                        let v = add(o, q).map(|x| x.div_euclid(2).rem_euclid(8));
                        Meets::Coarse(m, (v[0] + 8 * v[1] + 64 * v[2]) as usize)
                    }
                    Side::Out => Meets::Out(g),
                }
            };
            visit(i, d, what);
        }
    }
}

/// The plain kernel, one leaf: what a user of one grid writes.
#[inline]
pub fn plain<R: Real>(t: &Topology, now: &Field<R>, n: LeafNumber, lam: R, out: &mut [R; LEAF_VOXELS]) -> Result<(), FieldError> {
    let mut g = [now.background(); GATHER_VOXELS];
    gather(t, now, n, &mut g)?;
    let six = R::from(6.0);
    for (i, u) in out.iter_mut().enumerate() {
        let c = (i % 8 + 1) + 10 * (i / 8 % 8 + 1) + 100 * (i / 64 + 1);
        let sum = g[c - 1] + g[c + 1] + g[c - 10] + g[c + 10] + g[c - 100] + g[c + 100];
        *u = g[c] + lam * (sum - six * g[c]);
    }
    Ok(())
}
pub fn plain_step<R: Real>(t: &Topology, now: &Field<R>, next: &mut Field<R>, lam: R) {
    par_update(t, next, |n, out| plain(t, now, n, lam, out)).unwrap();
}

/// What a coarse voxel's value is taken to be beside one of its fine faces' centres: its own,
/// or that moved along the face by its slope there, from its neighbours on its level.
#[derive(Clone, Copy, PartialEq)]
pub enum Flux { Constant, Sloped }
/// `u` of coarse voxel `c` moved to beside fine voxel `f`, across axis `a`.
fn sloped<R: Real>(acc: &mut brodo::accessor::ValueAccessor<R>, c: V, f: V, a: usize) -> R {
    let mut u: R = acc.get(c);
    for j in (0..3).filter(|j| *j != a) {
        let mut e = [0; 3];
        e[j] = 1;
        let slope = (acc.get(add(c, e)) - acc.get(add(c, e.map(|x| -x)))) * R::from(0.5);
        u = u + slope * R::from(if f[j].rem_euclid(2) == 1 { 0.25 } else { -0.25 });
    }
    u
}

/// One step of every level, `lam` = D Δt / h² of the finest.
pub fn step<R: Real, L: Look>(lv: &Levels, look: &L, now: &[Field<R>], next: &mut [Field<R>], lam: f64, pick: Pick, defect: Defect, flux: Flux) {
    let last = lv.t.len() - 1;
    for l in 0..=last {
        let here = lam / 4f64.powi((last - l) as i32);
        let (same, to_fine) = (R::of(here), R::of(here / 3.0));
        let to_coarse = R::of(if defect == Defect::Coefficient { here } else { here / 1.5 });
        let (t, f) = (&lv.t[l], &now[l]);
        par_update(t, &mut next[l], |n, out| {
            let k = n.get() as usize;
            match lv.rel[l].class[k] {
                Class::Covered => Ok(()),
                Class::Plain => if pick == Pick::Interface { Ok(()) } else { plain(t, f, n, same, out) },
                Class::Interface => {
                    if pick == Pick::Plain { return Ok(()); }
                    let mut g = [f.background(); GATHER_VOXELS];
                    gather(t, f, n, &mut g)?;
                    let u = f.leaf(t, n)?;
                    let zero = R::from(0.0);
                    let mut gain = [zero; LEAF_VOXELS];
                    let fine = now.get(l + 1).map(|f| f.leaves(&lv.t[l + 1])).transpose()?;
                    let coarse = if l > 0 { Some(now[l - 1].leaves(&lv.t[l - 1])?) } else { None };
                    let o = t.leaf_origin(n).unwrap();
                    let at = |o: V, i: usize| add(o, [(i % 8) as i32, (i / 8 % 8) as i32, (i / 64) as i32]);
                    let mut own = brodo::accessor::ValueAccessor::new(t, f)?;
                    let mut above = if l > 0 { Some(brodo::accessor::ValueAccessor::new(&lv.t[l - 1], &now[l - 1])?) } else { None };
                    faces(lv, look, l, k, defect == Defect::WrongLayer, |i, d, what| {
                        gain[i] = gain[i] + match what {
                            Meets::Same(at) => same * (g[at] - u[i]),
                            Meets::Fine(m, four) => {
                                let v = &fine.unwrap()[m as usize];
                                let s = four.iter().skip(usize::from(defect == Defect::ThreeOfFour)).fold(zero, |s, &q| {
                                    let c = if flux == Flux::Constant { u[i] } else {
                                        // Along the face, the fine voxel's parity is its place's.
                                        sloped(&mut own, at(o, i), at([0; 3], q), d / 2)
                                    };
                                    s + (v[q] - c)
                                });
                                to_fine * s
                            }
                            Meets::Coarse(m, q) => {
                                let c = if flux == Flux::Constant { coarse.unwrap()[m as usize][q] } else {
                                    let v = at(o, i);
                                    sloped(above.as_mut().unwrap(), add(v, step_of(d)).map(|x| x.div_euclid(2)), v, d / 2)
                                };
                                to_coarse * (c - u[i])
                            }
                            Meets::Out(at) => if lv.walls { zero } else { same * (g[at] - u[i]) },
                        };
                    });
                    for i in 0..LEAF_VOXELS { out[i] = u[i] + gain[i]; }
                    Ok(())
                }
            }
        }).unwrap();
    }
    if pick == Pick::All { restrict(lv, next); }
}
/// Each covered voxel the mean of its eight fine ones, from the finest up.
pub fn restrict<R: Real>(lv: &Levels, f: &mut [Field<R>]) {
    for l in (0..lv.t.len() - 1).rev() {
        let (a, b) = f.split_at_mut(l + 1);
        let fine = b[0].leaves(&lv.t[l + 1]).unwrap();
        let rel = &lv.rel[l];
        par_update(&lv.t[l], &mut a[l], |n, out| -> Result<(), FieldError> {
            let k = n.get() as usize;
            for o in 0..8 {
                if rel.refined[k] >> o & 1 == 0 { continue; }
                let v = &fine[rel.child[k][o] as usize];
                for i in 0..64 {
                    let q = [i % 4, i / 4 % 4, i / 16];
                    let s: R = (0..8).map(|j| v[2 * q[0] + (j & 1) + 8 * (2 * q[1] + (j >> 1 & 1)) + 64 * (2 * q[2] + (j >> 2))]).sum();
                    let p: [usize; 3] = std::array::from_fn(|a| q[a] + 4 * ((o >> a) & 1));
                    out[p[0] + 8 * p[1] + 64 * p[2]] = s * R::from(0.125);
                }
            }
            Ok(())
        }).unwrap();
    }
}
/// The sum of value times volume over uncovered voxels, in level 0's voxels.
pub fn total<R: Real>(lv: &Levels, f: &[Field<R>]) -> f64 {
    (0..lv.t.len()).map(|l| {
        let rel = &lv.rel[l];
        par_reduce(&lv.t[l], &f[l], 0.0, |n, v| {
            let m = rel.refined[n.get() as usize];
            v.iter().enumerate().filter(|(i, _)| m >> octant([(i % 8) as i32, (i / 8 % 8) as i32, (i / 64) as i32]) & 1 == 0).map(|(_, x)| (*x).into()).sum::<f64>()
        }, |a, b| a + b).unwrap() / 8f64.powi(l as i32)
    }).sum()
}
/// Every level's field from `g`, a function of the place in level 0's voxels; averaged up.
pub fn fields<R: Real>(lv: &Levels, g: impl Fn([f64; 3]) -> f64 + Sync) -> Vec<Field<R>> {
    let mut f: Vec<Field<R>> = lv.t.iter().enumerate().map(|(l, t)| {
        let mut f = Field::new(t, R::from(0.0));
        let h = 0.5f64.powi(l as i32);
        par_update(t, &mut f, |n, out| -> Result<(), FieldError> {
            for (v, x) in t.leaf_voxels(n).unwrap().zip(out) { *x = R::of(g(v.map(|c| (f64::from(c) + 0.5) * h))); }
            Ok(())
        }).unwrap();
        f
    }).collect();
    restrict(lv, &mut f);
    f
}
pub fn blank<R: Real>(lv: &Levels) -> Vec<Field<R>> { lv.t.iter().map(|t| Field::new(t, R::from(0.0))).collect() }
/// The largest difference from `g` over uncovered voxels.
pub fn error<R: Real>(lv: &Levels, f: &[Field<R>], g: impl Fn([f64; 3]) -> f64 + Sync) -> f64 {
    (0..lv.t.len()).map(|l| {
        let (t, h) = (&lv.t[l], 0.5f64.powi(l as i32));
        par_reduce(t, &f[l], 0.0, |n, v| {
            let m = lv.rel[l].refined[n.get() as usize];
            t.leaf_voxels(n).unwrap().zip(v).filter(|(p, _)| m >> octant(p.map(|x| x.rem_euclid(8))) & 1 == 0)
                .map(|(p, x)| ((*x).into() - g(p.map(|c| (f64::from(c) + 0.5) * h))).abs()).fold(0.0, f64::max)
        }, f64::max).unwrap()
    }).fold(0.0, f64::max)
}
/// A digest of every level's leaves and values, by bits.
pub fn digest<R: Real>(lv: &Levels, f: &[Field<R>]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let mut eat = |x: u64| { h = (h ^ x).wrapping_mul(0x100_0000_01b3); };
    for (l, f) in f.iter().enumerate() {
        for o in lv.origins(l) { for c in o { eat(c as u64); } }
        for v in f.leaves(&lv.t[l]).unwrap() { for x in v { eat(Into::<f64>::into(*x).to_bits()); } }
    }
    h
}

/// `step` with an interface leaf updated by the plain kernel and then put right on the faces
/// between levels alone, an octant's side of 16 at a time. The same but for rounding.
pub fn quick<R: Real>(lv: &Levels, now: &[Field<R>], next: &mut [Field<R>], lam: f64, flux: Flux) {
    assert!(!lv.walls, "the domain's edge as the plain kernel has it");
    let last = lv.t.len() - 1;
    for l in 0..=last {
        let here = lam / 4f64.powi((last - l) as i32);
        let (same, to_fine, to_coarse) = (R::of(here), R::of(here / 3.0), R::of(here / 1.5));
        let (t, f, rel) = (&lv.t[l], &now[l], &lv.rel[l]);
        let fine = now.get(l + 1).map(|f| f.leaves(&lv.t[l + 1]).unwrap());
        let coarse = if l > 0 { Some(now[l - 1].leaves(&lv.t[l - 1]).unwrap()) } else { None };
        par_update(t, &mut next[l], |n, out| -> Result<(), FieldError> {
            let k = n.get() as usize;
            match rel.class[k] { Class::Covered => return Ok(()), Class::Plain => return plain(t, f, n, same, out), Class::Interface => {} }
            let mut g = [f.background(); GATHER_VOXELS];
            gather(t, f, n, &mut g)?;
            let six = R::from(6.0);
            for (i, u) in out.iter_mut().enumerate() {
                let c = (i % 8 + 1) + 10 * (i / 8 % 8 + 1) + 100 * (i / 64 + 1);
                *u = g[c] + same * (g[c - 1] + g[c + 1] + g[c - 10] + g[c + 10] + g[c - 100] + g[c + 100] - six * g[c]);
            }
            let sides = &rel.sides[rel.row[k] as usize];
            let o = t.leaf_origin(n).unwrap();
            let quarter = [R::from(-0.25), R::from(0.25)];
            let half = R::from(0.5);
            let mut above = if l > 0 { Some(brodo::accessor::ValueAccessor::new(&lv.t[l - 1], &now[l - 1])?) } else { None };
            for e in (0..8usize).filter(|e| rel.refined[k] >> e & 1 == 0) { for d in 0..6 {
                let (a, up) = (d / 2, d % 2);
                let across = e ^ (1 << a);
                let leaves = if (e >> a) & 1 == up {
                    match sides[d] {
                        Side::Same(m) if rel.refined[m as usize] >> across & 1 == 1 => Some(rel.child[m as usize][across]),
                        Side::Coarse(_) => None,
                        _ => continue,
                    }
                } else if rel.refined[k] >> across & 1 == 1 { Some(rel.child[k][across]) } else { continue };
                let (b, c) = ((a + 1) % 3, (a + 2) % 3);
                for j in 0..16 {
                    let mut p: [usize; 3] = std::array::from_fn(|x| 4 * (e >> x & 1));
                    p[a] += 3 * up;
                    p[b] += j % 4;
                    p[c] += j / 4;
                    let i = p[0] + 8 * p[1] + 64 * p[2];
                    let s = (p[0] + 1) + 10 * (p[1] + 1) + 100 * (p[2] + 1);
                    let u = g[s];
                    let past = if up == 0 { g[s - STRIDE[a]] } else { g[s + STRIDE[a]] };
                    let right = if let Some(m) = leaves {
                        let v = &fine.unwrap()[m as usize];
                        let q = p.map(|x| x as i32);
                        // The slopes' parts cancel in the sum of the four.
                        let sum = four({ let mut q = q; q[a] = (q[a] + if up == 0 { 7 } else { 1 }) % 8; q }, d, false).iter().fold(R::from(0.0), |x, &q| x + (v[q] - u));
                        to_fine * sum
                    } else {
                        let Side::Coarse(m) = sides[d] else { unreachable!() };
                        let mut w = add(o, p.map(|x| x as i32));
                        let odd = [b, c].map(|x| w[x].rem_euclid(2) as usize);
                        w[a] += if up == 0 { -1 } else { 1 };
                        let w = w.map(|x| x.div_euclid(2));
                        let r = w.map(|x| x.rem_euclid(8) as usize);
                        let (v, at) = (&coarse.unwrap()[m as usize], r[0] + 8 * r[1] + 64 * r[2]);
                        let mut x = v[at];
                        if flux == Flux::Sloped {
                            for (axis, odd) in [b, c].into_iter().zip(odd) {
                                let slope = if (1..7).contains(&r[axis]) { v[at + [1, 8, 64][axis]] - v[at - [1, 8, 64][axis]] } else {
                                    let mut s = [0; 3];
                                    s[axis] = 1;
                                    let acc = above.as_mut().unwrap();
                                    acc.get(add(w, s)) - acc.get(add(w, s.map(|x: i32| -x)))
                                };
                                x = x + slope * half * quarter[odd];
                            }
                        }
                        to_coarse * (x - u)
                    };
                    out[i] = out[i] + (right - same * (past - u));
                }
            }}
            Ok(())
        }).unwrap();
    }
    restrict(lv, next);
}
