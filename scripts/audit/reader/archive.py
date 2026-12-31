"""The archive profile (§8).

Part of `formats.py`, the reader written from docs/formats.md alone, whose section numbers
these are.
"""

import struct

from reader.common import BLOCK, need, u32
from reader.grid import Grid
from reader.cache import cache, metadata, places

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
