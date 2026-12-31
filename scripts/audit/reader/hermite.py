"""A set of Hermite data (§4).

Part of `formats.py`, the reader written from docs/formats.md alone, whose section numbers
these are.
"""

import struct

from reader.common import need
from reader.grid import LEVEL_EDGE_LOG2

SIGN_TYPE = 3
H = b"brodo.hermite."


def group_table(pairs, prefix=H):
    """§4.1: the names by id, group 0 first; [] when there is no group key."""
    by_id = {}
    for k, v in pairs:
        if not k.startswith(prefix + b"group."):
            continue
        id_ = k[len(prefix + b"group.") :]
        need(id_.isdigit() and id_[:1] != b"0" and int(id_) < 2 ** 32, "group key")
        by_id[int(id_)] = v
    need(sorted(by_id) == list(range(1, len(by_id) + 1)), "group ids")
    names = [v for _, v in sorted(by_id.items())]
    need(all(names) and len(set(names)) == len(names), "group names")
    return [b""] + names if names else []


def sets_of(grids, entries=()):
    """The names of the sets `grids` and `entries` hold, of this version or, by their keys
    beginning `hermite.`, of an earlier one (§4.2, rule 1)."""
    names = set()
    for m, _ in list(grids) + list(entries):
        pairs = dict(m["pairs"])
        names.add(pairs.get(H + b"set", pairs.get(b"hermite.set")))
    return sorted(names - {None})


def hermite(grids, name, entries=()):
    """§4.2: checks the set `name`; returns its group table."""
    for m, _ in list(grids) + list(entries):
        pairs = dict(m["pairs"])
        if pairs.get(H + b"set") == name:
            need(pairs.get(H + b"version") == b"3", "hermite version")
        elif H + b"set" not in pairs and pairs.get(b"hermite.set") == name:
            need(False, "hermite version of an earlier release")
    signs, crossings = [], []
    for m, g in grids:
        pairs = dict(m["pairs"])
        if pairs.get(H + b"set") == name:
            need(pairs.get(H + b"field") == b"sign", "hermite field")
            signs.append((m, g))
    for m, data in entries:
        pairs = dict(m["pairs"])
        if pairs.get(H + b"set") == name:
            need(pairs.get(H + b"field") == b"crossings", "hermite field")
            ours = {H + b"version", H + b"set", H + b"field"}
            need(all(not k.startswith(H) or k in ours for k in pairs), "hermite key")
            crossings.append(data)
    need(len(signs) == 1 and len(crossings) == 1, "hermite missing")
    (sm, s), data = signs[0], crossings[0]
    return hermite_check(group_table(sm["pairs"]), s, crossings_of(s, data))


def crossings_of(s, data):
    """§4.1, §4.2 rule 3: the crossings `data` holds for the sign grid `s`, as a function from
    a leaf, an axis and a place to a crossing or none."""
    need(s.code == SIGN_TYPE, "hermite type")
    masks, starts = [], [0]
    for n in range(s.nleaves):
        words = struct.unpack_from("<24Q", data, 192 * n) if 192 * (n + 1) <= len(data) else None
        need(words is not None, "crossings length")
        masks.append(words)
        starts.append(starts[-1] + sum(bin(w).count("1") for w in words))
    need(len(data) == 192 * s.nleaves + 20 * starts[-1], "crossings length")

    def crossing(n, axis, i):
        words = masks[n]
        if not (words[8 * axis + i // 64] >> (i % 64)) & 1:
            return None
        before = sum(bin(w).count("1") for w in words[: 8 * axis + i // 64])
        before += bin(words[8 * axis + i // 64] & ((1 << (i % 64)) - 1)).count("1")
        at = 192 * s.nleaves + 20 * (starts[n] + before)
        return data[at : at + 4], data[at + 4 : at + 16], struct.unpack_from("<I", data, at + 16)[0]

    return crossing


def crossing_check(c, a, here, groups):
    """§4.2 rule 8: a crossing's values, on an edge along `a` whose lower end's sign is `here`."""
    fraction = struct.unpack("<f", c[0])[0]
    normal = struct.unpack("<3f", c[1])
    length = sum(x * x for x in normal) ** 0.5
    need(0.0 <= fraction <= 1.0, "fraction")
    need(abs(length - 1.0) <= 1e-6, "normal length")
    need(normal[a] >= 0 if here == 1 else normal[a] <= 0, "normal inward")
    need(c[2] < groups, "group")


def hermite_check(names, s, crossing):
    """§4.2 rules 4 to 10 on a set's sign grid `s`, its crossings (`crossings_of`) and its
    group table; returns the table."""
    groups = max(len(names), 1)
    sign = lambda v: s.get(v)[0]
    need(s.background == b"\0", "sign background")
    leaves, tiles = s.regions()
    need(None not in leaves, "leaf unreached")
    for _, _, t in tiles:
        need(s.tile(t)[0] <= 1, "tile sign")
    for n in range(s.nleaves):
        need(all(x <= 1 for x in s.leaf(n)), "leaf sign")
    is_leaf = lambda v: s.locate(v)[0] == "leaf"
    unit = [[1, 0, 0], [0, 1, 0], [0, 0, 1]]
    for level, o, t in tiles:
        edge, inside = 1 << LEVEL_EDGE_LOG2[level], s.tile(t)[0]
        for a in range(3):
            e, p, q = unit[a], unit[(a + 1) % 3], unit[(a + 2) % 3]
            for i in range(0, edge, 8):
                for j in range(0, edge, 8):
                    lower = [o[k] + p[k] * i + q[k] * j for k in range(3)]
                    for v in ([lower[k] + e[k] * edge for k in range(3)],
                              [lower[k] - e[k] for k in range(3)]):
                        need(is_leaf(v) or sign(v) == inside, "tile face")
    for n, o in enumerate(leaves):
        for i in range(512):
            v = [o[0] + i % 8, o[1] + i // 8 % 8, o[2] + i // 64]
            here = sign(v)
            for a in range(3):
                w = [v[k] + unit[a][k] for k in range(3)]
                c = crossing(n, a, i)
                if sign(w) == here:
                    need(c is None, "crossing where signs agree")
                else:
                    need(c is not None, "no crossing where signs differ")
                    crossing_check(c, a, here, groups)
                u = [v[k] - unit[a][k] for k in range(3)]
                need(is_leaf(u) or sign(u) == here, "owner")
    return names
