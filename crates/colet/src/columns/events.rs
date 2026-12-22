//! What is done in the columns, as the tab in front tells it: the columns are drawn by [`Front`], and
//! what a press, a click or a drag in them asks for is Colet's to do. The elements tell the tab, which
//! tells Colet a [`ColumnsEvent`]; Colet does it in [`Colet::on_columns_event`], after the input that
//! asked for it has gone through the elements.

use std::{ops::Range, path::PathBuf};

use colet_core::entry::Sort;
use colet_state::{ColumnId, Kind};
use gpui_kit::base::input::InputState;
use gpui_kit::*;

use crate::{app::*, columns::keys::ColumnKey, home::HomeDrag, tabs::Front};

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
    /// The search is to be made again without its filter, as the button of results with nothing in it asks;
    /// by the keys, they go to the results.
    LiftFilter { by_keys: bool },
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
    /// A key the columns take, while the keys are among their rows.
    Key(ColumnKey),
    /// Typed in the rows, for the column worked in's field, which is not made yet: `caret` where the IME
    /// marks it, if it does.
    Typed { text: String, caret: Option<Option<Range<usize>>> },
    /// Typed in the rows and put in the column worked in's field, which took the keys.
    TypedIn,
    /// A field's own menu, at `at`, the field having taken the keys.
    TextMenu { input: Entity<InputState>, at: Point<Pixels> },
    /// The column's field was cleared by its button: it takes the keys.
    ClearField(ColumnId),
    /// ↓ in the column's field: the first row it lets through is picked, and the keys go there.
    FieldDown(ColumnId),
    /// Esc in the column's field: it clears, then the keys go to the rows.
    FieldEscape(ColumnId),
    /// The edge of what `of` names was pressed at `x`, as wide as `width`: a drag widens it.
    Resize { of: WidthOf, x: Pixels, width: f32 },
    /// The column's order button was pressed, before its click comes: a press while its menu is open shuts
    /// it, and the click then leaves it shut.
    SortPressed(ColumnId),
    /// The open menu is to close, by the key that opens it.
    CloseMenus,
    /// One of the examples to search for, shown while nothing is searched or opened, was chosen.
    SearchFor(&'static str),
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
            ColumnsEvent::LiftFilter { by_keys } => {
                self.choose_filter(None, cx);
                // The button goes with the results it was in: the keys go to the new ones.
                if *by_keys {
                    self.come_back_to_active(window, cx);
                }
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
            ColumnsEvent::Key(key) => self.on_column_key(*key, window, cx),
            ColumnsEvent::Typed { text, caret } => self.type_into_narrowing(text, caret.clone(), window, cx),
            ColumnsEvent::TypedIn => self.changed(cx),
            ColumnsEvent::TextMenu { input, at } => self.open_text_menu(input.clone(), *at, window, cx),
            ColumnsEvent::ClearField(column) => {
                let Some(input) = self.front.read(cx).narrow_fields.input(*column) else { return };
                input.update(cx, |input, cx| {
                    input.set_value("", window, cx);
                    input.focus(window, cx);
                });
                self.narrow(*column, "", cx);
            }
            ColumnsEvent::FieldDown(column) => self.open_from_narrow_field(*column, window, cx),
            ColumnsEvent::FieldEscape(column) => self.escape_narrow_field(*column, window, cx),
            ColumnsEvent::Resize { of, x, width } => self.widths.start_resize(*of, *x, *width),
            ColumnsEvent::SortPressed(column) => {
                let open = self.column_sort_open() == Some(*column);
                self.overlays.note_press(open);
            }
            ColumnsEvent::CloseMenus => self.close_menus(true, window, cx),
            ColumnsEvent::SearchFor(query) => {
                let filter = self.chosen_filter(cx);
                self.search_for(query, filter, window, cx);
            }
        }
    }
}
