use brodo::tree::Axis;
use colino::convert::{Options, convert};
use colino::mesh::Mesh;

use super::*;
use crate::offset::{self, offset};
use crate::sdf::world;
use colino::hermite::hermite;

/// The box from `lo` to `hi` along each of `turn`'s rows, about the origin, its
/// triangles counter-clockwise seen from outside.
fn cuboid(lo: f64, hi: f64, turn: [[f64; 3]; 3]) -> Mesh {
    let corner = |k: usize| {
        let u = [0, 1, 2].map(|a| if k >> a & 1 == 0 { lo } else { hi });
        [0, 1, 2].map(|j| (0..3).map(|i| turn[i][j] * u[i]).sum())
    };
    let triangles = vec![
        [0, 2, 1],
        [1, 2, 3],
        [4, 5, 6],
        [5, 7, 6],
        [0, 1, 4],
        [1, 5, 4],
        [2, 6, 3],
        [3, 6, 7],
        [0, 4, 2],
        [2, 4, 6],
        [1, 3, 5],
        [3, 7, 5],
    ];
    Mesh::new((0..8).map(corner).collect(), triangles).with_unit(Some("mm".to_owned()))
}

/// A turn by `a` about z, then by `b` about x: its rows are the box's axes.
fn turn(a: f64, b: f64) -> [[f64; 3]; 3] {
    let (s, c) = (a.sin(), a.cos());
    let (s2, c2) = (b.sin(), b.cos());
    [[c, s * c2, s * s2], [-s, c * c2, c * s2], [0.0, -s2, c2]]
}

/// `mesh` converted and offset by `r`, and the Hermite data rebuilt of it.
fn moved(mesh: &Mesh, r: f64) -> (Sdf, Hermite) {
    let c = convert(mesh, &Options::new(0.5)).unwrap();
    let own = hermite(mesh, &c).unwrap().set;
    let sdf = Sdf::from_converted(c).unwrap();
    let near = Surface::new(&own, sdf.meta()).unwrap();
    let sdf = offset(sdf, Some(&own), r, &offset::Options::new()).unwrap();
    let set = rebuilt(&sdf, &own, &near, r).unwrap();
    (sdf, set)
}

/// The Hermite data an opening rebuilds between its offsets, held to what the opening
/// promises of it (ARCHITECTURE.md §8.6, §8.8): a box from 0.13 to 4.07 along its axes, as
/// the lattice's and turned, offset by −0.6 is the box from 0.73 to 3.47, so each
/// lattice point is inside where it lies within that box, and a box from 0 to 4 offset
/// by −0.5 has lattice points on its faces, outside where s·d − r is 0, each crossing
/// lies on it
/// within an `f32`'s rounding, and its normal is the line from the
/// mesh's nearest point, on the nearest face, turned along its edge out of the inside
/// end.
#[test]
fn an_inward_offsets_hermite_data_is_the_smaller_boxs() {
    let identity = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let cases = [
        (0.13, 4.07, -0.6, identity),
        (0.13, 4.07, -0.6, turn(0.5, 0.3)),
        (0.0, 4.0, -0.5, identity),
    ];
    for (lo, hi, r, rows) in cases {
        let mesh = cuboid(lo, hi, rows);
        let (sdf, set) = moved(&mesh, r);
        let t = set.topology();
        let transform = sdf.meta().transform;
        let at = |v: Coord| world(&transform, v.map(f64::from));
        // A point along the box's axes.
        let local = |p: [f64; 3]| rows.map(|row| (0..3).map(|j| row[j] * p[j]).sum::<f64>());
        let within = |p: [f64; 3]| local(p).iter().all(|x| lo - r < *x && *x < hi + r);
        let (mut points, mut crossings, mut slanted) = (0, 0, 0);
        for n in t.leaf_numbers() {
            let signs = set.signs().leaf(t, n).unwrap();
            for (i, v) in t.leaf_voxels(n).unwrap().enumerate() {
                let inside = signs[i] == 1;
                assert_eq!(inside, within(at(v)), "{v:?}");
                points += usize::from(inside);
                for (k, axis) in Axis::ALL.into_iter().enumerate() {
                    let Some(c) = set.crossings().get(n, axis, i) else { continue };
                    crossings += 1;
                    let mut w = v;
                    w[k] += 1;
                    let (a, b) = (at(v), at(w));
                    let f = f64::from(c.fraction);
                    let u = local([0, 1, 2].map(|j| a[j] + f * (b[j] - a[j])));
                    // The depth to the box's nearest face, and that face's way out.
                    let (depth, (face, out)) = (0..3)
                        .flat_map(|j| [(u[j] - lo, (j, -1.0)), (hi - u[j], (j, 1.0))])
                        .fold((f64::INFINITY, (0, 0.0)), |m, x| if x.0 < m.0 { x } else { m });
                    assert!((depth + r).abs() < 1e-6, "{v:?} {k}: depth {depth}");
                    // Along the face's line, out of the inside end.
                    let mut want = rows[face].map(|x| out * x);
                    if (inside && want[k] < 0.0) || (!inside && want[k] > 0.0) {
                        want = want.map(|x| -x);
                    }
                    slanted += usize::from(want[k].abs() < 0.99);
                    let got = c.normal.map(f64::from);
                    let near = (0..3).all(|j| (got[j] - want[j]).abs() < 1e-6);
                    assert!(near, "{v:?} {k}: {got:?} {want:?}");
                }
            }
        }
        assert!(points > 0 && crossings > 0, "{points} {crossings}");
        assert!(rows == identity || slanted > 0, "no normal slanted to its edge");
    }
}
