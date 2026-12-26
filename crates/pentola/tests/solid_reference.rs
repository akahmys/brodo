//! Reference tier (TESTING.md §1) for `pentola::solid` (ARCHITECTURE.md §8.8, ADR-0064):
//! the Hermite data of Booleans, offsets, openings, closings and shells against the closed
//! form of the solid each gives, crossing by crossing, and the SDFs against the functions
//! of the operations' names.

mod alike;
mod sdfs;

use std::collections::BTreeMap;

use brodo::field::Field;
use brodo::hermite::{Crossing, Crossings, Hermite};
use brodo::topology::Location;
use brodo::tree::{Axis, Coord};
use colino::convert::{Options as Convert, convert};
use colino::hermite::hermite;
use colino::mesh::Mesh;
use pentola::contour::dual_contour;
use pentola::csg::{self, Options as Join};
use pentola::error::SdfError;
use pentola::offset::{self, Options};
use pentola::sdf::Sdf;
use pentola::solid::Solid;

use alike::same;
use sdfs::{Result, grid, meta};

type V = [f64; 3];

fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// A box: its half widths along its axes, the rows of `axes`, about `centre`, its faces
/// named by `name`, the axis and the side.
#[derive(Clone)]
struct Block {
    name: &'static str,
    half: V,
    centre: V,
    axes: [V; 3],
}

const STRAIGHT: [V; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// The axes turned by `a` about z, then by `b` about x.
fn turned(a: f64, b: f64) -> [V; 3] {
    let ((s, c), (t, d)) = (a.sin_cos(), b.sin_cos());
    [[c, s * d, s * t], [-s, c * d, c * t], [0.0, -t, d]]
}

/// A value, negative inside, its gradient and the names of the faces it is measured from:
/// every face the nearest point is on, one at a face, two at an edge, three at a corner.
type Hit = (f64, V, Vec<String>);

impl Block {
    fn new(name: &'static str, half: V, centre: V, axes: [V; 3]) -> Block {
        Block { name, half, centre, axes }
    }

    fn face(&self, axis: usize, high: bool) -> String {
        format!("{}{axis}{}", self.name, if high { '+' } else { '-' })
    }

    /// The signed distance to the box grown by `r`, exact, for a box still there.
    fn grown(&self, p: V, r: f64) -> Hit {
        let q = [0, 1, 2].map(|k| dot(self.axes[k], [0, 1, 2].map(|j| p[j] - self.centre[j])));
        let past = [0, 1, 2].map(|k| q[k].abs() - self.half[k]);
        let most = (0..3).fold(0, |m, k| if past[k] > past[m] { k } else { m });
        let out = past.map(|x| x.max(0.0));
        let length = dot(out, out).sqrt();
        let part = if length > 0.0 {
            out.map(|x| x / length)
        } else {
            [0, 1, 2].map(|k| if k == most { 1.0 } else { 0.0 })
        };
        let n = [0, 1, 2]
            .map(|j| (0..3).map(|k| part[k] * q[k].signum() * self.axes[k][j]).sum::<f64>());
        let d = if length > 0.0 { length } else { past[most] };
        let on = |k: &usize| if length > 0.0 { past[*k] > -1e-6 } else { past[*k] > d - 1e-6 };
        let names = (0..3).filter(on).map(|k| self.face(k, q[k] > 0.0)).collect();
        (d - r, n, names)
    }

    /// The box as a solid, converted by colino at voxel size `h`.
    fn solid(&self, h: f64) -> Result<Solid> {
        let corner = |k: usize| {
            let u = [0, 1, 2].map(|a| if k >> a & 1 == 0 { -self.half[a] } else { self.half[a] });
            [0, 1, 2].map(|j| self.centre[j] + (0..3).map(|a| u[a] * self.axes[a][j]).sum::<f64>())
        };
        let faces: [(usize, bool, [[u32; 3]; 2]); 6] = [
            (2, false, [[0, 2, 1], [1, 2, 3]]),
            (2, true, [[4, 5, 6], [5, 7, 6]]),
            (1, false, [[0, 1, 4], [1, 5, 4]]),
            (1, true, [[2, 6, 3], [3, 6, 7]]),
            (0, false, [[0, 4, 2], [2, 4, 6]]),
            (0, true, [[1, 3, 5], [3, 7, 5]]),
        ];
        let mut names = vec![String::new()];
        let (mut triangles, mut groups) = (Vec::new(), Vec::new());
        for (axis, high, pair) in faces {
            triangles.extend(pair);
            groups.extend([u32::try_from(names.len())?; 2]);
            names.push(self.face(axis, high));
        }
        let mesh = Mesh::new((0..8).map(corner).collect(), triangles).with_groups(groups, names);
        let c = convert(&mesh, &Convert::new(h).with_unit(Some("mm".to_owned())))?;
        let set = hermite(&mesh, &c)?.set;
        Ok(Solid::from_parts(Sdf::from_converted(c)?, set))
    }
}

/// The union of two hits by `join`, as ARCHITECTURE.md §8.4 states it.
fn joined((a, n, f): Hit, (b, m, g): Hit, join: Blend) -> Hit {
    let sum = |s: f64, t: f64| [0, 1, 2].map(|k| s * n[k] + t * m[k]);
    let face = if (a - b).abs() < 1e-6 {
        [f, g].concat()
    } else if b < a {
        g
    } else {
        f
    };
    let hard = if b < a { (b, m) } else { (a, n) };
    let (d, n) = match join {
        Blend::Round(r) if a < r && b < r => {
            let l = (r - a).hypot(r - b);
            (r - l, sum((r - a) / l, (r - b) / l))
        }
        Blend::Bevel(p, q) if (p * a + q * b - p * q) / p.hypot(q) < hard.0 => {
            let l = p.hypot(q);
            ((p * a + q * b - p * q) / l, sum(p / l, q / l))
        }
        Blend::Hard | Blend::Round(_) | Blend::Bevel(..) => hard,
    };
    (d, n, face)
}

fn negated((d, n, f): Hit) -> Hit {
    (-d, n.map(|x| -x), f)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Blend {
    Hard,
    Round(f64),
    Bevel(f64, f64),
}

impl Blend {
    fn options(self) -> Join {
        match self {
            Blend::Hard => Join::new(),
            Blend::Round(r) => Join::new().with_round(r),
            Blend::Bevel(p, q) => Join::new().with_bevel(p, q),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Op {
    Union,
    Difference,
    Intersection,
}

impl Op {
    const ALL: [Op; 3] = [Op::Union, Op::Difference, Op::Intersection];

    fn of(self, a: Hit, b: Hit, join: Blend) -> Hit {
        match self {
            Op::Union => joined(a, b, join),
            Op::Difference => negated(joined(negated(a), b, join)),
            Op::Intersection => negated(joined(negated(a), negated(b), join)),
        }
    }

    fn solid(self, a: &Solid, b: &Solid, join: Blend) -> Result<Solid> {
        let (a, o) = (a.clone(), join.options());
        Ok(match self {
            Op::Union => a.union(b, &o)?,
            Op::Difference => a.difference(b, &o)?,
            Op::Intersection => a.intersection(b, &o)?,
        })
    }

    fn sdf(self, a: &Solid, b: &Solid, join: Blend) -> Result<Sdf> {
        let (a, b, o) = (a.sdf().clone(), b.sdf(), join.options());
        Ok(match self {
            Op::Union => csg::union(a, b, &o)?,
            Op::Difference => csg::difference(a, b, &o)?,
            Op::Intersection => csg::intersection(a, b, &o)?,
        })
    }
}

/// Holds `s`'s Hermite data to `form`, the closed form of the solid it is of: every lattice
/// point farther than 1e-6 from the surface on its side, and every crossing where the edge
/// leaves the solid, on the surface within 1e-6, its normal the form's there and its group
/// the face's, one of those as near. Gives the crossings looked at.
fn held(s: &Solid, form: impl Fn(V) -> Hit, what: &str) -> Result<usize> {
    let (set, h) = (s.hermite(), s.sdf().voxel_size());
    let t = set.topology();
    let mut crossings = 0;
    for n in t.leaf_numbers() {
        for (i, (v, sign)) in t.leaf_voxels(n)?.zip(set.signs().leaf(t, n)?).enumerate() {
            let p = v.map(|x| h * f64::from(x));
            let d = form(p).0;
            assert!(d.abs() < 1e-6 || (d < 0.0) == (*sign == 1), "{what}: {v:?} at {d}");
            for (k, axis) in Axis::ALL.into_iter().enumerate() {
                let Some(c) = set.crossings().get(n, axis, i) else { continue };
                crossings += 1;
                let along = |f: f64| {
                    let mut q = p;
                    q[k] += h * f;
                    q
                };
                let (f, out) = (f64::from(c.fraction), if *sign == 1 { 1e-4 } else { -1e-4 });
                let (near, before, past) =
                    (form(along(f)), form(along(f - out)), form(along(f + out)));
                let at = format!("{what}: {v:?} along {k} at {f}");
                assert!(near.0.abs() < 1e-6 && before.0 < 1e-6 && past.0 > -1e-6, "{at}: {near:?}");
                let got = c.normal.map(f64::from);
                let normal = |x: &Hit| (0..3).all(|k| (x.1[k] - got[k]).abs() < 2e-3);
                // At an edge of the solid the normal is either face's.
                assert!([&near, &before, &past].into_iter().any(normal), "{at}: {got:?} {near:?}");
                let name = &set.group_names()[usize::try_from(c.group)?];
                let group = |x: &Hit| x.2.contains(name);
                assert!([&near, &before, &past].into_iter().any(group), "{at}: {name} {near:?}");
            }
        }
    }
    assert!(crossings > 0, "{what}: no crossing");
    Ok(crossings)
}

/// A set's crossings by place, for sets on topologies of their own.
fn placed(set: &Hermite) -> Result<Vec<(Coord, Axis, usize, Crossing)>> {
    let mut out = Vec::new();
    for n in set.topology().leaf_numbers() {
        let o = set.topology().leaf_origin(n)?;
        for axis in Axis::ALL {
            let on = |i| set.crossings().get(n, axis, i).map(|c| (o, axis, i, c));
            out.extend((0..512).filter_map(on));
        }
    }
    Ok(out)
}

/// Two boxes that pass into each other, on `axes`, and the second turned against it.
fn pairs(axes: [V; 3]) -> [(Block, Block); 2] {
    let a = Block::new("a", [3.0, 2.5, 2.0], [0.13, 0.07, 0.21], axes);
    let b = Block::new("b", [1.7, 1.5, 2.2], [2.4, 1.6, 1.4], axes);
    let c = Block::new("c", [1.7, 1.5, 2.2], [2.4, 1.6, 1.4], turned(0.9, 0.4));
    [(a.clone(), b), (a, c)]
}

/// Every hard Boolean of two boxes, on the lattice's axes and turned, holds its crossings
/// where the result's own surface leaves the solid, with that face's normal and group, and
/// the SDF `csg` gives.
#[test]
fn a_hard_booleans_crossings_are_its_operands() -> Result {
    for axes in [STRAIGHT, turned(0.5, 0.3)] {
        for (a, b) in pairs(axes) {
            let (x, y) = (a.solid(0.25)?, b.solid(0.25)?);
            for op in Op::ALL {
                let s = op.solid(&x, &y, Blend::Hard)?;
                let form = |p: V| op.of(a.grown(p, 0.0), b.grown(p, 0.0), Blend::Hard);
                held(&s, form, &format!("{op:?} {}", b.name))?;
                same(s.sdf(), &op.sdf(&x, &y, Blend::Hard)?)?;
            }
        }
    }
    Ok(())
}

/// A round's and a bevel's Boolean of two boxes on the lattice's axes holds its crossings
/// on the blend, its normal the blend's, and the operands' own past its reach.
#[test]
fn a_blends_crossings_lie_on_the_blend() -> Result {
    let [(a, b), _] = pairs(STRAIGHT);
    let (x, y) = (a.solid(0.25)?, b.solid(0.25)?);
    for join in [Blend::Round(0.5), Blend::Bevel(0.5, 0.3)] {
        for op in Op::ALL {
            let s = op.solid(&x, &y, join)?;
            let form = |p: V| op.of(a.grown(p, 0.0), b.grown(p, 0.0), join);
            held(&s, form, &format!("{op:?} {join:?}"))?;
            let hard = op.solid(&x, &y, Blend::Hard)?;
            assert!(placed(s.hermite())? != placed(hard.hermite())?, "{op:?} {join:?}");
            same(s.sdf(), &op.sdf(&x, &y, join)?)?;
        }
    }
    Ok(())
}

/// A box offset either way, by more than a voxel, by less, by so little that the operand
/// crosses the same edges, or touches it, and by nothing, holds its crossings on the box
/// grown so, in the groups of the faces they are measured from.
#[test]
fn an_offsets_crossings_lie_at_its_distance() -> Result {
    let o = Options::new();
    let a = Block::new("a", [3.0, 2.5, 2.0], [0.13, 0.07, 0.21], STRAIGHT);
    let x = a.solid(0.25)?;
    for r in [0.5_f64, 0.1, 0.025, 1e-7, 0.0, -1e-7, -0.025, -0.1, -0.5] {
        let s = x.clone().offset(r, &o)?;
        // Inwards a box stays a box, its faces moved.
        let b = Block { half: a.half.map(|w| w + r.min(0.0)), ..a.clone() };
        held(&s, |p| b.grown(p, r.max(0.0)), &format!("offset {r}"))?;
        same(s.sdf(), &offset::offset(x.sdf().clone(), Some(x.hermite()), r, &o)?)?;
    }
    // An offset by nothing keeps the operand's own, where its faces cross edges aslant too.
    let y = Block { axes: turned(0.5, 0.3), ..a }.solid(0.25)?;
    let s = y.clone().offset(0.0, &o)?;
    assert!(placed(s.hermite())? == placed(y.hermite())?);
    Ok(())
}

/// A cylinder's offset has each normal out of the solid, on the flat ends too, along which
/// edges of the lattice run (issue 43): with 200 sides on this lattice, rounding puts four
/// of the lower end's normals into the solid along their edges.
#[test]
fn an_offset_cylinders_normals_point_outwards() -> Result {
    let (r, h, n) = (5.0, 10.0, 200_u32);
    let mut vertices = vec![[0.0; 3], [0.0, 0.0, h]];
    let mut triangles = Vec::new();
    for i in 0..n {
        let (y, x) = (std::f64::consts::TAU * f64::from(i) / f64::from(n)).sin_cos();
        vertices.extend([[r * x, r * y, 0.0], [r * x, r * y, h]]);
        let (a, b) = (2 + 2 * i, 2 + 2 * ((i + 1) % n));
        triangles.extend([[a, b, b + 1], [a, b + 1, a + 1], [0, b, a], [1, a + 1, b + 1]]);
    }
    let mesh = Mesh::new(vertices, triangles);
    let c = convert(&mesh, &Convert::new(0.2).with_unit(Some("mm".to_owned())))?;
    let set = hermite(&mesh, &c)?.set;
    let grown = Solid::from_parts(Sdf::from_converted(c)?, set).offset(1.0, &Options::new())?;
    let transform = grown.sdf().meta().transform;
    let mut ends = 0;
    for (o, axis, place, c) in placed(grown.hermite())? {
        let place = i32::try_from(place)?;
        let v = [o[0] + (place & 7), o[1] + (place >> 3 & 7), o[2] + (place >> 6)];
        let mut p = v.map(f64::from);
        p[axis.index()] += f64::from(c.fraction);
        let p = transform.map(|row| dot([row[0], row[1], row[2]], p) + row[3]);
        // From the cylinder's nearest point to p, all of whose offset lies outside it.
        let short = (r / p[0].hypot(p[1])).min(1.0);
        let out = [p[0] * (1.0 - short), p[1] * (1.0 - short), p[2] - p[2].clamp(0.0, h)];
        let along = dot(out, c.normal.map(f64::from)) / dot(out, out).sqrt();
        assert!(along > 0.9, "{p:?}: {c:?}");
        ends += usize::from(short >= 1.0);
    }
    assert!(ends > 1000, "{ends} crossings on the ends");
    Ok(())
}

/// An opening and a closing of a box, by radii from a fiftieth of a voxel to two, give its
/// closed form, values and crossings: convex edges rounded, and a box, convex, closed onto
/// itself. The functions of `offset` given Hermite data give the same values, which below a
/// third of a voxel came out up to a voxel off.
#[test]
fn an_opening_and_a_closing_hold_at_small_radii() -> Result {
    let o = Options::new();
    let a = Block::new("a", [3.0, 2.5, 2.0], [0.13, 0.07, 0.21], STRAIGHT);
    let x = a.solid(0.25)?;
    let set = Some(x.hermite());
    let close = |s: &Sdf, form: &dyn Fn(V) -> Hit, what: &str| -> Result {
        let t = s.grid().topology();
        for n in t.leaf_numbers() {
            for (v, got) in t.leaf_voxels(n)?.zip(s.grid().field().leaf(t, n)?) {
                let want = form(v.map(|x| 0.25 * (f64::from(x) + 0.5))).0.clamp(-0.75, 0.75);
                assert!((f64::from(*got) - want).abs() < 1e-5, "{what}: {v:?} {got} {want}");
            }
        }
        Ok(())
    };
    for r in [0.005, 0.0125, 0.025, 0.05, 0.075, 0.2, 0.5] {
        let inner = Block { half: a.half.map(|w| w - r), ..a.clone() };
        let opened = x.clone().opening(r, &o)?;
        close(opened.sdf(), &|p| inner.grown(p, r), &format!("opening {r}"))?;
        held(&opened, |p| inner.grown(p, r), &format!("opening {r}"))?;
        same(opened.sdf(), &offset::opening(x.sdf().clone(), set, r, &o)?)?;
        let closed = x.clone().closing(r, &o)?;
        // Beside a face, whose nearest point is on no edge; past a third of a voxel the
        // rounding between the offsets is meshed by flat triangles, a sag of its own.
        let sag = if r < 0.06 { 1e-5 } else { 0.0125 };
        let t = closed.sdf().grid().topology();
        for n in t.leaf_numbers() {
            for (v, got) in t.leaf_voxels(n)?.zip(closed.sdf().grid().field().leaf(t, n)?) {
                let hit = a.grown(v.map(|x| 0.25 * (f64::from(x) + 0.5)), 0.0);
                let off = (f64::from(*got) - hit.0.clamp(-0.75, 0.75)).abs();
                assert!(hit.2.len() > 1 || off < sag, "closing {r}: {v:?} off by {off}");
            }
        }
        same(closed.sdf(), &offset::closing(x.sdf().clone(), set, r, &o)?)?;
    }
    Ok(())
}

/// A shell of a box, thicker than a voxel and thinner, turned and not, holds the operand's
/// crossings on its outer wall, bit for bit, and the inward offset's on its inner one.
#[test]
fn a_shell_keeps_its_outer_wall() -> Result {
    let o = Options::new();
    for axes in [STRAIGHT, turned(0.5, 0.3)] {
        let a = Block::new("a", [3.0, 2.5, 2.0], [0.13, 0.07, 0.21], axes);
        let x = a.solid(0.25)?;
        for thickness in [0.6, 0.15] {
            let s = x.clone().shell(thickness, &o)?;
            let wall = |p: V| {
                let hit = a.grown(p, 0.0);
                if hit.0 >= -hit.0 - thickness { hit } else { negated(a.grown(p, -thickness)) }
            };
            if axes == STRAIGHT {
                held(&s, wall, &format!("shell {thickness}"))?;
            }
            same(s.sdf(), &offset::shell(x.sdf().clone(), Some(x.hermite()), thickness, &o)?)?;
            let (own, t) = (x.hermite(), x.hermite().topology());
            let (got, u) = (s.hermite(), s.hermite().topology());
            for n in t.leaf_numbers() {
                let place = t.leaf_origin(n)?;
                let Location::Leaf(m) = u.locate(place) else { continue };
                for axis in Axis::ALL {
                    for i in 0..512 {
                        let Some(c) = own.crossings().get(n, axis, i) else { continue };
                        // A wall thinner than a voxel may lie between an edge's ends, both
                        // outside it.
                        match got.crossings().get(m, axis, i) {
                            Some(kept) => assert_eq!(kept, c, "{place:?} {i}"),
                            None => assert!(thickness < 0.25, "{place:?} {i}: none"),
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

/// The surface of an operation's result comes as near as that of the same box converted
/// itself: a box made by a union, a difference, an intersection and an offset inwards has
/// the vertices of its Dual Contouring mesh as near its faces, and its corners as near one,
/// as the box's own mesh.
#[test]
fn a_result_is_meshed_as_the_same_shape_made_directly() -> Result {
    let (o, j) = (Options::new(), Join::new());
    for axes in [STRAIGHT, turned(0.5, 0.3)] {
        let at = |x: f64| [0, 1, 2].map(|k| [0.13, 0.07, 0.21][k] + x * axes[0][k]);
        let block = |half: V, x: f64| Block::new("a", half, at(x), axes);
        let direct = block([2.0, 2.5, 1.8], 0.0);
        let left = block([1.2, 2.5, 1.8], -0.8).solid(0.25)?;
        let right = block([1.3, 2.5, 1.8], 0.7).solid(0.25)?;
        let long = block([3.0, 2.5, 1.8], 1.0).solid(0.25)?;
        let results = [
            left.union(&right, &j)?,
            long.clone().difference(&block([2.0, 4.0, 4.0], 4.0).solid(0.25)?, &j)?,
            long.intersection(&block([2.0, 4.0, 4.0], 0.0).solid(0.25)?, &j)?,
            block([2.6, 3.1, 2.4], 0.0).solid(0.25)?.offset(-0.6, &o)?,
        ];
        // How far the worst vertex of the solid's mesh lies from the box, and the worst
        // corner of the box from a vertex.
        let apart = |s: &Solid| -> Result<(f64, f64)> {
            let mesh = dual_contour(s.hermite(), s.sdf().meta())?;
            let off = mesh.vertices.iter().map(|v| direct.grown(*v, 0.0).0.abs());
            let off = off.fold(0.0, f64::max);
            let away = |k: usize| {
                let u =
                    [0, 1, 2].map(|a| direct.half[a] * if k >> a & 1 == 0 { -1.0 } else { 1.0 });
                let c = [0, 1, 2]
                    .map(|j| direct.centre[j] + (0..3).map(|a| u[a] * axes[a][j]).sum::<f64>());
                let to =
                    |v: &V| dot([0, 1, 2].map(|j| v[j] - c[j]), [0, 1, 2].map(|j| v[j] - c[j]));
                mesh.vertices.iter().map(to).fold(f64::INFINITY, f64::min).sqrt()
            };
            Ok((off, (0..8).map(away).fold(0.0, f64::max)))
        };
        let own = apart(&direct.solid(0.25)?)?;
        for (i, s) in results.iter().enumerate() {
            let got = apart(s)?;
            assert!(got.0 < own.0 + 1e-5 && got.1 < own.1 + 1e-5, "{i}: {got:?}, {own:?}");
        }
    }
    Ok(())
}

/// Operations one after another gather no error: a box less another, both on the lattice's
/// axes, offset outwards, so that the slot's edges stay sharp, and hollowed.
#[test]
fn a_chain_of_operations_holds_its_closed_form() -> Result {
    let a = Block::new("a", [3.0, 2.5, 2.0], [0.13, 0.07, 0.21], STRAIGHT);
    let slot = Block::new("b", [0.9, 4.0, 1.2], [0.13, 0.07, 2.21], STRAIGHT);
    let cut = a.solid(0.25)?.difference(&slot.solid(0.25)?, &Join::new())?;
    let grown = cut.offset(0.3, &Options::new())?;
    // The slot narrows; outside its mouth, whose edges are rounded, the box's own faces lie.
    let form = |p: V| {
        let narrowed = Block { half: slot.half.map(|w| w - 0.3), ..slot.clone() };
        joined_cut(a.grown(p, 0.3), narrowed.grown(p, 0.0))
    };
    let t = grown.hermite().topology();
    let mut looked = 0;
    for n in t.leaf_numbers() {
        for (i, v) in t.leaf_voxels(n)?.enumerate() {
            for (k, axis) in Axis::ALL.into_iter().enumerate() {
                let Some(c) = grown.hermite().crossings().get(n, axis, i) else { continue };
                let mut p = v.map(|x| 0.25 * f64::from(x));
                p[k] += 0.25 * f64::from(c.fraction);
                // Below the mouth's rounding, in the slot.
                if p[2] > 1.9
                    || (p[0] - 0.13).abs() > 1.0
                    || (p[1] - 0.07).abs() > 2.4
                    || p[2] < 0.0
                {
                    continue;
                }
                looked += 1;
                let (d, normal, _) = form(p);
                assert!(d.abs() < 1e-6, "{v:?} {k}: {d}");
                let got = c.normal.map(f64::from);
                let edge = (p[0] - 0.13).abs() > 0.6 - 1e-3 && p[2] < 1.31 + 1e-3;
                assert!(edge || (0..3).all(|k| (got[k] - normal[k]).abs() < 1e-5), "{v:?} {k}");
            }
        }
    }
    assert!(looked > 100, "{looked}");
    Ok(())
}

/// The value of a solid less another.
fn joined_cut(a: Hit, b: Hit) -> Hit {
    Op::Difference.of(a, b, Blend::Hard)
}

/// A solid of the lattice points `inside` one leaf, `o`'s, every crossing halfway along its
/// edge with the normal `normal` gives for its axis and the way out along it.
fn points(o: Coord, inside: &[Coord], normal: fn(usize, f32) -> [f32; 3]) -> Result<Solid> {
    let set: Vec<_> = inside.iter().map(|v| (*v, -0.5)).collect();
    let sdf = Sdf::from_parts(grid(3.0, &[o], &[], &set)?, meta(1.0, [0.0; 3]))?;
    let t = sdf.grid().topology().clone();
    let n = t.leaf_numbers().next().unwrap();
    let voxels: Vec<Coord> = t.leaf_voxels(n)?.collect();
    let mut signs = Field::new(&t, 0_u8);
    for (v, x) in voxels.iter().zip(signs.leaf_mut(&t, n)?.iter_mut()) {
        *x = u8::from(inside.contains(v));
    }
    let on = |k: usize| -> Vec<(usize, Crossing)> {
        let crossing = |(i, v): (usize, &Coord)| {
            let far = v[k].checked_add(1).is_some_and(|x| {
                let mut w = *v;
                w[k] = x;
                inside.contains(&w)
            });
            let own = inside.contains(v);
            let out = if own { 1.0 } else { -1.0 };
            (own != far).then(|| (i, Crossing::new(0.5, normal(k, out), 0)))
        };
        voxels.iter().enumerate().filter_map(crossing).collect()
    };
    let mut b = Crossings::builder(&t);
    b.leaf(n, [&on(0), &on(1), &on(2)])?;
    let set = Hermite::new(t, signs, b.build()?, Vec::new())?;
    Ok(Solid::from_parts(sdf, set))
}

/// The normal along the edge, out of its inside end.
fn along(axis: usize, out: f32) -> [f32; 3] {
    let mut n = [0.0; 3];
    n[axis] = out;
    n
}

/// A solid at the last voxel of brodo's coordinates, past which lies the background, joined
/// with itself is itself.
#[test]
fn a_solid_at_the_coordinates_end_is_joined() -> Result {
    let point = [i32::MAX, i32::MAX - 3, i32::MAX - 3];
    let s = points([i32::MAX - 7; 3], &[point], along)?;
    let joined = s.clone().union(&s, &Join::new())?;
    assert_eq!(placed(s.hermite())?.len(), 6);
    assert!(placed(joined.hermite())? == placed(s.hermite())?);
    Ok(())
}

/// The normals of a solid taken out are turned round, those across their edge too, which
/// the edge's inside end does not turn.
#[test]
fn a_solid_taken_out_has_its_normals_turned() -> Result {
    let across = |axis: usize, _: f32| along((axis + 1) % 3, 1.0);
    let cube: Vec<Coord> = (0..27).map(|k| [2 + k % 3, 2 + k / 3 % 3, 2 + k / 9]).collect();
    let whole = points([0; 3], &cube, along)?;
    let hole = points([0; 3], &[[3; 3]], across)?;
    let s = whole.clone().difference(&hole, &Join::new())?;
    let (all, outer) = (placed(s.hermite())?, placed(whole.hermite())?);
    let mut inner = 0;
    for (o, axis, i, c) in all {
        if outer.iter().any(|x| (x.0, x.1, x.2) == (o, axis, i)) {
            continue;
        }
        inner += 1;
        let want = along((axis.index() + 1) % 3, 1.0).map(|x| (-x).to_bits());
        assert_eq!(c.normal.map(f32::to_bits), want, "{axis:?} {i}");
    }
    assert_eq!(inner, 6);
    Ok(())
}

/// A solid whose SDF and Hermite data are of two surfaces, a box's and one's far from it, is
/// refused where the result has no leaf for a sign the data give.
#[test]
fn data_of_another_surface_is_refused() -> Result {
    let a = Block::new("a", [3.0, 2.5, 2.0], [0.13, 0.07, 0.21], STRAIGHT).solid(0.25)?;
    // The data all inside where the SDF ends: a tile's worth past its leaves.
    let far = Block::new("b", [6.0, 5.5, 5.0], [0.13, 0.07, 0.21], STRAIGHT).solid(0.25)?;
    let mixed = Solid::from_parts(a.sdf().clone(), far.hermite().clone());
    let got = mixed.union(&a, &Join::new()).map(|_| ());
    assert_eq!(got, Err(SdfError::Hermite));
    Ok(())
}

/// A radius or a thickness not finite and positive, and a distance not finite, are refused.
#[test]
fn each_length_is_refused_as_its_functions() -> Result {
    let a = Block::new("a", [1.0; 3], [0.13, 0.07, 0.21], STRAIGHT).solid(0.25)?;
    let o = Options::new();
    let bad = |r: std::result::Result<Solid, SdfError>| {
        assert!(matches!(r, Err(SdfError::BadOption(_))), "{:?}", r.map(|_| ()));
    };
    for x in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        bad(a.clone().opening(x, &o));
        bad(a.clone().closing(x, &o));
        bad(a.clone().shell(x, &o));
    }
    bad(a.clone().offset(f64::NAN, &o));
    bad(a.clone().union(&a, &Join::new().with_round(0.0)));
    let (sdf, set) = a.clone().into_parts();
    same(&sdf, a.sdf())?;
    assert_eq!(set.crossings(), a.hermite().crossings());
    Ok(())
}

/// The same solid comes of one thread and of eight, values, signs, crossings and names
/// (AGENTS.md, Principles).
#[test]
fn a_solid_is_the_same_on_any_thread_count() -> Result {
    let [(a, b), _] = pairs(turned(0.5, 0.3));
    let (x, y) = (a.solid(0.25)?, b.solid(0.25)?);
    let run = |threads: usize| -> Result<Solid> {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build()?;
        Ok(pool.install(|| {
            let o = Options::new();
            x.clone().union(&y, &Join::new().with_round(0.5))?.shell(0.6, &o)?.offset(0.1, &o)
        })?)
    };
    let (one, eight) = (run(1)?, run(8)?);
    same(one.sdf(), eight.sdf())?;
    let (p, q) = (one.hermite(), eight.hermite());
    assert!(placed(p)? == placed(q)? && p.group_names() == q.group_names());
    for n in p.topology().leaf_numbers() {
        assert_eq!(p.signs().leaf(p.topology(), n)?, q.signs().leaf(q.topology(), n)?);
    }
    Ok(())
}

/// A solid's data do not depend on the unit it is measured in: the solids and lengths
/// scaled together with the voxel size, to voxels of 2¹⁶ and of 2⁻¹², give each operation's
/// signs and crossings again (ARCHITECTURE.md §8.8), a blend of two faces nearly one across
/// the lattice's diagonal, where its value changes fastest, among them; scaled by a power of two so that the
/// rounding is the same.
fn the_same_scaled(scale: f64) -> Result {
    let results = |scale: f64| -> Result<Vec<(String, Solid)>> {
        let block = |b: &Block| {
            Block::new(b.name, b.half.map(|x| x * scale), b.centre.map(|x| x * scale), b.axes)
        };
        let o = Options::new();
        let mut out = Vec::new();
        let (s, t) = (2.0_f64.sqrt().recip(), 6.0_f64.sqrt().recip());
        let diagonal = [[s, -s, 0.0], [t, t, -2.0 * t], [3.0_f64.sqrt().recip(); 3]];
        let d = Block::new("d", [2.5, 2.5, 1.5], [0.13, 0.07, 0.21], diagonal);
        let e = Block::new("e", [2.5, 2.5, 1.5], [0.15, 0.09, 0.23], diagonal);
        for (a, b) in pairs(STRAIGHT).into_iter().skip(1).chain([(d, e)]) {
            let (x, y) = (block(&a).solid(0.25 * scale)?, block(&b).solid(0.25 * scale)?);
            for op in Op::ALL {
                for join in [Blend::Round(0.5 * scale), Blend::Bevel(0.5 * scale, 0.3 * scale)] {
                    out.push((format!("{op:?} {join:?} {}", b.name), op.solid(&x, &y, join)?));
                }
            }
            for r in [0.6, 0.1, -0.6] {
                out.push((format!("offset {r}"), x.clone().offset(r * scale, &o)?));
            }
            out.push(("shell".to_owned(), x.shell(0.6 * scale, &o)?));
        }
        Ok(out)
    };
    let own = results(1.0)?;
    for ((what, want), (_, got)) in own.iter().zip(results(scale)?) {
        let (t, u) = (want.hermite().topology(), got.hermite().topology());
        for (n, m) in t.leaf_numbers().zip(u.leaf_numbers()) {
            assert_eq!(t.leaf_origin(n)?, u.leaf_origin(m)?, "{what} by {scale}");
            let (x, y) = (want.hermite().signs().leaf(t, n)?, got.hermite().signs().leaf(u, m)?);
            assert!(x == y, "{what} by {scale}: the signs of {n:?}");
        }
        let (x, y) = (placed(want.hermite())?, placed(got.hermite())?);
        assert_eq!(x.len(), y.len(), "{what} by {scale}");
        for (x, y) in x.iter().zip(&y) {
            let near = |a: f32, b: f32| (a - b).abs() < 1e-5;
            let normals = x.3.normal.iter().zip(y.3.normal).all(|(a, b)| near(*a, b));
            let at = format!("{what} by {scale}: {x:?} {y:?}");
            assert!(near(x.3.fraction, y.3.fraction) && normals, "{at}");
        }
    }
    Ok(())
}

/// As [`the_same_scaled`] says, to voxels of 2¹⁶.
#[test]
fn a_solids_data_are_the_same_on_great_voxels() -> Result {
    the_same_scaled(f64::from(1 << 18))
}

/// As [`the_same_scaled`] says, to voxels of 2⁻¹².
#[test]
fn a_solids_data_are_the_same_on_small_voxels() -> Result {
    the_same_scaled(1.0 / 1024.0)
}

/// A blend keeps the operands' crossings where its own term does not give the surface
/// (ARCHITECTURE.md §8.8): there a round union's are the hard union's to the bit, near the
/// round and far from it.
#[test]
fn a_blend_keeps_the_crossings_past_it() -> Result {
    let r = 0.5;
    let (mut kept, mut own) = (0, 0);
    for axes in [STRAIGHT, turned(0.5, 0.3)] {
        // Faces on the lattice's points besides, each inside where its operand has it.
        let on = [([2.0; 3], "a"), ([1.0, 1.0, 3.0], "b")];
        let [a, b] = on.map(|(half, name)| Block::new(name, half, [0.0; 3], axes));
        for (a, b) in pairs(axes).into_iter().chain([(a, b)]) {
            let (x, y) = (a.solid(0.25)?, b.solid(0.25)?);
            let hard = placed(Op::Union.solid(&x, &y, Blend::Hard)?.hermite())?;
            let round = Op::Union.solid(&x, &y, Blend::Round(r))?;
            let of = |c: &(Coord, Axis, usize, Crossing)| (c.0, c.1.index(), c.2);
            let hard: BTreeMap<_, _> = hard.iter().map(|c| (of(c), c.3)).collect();
            for c in placed(round.hermite())? {
                let (o, axis, i, crossing) = c;
                let mut p = [i & 7, i >> 3 & 7, i >> 6].map(|k| i32::try_from(k).unwrap());
                p = [0, 1, 2].map(|k| p[k] + o[k]);
                let mut p = p.map(|k| 0.25 * f64::from(k));
                p[axis.index()] += 0.25 * f64::from(crossing.fraction);
                if a.grown(p, 0.0).0.max(b.grown(p, 0.0).0) < r + 1e-3 {
                    own += 1;
                    continue;
                }
                kept += 1;
                assert_eq!(hard.get(&of(&c)), Some(&crossing), "{}: {c:?}", b.name);
            }
        }
    }
    assert!(kept > 0 && own > 0, "{kept} {own}");
    Ok(())
}

/// A lattice point exactly on a round is on the side of its value, zero, which is outside
/// (ARCHITECTURE.md §8.8): points a voxel from one box and half of one from the other, by a
/// round of 2.5 voxels, whose value is 2.5 − √(1.5² + 2²).
#[test]
fn a_point_on_a_round_is_outside() -> Result {
    let r = 0.625;
    let a = Block::new("a", [2.0; 3], [0.0; 3], STRAIGHT);
    let b = Block::new("b", [1.125, 1.125, 3.0], [0.0; 3], STRAIGHT);
    let s = Op::Union.solid(&a.solid(0.25)?, &b.solid(0.25)?, Blend::Round(r))?;
    let (set, t) = (s.hermite(), s.hermite().topology());
    let mut on = 0;
    for n in t.leaf_numbers() {
        for (v, sign) in t.leaf_voxels(n)?.zip(set.signs().leaf(t, n)?) {
            let p = v.map(|x| 0.25 * f64::from(x));
            let (x, y) = (a.grown(p, 0.0), b.grown(p, 0.0));
            if x.0.max(y.0) < r && joined(x, y, Blend::Round(r)).0 == 0.0 {
                on += 1;
                assert_eq!(*sign, 0, "{v:?}");
            }
        }
    }
    assert!(on > 0, "no point on the round");
    Ok(())
}

/// A shell's normals point out of its wall (ARCHITECTURE.md §8.8) where an edge of the
/// lattice runs along one of the walls' faces and leaves it: the face's normal is square to
/// the edge, whose inside end says nothing of the way it points. Each is that of the face
/// its group names, of two as near either.
#[test]
fn a_shells_normals_leave_the_wall_along_the_lattice() -> Result {
    // On the lattice both ways, no crossing need lie on a face its edge runs along.
    for (x, along) in [(2.0, false), (2.1, true), (2.2, true)] {
        let a = Block::new("a", [x, 2.0, 2.0], [0.0; 3], STRAIGHT);
        let s = a.solid(0.25)?.shell(0.5, &Options::new())?;
        let (mut inner, mut square) = (0, 0);
        for (o, axis, i, c) in placed(s.hermite())? {
            let i = [i & 7, i >> 3 & 7, i >> 6];
            let mut p = [0.0; 3];
            for k in 0..3 {
                p[k] = 0.25 * (f64::from(o[k]) + f64::from(u32::try_from(i[k])?));
            }
            p[axis.index()] += 0.25 * f64::from(c.fraction);
            let hollow = a.grown(p, 0.0).0 < -0.25;
            let name = &s.hermite().group_names()[usize::try_from(c.group)?];
            let faces = (0..3).flat_map(|k| [(k, false), (k, true)]);
            let (face, high) = faces.into_iter().find(|(k, h)| a.face(*k, *h) == *name).unwrap();
            let mut want = [0.0_f32; 3];
            want[face] = if high == hollow { -1.0 } else { 1.0 };
            let near = (0..3).all(|k| (c.normal[k] - want[k]).abs() < 1e-5);
            assert!(near, "{x}: {p:?} along {axis:?}: {c:?} of {name}");
            inner += usize::from(hollow);
            square += usize::from(hollow && face != axis.index());
        }
        assert!(inner > 0 && (square > 0 || !along), "{x}: {inner} {square}");
    }
    Ok(())
}
