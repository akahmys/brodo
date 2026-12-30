//! A change of the refined region: every level edited at once, and committed with a remap for
//! each.

use std::collections::BTreeMap;

use super::{Levels, child_origin, leaf_at, leaf_of, octant};
use crate::error::LevelsError;
use crate::topology::{LeafSource, Remap, TopologyEditor};
use crate::tree::Coord;

impl Levels {
    /// An editor of a copy of this set, which stays usable with its fields.
    pub fn edit(&self) -> LevelsEditor<'_> {
        LevelsEditor {
            old: self,
            editors: self.topologies.iter().map(crate::topology::Topology::edit).collect(),
            marks: vec![BTreeMap::new(); self.masks.len()],
        }
    }
}

/// Edits a copy of a set of levels; `commit` makes it a new set. The number of levels stays:
/// one to be refined into later is made empty, `Topology::new()`.
#[derive(Debug)]
pub struct LevelsEditor<'a> {
    old: &'a Levels,
    editors: Vec<TopologyEditor<'a>>,
    /// The masks changed, by level and leaf origin.
    marks: Vec<BTreeMap<Coord, u8>>,
}

impl<'a> LevelsEditor<'a> {
    /// Level 0's editor, to change the domain itself. Its leaves are activated before they
    /// are refined, and coarsened before they are removed, or `commit` refuses the set.
    pub fn base(&mut self) -> Option<&mut TopologyEditor<'a>> {
        self.editors.first_mut()
    }

    /// Refines the octant of level `level` holding its voxel `v`: marks it, and makes the
    /// next level's leaf over it, its values the background until the caller fills them. An
    /// octant refined already stays as it is. Refused where the next level is not in the set,
    /// no leaf of the level holds the voxel, or the next level's coordinates would leave the
    /// `i32` range.
    pub fn refine(&mut self, level: usize, v: Coord) -> Result<(), LevelsError> {
        let (leaf, mask) = self.mask(level, v)?;
        let k = octant(v);
        let over = child_origin(leaf, k).ok_or(LevelsError::OutOfRange { level, leaf })?;
        self.editor(level + 1)?.activate(over)?;
        self.mark(level, leaf, mask | 1 << k)
    }

    /// Coarsens the octant of level `level` holding its voxel `v`: clears its mark, and
    /// removes the next level's leaf over it with its values, which the caller takes down
    /// first where they are wanted. An octant not refined stays as it is. Refused where that
    /// leaf is refined itself.
    pub fn coarsen(&mut self, level: usize, v: Coord) -> Result<(), LevelsError> {
        let (leaf, mask) = self.mask(level, v)?;
        let k = octant(v);
        if mask >> k & 1 == 0 {
            return Ok(());
        }
        if let Some(over) = child_origin(leaf, k)
            && self.editor(level + 1)?.holds_leaf(over)
        {
            if level + 1 < self.marks.len() && self.mask(level + 1, over)?.1 != 0 {
                return Err(LevelsError::StillRefined { level, voxel: v });
            }
            self.editor(level + 1)?.deactivate(over)?;
        }
        self.mark(level, leaf, mask & !(1 << k))
    }

    /// The edited set, and for each level the remap to its topology from the old one, by
    /// which `Field::remap` moves each of that level's fields. Refused as `Levels::new`
    /// refuses a set.
    pub fn commit(self) -> Result<(Levels, Vec<Remap>), LevelsError> {
        let (mut topologies, mut remaps) = (Vec::new(), Vec::new());
        for editor in self.editors {
            let (t, remap) = editor.commit()?;
            topologies.push(t);
            remaps.push(remap);
        }
        let mut masks = Vec::new();
        for (((t, remap), changed), old) in
            topologies.iter().zip(&remaps).zip(&self.marks).zip(&self.old.masks)
        {
            let mut level = Vec::with_capacity(t.leaf_count());
            for (n, from) in t.leaf_numbers().zip(remap.leaf_sources()) {
                let kept = match from {
                    LeafSource::Leaf(m) => old.get(m.get() as usize).copied().unwrap_or(0),
                    LeafSource::Split(_) | LeafSource::Background => 0,
                };
                level.push(changed.get(&t.leaf_origin(n)?).copied().unwrap_or(kept));
            }
            masks.push(level);
        }
        Ok((Levels::new(topologies, masks)?, remaps))
    }

    fn editor(&mut self, level: usize) -> Result<&mut TopologyEditor<'a>, LevelsError> {
        self.editors.get_mut(level).ok_or(LevelsError::UnknownLevel(level))
    }

    fn mark(&mut self, level: usize, leaf: Coord, mask: u8) -> Result<(), LevelsError> {
        let marks = self.marks.get_mut(level).ok_or(LevelsError::UnknownLevel(level + 1))?;
        marks.insert(leaf, mask);
        Ok(())
    }

    /// The origin of level `level`'s leaf holding its voxel `v`, and that leaf's mask as
    /// edited so far; refused on the finest level, whose leaves have none.
    fn mask(&mut self, level: usize, v: Coord) -> Result<(Coord, u8), LevelsError> {
        let old = self.old;
        if !self.editor(level)?.holds_leaf(v) {
            return Err(LevelsError::NotALeaf { level, voxel: v });
        }
        let leaf = leaf_at(v);
        let changed = self.marks.get(level).ok_or(LevelsError::UnknownLevel(level + 1))?;
        if let Some(mask) = changed.get(&leaf) {
            return Ok((leaf, *mask));
        }
        let kept = match leaf_of(old.topology(level)?, leaf) {
            Some(n) => old.refined(level, n)?,
            None => 0,
        };
        Ok((leaf, kept))
    }
}
