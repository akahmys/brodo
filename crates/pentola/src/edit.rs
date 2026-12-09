//! Edits of a grid's topology decided before they are made, since inside `Grid::edit` the
//! grid is borrowed by the editor, and its tiles' values set after.

use brodo::error::TreeError;
use brodo::field::Value;
use brodo::grid::Grid;
use brodo::topology::TopologyEditor;
use brodo::tree::{Coord, TileLevel};

use crate::error::SdfError;

/// One edit of a topology.
#[derive(Clone, Copy)]
pub(crate) enum Edit {
    /// A leaf where there was the background.
    Activate(Coord),
    /// A tile split down to the leaf holding the voxel.
    Split(Coord),
    /// A leaf-sized tile where there was the background.
    AddTile(Coord),
    /// The leaf holding the voxel removed, the background left.
    Deactivate(Coord),
}

/// Applies `edits` in order.
pub(crate) fn apply(e: &mut TopologyEditor<'_>, edits: &[Edit]) -> Result<(), TreeError> {
    edits.iter().try_for_each(|edit| match *edit {
        Edit::Activate(o) => e.activate(o).map(|_| ()),
        Edit::Split(o) => e.split_tile(o),
        Edit::AddTile(o) => e.add_tile(TileLevel::Lower, o),
        Edit::Deactivate(o) => e.deactivate(o).map(|_| ()),
    })
}

/// Each tile of `grid` set to what `new` gives from its origin and its value.
pub(crate) fn set_tiles<T: Value>(
    grid: &mut Grid<T>,
    new: impl Fn(Coord, T) -> Result<T, SdfError>,
) -> Result<(), SdfError> {
    let tiles: Vec<_> = grid.topology().tile_numbers().collect();
    for n in tiles {
        let (_, o) = grid.topology().tile(n)?;
        let value = new(o, grid.field().tile(grid.topology(), n)?)?;
        grid.set_tile(n, value)?;
    }
    Ok(())
}
