//! Where a tab is scrolled: each column's rows up and down, the columns sideways, and home's list. A tab
//! parked out of sight keeps them, and takes them up again as it comes back.
use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    rc::Rc,
};

use colet_state::{ColumnId, Kind, Showing};
use gpui_kit::{ScrollHandle, ScrollStrategy, UniformListScrollHandle};

use crate::{home::home_groups, reveal::Sideways, settings::Settings, tabs::Front};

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
    /// The row Colet just made or renamed in a column, till a listing sorts it in: where it stands before
    /// then is not where it stays, so it is brought in sight only after.
    placing: HashMap<ColumnId, PathBuf>,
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

    /// Each column of `ids` has its handle and its note of the rows in sight, for the frame to draw them
    /// with, which only reads them.
    pub fn ready(&mut self, ids: impl IntoIterator<Item = ColumnId>) {
        for id in ids {
            self.handle(id);
            self.in_sight(id);
        }
    }

    /// The handle of `id` and its note of the rows in sight, as [`ready`](Self::ready) made them.
    pub fn drawn(&self, id: ColumnId) -> (UniformListScrollHandle, InSight) {
        (self.handles.get(&id).cloned().unwrap_or_default(), self.in_sight.get(&id).cloned().unwrap_or_default())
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
        self.placing.retain(|id, _| live.contains(id));
        self.in_sight.retain(|id, _| live.contains(id));
    }
}

impl Front {
    /// The folder columns list the hidden items `showing` lets through; their rows move, so the focused
    /// ones are brought in sight again.
    pub fn show(&mut self, showing: Showing) {
        self.state.set_showing(showing);
        for c in self.state.columns.iter().filter(|c| c.kind == Kind::Folder) {
            self.scrolls.rows.moved(c.id);
        }
    }

    /// The item now at `path` was just made or renamed: where the keys are on it, it is brought in sight
    /// once a listing sorts it in (see [`placed`](Self::placed)).
    pub fn await_place(&mut self, path: &Path) {
        for c in self.state.columns.iter().filter(|c| c.kind != Kind::Home && c.focused.as_deref() == Some(path)) {
            self.scrolls.rows.placing.insert(c.id, path.to_owned());
        }
    }

    /// The column `id` took the listing asked by `request`: the row that waited for its place has it.
    pub fn placed(&mut self, id: ColumnId, request: u64) {
        let Some(index) = self.state.index_of(id) else { return };
        let c = &self.state.columns[index];
        let rows = &mut self.scrolls.rows;
        if c.request == request && rows.placing.get(&id).is_some_and(|path| c.entry(path).is_some()) {
            rows.placing.remove(&id);
            rows.moved(id);
        }
    }

    /// Each column has its scroll and its note of the rows in sight, for the frame to draw it with, and
    /// keeps its focused row in sight once it is listed; home's rows stand under the headings `settings`
    /// group them by. Called as each change to Colet settles, before it is drawn (see [`crate::app::Colet::settle`]).
    pub fn scroll_rows(&mut self, settings: &Settings) {
        let ids = self.state.column_ids();
        self.scrolls.rows.ready(ids);
        for c in &self.state.columns {
            let Some(path) = c.focused.as_ref().or(c.highlight.as_ref()) else { continue };
            match self.scrolls.rows.placing.get(&c.id) {
                Some(placing) if placing == path => continue,
                // The keys went on to another row.
                Some(_) => _ = self.scrolls.rows.placing.remove(&c.id),
                None => {}
            }
            if self.scrolls.rows.scrolled_to.get(&c.id) == Some(path) {
                continue;
            }
            let Some(index) = c.entries.iter().position(|e| &e.path == path) else { continue };
            if c.kind == Kind::Home {
                let mut row = 0;
                for (_, entries) in home_groups(settings, &c.entries) {
                    row += 1; // The heading is a child of the same scroll container.
                    if let Some(at) = entries.iter().position(|e| &e.path == path) {
                        self.scrolls.home.scroll_to_item(row + at);
                        break;
                    }
                    row += entries.len();
                }
            } else {
                let handle = self.scrolls.rows.handle(c.id);
                handle.scroll_to_item(index, ScrollStrategy::Nearest);
            }
            self.scrolls.rows.scrolled_to.insert(c.id, path.clone());
        }
    }
}
