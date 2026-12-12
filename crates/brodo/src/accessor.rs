//! Value accessors (ARCHITECTURE.md §4.4, ADR-0015): reads and writes by voxel that start
//! from the regions last visited, so nearby accesses skip most of the tree. One per thread.

use crate::error::FieldError;
use crate::field::{Field, Value};
use crate::topology::{Location, Path, Topology};
use crate::tree::Coord;

/// Reads a field by voxel. The field's stamp is checked when the accessor is made; the
/// borrows keep topology and field unchanged after.
#[derive(Debug)]
pub struct ValueAccessor<'a, T> {
    topology: &'a Topology,
    field: &'a Field<T>,
    path: Path,
}

impl<'a, T: Value> ValueAccessor<'a, T> {
    /// An accessor for `field`, which must belong to `topology`.
    pub fn new(topology: &'a Topology, field: &'a Field<T>) -> Result<Self, FieldError> {
        field.belongs_to(topology)?;
        Ok(Self { topology, field, path: Path::default() })
    }

    /// What holds the voxel.
    pub fn locate(&mut self, v: Coord) -> Location {
        self.topology.locate_on(&mut self.path, v)
    }

    /// The value at the voxel: its leaf's, its tile's, or the background.
    pub fn get(&mut self, v: Coord) -> T {
        let loc = self.locate(v);
        self.field.at(loc, v)
    }
    /// Lookups answered from the leaf, lower, upper level, and from the root.
    #[cfg(test)]
    fn hits(&self) -> [u64; 4] {
        self.path.hits
    }
}

/// Reads and writes a field by voxel; writes go to leaves only (ADR-0015).
#[derive(Debug)]
pub struct ValueAccessorMut<'a, T> {
    topology: &'a Topology,
    field: &'a mut Field<T>,
    path: Path,
}

impl<'a, T: Value> ValueAccessorMut<'a, T> {
    /// An accessor for `field`, which must belong to `topology`.
    pub fn new(topology: &'a Topology, field: &'a mut Field<T>) -> Result<Self, FieldError> {
        field.belongs_to(topology)?;
        Ok(Self { topology, field, path: Path::default() })
    }

    /// What holds the voxel.
    pub fn locate(&mut self, v: Coord) -> Location {
        self.topology.locate_on(&mut self.path, v)
    }

    /// The value at the voxel.
    pub fn get(&mut self, v: Coord) -> T {
        let loc = self.locate(v);
        self.field.at(loc, v)
    }

    /// Sets the value at a voxel of a leaf; anywhere else is refused, naming what holds it.
    pub fn set(&mut self, v: Coord, value: T) -> Result<(), FieldError> {
        match self.locate(v) {
            Location::Leaf(n) => {
                *self.field.at_mut(n, v) = value;
                Ok(())
            }
            location @ (Location::Tile(..) | Location::Background) => {
                Err(FieldError::NotALeaf { voxel: v, location })
            }
        }
    }
}

#[cfg(test)]
mod tests;
