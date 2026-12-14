//! The limits at which two ways of reading one input are compared (TESTING.md T16),
//! included by `#[path]` into the test files that compare them.

/// The limits about which reading `len` bytes may turn, each way's `accepts` saying whether
/// it reads them within a limit: 0 to 9, below and about the 8 bytes that name a kind, the
/// three about `len`, and the three about the least limit each way accepts, found by
/// halving.
pub fn edges(len: u64, accepts: &[&dyn Fn(u64) -> bool]) -> Vec<u64> {
    let mut at: Vec<u64> = (0..=9).chain([len.saturating_sub(1), len, len + 1]).collect();
    for a in accepts {
        if let Some(least) = least(a) {
            at.extend([least.saturating_sub(1), least, least + 1]);
        }
    }
    at.sort_unstable();
    at.dedup();
    at
}

/// The least limit `accepts` takes, by halving between 0 and 2⁴⁰; none if it refuses 2⁴⁰.
fn least(accepts: &dyn Fn(u64) -> bool) -> Option<u64> {
    let mut high = 1_u64 << 40;
    if !accepts(high) {
        return None;
    }
    if accepts(0) {
        return Some(0);
    }
    let mut low = 0;
    while high - low > 1 {
        let mid = low + (high - low) / 2;
        if accepts(mid) {
            high = mid;
        } else {
            low = mid;
        }
    }
    Some(high)
}
