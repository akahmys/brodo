# colino

Converts triangle meshes into narrow-band signed distance fields on
[brodo](https://github.com/akahmys/brodo)'s sparse volumes, and into Hermite data. It is
the way meshes come into brodo's volumes; `pentola` reports how a conversion may have
changed the shape. ARCHITECTURE.md §5 says what a conversion gives.

- **Reading**: binary and ASCII STL, Wavefront OBJ and 3MF, each into a `Mesh`, under
  the `Limits` you set on triangles, vertices and bytes, so that an untrusted file cannot
  exhaust memory. A mesh from elsewhere, a CAD kernel's triangulation say, is built as a
  `Mesh` directly; its `groups` and `group_names` carry the faces' names into the Hermite
  data.
- **Converting**: `convert` with `Options`, chiefly the voxel size in the mesh's unit and
  the band's half-width in voxels (`with_band`). It gives the topology, the distances
  (negative inside, in the mesh's unit) and the grid's metadata. Inside and outside are
  told by the generalised winding number, which holds where parts pass into each other or
  walls are doubled, approximate by default or exact (`with_accuracy`); or, for a mesh
  whose triangles face either way at random, by counting crossings
  (`with_sign(Sign::Parity)`).
- **Writing**: a `Mesh` as binary STL (`colino::stl::to_bytes`, `write`), such as one
  made from a grid's surface.
- **Hermite data**: where the mesh crosses each voxel edge, with its normal and the
  triangle's group, beside the signs at the corners, in brodo's format
  (`colino::hermite`).
- **A region alone**: the leaves you name converted, distances and Hermite data, at a finer
  voxel size than the rest, for a level of brodo's levels of grids, with the same values as
  the whole's. A `Source` holds the mesh's search tree, built once for every level
  (`colino::region`).

Features, each a part a user may leave out or opt into:

| Feature | Default | Gives |
| :--- | :--- | :--- |
| `stl` | on | reading STL, and writing binary STL |
| `obj` | on | reading OBJ |
| `threemf` | on | reading 3MF, with its ZIP and XML parsing |

## Example

An octahedron read from OBJ text and converted, its distances checked:

```rust
use colino::convert::{Options, convert};
use colino::mesh::Limits;

// An octahedron, its faces turned outward, as OBJ text.
let obj = b"v 10 0 0\nv -10 0 0\nv 0 10 0\nv 0 -10 0\nv 0 0 10\nv 0 0 -10\n\
            f 1 3 5\nf 3 2 5\nf 2 4 5\nf 4 1 5\nf 3 1 6\nf 2 3 6\nf 4 2 6\nf 1 4 6\n";
// At most 2²⁰ triangles, 2²⁰ vertices and 64 MiB read.
let limits = Limits::new(1 << 20, 1 << 20, 1 << 26);
let mesh = colino::obj::from_bytes(obj, &limits)?;

// Voxels of 0.5 in the mesh's unit; OBJ states none, so the grid is told its own.
let options = Options::new(0.5).with_unit(Some("millimeter".into()));
let converted = convert(&mesh, &options)?;

// The voxel [18, 0, 0], its centre at (9.25, 0.25, 0.25), lies 0.25/√3 inside the face
// x + y + z = 10.
let d = converted.field.value_at(&converted.topology, [18, 0, 0])?;
assert!((d + 0.25 / 3f32.sqrt()).abs() < 1e-5);
// The origin's voxel lies beyond the band inside, at the band's half-width of 3 voxels.
assert_eq!(converted.field.value_at(&converted.topology, [0, 0, 0])?, -1.5);
# Ok::<(), Box<dyn std::error::Error>>(())
```

The examples, a torus checked against its exact distance and a vented box whose vent
closes at a coarser voxel size, are `pentola`'s, since they report on the conversion.

It is written by a human, its owner, together with AI coding agents, chiefly Claude Code
and Antigravity in support: the owner decides and approves, the agents write under the
repository's rules, and every change passes the same checks and tests (the repository's
README says more).

Issues are welcome at <https://github.com/akahmys/brodo/issues>, a bug with the steps
that show it or a request. Pull requests are not accepted: code written elsewhere cannot
be shown free of copyleft sources, so fixes are written here from issues.

Licensed under either of MIT or Apache-2.0, at your option.
