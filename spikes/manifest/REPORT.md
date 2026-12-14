# Spike: the size of a leaf's table of neighbours (issue 34)

Run at `5b809bc3218b`: `git worktree add <dir> 5b809bc3218b` gives back its code as it ran
(PLANNING.md §3).

Measured on 2026-12-13 on an Apple M5, with the toolchain of `rust-toolchain.toml`.
Reproduce from this directory:

```bash
cargo build --release
./target/release/manifest-spike > output.txt
```

## Question

A topology keeps, for each leaf, what lies one leaf away in each of 26 directions, as a
`Location` (ADR-0014). How large is a `Location`, and how much of a topology's memory is
that table?

## What is measured

A counting global allocator gives the heap a committed topology holds, less what was held
before it was made: its tree, leaf origins, numbering, tiles and the table. The table's
share is 26 × `size_of::<Location>()` over its bytes a leaf, and the smaller row's
topology the rest with 112 bytes a leaf instead. Shapes: spheres' bands, |φ| < 3
voxels, of R = 80 and 250; a plate one leaf thick, 256 × 256 leaves; solid blocks of 32³
and 64³ leaves.

## Results

From `output.txt`: a `Location` is 8 bytes, so the table is 208 bytes a leaf.

| Shape | Leaves | Topology, bytes a leaf | The table's share | With the smaller row, bytes a leaf | Saved |
| :--- | ---: | ---: | ---: | ---: | ---: |
| sphere R=80 | 2552 | 296.2 | 70 % | 200 | 32 % |
| sphere R=250 | 25528 | 259.7 | 80 % | 164 | 37 % |
| plate 256×256 | 65536 | 248.8 | 84 % | 153 | 39 % |
| block 32³ | 32768 | 244.6 | 85 % | 149 | 39 % |
| block 64³ | 262144 | 244.3 | 85 % | 148 | 39 % |

- The table is 70 to 85 % of a topology's memory, the rest 36 to 88 bytes a leaf.
- Beside one `f32` field, 2048 bytes a leaf, the table is 8.9 to 9.1 % of the two.

## What a smaller table could be

A `Location` is a number and what it numbers: a leaf, a tile, or the background, a tile's
level being its tile's, which the topology already holds by tile number. Kept as 26
numbers of 4 bytes and the 26 kinds in 2 bits each, a `u64` of 8 bytes, a row is 112
bytes, and a topology 148 to 200 bytes a leaf, 32 to 39 % less on these shapes, the last
two columns above. No number stands for absence (CODING.md Rule 5): a background
neighbour is told by its kind, and its number never read. `neighbours` could then no
longer lend a `&[Location; 26]`; it would make the row, finding each tile's level by its
number.

## Conclusion

The table is most of a topology's memory. Its encoding, and what `neighbours` returns, are
for ADR-0014's amendment; the speed of gather and of the Euler characteristic, which read
the table, is then held to their benchmark baselines.
