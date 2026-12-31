<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/logo/brodo-logo-dark.svg">
  <img alt="brodo: Block-sparse Rust Occupancy Data Objects" src="docs/logo/brodo-logo-light.svg" width="410">
</picture>

# brodo

Sparse 3D volumes in pure Rust. Store fields over the voxels that matter rather than a
whole box, edit where they lie, and save them to files you can read back in place, map
from disk, compress, or open in OpenVDB tools. Turn triangle meshes into signed distance
fields, and find out whether the voxelisation changed the shape's topology.

- **[brodo](crates/brodo/README.md)**: the sparse tree, in the style of VDB, with many
  fields sharing one topology; its own file formats and OpenVDB's `.vdb`; Hermite data; levels of
  grids, the finer laid where a coarse one is not enough; and a slice as PNG
  or a field for ParaView, to check a result by eye.
- **[colino](crates/colino/README.md)**: reads STL, OBJ and 3MF meshes, converts them to
  narrow-band signed distance fields and Hermite data on brodo's tree, and writes a mesh as
  binary STL.
- **[pentola](crates/pentola/README.md)**: operations on signed distance fields on brodo's
  tree: Booleans, offsets, openings, closings and shells, a surface as a mesh by surface
  nets or Dual Contouring, and mass properties; connected components, the Euler
  characteristic, dilation and erosion; and a report of the holes, cavities, thin walls
  and narrow gaps a conversion may have closed or opened.
- **[mestolo](crates/mestolo/README.md)**: a command that shows what a cache file, an
  archive or a `.vdb` holds, draws a slice of a grid as PNG, and converts grids to `.vdb`
  or `.vtu`, for someone who writes no Rust.

Each crate's README has an example that runs as a test.

## Using it

Depend on the crates from crates.io:

```toml
[dependencies]
brodo = "3"
colino = "3"
pentola = "3"
```

- A type of your own that a field holds implements `brodo::field::Value`, which asks only
  `Copy`, `Send`, `Sync` and a comparison by bits; no dependency's trait is in brodo's API.
- They need Rust 1.98 or later, and build for 64-bit, little-endian targets alone, which
  the frozen layout reads in place. Their tests run on Linux (x86-64), macOS (arm64) and
  Windows (x86-64) after each push.
- They follow semantic versioning: a minor version (1.0 to 1.1) adds and a patch version
  (1.0.0 to 1.0.1) only fixes, and only a major version (1 to 2) breaks what they promise.
  [CHANGELOG.md](CHANGELOG.md) lists what each release changes and anything it breaks.

## Looking inside

A cache file, an archive or a `.vdb` can be looked at without writing Rust:

```bash
cargo install mestolo
mestolo info grids.cache                           # its grids, bounds, values, metadata
mestolo slice grids.cache --grid sdf --axis z --at 0 -o z0.png
mestolo convert grids.cache -o grids.vdb           # every grid but u8 and u32
mestolo convert grids.cache --grid sdf -o sdf.vtu  # one grid, for ParaView
```

What was checked, and what other tools' documentation says:

- **`.vdb`**: brodo's files are read back by OpenVDB 14.0.0's own tools with every value
  the same (ADR-0046). Blender imports `.vdb` files as volume objects, from the Add menu
  or by dragging them in, and Houdini reads and writes them, as their manuals state;
  neither has been tried with brodo's files.
- **`.vtu`**: brodo's files are read back by VTK's Python (ARCHITECTURE.md §6.1).
  ParaView reads VTK's XML unstructured grids, as its reference manual states; it has not
  been tried with brodo's files.

[crates/mestolo/README.md](crates/mestolo/README.md) has the rest of mestolo's options.

## Documentation

- The API reference, on docs.rs:
  [brodo](https://docs.rs/brodo), [colino](https://docs.rs/colino),
  [pentola](https://docs.rs/pentola) and
  [mestolo](https://docs.rs/mestolo).

- What the crates do and promise: [ARCHITECTURE.md](ARCHITECTURE.md), its scope in §1,
  brodo in §4, colino in §5 and pentola in §8.
- The bytes of each file brodo writes, for a reader in another language:
  [docs/formats.md](docs/formats.md).
- Where the work is, and what is planned, a viewer among it:
  [ROADMAP.md](ROADMAP.md).

## How it is written

brodo is written by a human, its owner, together with AI coding agents: chiefly Claude
Code, and Antigravity in support. The owner sets the direction, decides every rule and
design question, and approves each release; the agents write code, tests and documents
under the rules in [AGENTS.md](AGENTS.md). A change from any of them lands only through
the same gate of checks and tests (TESTING.md §4), and each commit Claude Code took part
in names it as a co-author.

## Issues and pull requests

[Issues](https://github.com/akahmys/brodo/issues) are welcome: a bug with the steps that
show it and the result you expected, or a request for something the crates do not do. One
is worked on once the owner labels it `owner-approved`, and is closed by the owner
(AGENTS.md S5). Do not report a vulnerability in a public issue: report it privately, as
[SECURITY.md](SECURITY.md) says.

Pull requests are not accepted, and only collaborators can open one. brodo is MIT or
Apache-2.0, and must hold no code derived from a project under a copyleft licence, not
even by translation or from memory (AGENTS.md S1). Of code written elsewhere, that cannot
be shown, however good the code, so none is taken: a fix is written here from an issue's
steps and expected result, never from code the issue carries (AGENTS.md S5).

## Working on brodo

Contributors, human or agent, start with [AGENTS.md](AGENTS.md). To build and test:

```bash
cargo build --workspace
cargo test --workspace --all-features
```

To set up a clone that can land a change:

1. Install the commit hooks:

   ```bash
   git config core.hooksPath scripts/hooks
   ```

2. Install what the gate needs: `rustup` (it selects the toolchain pinned in
   `rust-toolchain.toml`), `cargo-deny`, `cargo-mutants`, `cargo-nextest`,
   `cargo-semver-checks` and `betterleaks` at the versions `.github/workflows/audit.yml` installs, `python3` and
   `git`; for the fuzzer and Miri, a nightly toolchain, `cargo-fuzz` and the `miri`
   component (TESTING.md §3).
3. Write the personal rules, which match the owner's name and stay outside the repository
   (AUDITING.md §2), at `~/.config/betterleaks/personal.toml` or `$PERSONAL_LEAKS`; and
   the local list of forbidden sources (AGENTS.md S1), one project a line, at
   `~/.config/brodo/forbidden-sources` or `$BRODO_FORBIDDEN_SOURCES`.
4. Run the gate:

   ```bash
   ./scripts/audit/verify_compliance.sh
   ```

## Licence

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your
option.
