//! Checking a frozen grid (ARCHITECTURE.md §4.6, ADR-0052): its header, its sections, and
//! every writer rule its nodes keep, whole or without its leaf values, before a view of it is
//! given.

use super::*;

/// Whether `first + set bits of mask` fits within `len`, and the masks share no bit.
fn links_fit(children: &[U32], tiles: &[U32], first: [U32; 2], len: [usize; 2]) -> bool {
    let fits = |f: U32, mask: &[U32], n: usize| {
        f.get()
            .checked_add(ones(mask))
            .and_then(|end| usize::try_from(end).ok())
            .is_some_and(|end| end <= n)
    };
    let [fc, ft] = first;
    let [nc, nt] = len;
    fits(fc, children, nc)
        && fits(ft, tiles, nt)
        && children.iter().zip(tiles).all(|(c, t)| c.get() & t.get() == 0)
}

/// A node (docs/formats.md §2.5, rule 11): holding a child or a tile, its first
/// child and first tile the counts so far, or 0 for none, the counts then moved past its
/// own; `None` where it breaks the rule.
fn consecutive(
    children: &[U32],
    tiles: &[U32],
    first: [U32; 2],
    counts: [&mut u32; 2],
) -> Option<()> {
    let held = [ones(children), ones(tiles)];
    if held == [0, 0] {
        return None;
    }
    for ((n, f), count) in held.into_iter().zip(first).zip(counts) {
        let expected = if n == 0 { 0 } else { *count };
        if f.get() != expected {
            return None;
        }
        *count = count.checked_add(n)?;
    }
    Some(())
}

fn check_header<T: Stored>(h: &Header, len: usize) -> Result<(), FormatError> {
    if h.magic.get() != MAGIC {
        return Err(FormatError::BadMagic(h.magic.get()));
    }
    if h.version.get() != VERSION {
        return Err(FormatError::UnsupportedVersion(h.version.get()));
    }
    let code = h.value_type.get();
    if code != T::VALUE_TYPE.code() {
        return Err(match ValueType::from_code(code) {
            Some(found) => FormatError::WrongValueType { expected: T::VALUE_TYPE, found },
            None => FormatError::UnknownValueType(code),
        });
    }
    if usize::try_from(h.value_size.get()).ok() != Some(size_of::<T>()) {
        return Err(lost("header"));
    }
    let blocks = usize::try_from(h.blocks.get()).ok().and_then(|b| b.checked_mul(BLOCK));
    if blocks != Some(len) {
        return Err(lost("header"));
    }
    Ok(())
}

/// The sections' bytes, each where the header says, in order, none overlapping, each
/// found by `find` from its place among them and its byte range.
fn sections<'a, T>(
    h: &Header,
    find: impl Fn(usize, std::ops::Range<usize>, &'static str) -> Result<&'a [u8], FormatError>,
) -> Result<[&'a [u8]; 5], FormatError> {
    let sizes = [
        size_of::<RootEntry>(),
        size_of::<UpperNode>(),
        size_of::<LowerNode>(),
        size_of::<[T; LEAF_VOXELS]>(),
        size_of::<T>(),
    ];
    let mut at = size_of::<Header>();
    let mut out: [&[u8]; 5] = [&[]; 5];
    for (i, ((((slot, size), count), offset), name)) in
        out.iter_mut().zip(sizes).zip(h.counts).zip(h.offsets).zip(NAMES).enumerate()
    {
        let start = usize::try_from(offset.get())
            .ok()
            .and_then(|o| o.checked_mul(BLOCK))
            .ok_or(lost(name))?;
        let len = usize::try_from(count.get())
            .ok()
            .and_then(|c| c.checked_mul(size))
            .ok_or(lost(name))?;
        let end = start.checked_add(len).ok_or(lost(name))?;
        if start < at {
            return Err(lost(name));
        }
        *slot = find(i, start..end, name)?;
        at = end;
    }
    Ok(out)
}

/// Rule 7's padding after the tile values, to the buffer's last block boundary, in `bytes`,
/// the buffer's bytes from `from` to its end: the tile values are the last section, and
/// the only one whose length need not be a multiple of a block.
fn zero_after_tiles<T>(h: &Header, from: usize, bytes: &[u8]) -> Result<(), FormatError> {
    let end = usize::try_from(h.offsets[4].get())
        .ok()
        .and_then(|o| o.checked_mul(BLOCK))
        .zip(usize::try_from(h.counts[4].get()).ok())
        .and_then(|(at, n)| at.checked_add(n.checked_mul(size_of::<T>())?))
        .and_then(|end| end.checked_sub(from));
    match end.and_then(|end| bytes.get(end..)) {
        Some(rest) if rest.iter().all(|b| *b == 0) => Ok(()),
        _ => Err(lost("padding")),
    }
}

impl<'a, T: Stored> GridView<'a, T> {
    /// Checks `bytes` whole as a frozen grid of `T` values and reads it in place, as
    /// docs/formats.md §2.5 states; a broken rule is refused with the `FormatError` whose
    /// documentation names it, and of several, which is named is not promised.
    pub fn new(bytes: &'a [u8]) -> Result<Self, FormatError> {
        if bytes.as_ptr().align_offset(BLOCK) != 0 || !bytes.len().is_multiple_of(BLOCK) {
            return Err(FormatError::Misaligned);
        }
        let (h, _) =
            Header::ref_from_prefix(bytes).map_err(|_| FormatError::Truncated("header"))?;
        check_header::<T>(h, bytes.len())?;
        let found =
            sections::<T>(h, |_, r, name| bytes.get(r).ok_or(FormatError::Truncated(name)))?;
        let view = Self::from_sections(h, found)?;
        zero_after_tiles::<T>(h, 0, bytes)?;
        Ok(view)
    }

    /// Checks a frozen buffer of `len` bytes of `T` values whose leaf values section is
    /// left out: `head`, its bytes before that section, and `tail`, its bytes after it, each
    /// starting on a 32-byte boundary. The view checks as `new` does, the leaf values aside,
    /// and holds no leaf values (docs/formats.md §8.6).
    #[cfg(feature = "archive")]
    pub(crate) fn nodes(head: &'a [u8], tail: &'a [u8], len: usize) -> Result<Self, FormatError> {
        let tail_at = len.checked_sub(tail.len()).ok_or(lost("header"))?;
        let aligned = |b: &[u8]| b.as_ptr().align_offset(BLOCK) == 0;
        if !(aligned(head) && aligned(tail)) || !head.len().is_multiple_of(BLOCK) {
            return Err(FormatError::Misaligned);
        }
        let (h, _) = Header::ref_from_prefix(head).map_err(|_| FormatError::Truncated("header"))?;
        check_header::<T>(h, len)?;
        let found = sections::<T>(h, |i, r, name| {
            if i == 3 {
                // The leaf values: exactly what lies between the two, held as no bytes at
                // the end of `head`, which is aligned as they would be.
                let between = r == (head.len()..tail_at);
                return head.get(head.len()..).filter(|_| between).ok_or(lost(name));
            }
            let held = if r.end <= head.len() {
                head.get(r)
            } else {
                let start = r.start.checked_sub(tail_at);
                start.zip(r.end.checked_sub(tail_at)).and_then(|(s, e)| tail.get(s..e))
            };
            held.ok_or(FormatError::Truncated(name))
        })?;
        let view = Self::from_sections(h, found)?;
        zero_after_tiles::<T>(h, tail_at, tail)?;
        Ok(view)
    }

    /// The view of the sections `found` holds, its links and the writer's rules checked.
    fn from_sections(h: &Header, found: [&'a [u8]; 5]) -> Result<Self, FormatError> {
        let [r, u, l, leaf, tile] = found;
        let view = Self {
            roots: <[RootEntry]>::ref_from_bytes(r).map_err(|_| lost("root"))?,
            uppers: <[UpperNode]>::ref_from_bytes(u).map_err(|_| lost("upper node"))?,
            lowers: <[LowerNode]>::ref_from_bytes(l).map_err(|_| lost("lower node"))?,
            leaves: <[[T; LEAF_VOXELS]]>::ref_from_bytes(leaf).map_err(|_| lost("leaf value"))?,
            leaf_count: usize::try_from(h.counts[3].get()).map_err(|_| lost("leaf value"))?,
            tiles: <[T]>::ref_from_bytes(tile).map_err(|_| lost("tile value"))?,
            background: T::read_from_prefix(h.background.as_bytes()).map_err(|_| lost("header"))?.0,
            version: h.version.get(),
        };
        view.check_links()?;
        view.check_writer(h)?;
        Ok(view)
    }

    /// The writer's rules beyond the links (docs/formats.md §2.5, rules 7 to 11): every rule
    /// the writer keeps, so that each node, leaf and tile value is reached from one place.
    fn check_writer(&self, h: &Header) -> Result<(), FormatError> {
        let zero = |b: &[u8]| b.iter().all(|x| *x == 0);
        let background = h.background.as_bytes().get(size_of::<T>()..).unwrap_or_default();
        let padded = zero(h.pad.as_bytes())
            && zero(background)
            && self.roots.iter().all(|e| zero(e.pad.as_bytes()))
            && self.uppers.iter().all(|u| zero(u.pad.as_bytes()))
            && self.lowers.iter().all(|l| zero(l.pad.as_bytes()));
        if !padded {
            return Err(lost("padding"));
        }
        self.check_places(h)?;
        self.check_order()
    }

    /// Rule 8: each section at the block right after the one before, the buffer ending at
    /// the last; and rule 9: root tiles numbered in table order.
    fn check_places(&self, h: &Header) -> Result<(), FormatError> {
        let lens = [
            self.roots.as_bytes().len(),
            self.uppers.as_bytes().len(),
            self.lowers.as_bytes().len(),
            self.leaf_count.saturating_mul(size_of::<[T; LEAF_VOXELS]>()),
            self.tiles.as_bytes().len(),
        ];
        let mut at = size_of::<Header>().div_ceil(BLOCK);
        for ((offset, len), name) in h.offsets.iter().zip(lens).zip(NAMES) {
            if usize::try_from(offset.get()).ok() != Some(at) {
                return Err(lost(name));
            }
            at = at.saturating_add(len.div_ceil(BLOCK));
        }
        if usize::try_from(h.blocks.get()).ok() != Some(at) {
            return Err(lost("header"));
        }
        let mut tiles = 0_u32;
        for e in self.roots.iter().filter(|e| e.kind.get() == ROOT_TILE) {
            if e.index.get() != tiles {
                return Err(lost("root"));
            }
            tiles = tiles.saturating_add(1);
        }
        Ok(())
    }

    /// Rule 9's second half and rules 10 and 11: each upper node named by one root entry,
    /// in ascending Morton key of its origin, every node holding a child or a tile, and each
    /// node's first child and first tile the count of those before it, so that each lower
    /// node, leaf and tile value is reached from one place alone; the lower nodes' and
    /// leaves' Morton order follows, their origins being their parents' and their places.
    fn check_order(&self) -> Result<(), FormatError> {
        let mut origins: Vec<Option<u128>> = vec![None; self.uppers.len()];
        for e in self.roots.iter().filter(|e| e.kind.get() == ROOT_NODE) {
            let slot = origins.get_mut(e.index.get() as usize).ok_or(lost("root"))?;
            if slot.replace(morton(e.key.map(|k| k.get()))).is_some() {
                return Err(lost("root"));
            }
        }
        let mortons: Vec<u128> = origins.into_iter().collect::<Option<_>>().ok_or(lost("root"))?;
        if !mortons.iter().zip(mortons.iter().skip(1)).all(|(a, b)| a < b) {
            return Err(lost("upper node"));
        }
        let root_tiles = self.roots.iter().filter(|e| e.kind.get() == ROOT_TILE).count();
        let mut tiles = u32::try_from(root_tiles).map_err(|_| lost("root"))?;
        let mut lowers = 0_u32;
        for u in self.uppers {
            consecutive(
                &u.children,
                &u.tiles,
                [u.first_child, u.first_tile],
                [&mut lowers, &mut tiles],
            )
            .ok_or(lost("upper node"))?;
        }
        let mut leaves = 0_u32;
        for l in self.lowers {
            consecutive(
                &l.children,
                &l.tiles,
                [l.first_child, l.first_tile],
                [&mut leaves, &mut tiles],
            )
            .ok_or(lost("lower node"))?;
        }
        let ends =
            [(lowers, self.lowers.len()), (leaves, self.leaf_count), (tiles, self.tiles.len())];
        if ends.iter().all(|(n, len)| usize::try_from(*n).ok() == Some(*len)) {
            Ok(())
        } else {
            Err(lost("tile value"))
        }
    }

    /// Every root entry sorted, aligned and pointing within its section; every node's
    /// children and tiles within theirs.
    fn check_links(&self) -> Result<(), FormatError> {
        let keys = self.roots.iter().map(|e| e.key.map(|k| k.get()));
        let sorted = keys.clone().zip(keys.clone().skip(1)).all(|(a, b)| a < b);
        let aligned = keys.clone().all(|k| k.iter().all(|c| c & ((1 << UPPER_SPAN_LOG2) - 1) == 0));
        let pointing = self.roots.iter().all(|e| match e.kind.get() {
            ROOT_NODE => usize::try_from(e.index.get()).is_ok_and(|i| i < self.uppers.len()),
            ROOT_TILE => usize::try_from(e.index.get()).is_ok_and(|i| i < self.tiles.len()),
            _ => false,
        });
        if !(sorted && aligned && pointing) {
            return Err(lost("root"));
        }
        let n = [self.lowers.len(), self.tiles.len()];
        if !self
            .uppers
            .iter()
            .all(|u| links_fit(&u.children, &u.tiles, [u.first_child, u.first_tile], n))
        {
            return Err(lost("upper node"));
        }
        let n = [self.leaf_count, self.tiles.len()];
        if !self
            .lowers
            .iter()
            .all(|l| links_fit(&l.children, &l.tiles, [l.first_child, l.first_tile], n))
        {
            return Err(lost("lower node"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
