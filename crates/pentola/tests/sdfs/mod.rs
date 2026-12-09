//! SDFs the tests build by hand: metadata marked as the convention, grids of given leaves,
//! tiles and values, and the volume a closed mesh encloses.

use brodo::grid::Grid;
use brodo::meta::{GridMeta, SDF_KEY, SDF_VERSION};
use brodo::topology::Location;
use brodo::tree::{Coord, TileLevel};
use colino::mesh::Mesh;

pub type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Metadata of voxel size `h` moved by `at`, marked as the SDF convention.
pub fn meta(h: f64, at: [f64; 3]) -> GridMeta {
    let mut m = GridMeta::new("sdf", [h; 3], "mm").unwrap();
    for (row, t) in m.transform.iter_mut().zip(at) {
        row[3] = t;
    }
    m.extra.insert(SDF_KEY.to_owned(), SDF_VERSION.to_owned());
    m
}

/// A grid of `background`, leaves at `leaves`, tiles of `-background` at the levels and
/// places `tiles` gives, and the voxels `set` given their values.
pub fn grid(
    background: f32,
    leaves: &[Coord],
    tiles: &[(TileLevel, Coord)],
    set: &[(Coord, f32)],
) -> Result<Grid<f32>> {
    let mut g = Grid::new(background);
    g.edit(|e| {
        leaves.iter().try_for_each(|o| e.activate(*o).map(|_| ()))?;
        tiles.iter().try_for_each(|(level, o)| e.add_tile(*level, *o))
    })?;
    for (_, o) in tiles {
        let Location::Tile(n, _) = g.topology().locate(*o) else { panic!("no tile at {o:?}") };
        g.set_tile(n, -background)?;
    }
    for (v, value) in set {
        let Location::Leaf(n) = g.topology().locate(*v) else { panic!("no leaf at {v:?}") };
        let voxels: Vec<Coord> = g.topology().leaf_voxels(n)?.collect();
        let at = voxels.iter().position(|w| w == v).unwrap();
        g.leaf_mut(n)?[at] = *value;
    }
    Ok(g)
}

/// The volume a closed mesh encloses, positive when its triangles turn counter-clockwise
/// seen from outside: the sum of each triangle's tetrahedron with the origin.
pub fn volume(m: &Mesh) -> f64 {
    let p = |i: u32| m.vertices[usize::try_from(i).unwrap()];
    m.triangles
        .iter()
        .map(|&[a, b, c]| {
            let [a, b, c] = [p(a), p(b), p(c)];
            a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                + a[2] * (b[0] * c[1] - b[1] * c[0])
        })
        .sum::<f64>()
        / 6.0
}
