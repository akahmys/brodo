//! The masks of a node's children: a bit per child, and with it the count of set bits
//! before each word, so that a child's offset among the children is found in one read.

use super::to_usize;

/// A bit per child of a node.
#[derive(Debug, Clone)]
pub(super) struct Mask<const W: usize>([u64; W]);

impl<const W: usize> Mask<W> {
    pub(super) const EMPTY: Self = Self([0; W]);
    pub(super) const FULL: Self = Self([u64::MAX; W]);

    pub(super) fn get(&self, i: usize) -> bool {
        (self.0[i >> 6] >> (i & 63)) & 1 == 1
    }

    pub(super) fn set(&mut self, i: usize) {
        self.0[i >> 6] |= 1 << (i & 63);
    }

    pub(super) fn clear(&mut self, i: usize) {
        self.0[i >> 6] &= !(1 << (i & 63));
    }

    /// The set bits, lowest first.
    pub(super) fn ones(&self) -> impl Iterator<Item = usize> + '_ {
        self.0.iter().enumerate().flat_map(|(w, word)| {
            let mut bits = *word;
            std::iter::from_fn(move || {
                let b = bits.trailing_zeros();
                (bits != 0).then(|| {
                    bits &= bits - 1;
                    (w << 6) + to_usize(b)
                })
            })
        })
    }

    pub(super) fn count(&self) -> usize {
        self.0.iter().map(|x| to_usize(x.count_ones())).sum()
    }
}

/// A mask of a node's children with the number of set bits before each word, so that a
/// child's offset among the children is one read and one `count_ones`. An upper node's
/// 32768 places count at most 32704 bits before its last word, within a `u16`.
#[derive(Debug, Clone)]
pub(super) struct Ranked<const W: usize> {
    mask: Mask<W>,
    before: [u16; W],
}

impl<const W: usize> Ranked<W> {
    pub(super) const EMPTY: Self = Self { mask: Mask::EMPTY, before: [0; W] };

    pub(super) fn get(&self, i: usize) -> bool {
        self.mask.get(i)
    }

    /// Sets bit `i`, which is clear.
    pub(super) fn set(&mut self, i: usize) {
        debug_assert!(!self.mask.get(i), "the bit is clear");
        self.mask.set(i);
        for b in &mut self.before[(i >> 6) + 1..] {
            *b += 1;
        }
    }

    /// Clears bit `i`, which is set.
    pub(super) fn clear(&mut self, i: usize) {
        debug_assert!(self.mask.get(i), "the bit is set");
        self.mask.clear(i);
        for b in &mut self.before[(i >> 6) + 1..] {
            *b -= 1;
        }
    }

    /// The number of set bits below bit `i`: the offset of child `i` among the children.
    pub(super) fn count_before(&self, i: usize) -> usize {
        let w = i >> 6;
        let part = (self.mask.0[w] & ((1_u64 << (i & 63)) - 1)).count_ones();
        usize::from(self.before[w]) + to_usize(part)
    }

    /// The set bits, lowest first.
    pub(super) fn ones(&self) -> impl Iterator<Item = usize> + '_ {
        self.mask.ones()
    }

    pub(super) fn count(&self) -> usize {
        self.mask.count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_offsets_cross_word_boundaries() {
        let mut m = Ranked::<2>::EMPTY;
        for i in [0, 63, 64, 127] {
            m.set(i);
        }
        let got: Vec<usize> = [0, 1, 63, 64, 65, 127].map(|i| m.count_before(i)).to_vec();
        assert_eq!(got, vec![0, 1, 1, 2, 3, 3]);
        assert_eq!(m.count(), 4);
        m.clear(63);
        assert_eq!(m.count_before(127), 2);
    }
}
