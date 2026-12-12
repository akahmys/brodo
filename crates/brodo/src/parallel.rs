//! Leaf-parallel work (ARCHITECTURE.md §4.4, ADR-0015): an update that writes one field a
//! leaf at a time on `rayon`'s threads, and a reduction whose result does not depend on the
//! thread count.

use rayon::prelude::*;

use crate::error::FieldError;
use crate::field::{Field, LEAF_VOXELS, Value};
use crate::topology::{LeafNumber, Topology};

/// Writes every leaf of `out` in parallel, calling `f` with the leaf's number and its 512
/// values. `f` reads other fields by `&`, each checked against `t` (`Field::leaf`), and may
/// fail. Every leaf is visited; the error returned is that of the lowest-numbered leaf that
/// failed, whatever the thread count. A failure undoes nothing: the leaves `f` wrote, the
/// failed ones as far as it got among them, keep what it wrote.
pub fn par_update<U, E, F>(t: &Topology, out: &mut Field<U>, f: F) -> Result<(), E>
where
    U: Value,
    E: Send + From<FieldError>,
    F: Fn(LeafNumber, &mut [U; LEAF_VOXELS]) -> Result<(), E> + Sync,
{
    let numbers: Vec<LeafNumber> = t.leaf_numbers().collect();
    let leaves = out.leaves_mut(t)?;
    let results: Vec<Result<(), E>> =
        leaves.par_iter_mut().zip(numbers.par_iter()).map(|(values, n)| f(*n, values)).collect();
    results.into_iter().collect()
}

/// Reduces the leaf values of `field` to one result: `map` turns each leaf into a partial
/// result, in parallel, then `combine` folds the partials from `identity` in leaf order. The
/// result does not depend on the thread count. Tiles and the background are not included.
pub fn par_reduce<T, A, M, C>(
    t: &Topology,
    field: &Field<T>,
    identity: A,
    map: M,
    combine: C,
) -> Result<A, FieldError>
where
    T: Value,
    A: Send,
    M: Fn(LeafNumber, &[T; LEAF_VOXELS]) -> A + Sync,
    C: Fn(A, A) -> A,
{
    let numbers: Vec<LeafNumber> = t.leaf_numbers().collect();
    let leaves = field.leaves(t)?;
    let partials: Vec<A> =
        leaves.par_iter().zip(numbers.par_iter()).map(|(values, n)| map(*n, values)).collect();
    Ok(partials.into_iter().fold(identity, combine))
}

#[cfg(test)]
mod tests;
