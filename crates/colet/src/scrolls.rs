//! Where a tab is scrolled: each column's rows up and down, the columns sideways, and home's list. A tab
//! parked out of sight keeps them, and takes them up again as it comes back.
use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
};

use gpui_kit::{ScrollHandle, UniformListScrollHandle};

use crate::{reveal::Sideways, state::ColumnId};

#[derive(Default)]
pub struct Scrolls {
    pub rows: RowScrolls,
    pub sideways: Sideways,
    /// Home's list, for its scrollbar.
    pub home: ScrollHandle,
}

/// The rows of each column, scrolled up and down apart from the others.
#[derive(Default)]
pub struct RowScrolls {
    pub handles: HashMap<ColumnId, UniformListScrollHandle>,
    /// The row each column was last scrolled to bring in sight.
    pub(crate) scrolled_to: HashMap<ColumnId, PathBuf>,
    /// How many rows of each column the last frame drew in sight or above them, as its list told.
    in_sight: HashMap<ColumnId, InSight>,
}

/// How many rows of a column the last frame drew in sight or above them, noted as its list lays them out;
/// `None` until it has drawn one.
#[derive(Clone, Default)]
pub struct InSight(Rc<Cell<Option<usize>>>);

impl InSight {
    pub fn get(&self) -> Option<usize> {
        self.0.get()
    }

    pub fn set(&self, rows: usize) {
        self.0.set(Some(rows));
    }
}

impl RowScrolls {
    pub fn handle(&mut self, id: ColumnId) -> &UniformListScrollHandle {
        self.handles.entry(id).or_default()
    }

    /// Where the list of `id` notes how many of its rows it drew in sight.
    pub fn in_sight(&mut self, id: ColumnId) -> &InSight {
        self.in_sight.entry(id).or_default()
    }

    /// How many rows of `id` the last frame drew in sight or above them; `None` before one drew them.
    pub fn rows_in_sight(&self, id: ColumnId) -> Option<usize> {
        self.in_sight.get(&id).and_then(InSight::get)
    }

    /// The rows of `id` moved: the focused one is brought in sight again.
    pub fn moved(&mut self, id: ColumnId) {
        self.scrolled_to.remove(&id);
    }

    /// Only the columns `live` holds.
    pub fn keep(&mut self, live: &HashSet<ColumnId>) {
        self.handles.retain(|id, _| live.contains(id));
        self.scrolled_to.retain(|id, _| live.contains(id));
        self.in_sight.retain(|id, _| live.contains(id));
    }
}
