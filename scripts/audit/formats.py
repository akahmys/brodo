#!/usr/bin/env python3
"""A reader of brodo's files written from docs/formats.md alone (ADR-0037).

    formats.py [--brief] [--region I X0 Y0 Z0 X1 Y1 Z1] FILE...
    formats.py --patch FILE [--region I X0 Y0 Z0 X1 Y1 Z1] < PATCHES

For each file it prints `file PATH`, then either `refused REASON` or what it read: the
grids, each with its metadata, background, leaves, some of their voxels found as §2.4
says, and tiles, then the verdict of each Hermite set, set of levels and Hermite set on
levels, and `end`; for an OpenVDB file, §9, each grid's metadata, transform, background,
leaves, their values in brodo's order, and tiles. With `--brief`, a read file prints
`accepted` in place of its grids.
With `--region`, an archive's grid I is read through the box of voxels X0 Y0 Z0 to X1 Y1 Z1
as §8.6 says, printing each leaf meeting it, `leaf N X Y Z`, and each voxel in it, z
slowest, `voxel X Y Z VALUE`, or `accepted` with `--brief`.
With `--patch`, each line of standard input, a byte offset and a `u32` in hexadecimal,
gives a copy of FILE with that word replaced, read as `--brief` reads, named
`FILE@OFFSET=VALUE`.
`crates/brodo/tests/format_document.rs` compares the output with what the crates read.
Section numbers below are the document's. Each format is read by its own file in `reader/`.
"""

import struct
import sys
from pathlib import Path

# Run as `python3 -I`, which leaves the script's own directory out; and nothing is written
# beside the scripts.
sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.dont_write_bytecode = True

from reader.common import Refused  # noqa: E402
from reader.grid import Grid  # noqa: E402
from reader.cache import cache  # noqa: E402
from reader.archive import archive, region  # noqa: E402
from reader.vdb import vdb  # noqa: E402
from reader.hermite import hermite, sets_of  # noqa: E402
from reader.levels import L, levels  # noqa: E402
from reader.hermite_levels import HL, hermite_levels  # noqa: E402


def dump_vdb(name, kind, g):
    print("vdb", name.hex() or "-", kind.decode())
    for k, t, v in g["meta"]:
        print("meta", k.decode(), t.decode(), v.hex() or "-")
    print("transform", *(x.hex() for x in g["transform"]))
    print("background", g["background"].hex())
    for o, v in g["leaves"]:
        print("leaf", *o, v.hex())
    for level, o, v in g["tiles"]:
        print("tile", level, *o, v.hex())


def verdicts(grids, entries):
    """The verdict of each Hermite set, set of levels and Hermite set on levels, a line each."""
    out = []
    named = lambda key: sorted({dict(m["pairs"]).get(key + b"set") for m, _ in list(grids) + list(entries)} - {None})
    kinds = (("hermite", sets_of(grids, entries), hermite), ("levels", named(L), levels), ("hermite_levels", named(HL), hermite_levels))
    for kind, names, check in kinds:
        for name in names:
            try:
                found = check(grids, name, entries)
                said = found if kind == "levels" else " ".join(n.hex() or "-" for n in found)
                out.append(f"{kind} {name.hex() or '-'} ok {said}")
            except (Refused, struct.error, IndexError, ZeroDivisionError) as e:
                out.append(f"{kind} {name.hex() or '-'} refused {e}")
    return out


def read_region(path, brief, box, b):
    """§8.6: grid `box[0]`'s region `box[1:4]` to `box[4:7]`: its leaves and each voxel's
    value, or `accepted`, or `refused`."""
    print("file", path)
    lo, hi = box[1:4], box[4:7]
    try:
        g, leaves = region(b, box[0], lo, hi)
    except (Refused, struct.error, IndexError) as e:
        print("refused", e)
        print("end")
        return
    if brief:
        print("accepted")
    else:
        for n, o in leaves:
            print("leaf", n, *o)
        for z in range(lo[2], hi[2] + 1):
            for y in range(lo[1], hi[1] + 1):
                for x in range(lo[0], hi[0] + 1):
                    print("voxel", x, y, z, g.get([x, y, z]).hex())
    print("end")


def read(path, brief, b=None, box=None):
    if b is None:
        b = open(path, "rb").read()
    if box is not None:
        read_region(path, brief, box, b)
        return
    print("file", path)
    if b[0:8] == struct.pack("<q", 0x56444220):
        try:
            grids = vdb(b)
        except (Refused, struct.error, IndexError) as e:
            print("refused", e)
            return
        for name, kind, g in grids:
            dump_vdb(name, kind, g)
        print("end")
        return
    try:
        entries = []
        if b[0:4] == b"BRDG":
            grids, said = [(None, Grid(b))], []
        else:
            grids = archive(b, entries) if b[0:4] == b"BRDA" else cache(b, entries)
            said = verdicts(grids, entries)
    except (Refused, struct.error, IndexError) as e:
        print("refused", e)
        return
    if brief:
        print("accepted")
    else:
        for i, (m, g) in enumerate(grids):
            dump(i, m, g)
    for v in said:
        print(v)
    print("end")


def dump(i, m, g):
    print("grid", i, g.code)
    if m is not None:
        print("name", m["name"].hex() or "-")
        print("unit", m["unit"].hex())
        print("voxel_size", *(x.hex() for x in m["voxel_size"]))
        print("transform", *(x.hex() for x in m["transform"]))
        print("bounds", *(m["bounds"] if m["bounds"] else ["empty"]))
        for k, v in m["pairs"]:
            print("pair", k.hex(), v.hex() or "-")
    print("background", g.background.hex())
    leaves, tiles = g.regions()
    for n, o in enumerate(leaves):
        print("leaf", *(o if o else ["unreached"]), g.leaf(n).hex())
        for i in (1, 8, 64, 83, 511) if o else ():
            v = [o[0] + i % 8, o[1] + i // 8 % 8, o[2] + i // 64]
            print("voxel", *v, g.get(v).hex())
    for level, o, t in tiles:
        print("tile", level, *o, g.tile(t).hex())


if __name__ == "__main__":
    args = sys.argv[1:]
    box = None
    if "--region" in args:
        at = args.index("--region")
        box = [int(w) for w in args[at + 1 : at + 8]]
        args = args[:at] + args[at + 8 :]
    if args[:1] == ["--patch"]:
        base = open(args[1], "rb").read()
        for line in sys.stdin:
            offset, value = line.split()
            at, word = int(offset), int(value, 16)
            b = base[:at] + struct.pack("<I", word) + base[at + 4 :]
            read(f"{args[1]}@{offset}={value}", True, b, box)
    else:
        brief = "--brief" in args
        for path in (a for a in args if a != "--brief"):
            read(path, brief, None, box)
