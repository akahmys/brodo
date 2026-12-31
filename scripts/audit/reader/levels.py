"""A set of levels (§11).

Part of `formats.py`, the reader written from docs/formats.md alone, whose section numbers
these are.
"""

import struct

from reader.common import need

L = b"brodo.levels."


def plain(pairs, key, prefix=L):
    """§11.1: a number in decimal with no leading zero."""
    text = pairs.get(prefix + key, b"")
    need(text.isdigit() and len(text) <= 20 and str(int(text)).encode() == text, "levels number")
    return int(text)


def levels(grids, name, entries):
    """§11.2: checks the set of levels `name`; returns how many it has."""
    ours = lambda all_: [(dict(m["pairs"]), m, x) for m, x in all_ if dict(m["pairs"]).get(L + b"set") == name]
    own, masks = ours(grids), ours(entries)
    for kind, key in ((own, b"level"), (masks, b"count")):
        for pairs, _, _ in kind:
            need(pairs.get(L + b"version") == b"1", "levels version")
            need({k for k in pairs if k.startswith(L)} == {L + b"version", L + b"set", L + key}, "levels key")
    need(len(masks) == 1, "levels masks")
    pairs, _, data = masks[0]
    count = plain(pairs, b"count")
    by_level = {}
    for pairs, m, g in own:
        by_level.setdefault(plain(pairs, b"level"), []).append((m, g))
    need(count >= 1 and len(by_level) == count and max(by_level) == count - 1, "levels missing")
    regions, place = [], None
    for l in range(count):
        found = None
        for m, g in by_level[l]:
            leaves, tiles = g.regions()
            need(None not in leaves, "leaf unreached")
            shape = leaves, [(level, o) for level, o, _ in sorted(tiles, key=lambda t: t[2])]
            need(found in (None, shape), "levels topology")
            found = shape
            here = m["unit"], m["voxel_size"], m["transform"]
            need(place in (None, here), "levels spacing")
            place = here
        need(l == 0 or not found[1], "levels tile")
        regions.append({tuple(o): n for n, o in enumerate(found[0])})
        half = lambda x: struct.pack("<d", struct.unpack("<d", x)[0] * 0.5)
        unit, size, rows = place
        place = unit, [half(x) for x in size], [x if i % 4 == 3 else half(x) for i, x in enumerate(rows)]
    need(len(data) == sum(len(r) for r in regions[:-1]), "levels length")
    at = 0
    for above, fine in zip(regions, regions[1:]):
        over = set()
        for o, n in above.items():
            mask = data[at + n]
            need(mask == 0 or all(-(2 ** 30) <= c < 2 ** 30 for c in o), "levels range")
            over |= {tuple(2 * (o[a] + 4 * (k >> a & 1)) for a in range(3)) for k in range(8) if mask >> k & 1}
        for f in fine:
            need(any(tuple(f[a] - 8 * (k >> a & 1) for a in range(3)) in over for k in range(8)), "levels leaf")
        at += len(above)
    return count
