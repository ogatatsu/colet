//! What the columns are drawn with that is not the tab's own: what every tab shares, and how the window
//! stands as it draws them. Colet makes it as its frame begins and hands it to the columns, which draw
//! from it and from the tab alone; the rows a list lays out after the frame is built read the same one.

use std::{path::PathBuf, rc::Rc};

use colet_state::ColumnId;
use gpui_kit::base::input::InputState;
use gpui_kit::component::menu::PopupMenu;
use gpui_kit::*;

use crate::{
    app::Colet,
    columns::keys::RowsFocus,
    home::{HomeDrag, HomeDragging},
    icons::Icons,
    ops::Operations,
    settings::Settings,
    sorts::Sorts,
    stops::Stops,
    view::KeyMenuAnchor,
};

/// What the columns draw with apart from the tab: read out of Colet once a frame, as it then stands.
pub(crate) struct ColumnsLook {
    /// The width of each folder's column, given at 100%, as the user dragged it.
    pub column_width: f32,
    /// The width of the search results beside home.
    pub search_width: f32,
    /// The width of home's pane, which a row carried in home is drawn as wide as.
    pub sidebar_width: f32,
    pub settings: Rc<Settings>,
    pub sorts: Rc<Sorts>,
    /// The buttons Tab stops at, Colet's own.
    pub stops: Stops,
    pub icons: Icons,
    /// The drag putting home's rows in order.
    pub home_drag: Entity<HomeDragging>,
    /// What is on the clipboard, which marks the rows it holds.
    pub operations: Entity<Operations>,
    /// Where the keys are on the rows.
    pub rows_focus: RowsFocus,
    /// Where the menu key's menu drops from, which the row and heading the keys are on note as drawn.
    pub key_menu: KeyMenuAnchor,
    /// The file menu open: the column it is on, and what in it (see [`crate::file_menu::Menu`]).
    pub file_menu: Option<(ColumnId, Option<Vec<PathBuf>>)>,
    /// The column whose own order's menu is open, and the menu.
    pub sort_menu: Option<(ColumnId, Entity<PopupMenu>)>,
    /// A menu lies over the window, whichever.
    pub menu_open: bool,
    /// A dialog covers the window.
    pub dialog_open: bool,
    /// The left button is down on a row, which a move may yet drag out.
    pub pressing: bool,
    /// The column worked in is framed and its selection lit: see [`Colet::columns_marked`].
    pub columns_marked: bool,
    /// The keys are on home's rows or the columns': see [`Colet::keys_in_column`].
    pub keys_in_column: bool,
    /// The field whose menu is open, which keeps the keys for it.
    pub text_menu_on: Option<Entity<InputState>>,
}

impl ColumnsLook {
    /// The row carried in home, if one is.
    pub(crate) fn home_carried(&self, cx: &App) -> Option<HomeDrag> {
        self.home_drag.read(cx).carried().cloned()
    }

    /// The field has the keys, or its menu has them for it, as [`Colet::has_keys`] tells.
    pub(crate) fn has_keys(&self, input: &Entity<InputState>, window: &Window, cx: &App) -> bool {
        input.read(cx).focus_handle(cx).is_focused(window) || self.text_menu_on.as_ref() == Some(input)
    }
}

impl Colet {
    /// What the columns are drawn with this frame, as Colet stands now and the keys are in `window`.
    pub(crate) fn columns_look(&self, window: &Window) -> Rc<ColumnsLook> {
        Rc::new(ColumnsLook {
            column_width: self.widths.column,
            search_width: self.widths.search,
            sidebar_width: self.widths.sidebar,
            settings: self.stored.shared_settings(),
            sorts: self.stored.shared_sorts(),
            stops: self.stops.clone(),
            icons: self.icons.clone(),
            home_drag: self.home_drag.clone(),
            operations: self.operations.clone(),
            rows_focus: self.rows_focus(),
            key_menu: self.key_menu.clone(),
            file_menu: self.menu().map(|menu| (menu.column, menu.paths.clone())),
            sort_menu: self.column_sort_open().zip(self.overlays.menu().cloned()),
            menu_open: self.overlays.popup().is_some(),
            dialog_open: self.overlays.has_dialog(),
            pressing: self.press.is_some(),
            columns_marked: self.columns_marked(window),
            keys_in_column: self.keys_in_column(window),
            text_menu_on: self.text_menu().map(|menu| menu.input.clone()),
        })
    }
}
