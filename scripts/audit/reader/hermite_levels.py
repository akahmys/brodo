"""A set of Hermite data on levels (§12).

Part of `formats.py`, the reader written from docs/formats.md alone, whose section numbers
these are.
"""

from reader.common import need
from reader.hermite import crossing_check, crossings_of, group_table, hermite_check
from reader.levels import L, levels, plain

HL = b"brodo.hermite_levels."


def hermite_levels(grids, name, entries):
    """§12.2: checks the Hermite set on levels `name`; returns its group table."""
    count = levels(grids, name, entries)
    ours = lambda all_: [(dict(m["pairs"]), x) for m, x in all_ if dict(m["pairs"]).get(HL + b"set") == name]
    every = {HL + b"version", HL + b"set", HL + b"field"}
    signs, data = {}, {}
    for pairs, g in ours(grids):
        need(pairs.get(HL + b"version") == b"1" and pairs.get(HL + b"field") == b"sign", "sign grid's keys")
        need(pairs.get(L + b"set") == name, "sign grid of no level")
        l = plain(pairs, b"level")
        own = {k for k in pairs if k.startswith(HL)} - every
        need(not own or l == 0 and all(k.startswith(HL + b"group.") for k in own), "sign grid's keys")
        need(l not in signs, "two sign grids")
        signs[l] = g
        if l == 0:
            names = group_table(pairs.items(), HL)
    for pairs, x in ours(entries):
        need(pairs.get(HL + b"version") == b"1" and pairs.get(HL + b"field") == b"crossings", "crossings' keys")
        need({k for k in pairs if k.startswith(HL)} == every | {HL + b"level"}, "crossings' keys")
        l = plain(pairs, b"level", HL)
        need(l < count and l not in data, "crossings' level")
        data[l] = x
    need(len(signs) == count and len(data) == count, "a level's part missing")
    signs = [signs[l] for l in range(count)]
    crossings = [crossings_of(signs[l], data[l]) for l in range(count)]
    hermite_check(names, signs[0], crossings[0])
    marks = next(x for m, x in entries if dict(m["pairs"]).get(L + b"set") == name)
    blocks = [set()]
    for l in range(count - 1):
        leaves = signs[l].regions()[0]
        over = set()
        for n, o in enumerate(leaves):
            need(l == 0 or not marks[n] or tuple(o) in blocks[l], "refined past the region")
            over |= {tuple(2 * (o[a] + 4 * (k >> a & 1)) for a in range(3)) for k in range(8) if marks[n] >> k & 1}
        marks = marks[len(leaves) :]
        blocks.append(over)
    for l in range(1, count):
        level_check(signs[: l + 1], crossings[l], blocks[l], max(len(names), 1))
    return names


def level_check(signs, crossing, blocks, groups):
    """§12.2 rules 4 and 6 to 8 on the last of the levels `signs`, over the blocks at the
    corners `blocks`."""
    s = signs[-1]
    need(s.background == b"\0", "sign background")
    leaves = {tuple(o): s.leaf(n) for n, o in enumerate(s.regions()[0])}
    need(all(x <= 1 for leaf in leaves.values() for x in leaf), "leaf sign")
    beyond = lambda v: any(not -(2 ** 31) <= c < 2 ** 31 for c in v)

    def held(v):
        leaf = leaves.get(tuple(c & ~7 for c in v))
        return None if leaf is None else leaf[(v[0] & 7) + 8 * (v[1] & 7) + 64 * (v[2] & 7)]

    def above(v):
        for l in range(len(signs) - 2, -1, -1):
            v = [c >> 1 for c in v]
            if l == 0 or signs[l].locate(v)[0] == "leaf":
                return signs[l].get(v)[0]

    step = [(1, 0, 0), (0, 1, 0), (0, 0, 1)]
    # Every edge of every block, by its lower end and its axis; and rules 7 and 8.
    edges = set()
    for b in blocks:
        whole = all(tuple(b[k] + 8 * (d >> k & 1) for k in range(3)) in leaves for d in range(8))
        for i in range(729):
            d = (i % 9, i // 9 % 9, i // 81)
            v = tuple(b[k] + d[k] for k in range(3))
            here = held(v)
            if here is not None and not any(c & 1 for c in v):
                need(here == above(v), "signs of two levels")
            for a in range(3):
                if d[a] == 8 or whole and max(d) < 7:
                    continue
                w = tuple(v[k] + step[a][k] for k in range(3))
                edges.add((v, a))
                if here is None:
                    mine = 0 if beyond(v) else above(v)
                    other = 0 if beyond(w) else held(w)
                    need(mine == (above(w) if other is None else other), "a leaf left out")
    for n, (o, leaf) in enumerate(leaves.items()):
        for i in range(512):
            v = (o[0] + i % 8, o[1] + i // 8 % 8, o[2] + i // 64)
            here = leaf[i]
            for a in range(3):
                w = tuple(v[k] + step[a][k] for k in range(3))
                other = 0 if beyond(w) else held(w)
                if other is None and (v, a) in edges:
                    other = above(w)
                c = crossing(n, a, i)
                need(other is None or (c is not None) == (other != here), "crossing against signs")
                if c is not None:
                    crossing_check(c, a, here, groups)
