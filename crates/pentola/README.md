# pentola

Topology analysis and morphology on `brodo`'s sparse volumes, in pure Rust.

- **Topology analysis** (`analysis`): connected-component labelling (`label`), flood fill
  (`flood_fill`), and the Euler characteristic (`euler`), under 6- or 26-connectivity,
  tiles and the background included.
- **Morphology** (`morphology`): dilation and erosion of a topology on whole leaves
  (`dilate`, `erode`), returning the new topology and its `Remap`, and of field values by
  a max or min filter (`dilate_values`, `erode_values`).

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

Licensed under either of MIT or Apache-2.0, at your option.
