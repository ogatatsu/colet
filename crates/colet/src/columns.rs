//! The columns beside home's pane, as the tab in front draws them, a view of its own in the window: the
//! search results beside home when they are, the strip the folders folded above them fold into, and the
//! folder columns scrolled sideways. Each column has its heading, its narrowing field, the headings of its
//! rows and its rows ([`column`], [`rows`]); [`scrolling`] keeps what of them is on screen and brings
//! one in sight. What is pressed or typed in them is Colet's to do, reached through its handle; home's pane,
//! which Colet draws, draws home's rows with the tab's own.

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
pub(crate) use keys::put_in_field;
pub(crate) use look::ColumnsLook;
pub(crate) use rows::{CHEVRON, MODIFIED_TRAIL, MODIFIED_WIDTH, PAGE_AHEAD, SIZE_WIDTH, row_height};
#[cfg(test)]
pub(crate) use rows::{row_id, row_part_id};

/// The tab in front draws its columns itself, from what Colet holds for every tab; what is done in them
/// is Colet's.
impl Render for Front {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(colet) = self.colet() else { return div().into_any_element() };
        // Each column's scroll and its note of the rows in sight, which the frame only reads.
        let ids = self.state.column_ids();
        self.scrolls.rows.ready(ids);
        let cx: &App = cx;
        let look = colet.read(cx).columns_look(window);
        self.render_columns(&look, window, cx)
    }
}

/// What the tab in front draws of its columns, from the tab and the [`ColumnsLook`] it is handed.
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
