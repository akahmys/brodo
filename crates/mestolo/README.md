# mestolo

A command that looks inside [brodo](https://github.com/akahmys/brodo)'s files, for
someone who receives a cache file, an archive or a `.vdb` and writes no Rust. It needs no
GPU and no window. ARCHITECTURE.md §6.3 says what each command gives.

```bash
cargo install mestolo

mestolo info grids.cache                                   # what the file holds
mestolo slice grids.cache --grid sdf --axis z --at 0 -o z0.png
mestolo slice grids.cache --grid v --component magnitude --range 0,2 --axis z --at 0 -o v.png
mestolo convert grids.cache -o grids.vdb                   # for Blender, Houdini
mestolo convert grids.cache --grid sdf -o sdf.vtu          # for ParaView
mestolo convert grids.vdb --as archive -o grids.archive     # brodo's compressed archive
mestolo convert grids.vdb --as archive --encoding binary16 -o small.archive
mestolo convert grids.cache --as cache --format-version 2 -o old.cache  # for brodo before 3.0.0
cat grids.archive | mestolo info -                          # read from a pipe
mestolo convert grids.cache --as archive -o - | ssh host 'cat > grids.archive'
```

- A file's kind is told by its first bytes, not its name, and it is read whole within
  `--limit` bytes, 4 GiB unless given, which bounds the file and what reading and thawing
  its leaves and tiles make; its nodes make about twice the bytes they take in the file.
- Every string the file holds is written quoted and escaped, so that none can move your
  terminal.
- `--grid` names the grid where a file holds more than one.
- A file already at the output's path is refused unless `--force` is given.
- `-` as the input reads standard input, and `-o -` writes to standard output, `convert`
  then needing `--as`; a file named `-` is `./-`. A pipe or a device is read as a file is.
- `convert` writes the format `--as` names, `vdb`, `vtu`, `cache` or `archive`, or else
  the one the output's name ends in, `.vdb` or `.vtu`. `--skip-unsupported` leaves out,
  and names, the grids `.vdb` cannot hold and a `.vdb`'s grids brodo does not read,
  rather than refusing them, and is refused with `.vtu` alone. `--encoding
  exact|binary16|8bit`, with `--as archive` alone, stores the values of every grid of
  `f32`, `f64`, `[f32; 3]` or `[f64; 3]` so, `exact` unless given; other grids and entries
  of bytes are stored exact, and a grid holding a value the encoding cannot hold is
  refused. `--format-version 2|3`, with `--as cache` or `--as archive`, writes that
  format version, 3 unless given: 2 for a reader of brodo before 3.0.0. `info` writes a
  cache file's or an archive's version.
- `slice` draws a scalar grid, or by `--component x|y|z|magnitude` a component of a vector
  grid; `--range <min>,<max>` fixes its colours' range, so that slices of several files
  are drawn to one scale, and `--region <u0>,<v0>,<u1>,<v1>` draws a part of the plane,
  in its two other voxel coordinates.
- `mestolo help <command>`, or `-h` among a command's arguments, writes that command's
  usage, and `help` refuses a name that is no command's; `mestolo --version` the version,
  and refuses any argument after it.
- A command line refused, none given among them, exits with status 2, a command failing
  with 1.

## As a library

The program is a thin user of the library, which runs a command line into any two
writers, one for its output and one for what `convert` names beside a file written to the
first.
Its promises are `run`, `USAGE`, `args` and `error`, as semantic versioning holds them; the
command's other parts are public for its tests alone, hidden from its documentation, and
promise nothing:

```rust
use mestolo::args::{Command, parse};

let command = parse(["help"].map(std::ffi::OsString::from)).unwrap();
assert_eq!(command, Command::Help);
let mut out = Vec::new();
mestolo::run(&command, &mut out, &mut std::io::sink()).unwrap();
assert!(out.starts_with(b"usage: mestolo"));
```
