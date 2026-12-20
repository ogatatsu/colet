//! Home: the favorites, the saved searches and the places, the dialogs that edit a favorite or a saved
//! search, and the drag that puts the favorites and saved searches in order, each among its own kind.
//!
//! [`HomeDragging`] owns the drag: what is carried, where it would land, where home's rows were drawn for
//! it to find its place among, and the scrolling while it is held at an edge of home's list. Colet owns
//! the rest: what home lists, kept in the settings, the column home is in the tab's state, and where the
//! keys are.
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use colet_core::entry::{Entry, Order};
use colet_state::{HomeKey, Kind};
use gpui_kit::*;

use crate::words;
use crate::{
    app::Colet,
    app::{CopyPaths, OpenInNewTab, OpenItem, RenameItem, SaveCurrent, ShowProperties},
    dialogs::Dialog,
    file_menu::FileCommand,
    menus::{Line, line, shortcut},
    metrics::Scale,
    notices::Tone,
    ops::Reasons,
    settings::{Favorite, SavedSearch, Settings},
};

mod edit;
mod view;

pub use edit::{FavoriteDialog, SavedSearchDialog};
pub use view::HomeGhost;

/// Home's rows: the favorites, the saved searches and the places, each place once.
pub fn home_entries(settings: &Settings, drives: Vec<Entry>) -> Vec<Entry> {
    let favorites = settings.favorites.iter().map(|f| Entry::folder(f.key(), &f.label()));
    let searches = settings.saved_searches.iter().map(|s| Entry { directory: false, ..Entry::folder(s.key(), s.label()) });
    let mut seen = std::collections::HashSet::new();
    favorites.chain(searches).chain(drives).filter(|e| seen.insert(HomeKey::of(&e.path).identity())).collect()
}

/// Home's headings and their rows, shared by drawing and scrolling to the focused row.
pub fn home_groups<'a>(settings: &Settings, entries: &'a [std::sync::Arc<Entry>]) -> Vec<(&'static str, Vec<&'a Entry>)> {
    let favorite = |e: &&Entry| settings.is_favorite(&e.path);
    let search = |e: &&Entry| HomeKey::of(&e.path).is_search();
    let entries = || entries.iter().map(|e| &**e);
    [
        (words::home::favorites(), entries().filter(favorite).collect::<Vec<_>>()),
        (words::home::saved_searches(), entries().filter(search).collect()),
        (words::home::places(), entries().filter(|e| !favorite(e) && !search(e)).collect()),
    ]
    .into_iter()
    .filter(|(_, rows)| !rows.is_empty())
    .collect()
}

/// The kinds of home's rows that are put in order by dragging, each among its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shelf {
    Favorite,
    Search,
}

/// A favorite or saved search dragged in home, to a new place among its own kind.
#[derive(Clone)]
pub struct HomeDrag {
    pub path: PathBuf,
    pub shelf: Shelf,
}

/// Where a drag in home would put what it carries: before the row `before`, or after the last of its kind.
#[derive(Clone, Debug, PartialEq)]
pub struct Landing {
    pub before: Option<PathBuf>,
}

/// Where each of home's rows that a drag puts in order was drawn, by its path, with its kind.
pub type HomeRows = Rc<RefCell<Vec<(PathBuf, Shelf, Bounds<Pixels>)>>>;

/// Where each of home's headings was drawn, top to bottom.
pub type HomeHeadings = Rc<RefCell<Vec<Bounds<Pixels>>>>;

/// A drag in home, putting a favorite or saved search in order among its kind.
#[derive(Default)]
pub struct HomeDragging {
    /// What is being dragged; none while no drag is under way.
    carried: Option<HomeDrag>,
    /// Where it would land; none while outside its own kind.
    landing: Option<Landing>,
    /// Where the pointer last was, and home's list then: held at an edge, it scrolls on.
    pointer: Option<(Point<Pixels>, Bounds<Pixels>)>,
    /// Home's list as the pointer last moved over it, and the zoom it is drawn at.
    list: Option<(ScrollHandle, Scale)>,
    /// Home's list is scrolling toward the edge the drag is held at.
    scrolling: bool,
    /// Where each of the rows a drag puts in order was drawn, for a drag to find its place among them.
    rows: HomeRows,
    /// Where each of home's headings was drawn: a kind reaches from its own to the next.
    headings: HomeHeadings,
}

impl HomeDragging {
    /// What is being dragged, if a drag is under way.
    pub fn carried(&self) -> Option<&HomeDrag> {
        self.carried.as_ref()
    }

    /// Where what is carried would land; none while outside its own kind.
    pub fn landing(&self) -> Option<&Landing> {
        self.landing.as_ref().filter(|_| self.carried.is_some())
    }

    /// Where the rows a drag puts in order are drawn, to be filled in as home is drawn.
    pub fn rows(&self) -> &HomeRows {
        &self.rows
    }

    /// Where home's headings are drawn, to be filled in as home is drawn.
    pub fn headings(&self) -> &HomeHeadings {
        &self.headings
    }

    /// `drag` is picked up: its row fades where it was.
    pub fn start(&mut self, drag: HomeDrag, cx: &mut Context<Self>) {
        self.carried = Some(drag);
        self.landing = None;
        cx.notify();
    }

    /// The pointer moved to `at` in the drag, with home's list drawn at `bounds`, scrolled by `scroll` and
    /// drawn at the zoom `scale` gives.
    pub fn drag_to(&mut self, at: Point<Pixels>, bounds: Bounds<Pixels>, scroll: &ScrollHandle, scale: Scale, cx: &mut Context<Self>) {
        if self.carried.is_none() {
            return;
        }
        self.pointer = Some((at, bounds));
        self.list = Some((scroll.clone(), scale));
        if self.aim() {
            cx.notify();
        }
        if drag_edge(at, bounds, scale).is_some() {
            self.keep_scrolling(cx);
        }
    }

    /// The drag is let go of over home's list: where it would land, if anywhere. The drag is over.
    pub fn drop(&mut self, cx: &mut Context<Self>) -> Option<Landing> {
        let landing = self.landing.take();
        self.end(cx);
        landing
    }

    /// The drag is over, dropped or not: nothing has moved.
    pub fn end(&mut self, cx: &mut Context<Self>) {
        self.carried = None;
        self.landing = None;
        self.pointer = None;
        self.list = None;
        cx.notify();
    }

    /// Where the drag would land: between two rows of its own kind, by the half of the row it is over.
    /// Its kind reaches from its heading to the next kind's, or the list's end: over its heading it goes
    /// first, below its last row last. Nowhere outside that. True when that moved.
    fn aim(&mut self) -> bool {
        let (Some(drag), Some((at, list))) = (&self.carried, self.pointer) else { return false };
        let landing = {
            let rows = self.rows.borrow();
            let headings = self.headings.borrow();
            let own: Vec<_> = rows.iter().filter(|(_, shelf, _)| *shelf == drag.shelf).map(|(path, _, bounds)| (path, bounds)).collect();
            let reach = own.first().zip(own.last()).map(|(first, last)| {
                let top = headings.iter().rev().map(|h| h.top()).find(|&top| top <= first.1.top()).unwrap_or(first.1.top());
                let bottom = headings.iter().map(|h| h.top()).find(|&top| top >= last.1.bottom()).unwrap_or(list.bottom());
                (top, bottom)
            });
            match reach {
                // Above its first row it lands before it; below its last, after it.
                Some((top, bottom)) if list.contains(&at) && at.y >= top && at.y < bottom => {
                    let over = own.iter().position(|(_, bounds)| at.y < bounds.bottom()).unwrap_or(own.len() - 1);
                    let (path, bounds) = own[over];
                    let before =
                        if at.y < bounds.center().y { Some(path.clone()) } else { own.get(over + 1).map(|(path, _)| (*path).clone()) };
                    Some(Landing { before })
                }
                _ => None,
            }
        };
        let moved = self.landing != landing;
        self.landing = landing;
        moved
    }

    /// Scrolls home's list while the drag is held at its edge, a step a frame.
    fn keep_scrolling(&mut self, cx: &mut Context<Self>) {
        if self.scrolling {
            return;
        }
        self.scrolling = true;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(DRAG_SCROLL_EVERY).await;
                let more = this.update(cx, |this, cx| this.scroll_step(cx)).unwrap_or(false);
                if !more {
                    break;
                }
            }
        })
        .detach();
    }

    /// One step toward the edge the drag is held at; false once it is let go of, moved off the edge, or
    /// the list is as far as it goes.
    fn scroll_step(&mut self, cx: &mut Context<Self>) -> bool {
        let step = self.carried.as_ref().and(self.pointer).zip(self.list.clone()).and_then(|((at, bounds), (scroll, scale))| {
            let way = drag_edge(at, bounds, scale)?;
            let offset = scroll.offset();
            let max = f32::from(scroll.max_offset().y);
            let to = (f32::from(offset.y) - way * scale.up(DRAG_SCROLL_STEP)).clamp(-max, 0.);
            (to != f32::from(offset.y)).then(|| (scroll, point(offset.x, px(to))))
        });
        match step {
            Some((scroll, to)) => {
                scroll.set_offset(to);
                self.aim();
                cx.notify();
                true
            }
            None => {
                self.scrolling = false;
                false
            }
        }
    }
}

/// Which of home's kinds that are put in order by dragging `path` is: a saved search, a favorite, or
/// none, as a place is.
pub fn movable(settings: &Settings, path: &Path) -> Option<Shelf> {
    if HomeKey::of(path).is_search() { Some(Shelf::Search) } else { settings.is_favorite(path).then_some(Shelf::Favorite) }
}

/// Moves the item `is` finds by `path` to just before the one it finds by `before`, or to the end.
fn move_before<T>(items: &mut Vec<T>, is: impl Fn(&T, &Path) -> bool, path: &Path, before: Option<&Path>) {
    let Some(from) = items.iter().position(|item| is(item, path)) else { return };
    if before.is_some_and(|before| is(&items[from], before)) {
        return;
    }
    let item = items.remove(from);
    let to = before.and_then(|before| items.iter().position(|item| is(item, before))).unwrap_or(items.len());
    items.insert(to, item);
}

/// How near the top or bottom of home's list a drag scrolls it.
const DRAG_EDGE: f32 = 24.;
/// How far, and how often, a drag held at an edge scrolls home's list: a step a frame, at 60 a second.
const DRAG_SCROLL_STEP: f32 = 8.;
const DRAG_SCROLL_EVERY: Duration = Duration::from_millis(16);

/// Which way home's list scrolls with a drag held at `at`: up at its top edge, down at its bottom, the
/// edges as deep as `scale` draws them.
fn drag_edge(at: Point<Pixels>, list: Bounds<Pixels>, scale: Scale) -> Option<f32> {
    if at.x < list.left() || at.x >= list.right() {
        None
    } else if at.y < list.top() + scale.px(DRAG_EDGE) {
        Some(-1.)
    } else if at.y >= list.bottom() - scale.px(DRAG_EDGE) {
        Some(1.)
    } else {
        None
    }
}

impl Colet {
    /// Keeps or lets go of the favorite `key` names: a folder's path, or a narrowed favorite's key.
    pub fn toggle_favorite(&mut self, key: &Path, cx: &mut Context<Self>) {
        let HomeKey::Folder { path, narrow } = HomeKey::of(key) else { return };
        let (path, narrow) = (path.into_owned(), narrow.map(std::borrow::Cow::into_owned));
        let found = self.stored.settings().favorite(&path, narrow.as_deref()).cloned();
        self.update_settings(
            |s| match &found {
                Some(_) => s.favorites.retain(|f| !f.is(&path, narrow.as_deref())),
                None => s.favorites.push(Favorite { path: path.clone(), name: String::new(), narrow: narrow.clone() }),
            },
            cx,
        );
        // The name given to it, or the narrowing, goes too; say so.
        if let Some(found) = found.filter(|f| !f.name.is_empty() || f.narrow.is_some()) {
            self.notify(words::home::unfavorited(found.label()), Tone::Info, cx);
        }
    }

    // ---- The drag in home ----

    /// The drag in home, while one is under way: what it carries.
    pub fn home_carried(&self, cx: &App) -> Option<HomeDrag> {
        self.home_drag.read(cx).carried().cloned()
    }

    /// A favorite or saved search is picked up in home: its row fades where it was.
    pub fn start_home_drag(&mut self, drag: &HomeDrag, cx: &mut Context<Self>) {
        self.home_drag.update(cx, |dragging, cx| dragging.start(drag.clone(), cx));
    }

    /// The pointer moved in a drag in home, with home's list drawn at `list`.
    pub fn drag_home(&mut self, at: Point<Pixels>, list: Bounds<Pixels>, cx: &mut Context<Self>) {
        let (scroll, scale) = (self.front.read(cx).scrolls.home.clone(), self.scale(cx));
        self.home_drag.update(cx, |dragging, cx| dragging.drag_to(at, list, &scroll, scale, cx));
    }

    /// The drag is let go of over home's list: what it carries goes where it would land, if anywhere.
    pub fn drop_home(&mut self, drag: &HomeDrag, cx: &mut Context<Self>) {
        let landing = self.home_drag.update(cx, |dragging, cx| dragging.drop(cx));
        let Some(Landing { before }) = landing else { return };
        let (path, before) = (drag.path.as_path(), before.as_deref());
        self.update_settings(
            |s| match drag.shelf {
                Shelf::Search => move_before(&mut s.saved_searches, |s, key| s.identity() == key.as_os_str(), path, before),
                Shelf::Favorite => {
                    move_before(&mut s.favorites, |f, key| f.home_key().identity() == HomeKey::of(key).identity(), path, before)
                }
            },
            cx,
        );
    }

    /// The drag in home is over, dropped or not: nothing has moved.
    pub fn end_home_drag(&mut self, cx: &mut Context<Self>) {
        self.home_drag.update(cx, |dragging, cx| dragging.end(cx));
    }

    // ---- Saved searches ----

    /// Saved with no name of its own, so home shows the query until one is given; with the filter it runs
    /// within, what its results are narrowed to and their order, a search apart from the same query with
    /// others.
    pub fn toggle_saved(&mut self, query: &str, filter: Option<String>, narrow: Option<String>, order: Order, cx: &mut Context<Self>) {
        if query.trim().is_empty() {
            self.notify(words::home::query_needed(), Tone::Info, cx);
            return;
        }
        let found = self.stored.settings().saved(query, filter.as_deref(), narrow.as_deref(), order).cloned();
        let query = query.to_owned();
        self.update_settings(
            |s| match &found {
                Some(found) => s.saved_searches.retain(|saved| saved != found),
                None => s.saved_searches.push(SavedSearch { name: String::new(), query, filter, narrow, order }),
            },
            cx,
        );
        // The name given to it goes too; say so.
        if let Some(found) = found {
            self.notify(words::home::unsaved(found.label()), Tone::Info, cx);
        }
    }

    /// The search showing, as the results' star and Ctrl+D keep it: its query, its filter, what its
    /// results are narrowed to now, and their order.
    pub fn toggle_saved_current(&mut self, cx: &mut Context<Self>) {
        let (query, filter, narrow) = (
            self.front.read(cx).state.query.clone(),
            self.front.read(cx).state.search_filter.clone(),
            self.front.read(cx).state.search_narrowing(),
        );
        self.toggle_saved(&query, filter, narrow, self.front.read(cx).state.search_order, cx);
    }

    /// Ctrl+D saves what the active column shows: the search (from its field too), or the folder, each
    /// narrowed as it is.
    pub fn save_current(&mut self, window: &Window, cx: &mut Context<Self>) {
        let active = &self.front.read(cx).state.columns[self.front.read(cx).state.active];
        if self.search_has_keys(window, cx) || active.kind == Kind::Search {
            self.toggle_saved_current(cx);
        } else if active.kind == Kind::Folder
            && let Some(key) = self.front.read(cx).state.favorite_key_of(active.id)
        {
            self.toggle_favorite(&key, cx);
        } else {
            self.notify(words::home::save_where(), Tone::Info, cx);
        }
    }

    // ---- The dialogs that edit a favorite or a saved search ----

    /// F2 on a saved search: its name, query, filter, narrowing and order to edit.
    pub fn open_edit(&mut self, key: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let HomeKey::Search { query, filter, narrow, order } = HomeKey::of(key) else { return };
        let Some(found) = self.stored.settings().saved(query, filter, narrow, order).cloned() else { return };
        self.take_menu();
        self.begin_dialog(window, cx);
        let (settings, stops) = (self.stored.shared_settings(), self.stops.clone());
        let dialog = cx.new(|cx| SavedSearchDialog::new(found, settings, stops, window, cx));
        self.open_own_dialog(dialog, Dialog::EditSearch, |this, change, _, _, cx| this.keep_home_change(change, cx), window, cx);
    }

    /// The favorite `key` names, its name and narrowing to edit.
    pub fn open_favorite_edit(&mut self, key: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let HomeKey::Folder { path, narrow } = HomeKey::of(key) else { return };
        let Some(found) = self.stored.settings().favorite(&path, narrow.as_deref()).cloned() else { return };
        self.take_menu();
        self.begin_dialog(window, cx);
        let settings = self.stored.shared_settings();
        let dialog = cx.new(|cx| FavoriteDialog::new(found, settings, window, cx));
        self.open_own_dialog(dialog, Dialog::EditFavorite, |this, change, _, _, cx| this.keep_home_change(change, cx), window, cx);
    }

    /// Keeps the edit one of home's dialogs asks; home lists it as it is kept.
    fn keep_home_change(&mut self, change: &HomeChange, cx: &mut Context<Self>) {
        self.update_settings(|s| change.apply(s), cx);
    }
}

/// A change to home's favorites or saved searches, as one of home's dialogs asks it.
#[derive(Clone, Debug, PartialEq)]
pub enum HomeChange {
    /// The favorite found by `original`'s folder and narrowing is `to` now.
    EditFavorite { original: Favorite, to: Favorite },
    /// The saved search found by `original`'s query, filter, narrowing and order is `to` now.
    EditSearch { original: SavedSearch, to: SavedSearch },
}

impl HomeChange {
    /// Makes the change in `settings`; with `original` gone meanwhile, nothing changes.
    pub fn apply(&self, settings: &mut Settings) {
        match self {
            HomeChange::EditFavorite { original, to } => {
                if let Some(favorite) = settings.favorites.iter_mut().find(|f| f.is(&original.path, original.narrow.as_deref())) {
                    *favorite = to.clone();
                }
            }
            HomeChange::EditSearch { original, to } => {
                let was = original.identity();
                if let Some(saved) = settings.saved_searches.iter_mut().find(|saved| saved.identity() == was) {
                    *saved = to.clone();
                }
            }
        }
    }
}

/// What a line of home's menu does that the file menu does not.
#[derive(Clone, Debug, PartialEq)]
pub enum HomeCommand {
    /// A saved search, by its row's key.
    EditSearch(PathBuf),
    Unsave(PathBuf),
}

impl Colet {
    /// The menu of rows of home: opening them, their paths, and keeping them there. What home never does,
    /// as copying, cutting, pasting or deleting, is not offered. Home picks one row at a time.
    pub(crate) fn home_lines(&self, picked: &[PathBuf], reasons: &Reasons) -> Vec<Line> {
        let [path] = picked else { return Vec::new() };
        let path = path.clone();
        let in_tab = line(
            "menu-open-tab",
            "app-window",
            words::open_in_new_tab(),
            shortcut(OpenInNewTab),
            None,
            FileCommand::OpenInTab(path.clone()),
        );
        if HomeKey::of(&path).is_search() {
            return vec![
                line("menu-open", "external-link", words::open(), shortcut(OpenItem), None, FileCommand::Open),
                in_tab,
                line("menu-copy-query", "link", words::home::copy_query(), shortcut(CopyPaths), None, FileCommand::CopyPath).grouped(),
                line(
                    "menu-edit-search",
                    "pencil-line",
                    words::edit_command(),
                    shortcut(RenameItem),
                    None,
                    HomeCommand::EditSearch(path.clone()),
                )
                .grouped(),
                line("menu-unsave", "star", words::unsave_search(), None, None, HomeCommand::Unsave(path)),
            ];
        }
        let mut lines = vec![
            line("menu-open", "external-link", words::open(), shortcut(OpenItem), None, FileCommand::Open),
            in_tab,
            line("menu-explorer", "folder-open", words::show_in_explorer(), None, reasons.explorer, FileCommand::Explorer),
            line("menu-copy-path", "link", words::copy_path(), shortcut(CopyPaths), reasons.copy_path, FileCommand::CopyPath).grouped(),
        ];
        // F2 on a favorite edits it: a place has nothing to edit, and its folder is not renamed from here.
        let favorite = self.stored.settings().is_favorite(&path);
        if favorite {
            lines.push(line("menu-edit-favorite", "pencil-line", words::edit_command(), shortcut(RenameItem), None, FileCommand::Rename));
        }
        lines.push(line(
            "menu-favorite",
            if favorite { "star-fill" } else { "star" },
            if favorite { words::remove_favorite() } else { words::add_favorite() },
            shortcut(SaveCurrent),
            None,
            FileCommand::Favorite(path),
        ));
        lines[4].group = true;
        lines.push(
            line("menu-properties", "info", words::properties(), shortcut(ShowProperties), reasons.properties, FileCommand::Properties)
                .grouped(),
        );
        lines.push(line("menu-windows", "ellipsis", words::more_options(), None, reasons.shell, FileCommand::Windows));
        lines
    }

    /// Does what the line picked in home's menu says.
    pub(crate) fn run_home_command(&mut self, command: HomeCommand, window: &mut Window, cx: &mut Context<Self>) {
        match command {
            HomeCommand::EditSearch(key) => self.open_edit(&key, window, cx),
            HomeCommand::Unsave(key) => {
                if let HomeKey::Search { query, filter, narrow, order } = HomeKey::of(&key) {
                    self.toggle_saved(query, filter.map(str::to_owned), narrow.map(str::to_owned), order, cx);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Entry, Favorite, HomeChange, Order, SavedSearch, Settings, Shelf, home_entries, home_groups, movable, move_before};
    use std::path::Path;

    #[test]
    fn an_edit_finds_what_it_edits_by_what_it_was() {
        let narrowed = Favorite { narrow: Some("pdf".into()), ..Favorite::new(r"D:\work") };
        let search = |query: &str| SavedSearch { query: query.into(), ..Default::default() };
        let mut settings = Settings {
            favorites: vec![Favorite::new(r"D:\work"), narrowed.clone()],
            saved_searches: vec![search("ext:pdf"), search("dm:today")],
            ..Default::default()
        };
        // The folder's other favorite, narrowed apart, is left as it is.
        let to = Favorite { name: "PDF".into(), ..narrowed.clone() };
        HomeChange::EditFavorite { original: narrowed, to: to.clone() }.apply(&mut settings);
        assert_eq!(settings.favorites, [Favorite::new(r"D:\work"), to]);
        let to = SavedSearch { name: "today".into(), ..search("dm:today dm:yesterday") };
        HomeChange::EditSearch { original: search("dm:today"), to: to.clone() }.apply(&mut settings);
        assert_eq!(settings.saved_searches, [search("ext:pdf"), to.clone()]);
        // Gone meanwhile, nothing changes.
        HomeChange::EditSearch { original: search("size:>1gb"), to: search("x") }.apply(&mut settings);
        assert_eq!(settings.saved_searches, [search("ext:pdf"), to]);
    }

    #[test]
    fn lists_favorites_then_saved_searches_then_drives_each_once() {
        let settings = Settings {
            favorites: vec![r"D:\Work".into(), r"C:\".into()],
            saved_searches: vec![
                SavedSearch { name: "PDF".into(), query: "ext:pdf".into(), filter: None, narrow: None, order: Order::default() },
                SavedSearch {
                    name: "猫".into(), query: "cat".into(), filter: Some("画像".into()), narrow: None, order: Order::default()
                },
            ],
            ..Settings::default()
        };
        let entries = home_entries(&settings, vec![Entry::folder(r"C:\", "OS (C:)"), Entry::folder(r"D:\", "D:")]);
        let rows: Vec<(&str, &str)> = entries.iter().map(|e| (e.path.to_str().unwrap(), e.name.as_str())).collect();
        assert_eq!(rows, [(r"D:\Work", "Work"), (r"C:\", "C:"), ("search:ext:pdf", "PDF"), ("search:cat\0画像", "猫"), (r"D:\", "D:")]);
        assert!(!entries[2].directory);
    }

    #[test]
    fn takes_a_place_in_another_case_as_the_same_but_not_a_query() {
        let search =
            |query: &str| SavedSearch { name: String::new(), query: query.into(), filter: None, narrow: None, order: Order::default() };
        let settings =
            Settings { favorites: vec![r"c:\".into()], saved_searches: vec![search("ext:PDF"), search("ext:pdf")], ..Settings::default() };
        assert!(settings.is_favorite(Path::new(r"C:\")) && settings.is_favorite(Path::new("C:")));
        let entries = home_entries(&settings, vec![Entry::folder(r"C:\", "OS (C:)")]);
        let paths: Vec<&str> = entries.iter().map(|e| e.path.to_str().unwrap()).collect();
        assert_eq!(paths, [r"c:\", "search:ext:PDF", "search:ext:pdf"]);
    }

    #[test]
    fn groups_each_row_under_its_kind() {
        let settings = Settings {
            favorites: vec![r"D:\Work".into()],
            saved_searches: vec![SavedSearch {
                name: "PDF".into(),
                query: "ext:pdf".into(),
                filter: None,
                narrow: None,
                order: Order::default(),
            }],
            ..Settings::default()
        };
        let entries: Vec<std::sync::Arc<Entry>> =
            home_entries(&settings, vec![Entry::folder(r"C:\", "OS (C:)"), Entry::folder(r"D:\", "D:")])
                .into_iter()
                .map(std::sync::Arc::new)
                .collect();
        let groups: Vec<(&str, Vec<&str>)> = home_groups(&settings, &entries)
            .into_iter()
            .map(|(title, rows)| (title, rows.into_iter().map(|e| e.path.to_str().unwrap()).collect()))
            .collect();
        assert_eq!(groups, [("お気に入り", vec![r"D:\Work"]), ("保存した検索", vec!["search:ext:pdf"]), ("場所", vec![r"C:\", r"D:\"])]);
        assert_eq!(movable(&settings, Path::new("search:ext:pdf")), Some(Shelf::Search));
        assert_eq!(movable(&settings, Path::new(r"D:\Work")), Some(Shelf::Favorite));
        assert_eq!(movable(&settings, Path::new(r"D:\")), None);
    }

    #[test]
    fn moves_an_item_before_another_or_to_the_end() {
        let moved = |path: &str, before: Option<&str>| {
            let mut items = vec![Path::new("a"), Path::new("b"), Path::new("c"), Path::new("d")];
            move_before(&mut items, |item, key| *item == key, Path::new(path), before.map(Path::new));
            items.into_iter().map(|item| item.to_str().unwrap()).collect::<Vec<_>>()
        };
        assert_eq!(moved("c", Some("a")), ["c", "a", "b", "d"]);
        assert_eq!(moved("a", Some("c")), ["b", "a", "c", "d"]);
        assert_eq!(moved("b", None), ["a", "c", "d", "b"]);
        // Before itself, or before the one after it: where it was.
        assert_eq!(moved("b", Some("b")), ["a", "b", "c", "d"]);
        assert_eq!(moved("b", Some("c")), ["a", "b", "c", "d"]);
        // Not there to move.
        assert_eq!(moved("x", Some("a")), ["a", "b", "c", "d"]);
    }
}
