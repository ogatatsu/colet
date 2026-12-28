//! The columns beside home's pane, drawn from the tab in front ([`Columns`]): the search results beside
//! home when they are, the strip the folders folded above them fold into, and the folder columns scrolled
//! sideways. Each column has its heading, its narrowing field, the headings of its rows and its rows
//! ([`column`], [`rows`]); [`scrolling`] keeps what of them is on screen and brings one in sight. What
//! they draw with apart from the tab is the [`ColumnsLook`] Colet hands them; what is pressed or typed in
//! them the tab tells Colet ([`events`]). Home's pane, which Colet draws, draws home's rows with the
//! tab's own.

use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::{tabs::Front, theme::ActivePalette};

mod column;
mod events;
mod keys;
mod look;
mod rows;
mod scrolling;

pub(crate) use column::{count_said, resizer};
pub(crate) use events::{ColumnsEvent, Telling};
pub(crate) use keys::{ImeTold, put_in_field};
pub(crate) use look::ColumnsLook;
pub(crate) use rows::{CELL_GAP, CHEVRON, LIST_END, MODIFIED_TRAIL, MODIFIED_WIDTH, PAGE_AHEAD, SIZE_WIDTH, row_height};
#[cfg(test)]
pub(crate) use rows::{row_id, row_part_id};

/// The columns of the tab in front, drawn from the tab and the look Colet hands them, as an input is
/// drawn from its state: the tab keeps what they show and tells what is done in them, and is read as they
/// are drawn.
#[derive(IntoElement)]
pub(crate) struct Columns {
    front: Entity<Front>,
    look: Rc<ColumnsLook>,
}

impl Columns {
    pub(crate) fn new(front: &Entity<Front>, look: Rc<ColumnsLook>) -> Self {
        Self { front: front.clone(), look }
    }
}

impl RenderOnce for Columns {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.front.read(cx).render_columns(&self.look, window, cx)
    }
}

/// The columns' parts, drawn from the tab in front and the [`ColumnsLook`] [`Columns`] hands it.
impl Front {
    /// The columns' side of the window, which takes the keys for every column but home.
    pub(crate) fn render_columns(&self, look: &Rc<ColumnsLook>, window: &mut Window, cx: &App) -> AnyElement {
        let p = cx.palette();
        let beside = self.state.results_beside_home();
        let away = self.state.folded_away();
        let first = if beside { 2 } else { 1 } + away;
        let only_home = self.state.columns.len() == 1;
        let results_column = beside.then(|| self.render_column(look, 1, window, cx));
        let strip = (away > 0).then(|| self.unfold_strip(look, away, window, cx));
        let columns: Vec<AnyElement> = (first..self.state.columns.len()).map(|i| self.render_column(look, i, window, cx)).collect();
        let scrolling = self.scrolling_columns(look, columns, cx);
        let main = div()
            .id("main")
            .track_focus(&look.rows_focus.columns)
            .flex_1()
            .min_h_0()
            .flex()
            .relative()
            .bg(p.bg)
            .child(self.takes_text(&look.rows_focus.columns))
            .children(results_column)
            .children(strip)
            .child(scrolling)
            // Nothing searched or opened leaves this side dark; show where to start.
            .when(only_home, |d| d.child(self.home_hint(look, window, cx)));
        self.column_keys(look, main).into_any_element()
    }
}
