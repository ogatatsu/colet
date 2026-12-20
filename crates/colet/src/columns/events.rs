//! What is done in the columns, as the tab in front tells it: the columns are drawn by [`Front`], and
//! what a press, a click or a drag in them asks for is Colet's to do. The elements tell the tab, which
//! tells Colet a [`ColumnsEvent`]; Colet does it in [`Colet::on_columns_event`], after the input that
//! asked for it has gone through the elements.

use std::path::PathBuf;

use colet_core::entry::Sort;
use gpui_kit::*;

use crate::{
    app::*,
    home::HomeDrag,
    state::{ColumnId, Kind},
    tabs::Front,
};

/// What the columns ask of Colet.
#[derive(Clone)]
pub enum ColumnsEvent {
    /// The column was pressed in: it becomes the one worked in.
    Pressed(ColumnId),
    /// A press in a column was let go: it slides on screen, even when it was already the one worked in.
    Released,
    /// The column's own menu, at `at`: for the folder it lists, with nothing in it picked.
    ColumnMenu { column: ColumnId, at: Point<Pixels> },
    /// The menu for the row of `path`, at `at`: for the selection if the row is in it, else for the row.
    RowMenu { column: ColumnId, path: PathBuf, at: Point<Pixels> },
    /// The row of `path` is to open in a tab of its own, behind this one.
    OpenInTab { column: ColumnId, path: PathBuf },
    /// The row of `path` was pressed at `at`: moved far enough, held down, it is dragged out.
    RowPressed { column: ColumnId, path: PathBuf, at: Point<Pixels> },
    /// The row of `path` was clicked.
    RowClicked { column: ColumnId, kind: Kind, path: PathBuf, click: ClickEvent },
    /// The checkbox of the row of `path` was clicked.
    CheckClicked { column: ColumnId, path: PathBuf, click: ClickEvent },
    /// The checkbox heading the rows was clicked: all rows picked, or none.
    CheckAll(ColumnId),
    /// The column is to be listed again, as its error's button asks; by the keys, they go back to the
    /// columns.
    Retry { column: ColumnId, by_keys: bool },
    /// The column's star was clicked: a folder is kept in home's favorites or taken out, and the results
    /// in its saved searches.
    Star { column: ColumnId, kind: Kind },
    /// The column's order button asks for its menu, by its key.
    OpenSort(ColumnId),
    /// The column's order button was clicked: its menu opens, or shuts if open.
    SortClicked { column: ColumnId, click: ClickEvent },
    /// A heading over the rows was clicked: the column is ordered by it, or the other way.
    SortBy { column: ColumnId, by: Sort },
    /// The folders folded away above the others are to come back; by the keys, they go back to the column
    /// worked in.
    Unfold { by_keys: bool },
    /// The results' list nears the end of what it has: the next page of them.
    NextPage(ColumnId),
    /// A favorite or saved search began to be carried in home.
    HomeDragStarted(HomeDrag),
    /// The one carried in home moved to `at`, over home's rows laid in `list`.
    HomeDragged { at: Point<Pixels>, list: Bounds<Pixels> },
    /// The one carried in home was let go of.
    HomeDropped(HomeDrag),
}

impl EventEmitter<ColumnsEvent> for Front {}

/// An event the tab in front has ready to tell Colet.
#[derive(Clone)]
pub(crate) struct Telling {
    me: Option<WeakEntity<Front>>,
    event: ColumnsEvent,
}

impl Telling {
    pub(crate) fn tell(&self, cx: &mut App) {
        if let Some(me) = &self.me {
            let event = self.event.clone();
            me.update(cx, |_, cx| cx.emit(event)).ok();
        }
    }
}

impl Front {
    /// `event`, ready to be told to Colet from outside a listener.
    pub(crate) fn telling(&self, event: ColumnsEvent) -> Telling {
        Telling { me: self.me.clone(), event }
    }

    /// A listener that tells Colet what `event` makes of what the element hears.
    pub(crate) fn tell<E: ?Sized>(&self, event: impl Fn(&E) -> ColumnsEvent + 'static) -> impl Fn(&E, &mut Window, &mut App) + 'static {
        let me = self.me.clone();
        move |heard, _, cx| {
            let event = event(heard);
            if let Some(me) = &me {
                me.update(cx, |_, cx| cx.emit(event)).ok();
            }
        }
    }

    /// As [`Front::tell`], the element's own: the elements under it don't hear it.
    pub(crate) fn tell_alone<E: ?Sized>(
        &self,
        event: impl Fn(&E) -> ColumnsEvent + 'static,
    ) -> impl Fn(&E, &mut Window, &mut App) + 'static {
        let tell = self.tell(event);
        move |heard, window, cx| {
            cx.stop_propagation();
            tell(heard, window, cx);
        }
    }

    /// What redraws the tab as the columns move under the wheel: the crumbs and the edges' shades follow.
    pub(crate) fn redraw(&self) -> impl Fn(&mut App) + 'static {
        let me = self.me.clone();
        move |cx| {
            if let Some(me) = &me {
                me.update(cx, |_, cx| cx.notify()).ok();
            }
        }
    }
}

impl Colet {
    /// Does what the columns ask.
    pub(crate) fn on_columns_event(&mut self, event: &ColumnsEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            ColumnsEvent::Pressed(column) => {
                if let Some(index) = self.front.read(cx).state.index_of(*column) {
                    self.front.update(cx, |front, _| front.state.set_active(index));
                    cx.notify();
                }
            }
            ColumnsEvent::Released => self.changed(cx),
            ColumnsEvent::ColumnMenu { column, at } => self.open_menu(*column, Some(Vec::new()), *at, window, cx),
            ColumnsEvent::RowMenu { column, path, at } => {
                let state = &self.front.read(cx).state;
                let Some(index) = state.index_of(*column) else { return };
                let selected = state.columns[index].selected.holds(path);
                let paths = (!selected).then(|| vec![path.clone()]);
                self.open_menu(*column, paths, *at, window, cx);
            }
            ColumnsEvent::OpenInTab { column, path } => self.open_in_tab(*column, path, cx),
            ColumnsEvent::RowPressed { column, path, at } => self.press_row(*column, path.clone(), *at, cx),
            ColumnsEvent::RowClicked { column, kind, path, click } => self.click_row(*column, *kind, path, click, window, cx),
            ColumnsEvent::CheckClicked { column, path, click } => self.click_check(*column, path, click, cx),
            ColumnsEvent::CheckAll(column) => {
                let Some(index) = self.front.read(cx).state.index_of(*column) else { return };
                self.front.update(cx, |front, _| {
                    front.state.toggle_all(index);
                    front.state.set_active(index);
                });
                self.changed(cx);
            }
            ColumnsEvent::Retry { column, by_keys } => {
                // The button goes as the column loads: the keys go back to the columns.
                if *by_keys {
                    self.come_back_to_active(window, cx);
                }
                self.load(*column, 0, false, cx);
            }
            ColumnsEvent::Star { column, kind } => {
                if *kind == Kind::Search {
                    self.toggle_saved_current(cx);
                } else if let Some(key) = self.front.read(cx).state.favorite_key_of(*column) {
                    self.toggle_favorite(&key, cx);
                }
            }
            ColumnsEvent::OpenSort(column) => self.open_column_sort(*column, window, cx),
            ColumnsEvent::SortClicked { column, click } => {
                if self.column_sort_open() == Some(*column) {
                    self.close_menus(true, window, cx);
                } else if !self.pressed_shut(click) {
                    self.open_column_sort(*column, window, cx);
                }
            }
            ColumnsEvent::SortBy { column, by } => self.sort_by_heading(*column, *by, cx),
            ColumnsEvent::Unfold { by_keys } => {
                self.front.update(cx, |front, _| front.state.unfold());
                if *by_keys {
                    self.come_back_to_active(window, cx);
                } else {
                    self.changed(cx);
                }
            }
            ColumnsEvent::NextPage(column) => self.more(*column, cx),
            ColumnsEvent::HomeDragStarted(drag) => self.start_home_drag(drag, cx),
            ColumnsEvent::HomeDragged { at, list } => self.drag_home(*at, *list, cx),
            ColumnsEvent::HomeDropped(drag) => self.drop_home(drag, cx),
        }
    }
}
