"""What every format shares: a refusal, numbers and strings read from bytes (§1).

Part of `formats.py`, the reader written from docs/formats.md alone, whose section numbers
these are.
"""

import struct

BLOCK = 32


class Refused(Exception):
    pass


def need(ok, why):
    if not ok:
        raise Refused(why)


def u32(b, at):
    need(at + 4 <= len(b), "truncated")
    return struct.unpack_from("<I", b, at)[0]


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
