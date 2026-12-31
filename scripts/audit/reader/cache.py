"""The cache profile (§3).

Part of `formats.py`, the reader written from docs/formats.md alone, whose section numbers
these are.
"""

import struct

from reader.common import BLOCK, need, u32, Cursor
from reader.grid import TYPES, Grid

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
