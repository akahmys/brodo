//! How near a result's Hermite data and mesh come to the same made directly.

use std::collections::BTreeSet;

use brodo::hermite::Hermite;
use brodo::tree::Axis;
use colino::bvh::Bvh;
use colino::intersect::crossing;
use colino::mesh::Mesh;
use pentola::nearest::Nearest;

use crate::Result;
use crate::shapes::{Solid, V, dot};

/// A set against the direct one, edge by edge of their one topology.
#[derive(Default, Clone, Copy)]
pub struct Data {
    pub crossings: u64,
    /// Points whose signs differ, and how far from the surface the farthest lies.
    pub signs: u64,
    pub depth: f64,
    /// Edges both cross, how far apart, and those more than 0.01 voxel apart.
    pub both: u64,
    pub apart: f64,
    pub sum: f64,
    pub far: u64,
    /// The largest angle between the normals, in degrees, and the edges more than 5° apart.
    pub angle: f64,
    pub turned: u64,
    /// Edges whose group differs where one face alone is nearest.
    pub groups: u64,
}

impl Data {
    pub fn join(&mut self, o: Data) {
        self.crossings += o.crossings;
        self.signs += o.signs;
        self.depth = self.depth.max(o.depth);
        self.both += o.both;
        self.apart = self.apart.max(o.apart);
        self.sum += o.sum;
        self.far += o.far;
        self.angle = self.angle.max(o.angle);
        self.turned += o.turned;
        self.groups += o.groups;
    }
}

fn name(set: &Hermite, g: u32) -> &str {
    set.group_names().get(g as usize).map_or("", String::as_str)
}

pub fn data(set: &Hermite, direct: &Hermite, solid: &Solid) -> Result<Data> {
    let t = direct.topology();
    let mut out = Data { crossings: set.crossings().len() as u64, ..Data::default() };
    for n in t.leaf_numbers() {
        let (a, b) = (set.signs().leaf(t, n)?, direct.signs().leaf(t, n)?);
        for (i, v) in t.leaf_voxels(n)?.enumerate() {
            let p = v.map(f64::from);
            if a[i] != b[i] {
                out.signs += 1;
                out.depth = out.depth.max(solid.at(p).d.abs());
            }
            for (axis, ax) in Axis::ALL.into_iter().enumerate() {
                let (Some(c), Some(d)) = (set.crossings().get(n, ax, i), direct.crossings().get(n, ax, i)) else {
                    continue;
                };
                if a[i] != b[i] {
                    continue;
                }
                out.both += 1;
                let apart = f64::from((c.fraction - d.fraction).abs());
                out.apart = out.apart.max(apart);
                out.sum += apart;
                out.far += u64::from(apart > 0.01);
                let (m, k) = (c.normal.map(f64::from), d.normal.map(f64::from));
                let angle = dot(m, k).clamp(-1.0, 1.0).acos().to_degrees();
                out.angle = out.angle.max(angle);
                out.turned += u64::from(angle > 5.0);
                let mut q = p;
                q[axis] += f64::from(d.fraction);
                out.groups += u64::from(name(set, c.group) != name(direct, d.group) && !solid.at(q).tie);
            }
        }
    }
    Ok(out)
}

/// A mesh against the closed form.
#[derive(Default, Clone, Copy)]
pub struct Shape {
    /// How far the vertices and triangles' middles lie off the surface.
    pub off: f64,
    pub mean: f64,
    /// How far the solid's sharp edges lie from the mesh.
    pub edge: f64,
    pub edge_mean: f64,
    pub edge_points: u64,
    /// Pairs of triangles, of no common vertex, that cross.
    pub crossed: u64,
}

pub fn shape(m: &Mesh, solid: &Solid, edges: &[V]) -> Result<Shape> {
    let mut out = Shape { edge_points: edges.len() as u64, ..Shape::default() };
    let corners = |t: &[u32; 3]| t.map(|i| m.vertices[i as usize]);
    let middles = m.triangles.iter().map(|t| {
        let [a, b, c] = corners(t);
        [0, 1, 2].map(|k| (a[k] + b[k] + c[k]) / 3.0)
    });
    let mut n = 0.0;
    for p in m.vertices.iter().copied().chain(middles) {
        let d = solid.at(p).d.abs();
        out.off = out.off.max(d);
        out.mean += d;
        n += 1.0;
    }
    out.mean /= n;
    let near = Nearest::new(m)?;
    for &p in edges {
        let d = near.nearest(p).map_or(f64::INFINITY, |f| f.distance);
        out.edge = out.edge.max(d);
        out.edge_mean += d / edges.len() as f64;
    }
    let bvh = Bvh::new(m)?;
    let mut pairs = BTreeSet::new();
    for (i, t) in m.triangles.iter().enumerate() {
        let q = corners(t);
        for k in 0..3 {
            let (a, b) = (q[k], q[(k + 1) % 3]);
            for j in bvh.near_segment(a, b) {
                let o = &m.triangles[j as usize];
                if o.iter().any(|x| t.contains(x)) {
                    continue;
                }
                if crossing(a, b, corners(o)).is_some() {
                    pairs.insert((i.min(j as usize), i.max(j as usize)));
                }
            }
        }
    }
    out.crossed = pairs.len() as u64;
    Ok(out)
}
