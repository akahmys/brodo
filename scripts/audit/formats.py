#!/usr/bin/env python3
"""A reader of brodo's files written from docs/formats.md alone (ADR-0037).

    formats.py [--brief] [--region I X0 Y0 Z0 X1 Y1 Z1] FILE...
    formats.py --patch FILE [--region I X0 Y0 Z0 X1 Y1 Z1] < PATCHES

For each file it prints `file PATH`, then either `refused REASON` or what it read: the
grids, each with its metadata, background, leaves, some of their voxels found as §2.4
says, and tiles, then the verdict of
each Hermite set, set of levels and Hermite set on levels, and `end`; for an OpenVDB file, §9, each grid's metadata, transform, background,
leaves, their values in brodo's order, and tiles. With `--brief`, a read file prints `accepted` in place of its grids.
With `--region`, an archive's grid I is read through the box of voxels X0 Y0 Z0 to X1 Y1 Z1
as §8.6 says, printing each leaf meeting it, `leaf N X Y Z`, and each voxel in it, z
slowest, `voxel X Y Z VALUE`, or `accepted` with `--brief`.
With `--patch`, each line of standard input, a byte offset and a `u32` in hexadecimal,
gives a copy of FILE with that word replaced, read as `--brief` reads, named
`FILE@OFFSET=VALUE`.
`crates/brodo/tests/format_document.rs` compares the output with what the crates read.
Section numbers below are the document's.
"""

import struct
import sys

BLOCK = 32
# §1.1: code -> (size, struct format of one value).
TYPES = {1: (4, "<f"), 2: (8, "<d"), 3: (1, "<B"), 4: (4, "<I"), 5: (12, "<3f"), 6: (24, "<3d")}
LEVEL_EDGE_LOG2 = {"root": 12, "upper": 7, "lower": 3}
UPPER_NODE, LOWER_NODE = 8224, 1056
SIGN_TYPE = 3
H = b"brodo.hermite."
L = b"brodo.levels."
HL = b"brodo.hermite_levels."


class Refused(Exception):
    pass


def need(ok, why):
    if not ok:
        raise Refused(why)


def u32(b, at):
    need(at + 4 <= len(b), "truncated")
    return struct.unpack_from("<I", b, at)[0]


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


class Cursor:
    def __init__(self, b):
        self.b, self.at = b, 0

    def take(self, n):
        need(self.at + n <= len(self.b), "metadata truncated")
        out = self.b[self.at : self.at + n]
        self.at += n
        return out

    def u32(self):
        return struct.unpack("<I", self.take(4))[0]

    def string(self):
        n = self.u32()
        s = self.take(n)
        need(self.take(-n % 4) == b"\0" * (-n % 4), "string padding")
        try:
            s.decode("utf-8")
        except UnicodeDecodeError:
            raise Refused("utf-8")
        return s


def metadata(b):
    """§3.3, checked as §3.4 rule 4 says."""
    c = Cursor(b)
    m = {"name": c.string(), "unit": c.string()}
    m["voxel_size"] = [c.take(8) for _ in range(3)]
    m["transform"] = [c.take(8) for _ in range(12)]
    kind = c.u32()
    corners = list(struct.unpack("<6i", c.take(24)))
    need(kind in (0, 1), "bounds kind")
    need(kind == 1 or corners == [0] * 6, "empty bounds")
    need(kind == 0 or all(corners[k] <= corners[k + 3] for k in range(3)), "bounds")
    m["bounds"] = corners if kind == 1 else None
    pairs = []
    for _ in range(c.u32()):
        pairs.append((c.string(), c.string()))
    need(all(a[0] < b[0] for a, b in zip(pairs, pairs[1:])), "key order")
    need(c.at == len(b), "metadata length")
    need(m["unit"] != b"", "unit")
    f64 = lambda x: struct.unpack("<d", x)[0]
    finite = lambda x: f64(x) - f64(x) == 0
    need(all(finite(x) and f64(x) > 0 for x in m["voxel_size"]), "voxel size")
    need(all(finite(x) for x in m["transform"]), "transform")
    m["pairs"] = pairs
    return m


def bytes_metadata(b):
    """§3: an entry of bytes' metadata: its name, its byte length and its pairs."""
    c = Cursor(b)
    m = {"name": c.string(), "length": struct.unpack("<Q", c.take(8))[0]}
    pairs = []
    for _ in range(c.u32()):
        pairs.append((c.string(), c.string()))
    need(all(a[0] < z[0] for a, z in zip(pairs, pairs[1:])), "key order")
    need(c.at == len(b), "metadata length")
    m["pairs"] = pairs
    return m


def places(b, version):
    """§3.1, §3.5, §8.1, §8.8: the count of entries, where the first entry's metadata
    starts, where the directory starts, and where the last entry's payload ends. Version 3
    holds the count in its last block, the directory before it; version 2, in its header,
    the directory after it."""
    if version == 2:
        count = u32(b, 8)
        need((count + 1) * BLOCK <= len(b), "directory")
        return count, (count + 1) * BLOCK, BLOCK, len(b)
    need(u32(b, 8) == 0, "header")
    need(len(b) >= 2 * BLOCK, "last block")
    last = len(b) - BLOCK
    count = u32(b, last)
    need(b[last + 4 :] == b"\0" * 28, "last block")
    need((count + 2) * BLOCK <= len(b), "directory")
    start = last - count * BLOCK
    return count, BLOCK, start, start


def cache(b, entries=None):
    """§3, checked as §3.4 and §3.5 say: a list of (metadata, grid); each entry of bytes,
    (metadata, bytes), is added to `entries`."""
    need(len(b) % BLOCK == 0, "length")
    need(len(b) >= BLOCK and b[0:4] == b"BRDC", "magic")
    version = u32(b, 4)
    need(version in (2, 3), "version")
    need(b[12:32] == b"\0" * 20, "header")
    count, after, directory, end = places(b, version)
    out = []
    for i in range(count):
        d = directory + 32 * i
        meta_at, meta_len, grid_at, grid_blocks, code, kind = (u32(b, d + 4 * k) for k in range(6))
        need(b[d + 24 : d + 32] == b"\0" * 8, "directory")
        need(kind in (0, 1), "directory")
        start = meta_at * BLOCK
        need(start == after and start + meta_len <= end, "metadata place")
        meta_end = start + meta_len
        grid_start = -(-meta_end // BLOCK) * BLOCK
        grid_end = grid_start + grid_blocks * BLOCK
        need(grid_at * BLOCK == grid_start and grid_end <= end, "grid place")
        need(b[meta_end:grid_start] == b"\0" * (grid_start - meta_end), "padding")
        after = grid_end
        if kind == 1:
            m = bytes_metadata(b[start:meta_end])
            n = m["length"]
            need(code == 0 and n <= grid_end - grid_start < n + BLOCK, "entry of bytes")
            need(b[grid_start + n : grid_end] == b"\0" * (grid_end - grid_start - n), "padding")
            if entries is not None:
                entries.append((m, b[grid_start : grid_start + n]))
            continue
        m = metadata(b[start:meta_end])
        need(code in TYPES, "value type")
        g = Grid(b[grid_start:grid_end], code)
        need(m["bounds"] == g.bounds(), "bounds")
        out.append((m, g))
    need(after == end, "end")
    return out


def lz4(src, n):
    """§8.3: one LZ4 block, as `lz4_Block_format.md` describes it, of `n` bytes."""
    out, i = bytearray(), 0

    def length(first):
        nonlocal i
        total = first
        while first == 15:
            need(i < len(src), "lz4 length")
            first = 15 if src[i] == 255 else 0
            total += src[i]
            i += 1
        return total

    while True:
        need(i < len(src), "lz4 token")
        token = src[i]
        i += 1
        literals = length(token >> 4)
        need(i + literals <= len(src) and len(out) + literals <= n, "lz4 literals")
        out += src[i : i + literals]
        i += literals
        if i == len(src):
            break
        need(i + 2 <= len(src), "lz4 offset")
        offset = src[i] | src[i + 1] << 8
        i += 2
        need(0 < offset <= len(out), "lz4 offset")
        match = length(token & 15) + 4
        need(len(out) + match <= n, "lz4 match")
        for _ in range(match):
            out.append(out[-offset])
    need(len(out) == n, "lz4 length")
    return bytes(out)


def cuts(head, total):
    """§8.3: the chunks of a frozen buffer of `total` blocks, its header at `head`'s start:
    each its length in blocks and whether it holds leaf values."""
    size, leaves, start = u32(head, 12), u32(head, 28), u32(head, 48)
    leaf = 512 * size // BLOCK
    end = start + leaves * leaf
    need(leaf > 0 and end <= total, "grid")
    marks = [0] + list(range(start, end, 512 * leaf)) + [end, total]
    return [(b - a, a >= start and b <= end) for a, b in zip(marks, marks[1:]) if b > a]


# §8.5: value type code -> (scalar format, scalar size, components), for the floating ones.
FLOATING = {1: ("<f", 4, 1), 2: ("<d", 8, 1), 5: ("<f", 4, 3), 6: ("<d", 8, 3)}


def scalar(fmt, x):
    """`x` written as a scalar of `fmt`, rounded to the nearest; beyond `f32`, an infinity."""
    try:
        return struct.pack(fmt, x)
    except OverflowError:
        return struct.pack(fmt, x * float("inf"))


def restore(encoding, code, ranges, codes):
    """§8.5: a leaf chunk's values from its codes."""
    fmt, _, comps = FLOATING[code]
    if encoding == 1:
        n = len(codes) // 2
        values = (struct.unpack("<e", bytes([codes[i], codes[n + i]]))[0] for i in range(n))
    else:
        values = (ranges[i % comps][0] + q * ((ranges[i % comps][1] - ranges[i % comps][0]) / 255)
                  for i, q in enumerate(codes))
    return b"".join(scalar(fmt, x) for x in values)


def ranges_of(t, comps):
    """§8.5: an 8-bit grid's ranges, checked as §8.4 rule 3 says."""
    r = [struct.unpack("<2d", t[16 * c : 16 * c + 16]) for c in range(comps)]
    finite = lambda x: x == x and abs(x) != float("inf")
    for lo, hi in r:
        need(finite(lo) and finite(hi) and lo <= hi and finite(hi - lo), "ranges")
    return r


def parse(b):
    """§8.4 rules 1 to 3 and 7, and each grid's chunks' lengths adding up to its frozen
    buffer's: for each grid, its metadata's bytes, its frozen buffer's length in blocks, its
    value type and encoding, its ranges and its chunks, each its length before compression
    in blocks and its bytes."""
    need(len(b) % BLOCK == 0, "length")
    need(len(b) >= BLOCK and b[0:4] == b"BRDA", "magic")
    version = u32(b, 4)
    need(version in (2, 3), "version")
    need(u32(b, 12) == 1 and u32(b, 16) == 512 and b[20:32] == b"\0" * 12, "header")
    count, after, directory, end = places(b, version)
    grids = []
    for i in range(count):
        d = directory + 32 * i
        meta_at, meta_len, table_at, chunks, grid_blocks, code, encoding, kind = (u32(b, d + 4 * k) for k in range(8))
        need(kind == 0 or (kind == 1 and code == 0 and encoding == 0), "directory")
        need(encoding in (0, 1, 2), "encoding")
        need(encoding == 0 or code in FLOATING, "directory")
        comps = FLOATING[code][2] if encoding == 2 else 0
        parts = [(meta_at * BLOCK, meta_at * BLOCK + meta_len)]
        need(parts[0][0] == after and parts[0][1] <= end, "metadata place")
        table, table_len = table_at * BLOCK, 8 * chunks + 16 * comps
        need(table == -(-parts[0][1] // BLOCK) * BLOCK and table + table_len <= end, "table place")
        parts.append((table, table + table_len))
        ranges = ranges_of(b[table + 8 * chunks : table + table_len], comps) if comps else []
        listed = []
        for k in range(chunks):
            raw, n = u32(b, table + 8 * k), u32(b, table + 8 * k + 4)
            start = -(-parts[-1][1] // BLOCK) * BLOCK
            need(raw > 0 and start + n <= end, "chunk")
            parts.append((start, start + n))
            listed.append((raw, b[start : start + n]))
        need(sum(r for r, _ in listed) == grid_blocks, "chunk table")
        stop = -(-parts[-1][1] // BLOCK) * BLOCK
        for (_, a), (z, _) in zip(parts, parts[1:] + [(stop, stop)]):
            need(b[a:z] == b"\0" * (z - a), "padding")
        meta = b[parts[0][0] : parts[0][1]]
        grids.append((meta, grid_blocks, code, encoding, ranges, listed, kind))
        after = stop
    need(after == end, "end")
    return version, grids


def leaf_chunk(c, raw, code, encoding, ranges):
    """§8.3, §8.5: a leaf chunk's bytes of the frozen buffer, its values restored."""
    if not encoding:
        return lz4(c, raw * BLOCK)
    size = FLOATING[code][1]
    return restore(encoding, code, ranges, lz4(c, raw * BLOCK // size * {1: 2, 2: 1}[encoding]))


def archive(b, entries=None):
    """§8, checked as §8.4 and §8.8 say: the cache file of version 3 it decompresses
    into, and the chunks' lengths."""
    _, grids = parse(b)
    count = len(grids)
    # The cache file of the same entries, §3, its frozen buffers decompressed: each first
    # chunk, its header telling how the grid is cut, then the others, leaf values restored;
    # an entry of bytes's chunks each as it is, every 512 × 512 bytes but the last (§8.3).
    top, head, body, at = [b"BRDC", struct.pack("<II", 3, 0), b"\0" * 20], [], [], 1
    for meta, grid_blocks, code, encoding, ranges, listed, kind in grids:
        grid_at = at + -(-len(meta) // BLOCK)
        head.append(struct.pack("<6I", at, len(meta), grid_at, grid_blocks, code, kind) + b"\0" * 8)
        body.append(meta + b"\0" * (-len(meta) % BLOCK))
        if kind == 1:
            step = 512 * 512 // BLOCK
            sizes = [min(step, grid_blocks - s) for s in range(0, grid_blocks, step)]
            need([r for r, _ in listed] == sizes, "chunks")
            body.extend(lz4(c, raw * BLOCK) for raw, c in listed)
            at = grid_at + grid_blocks
            continue
        first = lz4(listed[0][1], listed[0][0] * BLOCK) if listed else b""
        pieces = cuts(first, grid_blocks)
        need([r for r, _ in pieces] == [r for r, _ in listed] and not pieces[0][1], "chunks")
        body.append(first)
        for (raw, c), (_, leaf) in list(zip(listed, pieces))[1:]:
            body.append(leaf_chunk(c, raw, code, encoding, ranges) if leaf else lz4(c, raw * BLOCK))
        at = grid_at + grid_blocks
    last = struct.pack("<I", count) + b"\0" * 28
    return cache(b"".join(top + body + head + [last]), entries)


def region(b, index, lo, hi):
    """§8.6: grid `index`'s region, the box of voxels `lo` to `hi`, checked as §8.6 says: the
    grid, holding the chunks read, the others zero, and the leaves meeting the box."""
    _, entries = parse(b)
    grids = [e for e in entries if e[6] == 0]
    need(index < len(grids), "no grid")
    meta, grid_blocks, code, encoding, ranges, listed, _ = grids[index]
    metadata(meta)
    need(listed, "chunks")
    first = lz4(listed[0][1], listed[0][0] * BLOCK)
    pieces = cuts(first, grid_blocks)
    need([r for r, _ in pieces] == [r for r, _ in listed] and not pieces[0][1], "chunks")
    starts = [sum(r for r, _ in pieces[:k]) * BLOCK for k in range(len(pieces))]
    held = bytearray(grid_blocks * BLOCK)
    held[: len(first)] = first
    if len(pieces) > 1 and not pieces[-1][1]:
        held[starts[-1] :] = lz4(listed[-1][1], listed[-1][0] * BLOCK)
    leaves = Grid(bytes(held), code).meeting(lo, hi)
    for k in sorted({n // 512 for n, _ in leaves}):
        raw, c = listed[1 + k]
        held[starts[1 + k] : starts[1 + k] + raw * BLOCK] = leaf_chunk(c, raw, code, encoding, ranges)
    return Grid(bytes(held), code), leaves


# §9: the value types of an OpenVDB file brodo writes, by tree type.
VDB_TYPES = {b"Tree_float_5_4_3": "<f", b"Tree_double_5_4_3": "<d",
             b"Tree_vec3s_5_4_3": "<3f", b"Tree_vec3d_5_4_3": "<3d"}
VDB_META = [b"class", b"file_bbox_max", b"file_bbox_min", b"file_compression",
            b"file_mem_bytes", b"file_voxel_count", b"name"]


class Bytes(Cursor):
    """§9: little-endian numbers and strings of a `u32` length, no padding."""

    def num(self, fmt):
        return struct.unpack(fmt, self.take(struct.calcsize(fmt)))[0]

    def string(self):
        return self.take(self.num("<I"))

    def mask(self, places):
        """§9.5: the places set, ascending."""
        words = struct.unpack(f"<{places // 64}Q", self.take(places // 8))
        return [p for p in range(places) if (words[p // 64] >> (p % 64)) & 1]


def vdb_place(p, n):
    """§9.4: a place's local coordinates, z fastest."""
    m = (1 << n) - 1
    return [p >> (2 * n), (p >> n) & m, p & m]


def vdb_values(c, fmt, places):
    """§9.5: a node's values block, one value for each of `places`."""
    need(c.take(1) == b"\0", "vdb values")
    return [c.take(struct.calcsize(fmt)) for _ in places]


def vdb_topology(c, fmt):
    """§9.4: the background, the leaves' origins and the tiles, (level, origin, value)."""
    size = struct.calcsize(fmt)
    need(c.num("<i") == 1, "vdb topology")
    background = c.take(size)
    ntiles, nuppers = c.num("<I"), c.num("<I")
    leaves, tiles = [], []
    for _ in range(ntiles):
        o = [c.num("<i") for _ in range(3)]
        tiles.append(("root", o, c.take(size)))
        need(c.take(1) == b"\1", "vdb root tile")
    for _ in range(nuppers):
        uo = [c.num("<i") for _ in range(3)]
        lowers, utiles = c.mask(1 << 15), c.mask(1 << 15)
        for p, v in zip(utiles, vdb_values(c, fmt, utiles)):
            tiles.append(("upper", [uo[k] + 128 * x for k, x in enumerate(vdb_place(p, 5))], v))
        for p in lowers:
            lo = [uo[k] + 128 * x for k, x in enumerate(vdb_place(p, 5))]
            lch, ltiles = c.mask(1 << 12), c.mask(1 << 12)
            for q, v in zip(ltiles, vdb_values(c, fmt, ltiles)):
                tiles.append(("lower", [lo[k] + 8 * x for k, x in enumerate(vdb_place(q, 4))], v))
            for q in lch:
                need(c.mask(512) == list(range(512)), "vdb leaf mask")
                leaves.append([lo[k] + 8 * x for k, x in enumerate(vdb_place(q, 4))])
    return background, leaves, tiles


def vdb_grid(b, at, end, fmt):
    """§9.3: a grid's body, from `at` to `end`; its leaf buffers' start is checked by the
    caller. Returns the grid and where its buffers start."""
    c = Bytes(b[:end])
    c.at = at
    need(c.num("<I") == 2, "vdb compression")
    meta = []
    for _ in range(c.num("<I")):
        name, kind = c.string(), c.string()
        meta.append((name, kind, c.take(c.num("<I"))))
    need([m[0] for m in meta] == VDB_META, "vdb metadata")
    need(c.string() == b"AffineMap", "vdb transform")
    transform = [c.take(8) for _ in range(16)]
    background, leaves, tiles = vdb_topology(c, fmt)
    buffers, size = c.at, struct.calcsize(fmt)
    values = []
    for _ in leaves:
        need(c.mask(512) == list(range(512)), "vdb leaf mask")
        need(c.take(1) == b"\0", "vdb leaf values")
        z_fastest = [c.take(size) for _ in range(512)]
        # §9.6: brodo's order, x fastest, from place x·64 + y·8 + z.
        values.append(b"".join(z_fastest[64 * (i % 8) + 8 * (i // 8 % 8) + i // 64] for i in range(512)))
    need(c.at == end, "vdb grid end")
    grid = {"meta": meta, "transform": transform, "background": background,
            "leaves": list(zip(leaves, values)), "tiles": tiles}
    return grid, buffers


def vdb(b):
    """§9: the grids of an OpenVDB file as brodo writes it, (name, type, grid)."""
    c = Bytes(b)
    need(c.num("<q") == 0x56444220, "magic")
    need([c.num("<I") for _ in range(3)] == [225, 14, 0], "vdb version")
    need(c.take(1) == b"\1", "vdb header")
    need(c.take(36) == b"00000000-0000-0000-0000-000000000000", "vdb uuid")
    need(c.num("<I") == 0, "vdb file metadata")
    out = []
    for _ in range(c.num("<i")):
        name, kind = c.string(), c.string()
        need(kind in VDB_TYPES and c.string() == b"", "vdb grid type")
        body, buffers, end = (c.num("<q") for _ in range(3))
        need(body == c.at and body <= buffers <= end <= len(b), "vdb offsets")
        grid, at = vdb_grid(b, body, end, VDB_TYPES[kind])
        need(at == buffers, "vdb buffers")
        out.append((name, kind, grid))
        c.at = end
    need(c.at == len(b), "end")
    return out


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
