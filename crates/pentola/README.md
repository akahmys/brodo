# pentola

Topology analysis and morphology on `brodo`'s sparse volumes, and a report of how a
`colino` conversion may have changed a mesh's shape, in pure Rust. ARCHITECTURE.md §8
says what each gives.

- **Topology analysis** (`analysis`): connected-component labelling (`label`), flood fill
  (`flood_fill`), and the Euler characteristic (`euler`), under 6- or 26-connectivity,
  tiles and the background included.
- **Morphology** (`morphology`): dilation and erosion of a topology on whole leaves
  (`dilate`, `erode`), returning the new topology and its `Remap`, and of field values by
  a max or min filter (`dilate_values`, `erode_values`).
- **Signed distance fields** (`sdf`, `contour`): a grid by brodo's SDF convention, such
  as a `colino` conversion, as an `Sdf`, and its zero set as a mesh by surface nets
  (`surface_nets`); Booleans of two, hard, blended by a rolling ball or chamfered
  (`csg`); Hermite data's surface by Dual Contouring, its sharp edges kept
  (`dual_contour`), repaired or, by `dual_contour_with`, not, and across levels of grids
  (`dual_contour_levels`); and offsets, openings,
  closings and shells, by the distance to that surface when Hermite data is given and to
  the surface nets otherwise, or to a mesh of your own (`offset`), and the search for a
  mesh's nearest point they use (`nearest`); an SDF and its Hermite data taken through
  Booleans, offsets, openings, closings and shells together, sharp edges and named faces
  kept (`solid`); its volume, centroid, inertia and area (`mass`), and its closed voids
  (`voids`).
- **The topology report** (`report`): of a mesh and its conversion, the components,
  tunnels and cavities of the solid and of the space around it; the Euler characteristic
  compared with the input's when the input is closed and manifold; which component each
  point you name lies in; and the places thinner, or gaps narrower, than two voxels, a hole
  closed or a wall opened there.

| Feature | Default | Gives |
| :--- | :--- | :--- |
| `serde` | off | the report serialisable with serde |

## Example

A solid ball in two leaves, its connected components and Euler characteristic counted:

```rust
use brodo::field::Field;
use brodo::topology::Topology;
use pentola::analysis::{Connectivity, euler, label};

let empty = Topology::new();
let mut edit = empty.edit();
edit.activate([0, 0, 0])?;
edit.activate([8, 0, 0])?;
let (t, _remap) = edit.commit()?;

let mut solid = Field::new(&t, 0_u8);
for n in t.leaf_numbers() {
    let voxels: Vec<_> = t.leaf_voxels(n)?.collect();
    for (value, v) in solid.leaf_mut(&t, n)?.iter_mut().zip(voxels) {
        let d2 = (v[0] - 8).pow(2) + (v[1] - 4).pow(2) + (v[2] - 4).pow(2);
        *value = u8::from(d2 <= 25);
    }
}
let inside = |x: u8| x == 1;
assert_eq!(label(&t, &solid, inside, Connectivity::TwentySix)?.count(), 1);
assert_eq!(euler(&t, &solid, inside, Connectivity::TwentySix)?, 1);
# Ok::<(), Box<dyn std::error::Error>>(())
```

An octahedron converted by `colino`, and its report checked:

```rust
use colino::convert::{Options, convert};
use colino::mesh::Mesh;
use pentola::report::{Place, report};

// An octahedron, its faces turned outward.
let v = vec![
    [10.0, 0.0, 0.0], [-10.0, 0.0, 0.0], [0.0, 10.0, 0.0],
    [0.0, -10.0, 0.0], [0.0, 0.0, 10.0], [0.0, 0.0, -10.0],
];
let t = vec![
    [0, 2, 4], [2, 1, 4], [1, 3, 4], [3, 0, 4], [2, 0, 5], [1, 2, 5], [3, 1, 5], [0, 3, 5],
];
let mesh = Mesh::new(v, t);
let options = Options::new(0.5).with_unit(Some("millimeter".into()));
let converted = convert(&mesh, &options)?;

let points = [("centre".to_string(), [0.1, 0.2, 0.3]), ("far".to_string(), [30.0, 0.0, 0.0])];
// One solid piece with no tunnel or cavity, its Euler characteristic as the mesh's, and
// the first point inside it.
let r = report(&mesh, &converted, &points)?;
assert_eq!((r.solid.components, r.solid.tunnels, r.solid.cavities), (1, 0, 0));
assert_eq!(r.euler_change, Some(0));
assert_eq!(r.regions[0].place, Place::Solid);
# Ok::<(), Box<dyn std::error::Error>>(())
```

The examples convert a torus, checked against its exact distance, and a vented box whose
vent closes at a coarser voxel size. Each writes a slice as PNG and its report to
`out/examples/pentola/`:

```bash
cargo run -p pentola --example torus
cargo run -p pentola --example vent
```

Given a mesh file of your own and a voxel size in its unit, the torus example converts
that file instead:

```bash
cargo run -p pentola --example torus -- part.stl 0.5
```

Licensed under either of MIT or Apache-2.0, at your option.
