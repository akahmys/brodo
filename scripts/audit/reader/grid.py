"""A frozen grid (§2), and the places of its tree (§1.2).

Part of `formats.py`, the reader written from docs/formats.md alone, whose section numbers
these are.
"""

import struct

from reader.common import BLOCK, need, u32

# §1.1: code -> (size, struct format of one value).
TYPES = {1: (4, "<f"), 2: (8, "<d"), 3: (1, "<B"), 4: (4, "<I"), 5: (12, "<3f"), 6: (24, "<3d")}
LEVEL_EDGE_LOG2 = {"root": 12, "upper": 7, "lower": 3}
UPPER_NODE, LOWER_NODE = 8224, 1056


def place(local, bits):
    """§1.2: bit i of x, y, z to bits 3i, 3i + 1, 3i + 2."""
    p = 0
    for i in range(bits):
        for axis in range(3):
            p |= ((local[axis] >> i) & 1) << (3 * i + axis)
    return p


def unplace(p, bits):
    out = [0, 0, 0]
    for i in range(bits):
        for axis in range(3):
            out[axis] |= ((p >> (3 * i + axis)) & 1) << i
    return out


def local(v, child_log2, bits):
    return [((c & 0xFFFFFFFF) >> child_log2) & ((1 << bits) - 1) for c in v]


def origin(v, edge_log2):
    return [c & ~((1 << edge_log2) - 1) for c in v]


def bit(mask, p):
    return (mask[p // 32] >> (p % 32)) & 1


def set_bits(mask):
    """The places whose bit is set, ascending."""
    return [32 * i + j for i, w in enumerate(mask) if w for j in range(32) if (w >> j) & 1]


def below(mask, p):
    n = sum(bin(w).count("1") for w in mask[: p // 32])
    return n + bin(mask[p // 32] & ((1 << (p % 32)) - 1)).count("1")


def morton(c):
    """§1.2: the Morton key of an origin."""
    out = 0
    for axis, x in enumerate(c):
        x = (x & 0xFFFFFFFF) ^ 0x80000000
        for i in range(32):
            out |= ((x >> i) & 1) << (3 * i + axis)
    return out


class Grid:
    """A frozen buffer, §2, checked as §2.5 says."""

    def __init__(self, b, value_type=None):
        need(len(b) % BLOCK == 0 and len(b) >= 96, "length")
        need(b[0:4] == b"BRDG", "magic")
        self.version = u32(b, 4)
        need(self.version == 2, "version")
        code, size = u32(b, 8), u32(b, 12)
        need(code in TYPES and TYPES[code][0] == size, "value type")
        need(value_type is None or code == value_type, "value type")
        self.code, self.size = code, size
        counts = [u32(b, 16 + 4 * i) for i in range(5)]
        offsets = [u32(b, 36 + 4 * i) for i in range(5)]
        need(u32(b, 56) * BLOCK == len(b), "blocks")
        self.background = b[60 : 60 + size]
        entry = [32, UPPER_NODE, LOWER_NODE, 512 * size, size]
        at, sections = 96, []
        for count, offset, e in zip(counts, offsets, entry):
            start, end = offset * BLOCK, offset * BLOCK + count * e
            need(start >= at and end <= len(b), "section")
            sections.append((start, count))
            at = end
        (r, nr), (u, nu), (lo, nl), (lv, self.nleaves), (t, self.ntiles) = sections
        self.b, self.leaf_at, self.tile_at = b, lv, t
        self.tree = (
            b[r : r + 32 * nr],
            b[u : u + UPPER_NODE * nu],
            b[lo : lo + LOWER_NODE * nl],
            self.nleaves,
            self.ntiles,
        )
        self.roots = []
        for i in range(nr):
            key = list(struct.unpack_from("<3i", b, r + 32 * i))
            kind, index = u32(b, r + 32 * i + 12), u32(b, r + 32 * i + 16)
            need(all(k % 4096 == 0 for k in key), "root key")
            need(not self.roots or self.roots[-1][0] < key, "root order")
            need(kind in (0, 1) and index < (self.ntiles if kind == 0 else nu), "root index")
            self.roots.append((key, kind, index))
        self.uppers = [self.node(u + UPPER_NODE * i, 1024, nl) for i in range(nu)]
        self.lowers = [self.node(lo + LOWER_NODE * i, 128, self.nleaves) for i in range(nl)]
        self.writer_rules(counts, offsets, entry, (r, u, lo))

    def writer_rules(self, counts, offsets, entry, at):
        """§2.5 rules 7 to 11."""
        b, (r, u, lo) = self.b, at
        zero = lambda x: x == b"\0" * len(x)
        need(zero(b[84:96]) and zero(b[60 + self.size : 84]), "padding")
        need(all(zero(b[r + 32 * i + 20 : r + 32 * i + 32]) for i in range(counts[0])), "padding")
        need(all(zero(b[u + UPPER_NODE * i + 8200 : u + UPPER_NODE * (i + 1)]) for i in range(counts[1])), "padding")
        need(all(zero(b[lo + LOWER_NODE * i + 1032 : lo + LOWER_NODE * (i + 1)]) for i in range(counts[2])), "padding")
        need(zero(b[self.tile_at + self.ntiles * self.size :]), "padding")
        block = 3
        for count, offset, e in zip(counts, offsets, entry):
            need(offset == block, "section place")
            block += -(-count * e // BLOCK)
        need(u32(b, 56) == block, "blocks")
        root_tiles = [index for _, kind, index in self.roots if kind == 0]
        need(root_tiles == list(range(len(root_tiles))), "root tile places")
        named = {}
        for key, kind, index in self.roots:
            if kind == 1:
                need(index not in named, "upper node named twice")
                named[index] = key
        need(sorted(named) == list(range(len(self.uppers))), "upper node unnamed")
        keys = [morton(named[i]) for i in range(len(self.uppers))]
        need(all(a < c for a, c in zip(keys, keys[1:])), "upper node order")
        ones = lambda m: sum(bin(w).count("1") for w in m)
        tiles, lowers, leaves = len(root_tiles), 0, 0
        for nodes, count_of in ((self.uppers, "lowers"), (self.lowers, "leaves")):
            for children, ntiles, first_child, first_tile in nodes:
                nc, nt = ones(children), ones(ntiles)
                need(nc + nt > 0, "empty node")
                done = lowers if count_of == "lowers" else leaves
                need(first_child == (done if nc else 0), "first child")
                need(first_tile == (tiles if nt else 0), "first tile")
                if count_of == "lowers":
                    lowers += nc
                else:
                    leaves += nc
                tiles += nt
        need(lowers == len(self.lowers) and leaves == self.nleaves, "children count")
        need(tiles == self.ntiles, "tile count")

    def bounds(self):
        """The box of the voxels the leaves and tiles cover, or None."""
        leaves, tiles = self.regions()
        cubes = [(o, 8) for o in leaves if o is not None]
        cubes += [(o, 1 << LEVEL_EDGE_LOG2[level]) for level, o, _ in tiles]
        if not cubes:
            return None
        lo = [min(o[k] for o, _ in cubes) for k in range(3)]
        hi = [max(o[k] + e - 1 for o, e in cubes) for k in range(3)]
        return lo + hi

    def node(self, at, words, nchildren):
        b = self.b
        children = list(struct.unpack_from(f"<{words}I", b, at))
        tiles = list(struct.unpack_from(f"<{words}I", b, at + 4 * words))
        first_child, first_tile = u32(b, at + 8 * words), u32(b, at + 8 * words + 4)
        ones = lambda m: sum(bin(w).count("1") for w in m)
        need(first_child + ones(children) <= nchildren, "node children")
        need(first_tile + ones(tiles) <= self.ntiles, "node tiles")
        need(all(c & t == 0 for c, t in zip(children, tiles)), "node masks")
        return children, tiles, first_child, first_tile

    def meeting(self, lo, hi):
        """§8.6 rule 6: the leaves whose voxels meet the box `lo` to `hi`, by number, each
        with its origin, walking from the root table into the regions meeting it alone."""
        meets = lambda o, edge: all(o[k] <= hi[k] and lo[k] < o[k] + edge for k in range(3))
        out = []
        for key, kind, index in self.roots:
            if kind == 0 or not meets(key, 4096):
                continue
            children, _, fc, _ = self.uppers[index]
            for p in set_bits(children):
                at = [key[k] + 128 * c for k, c in enumerate(unplace(p, 5))]
                if not meets(at, 128):
                    continue
                lch, _, lfc, _ = self.lowers[fc + below(children, p)]
                for q in set_bits(lch):
                    leaf_at = [at[k] + 8 * c for k, c in enumerate(unplace(q, 4))]
                    if meets(leaf_at, 8):
                        out.append((lfc + below(lch, q), leaf_at))
        return sorted(out)

    def leaf(self, n):
        at = self.leaf_at + n * 512 * self.size
        return self.b[at : at + 512 * self.size]

    def tile(self, i):
        return self.b[self.tile_at + i * self.size : self.tile_at + (i + 1) * self.size]

    def locate(self, v):
        """§2.4: ("leaf", n), ("tile", place) or ("background",)."""
        key = origin(v, 12)
        root = next((e for e in self.roots if e[0] == key), None)
        if root is None:
            return ("background",)
        if root[1] == 0:
            return ("tile", root[2])
        children, tiles, fc, ft = self.uppers[root[2]]
        p = place(local(v, 7, 5), 5)
        if bit(tiles, p):
            return ("tile", ft + below(tiles, p))
        if not bit(children, p):
            return ("background",)
        children, tiles, fc2, ft2 = self.lowers[fc + below(children, p)]
        p = place(local(v, 3, 4), 4)
        if bit(children, p):
            return ("leaf", fc2 + below(children, p))
        if bit(tiles, p):
            return ("tile", ft2 + below(tiles, p))
        return ("background",)

    def get(self, v):
        where = self.locate(v)
        if where[0] == "leaf":
            o = origin(v, 3)
            x, y, z = (v[k] - o[k] for k in range(3))
            i = x + 8 * y + 64 * z
            return self.leaf(where[1])[i * self.size : (i + 1) * self.size]
        if where[0] == "tile":
            return self.tile(where[1])
        return self.background

    def regions(self):
        """Every leaf's origin by number, and every tile's (level, origin, place), each
        reached from one place (§2.5, rule 11)."""
        leaves, tiles = [None] * self.nleaves, []
        for key, kind, index in self.roots:
            if kind == 0:
                tiles.append(("root", key, index))
                continue
            children, utiles, fc, ft = self.uppers[index]
            for p in sorted(set(set_bits(children)) | set(set_bits(utiles))):
                at = [key[k] + 128 * c for k, c in enumerate(unplace(p, 5))]
                if bit(utiles, p):
                    tiles.append(("upper", at, ft + below(utiles, p)))
                    continue
                lch, ltiles, lfc, lft = self.lowers[fc + below(children, p)]
                for q in sorted(set(set_bits(lch)) | set(set_bits(ltiles))):
                    leaf_at = [at[k] + 8 * c for k, c in enumerate(unplace(q, 4))]
                    if bit(ltiles, q):
                        tiles.append(("lower", leaf_at, lft + below(ltiles, q)))
                    if bit(lch, q):
                        leaves[lfc + below(lch, q)] = leaf_at
        return leaves, tiles
