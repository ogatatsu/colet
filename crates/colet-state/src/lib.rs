//! Where the user is: the columns on screen, what each lists and has picked, and the way back and forward.
//! Knows nothing of drawing, of where listings come from, or of the words the user is told anything in.
//!
//! [`State`] is a tab's; each of its parts is a module: a column ([`column`]), narrowing one
//! ([`narrowing`]), which hidden items show ([`hidden`]), home's keys ([`home_key`]), the way back and
//! forward ([`navigation`]), opening a place ([`opening`]), the search ([`search`]), picking
//! ([`selection`]), the listings as they come ([`listing`]), and what Colet changed on disk ([`changes`]).
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    ffi::OsString,
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
};

use colet_core::{
    entry::{Entry, Hiding, Marks, Order},
    paths::{self, ancestors, folder_name, parent_folder, path_key, shown},
};

mod changes;
mod column;
mod hidden;
mod home_key;
mod listing;
mod narrowing;
mod navigation;
mod opening;
mod path_list;
mod search;
mod selection;

pub use column::{Column, ColumnId, Kind};
pub use hidden::Showing;
pub use home_key::HomeKey;
#[cfg(test)]
pub use narrowing::found;
pub use narrowing::{Narrowing, Needles, holds, narrow_words, narrowing, room_for_a_word};
use navigation::Location;
pub use navigation::{Fold, Folded, Kept};
use opening::{Spec, reveal_chain};
pub use path_list::PathList;

/// What a tab has to tell the user, once: Colet says it in the words of the language spoken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// The folder picked in a column is gone, so the columns right of it were closed.
    ClosedRight,
}

#[derive(Clone)]
pub struct State {
    pub query: String,
    /// The search filter the results are narrowed by, by name; with one, they show with no query too.
    pub search_filter: Option<String>,
    /// The order the search results are listed in: this tab's own, kept as it searches again.
    pub search_order: Order,
    pub columns: Vec<Column>,
    /// The column being worked in.
    pub active: usize,
    past: Vec<Location>,
    future: Vec<Location>,
    /// Something to tell the user, once.
    pub notice: Option<Notice>,
    /// Paths held in another case than the disk's, found so by a listing, each with the disk's: what keeps
    /// them, a favorite, takes it too.
    pub respelled: Vec<(PathBuf, PathBuf)>,
    /// A search result or favorite opens on its own column with the folders above it folded away until
    /// asked for. Gone with the anchor.
    pub fold: Option<Fold<ColumnId>>,
    /// The folder column worked in last, which → from the results or home goes back to while it stays.
    last_folder: Option<ColumnId>,
    next_id: ColumnId,
    /// Which hidden items the folder columns list; leaving any out, they still show the one on the way to
    /// where the user is: the folder open beside, or the item pointed at.
    showing: Showing,
}

impl Default for State {
    fn default() -> Self {
        Self::new()
    }
}

impl State {
    pub fn new() -> Self {
        let mut state = Self {
            query: String::new(),
            search_filter: None,
            search_order: Order::default(),
            columns: Vec::new(),
            active: 0,
            past: Vec::new(),
            future: Vec::new(),
            notice: None,
            respelled: Vec::new(),
            fold: None,
            last_folder: None,
            next_id: 0,
            showing: Showing { hidden: true, protected: true },
        };
        let home = state.column(Kind::Home, Path::new(""), None);
        state.columns.push(home);
        state
    }

    fn column(&mut self, kind: Kind, path: &Path, highlight: Option<PathBuf>) -> Column {
        self.next_id += 1;
        Column::new(self.next_id, kind, path, highlight)
    }

    pub fn index_of(&self, id: ColumnId) -> Option<usize> {
        self.columns.iter().position(|c| c.id == id)
    }

    /// The columns' ids, left to right.
    pub fn column_ids(&self) -> Vec<ColumnId> {
        self.columns.iter().map(|c| c.id).collect()
    }

    /// There is a search among the columns.
    pub fn searches(&self) -> bool {
        self.columns.iter().any(|c| c.kind == Kind::Search)
    }

    /// The deepest folder open; none while only home or the results are.
    pub fn deepest_folder(&self) -> Option<&Path> {
        self.columns.iter().rev().find(|c| c.kind == Kind::Folder).map(|c| c.path.as_path())
    }

    /// What there is to tell the user, told once: taken, it is gone.
    pub fn take_notice(&mut self) -> Option<Notice> {
        self.notice.take()
    }

    /// The paths found held in another case than the disk's since last asked, each with the disk's.
    pub fn take_respelled(&mut self) -> Vec<(PathBuf, PathBuf)> {
        std::mem::take(&mut self.respelled)
    }

    /// The column worked in is home.
    pub fn in_home(&self) -> bool {
        self.columns.get(self.active).is_some_and(|c| c.kind == Kind::Home)
    }

    /// The favorite the star and Ctrl+D of the folder column `id` keep: its folder, narrowed as it is now;
    /// none if the column has closed since.
    pub fn favorite_key_of(&self, id: ColumnId) -> Option<PathBuf> {
        let c = &self.columns[self.index_of(id)?];
        Some(HomeKey::favorite(&c.path, c.narrowing().as_deref()).key())
    }

    /// Whether the search results stand beside home.
    pub fn results_beside_home(&self) -> bool {
        self.columns.get(1).is_some_and(|c| c.kind == Kind::Search)
    }

    /// The column of the folder the one row picked in home opened, while it is open still: the folders
    /// above it may be folded before it, and the user may have gone deeper. None once the columns have
    /// left it, as for a folder above it folded and another picked there, or with no folder picked.
    pub fn opened_from_home(&self) -> Option<usize> {
        let [key] = self.columns[0].selected.as_slice() else { return None };
        if HomeKey::of(key).is_search() {
            return None;
        }
        let path = path_key(&HomeKey::on_disk(key));
        self.columns.iter().rposition(|c| c.kind == Kind::Folder && path_key(&c.path) == path)
    }
}
#[cfg(test)]
// A mark is a list of ranges, most often holding only one.
#[allow(clippy::single_range_in_vec_init)]
mod tests;
