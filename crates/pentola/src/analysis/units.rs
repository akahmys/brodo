//! Disjoint sets of the units labelling joins, each meeting the condition or not.

/// Disjoint sets of units, each unit meeting the condition or not.
#[derive(Debug, Clone, Default)]
pub(super) struct Units {
    pub(super) parent: Vec<u32>,
    pub(super) meets: Vec<bool>,
    /// Set when a unit could not be numbered; the labelling then fails.
    pub(super) overflow: bool,
}

impl Units {
    pub(super) fn add(&mut self, meets: bool) -> u32 {
        let Ok(id) = u32::try_from(self.parent.len()) else {
            self.overflow = true;
            return 0;
        };
        self.parent.push(id);
        self.meets.push(meets);
        id
    }

    pub(super) fn len(&self) -> u32 {
        u32::try_from(self.parent.len()).unwrap_or(u32::MAX)
    }

    fn find(&mut self, mut x: u32) -> u32 {
        loop {
            let p = self.parent[x as usize];
            if p == x {
                return x;
            }
            let grand = self.parent[p as usize];
            self.parent[x as usize] = grand;
            x = grand;
        }
    }

    /// Joins two units that both meet the condition; the smaller root wins, so the result
    /// does not depend on the order of joins.
    pub(super) fn join(&mut self, a: u32, b: u32) {
        if !(self.meets[a as usize] && self.meets[b as usize]) {
            return;
        }
        let (ra, rb) = (self.find(a), self.find(b));
        let (lo, hi) = (ra.min(rb), ra.max(rb));
        self.parent[hi as usize] = lo;
    }
}
