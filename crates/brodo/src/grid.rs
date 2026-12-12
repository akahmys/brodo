//! A grid: one topology and one field on it, for single-field use (ARCHITECTURE.md §4.2).
//! Editing a grid commits its topology and remaps its field in one step, so its field is
//! never stale.

use std::sync::Arc;

use crate::error::{FieldError, GridError, TreeError};
use crate::field::{Field, LEAF_VOXELS, MergeRule, Value, uniform};
use crate::parallel::par_update;
use crate::topology::{LeafNumber, Remap, TileNumber, Topology, TopologyEditor};
use crate::tree::Coord;

/// One topology and one field on it, with the rule its merges use.
#[derive(Clone)]
pub struct Grid<T> {
    topology: Topology,
    field: Field<T>,
    rule: Arc<MergeRule<T>>,
}

impl<T: std::fmt::Debug> std::fmt::Debug for Grid<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Grid")
            .field("topology", &self.topology)
            .field("field", &self.field)
            .finish_non_exhaustive()
    }
}

impl<T: Value> Grid<T> {
    /// An empty grid: every voxel the background. Its merges use the same-bits rule.
    pub fn new(background: T) -> Self {
        Self::with_rule(background, Arc::new(uniform::<T>))
    }

    /// An empty grid whose merges use `rule`.
    pub fn with_rule(background: T, rule: Arc<MergeRule<T>>) -> Self {
        let topology = Topology::new();
        let field = Field::new(&topology, background);
        Self { topology, field, rule }
    }

    /// A grid of `topology` and `field`, whose merges use `rule`, such as a grid thawed from
    /// a file (`GridView::thaw`). Refused if the field belongs to another topology.
    pub fn from_parts(
        topology: Topology,
        field: Field<T>,
        rule: Arc<MergeRule<T>>,
    ) -> Result<Self, FieldError> {
        field.check(&topology)?;
        Ok(Self { topology, field, rule })
    }

    /// Its topology, field and merge rule, the grid given up.
    pub fn into_parts(self) -> (Topology, Field<T>, Arc<MergeRule<T>>) {
        (self.topology, self.field, self.rule)
    }

    /// Takes `topology` in place of its own, its field remapped by `remap`, the remap from
    /// its topology to `topology` that a commit gives. If
    /// the remap is not from its topology to `topology`, or the merge rule refuses a merged
    /// tile, the grid is unchanged.
    pub fn replace(&mut self, topology: Topology, remap: &Remap) -> Result<(), FieldError> {
        let field = self.field.remap(remap, &*self.rule)?;
        field.check(&topology)?;
        self.topology = topology;
        self.field = field;
        Ok(())
    }

    /// Its topology.
    pub fn topology(&self) -> &Topology {
        &self.topology
    }

    /// Its field.
    pub fn field(&self) -> &Field<T> {
        &self.field
    }

    /// Writes every leaf in parallel, as `parallel::par_update` does, `f` given the
    /// topology, the leaf's number and its 512 values. The field is written, never replaced,
    /// so that it stays the topology's; as there, a failure undoes nothing.
    pub fn par_update_leaves<E, F>(&mut self, f: F) -> Result<(), E>
    where
        E: Send + From<FieldError>,
        F: Fn(&Topology, LeafNumber, &mut [T; LEAF_VOXELS]) -> Result<(), E> + Sync,
    {
        let t = &self.topology;
        par_update(t, &mut self.field, |n, values| f(t, n, values))
    }

    /// A leaf's values, to write.
    pub fn leaf_mut(&mut self, n: LeafNumber) -> Result<&mut [T; LEAF_VOXELS], FieldError> {
        self.field.leaf_mut(&self.topology, n)
    }

    /// Sets a tile's value.
    pub fn set_tile(&mut self, n: TileNumber, value: T) -> Result<(), FieldError> {
        self.field.set_tile(&self.topology, n, value)
    }

    /// The value at a voxel.
    pub fn value_at(&self, v: Coord) -> Result<T, FieldError> {
        self.field.value_at(&self.topology, v)
    }

    /// Edits the topology with `f`, commits it and remaps the field. If `f`, the commit or
    /// the remap fails, the grid is unchanged.
    ///
    /// Edits whose work fails with an error of the caller's own are made by the steps this
    /// joins, editing the topology's copy, committing it and `replace`, the grid unchanged
    /// as here if any fails (ADR-0059):
    ///
    /// ```
    /// use brodo::error::{FieldError, TreeError};
    /// use brodo::grid::Grid;
    ///
    /// #[derive(Debug)]
    /// enum Error {
    ///     Tree(TreeError),
    ///     Field(FieldError),
    ///     Behind([i32; 3]),
    /// }
    /// impl From<TreeError> for Error {
    ///     fn from(e: TreeError) -> Self {
    ///         Self::Tree(e)
    ///     }
    /// }
    /// impl From<FieldError> for Error {
    ///     fn from(e: FieldError) -> Self {
    ///         Self::Field(e)
    ///     }
    /// }
    ///
    /// /// Activates each voxel, refusing all of them if one lies behind the origin.
    /// fn grow(g: &mut Grid<f32>, at: &[[i32; 3]]) -> Result<(), Error> {
    ///     let mut e = g.topology().edit();
    ///     for v in at {
    ///         if v[0] < 0 {
    ///             return Err(Error::Behind(*v));
    ///         }
    ///         e.activate(*v)?;
    ///     }
    ///     let (t, remap) = e.commit()?;
    ///     g.replace(t, &remap)?;
    ///     Ok(())
    /// }
    ///
    /// let mut g = Grid::new(0.0_f32);
    /// grow(&mut g, &[[0, 0, 0], [8, 0, 0]])?;
    /// assert_eq!(g.topology().leaf_count(), 2);
    /// assert!(matches!(grow(&mut g, &[[16, 0, 0], [-1, 0, 0]]), Err(Error::Behind(_))));
    /// assert_eq!(g.topology().leaf_count(), 2);
    /// # Ok::<(), Error>(())
    /// ```
    pub fn edit<R>(
        &mut self,
        f: impl FnOnce(&mut TopologyEditor<'_>) -> Result<R, TreeError>,
    ) -> Result<R, GridError> {
        let mut editor = self.topology.edit();
        let out = f(&mut editor)?;
        let (topology, remap) = editor.commit()?;
        let field = self.field.remap(&remap, &*self.rule)?;
        self.topology = topology;
        self.field = field;
        Ok(out)
    }
}

#[cfg(test)]
mod tests;
