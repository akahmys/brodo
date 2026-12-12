//! Editing the tree (ARCHITECTURE.md §4.1, ADR-0013): activating and deactivating voxels,
//! adding, removing and splitting tiles, and merging regions into tiles, each creating the
//! nodes it needs.

use super::*;

impl Tree {
    /// Makes the voxel's region a leaf, creating the nodes above it that are missing.
    /// Inside a tile it changes nothing (ADR-0013).
    pub fn activate(&mut self, v: Coord) -> Result<Activation, TreeError> {
        let u = match self.root.get(&align(v, UPPER_SPAN_LOG2)) {
            Some(RootEntry::Tile) => return Ok(Activation::InTile(TileLevel::Root)),
            Some(RootEntry::Node(u)) => *u,
            None => self.new_upper(v, Mask::EMPTY)?,
        };
        let l = match self.upper[to_usize(u)].slot(v) {
            Slot::Tile => return Ok(Activation::InTile(TileLevel::Upper)),
            Slot::Child(l) => l,
            Slot::Empty => self.new_lower(u, v, Mask::EMPTY)?,
        };
        match self.lower[to_usize(l)].slot(v) {
            Slot::Tile => Ok(Activation::InTile(TileLevel::Lower)),
            Slot::Child(_) => Ok(Activation::Existing),
            Slot::Empty => self.new_leaf(l, v).map(|_| Activation::Created),
        }
    }

    /// Removes the leaf holding the voxel, and each node above it that is left with nothing
    /// in it, so that its region is the background again. A tile is not split: removing a
    /// voxel in one is refused (ADR-0025). The removed entries become unreachable.
    pub fn deactivate(&mut self, v: Coord) -> Result<Deactivation, TreeError> {
        let key = align(v, UPPER_SPAN_LOG2);
        let in_tile = |level| Err(TreeError::InTile { level, voxel: v });
        let u = match self.root.get(&key) {
            None => return Ok(Deactivation::Background),
            Some(RootEntry::Tile) => return in_tile(TileLevel::Root),
            Some(RootEntry::Node(u)) => *u,
        };
        let l = match self.upper[to_usize(u)].slot(v) {
            Slot::Empty => return Ok(Deactivation::Background),
            Slot::Tile => return in_tile(TileLevel::Upper),
            Slot::Child(l) => l,
        };
        let lower = &mut self.lower[to_usize(l)];
        match lower.slot(v) {
            Slot::Empty => return Ok(Deactivation::Background),
            Slot::Tile => return in_tile(TileLevel::Lower),
            Slot::Child(_) => {
                let _removed = lower.remove_child(v);
            }
        }
        if lower.is_empty() {
            let upper = &mut self.upper[to_usize(u)];
            upper.remove_child(v);
            if upper.is_empty() {
                self.root.remove(&key);
            }
        }
        Ok(Deactivation::Removed)
    }

    /// Makes the region of the given level holding the voxel a tile, creating the nodes
    /// above it that are missing. The region must hold nothing and lie in no tile.
    pub fn add_tile(&mut self, level: TileLevel, v: Coord) -> Result<(), TreeError> {
        let occupied = TreeError::Occupied { level, voxel: v };
        let key = align(v, UPPER_SPAN_LOG2);
        let u = match (level, self.root.get(&key)) {
            (TileLevel::Root, None) => {
                self.root.insert(key, RootEntry::Tile);
                return Ok(());
            }
            (TileLevel::Root, Some(_)) | (_, Some(RootEntry::Tile)) => return Err(occupied),
            (TileLevel::Upper | TileLevel::Lower, Some(RootEntry::Node(u))) => *u,
            (TileLevel::Upper | TileLevel::Lower, None) => self.new_upper(v, Mask::EMPTY)?,
        };
        let l = match (level, self.upper[to_usize(u)].slot(v)) {
            (TileLevel::Upper, Slot::Empty) => {
                self.upper[to_usize(u)].set_tile(v);
                return Ok(());
            }
            (TileLevel::Lower, Slot::Child(l)) => l,
            (TileLevel::Lower, Slot::Empty) => self.new_lower(u, v, Mask::EMPTY)?,
            (TileLevel::Root | TileLevel::Upper, _) | (TileLevel::Lower, Slot::Tile) => {
                return Err(occupied);
            }
        };
        match self.lower[to_usize(l)].slot(v) {
            Slot::Empty => {
                self.lower[to_usize(l)].set_tile(v);
                Ok(())
            }
            Slot::Tile | Slot::Child(_) => Err(occupied),
        }
    }

    /// Removes the tile holding the voxel, at whatever level, and each node above it that is
    /// left with nothing in it, so that its region is the background again, giving the
    /// tile's level. A voxel in no tile is refused.
    pub fn remove_tile(&mut self, v: Coord) -> Result<TileLevel, TreeError> {
        let key = align(v, UPPER_SPAN_LOG2);
        let u = match self.root.get(&key) {
            None => return Err(TreeError::NotATile(v)),
            Some(RootEntry::Tile) => {
                self.root.remove(&key);
                return Ok(TileLevel::Root);
            }
            Some(RootEntry::Node(u)) => *u,
        };
        let level = match self.upper[to_usize(u)].slot(v) {
            Slot::Empty => return Err(TreeError::NotATile(v)),
            Slot::Tile => {
                self.upper[to_usize(u)].clear_tile(v);
                TileLevel::Upper
            }
            Slot::Child(l) => {
                let lower = &mut self.lower[to_usize(l)];
                match lower.slot(v) {
                    Slot::Tile => lower.clear_tile(v),
                    Slot::Empty | Slot::Child(_) => return Err(TreeError::NotATile(v)),
                }
                if lower.is_empty() {
                    let _removed = self.upper[to_usize(u)].remove_child(v);
                }
                TileLevel::Lower
            }
        };
        if self.upper[to_usize(u)].is_empty() {
            self.root.remove(&key);
        }
        Ok(level)
    }

    /// Splits the tile holding the voxel down to the voxel's leaf: each level on the path
    /// becomes a node whose other children are tiles (ADR-0013).
    pub fn split_tile(&mut self, v: Coord) -> Result<LeafId, TreeError> {
        let u = match self.root.get(&align(v, UPPER_SPAN_LOG2)) {
            None => return Err(TreeError::NotATile(v)),
            // `new_upper` replaces the root's tile with a node of tiles.
            Some(RootEntry::Tile) => {
                let u = self.new_upper(v, Mask::FULL)?;
                return self.split_upper_tile(u, v);
            }
            Some(RootEntry::Node(u)) => *u,
        };
        let l = match self.upper[to_usize(u)].slot(v) {
            Slot::Empty => return Err(TreeError::NotATile(v)),
            Slot::Tile => return self.split_upper_tile(u, v),
            Slot::Child(l) => l,
        };
        match self.lower[to_usize(l)].slot(v) {
            Slot::Tile => self.new_leaf(l, v),
            Slot::Empty | Slot::Child(_) => Err(TreeError::NotATile(v)),
        }
    }

    /// Merges the child holding the voxel into a tile at `level`: a leaf into a tile in its
    /// lower node (`Lower`), or a lower node into a tile in its upper node (`Upper`), which
    /// every place of the lower node must fill, with leaves or tiles (ADR-0014). Merging into
    /// a root tile is not built. The merged child's arena entries become unreachable.
    pub fn merge(&mut self, level: TileLevel, v: Coord) -> Result<(), TreeError> {
        if level == TileLevel::Root {
            return Err(TreeError::MergeUnsupported(level));
        }
        let none = TreeError::NotMergeable { level, voxel: v };
        let u = match self.root.get(&align(v, UPPER_SPAN_LOG2)) {
            Some(RootEntry::Node(u)) => *u,
            Some(RootEntry::Tile) | None => return Err(none),
        };
        let l = match self.upper[to_usize(u)].slot(v) {
            Slot::Child(l) => l,
            Slot::Tile | Slot::Empty => return Err(none),
        };
        match level {
            TileLevel::Root => Err(none),
            TileLevel::Upper if !self.lower[to_usize(l)].is_full() => {
                Err(TreeError::HoldsEmpty { level, voxel: v })
            }
            TileLevel::Upper => {
                self.upper[to_usize(u)].child_to_tile(v);
                Ok(())
            }
            TileLevel::Lower => self.lower[to_usize(l)].child_to_tile(v).map(|_| ()).ok_or(none),
        }
    }

    /// The place holding `v` in upper node `u` is a tile: it becomes a lower node of tiles,
    /// whose place holding `v` becomes a leaf.
    fn split_upper_tile(&mut self, u: u32, v: Coord) -> Result<LeafId, TreeError> {
        let l = self.new_lower(u, v, Mask::FULL)?;
        self.new_leaf(l, v)
    }

    /// A new upper node for the region holding `v`, put in the root.
    fn new_upper(&mut self, v: Coord, tiles: Mask<512>) -> Result<u32, TreeError> {
        let id = push(&mut self.upper, Upper::new(tiles), NodeKind::Upper)?;
        self.root.insert(align(v, UPPER_SPAN_LOG2), RootEntry::Node(id));
        Ok(id)
    }

    /// A new lower node for the region holding `v`, put in upper node `u`.
    fn new_lower(&mut self, u: u32, v: Coord, tiles: Mask<64>) -> Result<u32, TreeError> {
        let id = push(&mut self.lower, Lower::new(tiles), NodeKind::Lower)?;
        self.upper[to_usize(u)].insert_child(v, id);
        Ok(id)
    }

    /// A new leaf for the region holding `v`, put in lower node `l`.
    fn new_leaf(&mut self, l: u32, v: Coord) -> Result<LeafId, TreeError> {
        let id = push(&mut self.leaves, align(v, LEAF_LOG2), NodeKind::Leaf)?;
        self.lower[to_usize(l)].insert_child(v, id);
        Ok(LeafId(id))
    }
}

#[cfg(test)]
mod tests;
