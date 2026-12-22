//! A column: its heading, narrowing field, headings, rows and the edge that widens it.

use std::rc::Rc;

use colet_core::{entry::Sort, paths::shown, time};

use colet_state::{Column, ColumnId, Kind};
use gpui_kit::component::{
    Disableable, Selectable, Sizable,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    spinner::Spinner,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::words;
use crate::{
    app::*,
    column_order::Orders,
    columns::{ColumnsEvent, ColumnsLook},
    menus,
    metrics::{self, scaled},
    stops::Stop,
    tabs::Front,
    theme::ActivePalette,
    view::*,
};

use super::{CELL_GAP, CHEVRON, LIST_END, MODIFIED_TRAIL, MODIFIED_WIDTH, SIZE_WIDTH};

/// How many the column holds, in its heading: narrowed, how many show of how many in all. Nothing while it
/// cannot be listed or has not been yet.
fn count_text(c: &Column) -> String {
    match counts(c) {
        Some((shown, Some(of))) => format!("{shown} / {of}"),
        Some((shown, None)) => shown,
        None => String::new(),
    }
}

/// How many the column holds, said in full, with what they are: the status bar's count and the tip of
/// the heading's. Nothing while it cannot be listed or has not been yet, nor for home.
pub(crate) fn count_said(c: &Column) -> Option<String> {
    Some(match counts(c)? {
        (shown, Some(of)) => words::status::items_of(&shown, &of),
        (shown, None) => words::status::items(&shown),
    })
}

/// How many show, and narrowed, of how many in all.
fn counts(c: &Column) -> Option<(String, Option<String>)> {
    let n = |n: usize| time::count(n as u64);
    match &c.narrow {
        _ if c.kind == Kind::Home || c.error.is_some() || c.unread() => None,
        // Everything narrows the results: how many it lets through, of how many the search finds.
        Some(w) if c.kind == Kind::Search => Some((n(c.total), Some(n(w.whole)))),
        Some(w) if !w.text().is_empty() => Some((n(c.entries.len()), Some(n(c.shown_total())))),
        _ => Some((n(c.shown_total()), None)),
    }
}

impl Colet {
    /// Shift+↑↓, with Ctrl adding: picks rows on the way, or in home, which picks one at a time, moves as
    /// the arrows do.
    pub(crate) fn extend_step(&mut self, by: isize, add: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.front.read(cx).state.in_home() {
            self.step(by, window, cx);
            return;
        }
        self.front.update(cx, |front, _| front.state.extend_step(by, add));
        self.changed(cx);
    }

    /// What starts a drag widening what `of` names, from `width`, pressed on its edge.
    pub(crate) fn start_resizing(&self, of: WidthOf, width: f32) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
        self.listener(move |this, event: &MouseDownEvent, _, cx| {
            this.widths.start_resize(of, event.position.x, width);
            cx.stop_propagation();
        })
    }
}

/// The edge a drag widens a column from: astride its border, so its scrollbar stays clear of it. `press`
/// starts the drag, and keeps the press from what lies under the edge. None while a dialog covers it.
pub(crate) fn resizer(
    id: &'static str,
    covered: bool,
    press: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let p = cx.palette();
    // Over what lies past the border, drawn after it.
    if covered {
        return div().into_any_element();
    }
    let handle = div()
        .id(id)
        .group(id)
        .absolute()
        .top_0()
        // Off the columns' scrollbar along the bottom, which it would take the presses of.
        .bottom(scaled(SCROLLBAR_WIDTH))
        .right(scaled(-RESIZER_WIDTH / 2.))
        .w(scaled(RESIZER_WIDTH))
        .flex()
        .justify_center()
        .cursor_col_resize()
        // A line on the border, not a band over the rows.
        .child(div().w_0p5().h_full().group_hover(id, |d| d.bg(p.accent)))
        .on_mouse_down(MouseButton::Left, press)
        .test_support();
    on_top(handle).into_any_element()
}

/// The columns' parts, drawn from the tab in front and the [`ColumnsLook`] [`crate::columns::Columns`] hands it.
impl Front {
    pub(crate) fn message(&self, icon_name: &'static str, text: String, cx: &App) -> Div {
        let p = cx.palette();
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_3()
            .px_4()
            .py_8()
            .text_xs()
            .text_color(p.text_muted)
            .child(icon(icon_name, metrics::MESSAGE_GLYPH, p.text_faint))
            .child(div().text_center().child(text))
    }

    pub(crate) fn loading(&self, cx: &App) -> Div {
        let p = cx.palette();
        div()
            .flex()
            .items_center()
            .gap_2()
            .px_4()
            .py_3()
            .text_xs()
            .text_color(p.text_muted)
            .child(Spinner::new().icon(glyph("loader-circle")).color(p.text_muted).with_size(self.scale().px(metrics::GLYPH)))
            .child(words::column::loading())
    }

    /// What a column lists, or why it lists nothing.
    /// The column at `index` under its headings: its rows, or why it has none.
    pub(crate) fn column_body(&self, look: &Rc<ColumnsLook>, index: usize, marked: bool, window: &Window, cx: &App) -> AnyElement {
        let c = &self.state.columns[index];
        let (id, kind) = (c.id, c.kind);
        if let Some(error) = c.error.clone() {
            return self.column_error(look, id, error, window, cx);
        }
        if c.unread() {
            return self.loading(cx).into_any_element();
        }
        if c.entries.is_empty() {
            // The filter may be all that keeps the results empty: said, with a way out of it. Not when the
            // search found some and the column's own narrowing hides them.
            if kind == Kind::Search
                && let Some(filter) = &self.state.search_filter
                && c.narrow.as_ref().is_none_or(|narrow| narrow.whole == 0)
            {
                return self.none_within(look, id, filter, window, cx);
            }
            let (name, text) = match kind {
                Kind::Search if c.narrow.is_some() => (NARROW_GLYPH, words::no_match()),
                Kind::Search => ("search", words::no_match()),
                Kind::Home if c.narrow.is_some() => (NARROW_GLYPH, words::no_match()),
                Kind::Home => ("hard-drive", words::home::empty()),
                Kind::Folder if c.shown_total() > 0 && c.is_narrowed() => (NARROW_GLYPH, words::no_match()),
                Kind::Folder if c.total > 0 => ("eye-off", words::column::only_hidden()),
                Kind::Folder => ("folder", words::column::empty_folder()),
            };
            return self.message(name, text.into(), cx).into_any_element();
        }
        // The keys are on the column worked in: its focused row is ringed.
        let keys = marked && look.keys_in_column;
        if kind == Kind::Home {
            return self.home_rows(look, marked, keys, cx);
        }
        self.column_rows(look, index, marked, keys, cx)
    }

    /// That nothing the search `id` lists is within `filter`, with a button to search without it.
    fn none_within(&self, look: &ColumnsLook, id: ColumnId, filter: &str, window: &Window, cx: &App) -> AnyElement {
        let lift = Button::new(("lift-filter", id))
            .outline()
            .icon(glyph("x"))
            .label(words::search::lift_filter())
            .on_click(self.tell(|event: &ClickEvent| ColumnsEvent::LiftFilter { by_keys: event.is_keyboard() }));
        let lift = look.stops.ringed(lift, Stop::LiftFilter(id), RingAt::Round, window, cx).m(scaled(-RING_ROOM));
        self.message("funnel", words::search::none_within(filter), cx).child(lift).into_any_element()
    }

    /// Why the column `id` could not be listed, with a button to try again.
    fn column_error(&self, look: &ColumnsLook, id: ColumnId, error: String, window: &Window, cx: &App) -> AnyElement {
        let retry = Button::new(("retry", id))
            .outline()
            .icon(glyph("refresh-cw"))
            .label(words::column::retry())
            .on_click(self.tell(move |event: &ClickEvent| ColumnsEvent::Retry { column: id, by_keys: event.is_keyboard() }));
        let retry = look.stops.ringed(retry, Stop::Retry(id), RingAt::Round, window, cx).m(scaled(-RING_ROOM));
        self.message("circle-alert", words::sentence(error), cx).child(retry).into_any_element()
    }

    pub(crate) fn render_column(&self, look: &Rc<ColumnsLook>, index: usize, window: &Window, cx: &App) -> AnyElement {
        let p = cx.palette();
        let marked = index == self.state.active && look.columns_marked;
        let c: &Column = &self.state.columns[index];
        let (id, kind) = (c.id, c.kind);
        let (width, of) = match kind {
            Kind::Search => (look.search_width, WidthOf::Search),
            _ => (look.column_width, WidthOf::Column),
        };
        let title = words::column_title(c).into_owned();
        let header_title = title.clone();
        let count = count_text(c);
        let count_tip = count_said(c);
        let narrowed = c.is_narrowed();
        let field = self.narrow_fields.input(id);
        let path = shown(&c.path);
        let star = self.star_button(look, index, window, cx);
        let body = self.column_body(look, index, marked, window, cx);
        let sort_button = self.sort_button(look, index, window, cx);
        let headings = self.headings(look, index, cx);
        div()
            .id(("column", id))
            .role(Role::Group)
            .aria_label(words::column::label(&title))
            // A press anywhere in it takes the keys there, before the columns' focus would send them to
            // the first one beside home.
            .on_mouse_down(MouseButton::Left, self.tell(move |_: &MouseDownEvent| ColumnsEvent::Pressed(id)))
            // Let go, it slides on screen as a crumb brings it, even when it was already active: sliding
            // under the press would carry a button in it away from the pointer.
            .on_click(self.tell(|_: &ClickEvent| ColumnsEvent::Released))
            .on_mouse_down(
                MouseButton::Right,
                self.tell_alone(move |event: &MouseDownEvent| ColumnsEvent::ColumnMenu { column: id, at: event.position }),
            )
            .w(scaled(width))
            .flex_none()
            .h_full()
            .relative()
            .flex()
            .flex_col()
            .bg(p.surface)
            .border_r_1()
            .border_color(p.border)
            .child(
                div()
                    .id(("head", id))
                    .h(scaled(metrics::HEADING_HEIGHT))
                    .flex_none()
                    .pl_3()
                    .pr_2()
                    .flex()
                    .items_center()
                    .gap_2()
                    .border_b_1()
                    .border_color(p.border)
                    .child(
                        div()
                            .id(("title", id))
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if marked { p.text } else { p.text_muted })
                            .when(!path.is_empty(), |d| d.tip(path))
                            .child(header_title),
                    )
                    .child(
                        div()
                            .id(("count", id))
                            .text_xs()
                            .text_color(p.text_faint)
                            .when_some(count_tip, |d, said| d.aria_label(said.clone()).tip(said))
                            .child(count)
                            .test_support(),
                    )
                    .child(sort_button)
                    .child(star)
                    .when(index == self.state.active, |d| {
                        let cell = look.key_menu.heading.clone();
                        d.relative().child(canvas(move |bounds, _, _| cell.set(Some(bounds)), |_, _, _, _| {}).absolute().size_full())
                    })
                    .test_support(),
            )
            .when_some(field, |d, input| {
                d.child(
                    div()
                        .flex_none()
                        .px_2()
                        .py_1p5()
                        .border_b_1()
                        .border_color(p.border)
                        .child(self.column_narrow_field(look, id, narrowed, &input, window, cx)),
                )
            })
            .child(headings)
            .child(body)
            .child(resizer(
                if kind == Kind::Search { "search-resizer" } else { "column-resizer" },
                look.dialog_open,
                self.tell_alone(move |event: &MouseDownEvent| ColumnsEvent::Resize { of, x: event.position.x, width }),
                cx,
            ))
            // The scrolling columns' frame is drawn over their scroll, which would cut this one's edges.
            // Out by a line on the left and below, so it falls on the lines there.
            .when(marked && kind == Kind::Search, |d| d.child(on_top(active_frame(p).left(-metrics::HAIRLINE).bottom(-metrics::HAIRLINE))))
            .test_support()
            .into_any_element()
    }

    /// The star in the column's heading: keeps the folder as a favorite, or the search as a saved one, as
    /// it is narrowed now, or lets go of it.
    fn star_button(&self, look: &ColumnsLook, index: usize, window: &Window, cx: &App) -> Div {
        let p = cx.palette();
        let c = &self.state.columns[index];
        let (id, kind) = (c.id, c.kind);
        // What it is narrowed to now is part of what is kept, and so for the results is their order.
        let narrowing = c.narrowing();
        let kept = match kind {
            Kind::Search => look
                .settings
                .saved(&self.state.query, self.state.search_filter.as_deref(), narrowing.as_deref(), self.state.search_order)
                .is_some(),
            _ => look.settings.favorite(&c.path, narrowing.as_deref()).is_some(),
        };
        let label = match (kind, kept) {
            (Kind::Search, true) => words::column::unsave_search_key(),
            (Kind::Search, false) => words::column::save_search_key(),
            (_, true) => words::column::remove_favorite_key(),
            (_, false) => words::column::add_favorite_key(),
        };
        let star = Button::new(("star", id))
            .ghost()
            .xsmall()
            .icon(if kept { glyph("star-fill").text_color(p.accent) } else { glyph("star") })
            .accessibility_label(label)
            .tooltip(label)
            .on_click(self.tell(move |_: &ClickEvent| ColumnsEvent::Star { column: id, kind }));
        look.stops.ringed(star, Stop::Star(id), RingAt::Edge, window, cx)
    }

    /// The button of the column's own order, beside its star: accented while it is given one apart from
    /// the default, and its menu under it.
    fn sort_button(&self, look: &ColumnsLook, index: usize, window: &Window, cx: &App) -> AnyElement {
        let p = cx.palette();
        let c = &self.state.columns[index];
        let id = c.id;
        let (order, own) = (self.state.order_of(c, &look.sorts), self.state.own_order(c, &look.sorts).is_some());
        let menu = look.sort_menu.as_ref().filter(|(column, _)| *column == id).map(|(_, menu)| menu);
        let open = menu.is_some();
        let label = words::column::sort_order(words::order(order), own);
        let button = Button::new(("column-sort", id))
            .ghost()
            .xsmall()
            .icon(glyph("arrow-up-down").text_color(if own { p.accent } else { p.text_muted }))
            .accessibility_label(label.clone())
            // Pressed while its menu is open, and told so.
            .open(open)
            .aria_expanded(open)
            // Shown only while the menu is shut: open, the tip would lie over it.
            .when(!open, |b| b.tooltip(label))
            // ↓ opens the menu as well as Enter and Space, as with the search filter's button.
            .key_context(SORT)
            .on_action(self.tell(move |_: &OpenSort| ColumnsEvent::OpenSort(id)))
            .on_click(self.tell(move |click: &ClickEvent| ColumnsEvent::SortClicked { column: id, click: click.clone() }));
        // The button takes no listener for the press, so the box round it notes it.
        let button = look.stops.ringed(button, Stop::ColumnSort(id), RingAt::Edge, window, cx);
        div()
            .relative()
            .flex_none()
            .child(div().flex().capture_any_mouse_down(self.tell(move |_: &MouseDownEvent| ColumnsEvent::SortPressed(id))).child(button))
            .when_some(
                menu.map(|menu| {
                    menus::menu_element(menu, "column-sort-menu", words::sort_order(), self.tell(|_: &CloseMenu| ColumnsEvent::CloseMenus))
                }),
                |d, menu| d.child(drop_down(menu, MenuSide::Right, 160., Some(160.), self.scale())),
            )
            .into_any_element()
    }

    /// The headings over the column's rows, each sorting it by what it heads; the one it goes by shows
    /// the way it runs. Laid out as a row is, so each stands over its cells.
    pub(crate) fn headings(&self, look: &ColumnsLook, index: usize, cx: &App) -> AnyElement {
        let p = cx.palette();
        let kind = self.state.columns[index].kind;
        let check_all = (kind != Kind::Home).then(|| self.check_all(index));
        let state = &self.state;
        let c = &state.columns[index];
        let id = c.id;
        let order = state.order_of(c, &look.sorts);
        let search = kind == Kind::Search;
        let shown = self.cells_shown(look, index);
        let heading = |by: Sort, name: &'static str| {
            let chosen = order.by == by;
            let label = if chosen {
                words::column::sorted_by_in(words::sort_name(by), words::direction(order.descending))
            } else {
                words::column::sorted_by(words::sort_name(by))
            };
            // The sizes stand flush right, and their heading with them: its arrow goes before the name, so
            // the name ends where the sizes do.
            let flush_right = by == Sort::Size;
            let arrow = chosen.then(|| icon(if order.descending { "arrow-down" } else { "arrow-up" }, metrics::TINY_GLYPH, p.text_muted));
            let heading_id = std::sync::Arc::new(ElementId::from((name, id)));
            div()
                .id(ElementId::clone(&heading_id))
                .role(Role::Button)
                .aria_label(label)
                .h_full()
                .px_1()
                .flex()
                .items_center()
                .when(flush_right, |d| d.justify_end())
                .gap_0p5()
                .rounded(scaled(self.radii(cx).sm))
                .hover(|d| d.bg(p.hover))
                .text_color(if chosen { p.text } else { p.text_muted })
                .map(|d| {
                    let name = div()
                        .id(ElementId::NamedChild(heading_id.clone(), "name".into()))
                        .flex_none()
                        .child(words::sort_name(by))
                        .test_support();
                    if flush_right { d.children(arrow).child(name) } else { d.child(name).children(arrow) }
                })
                .on_click(self.tell(move |_: &ClickEvent| ColumnsEvent::SortBy { column: id, by }))
                .test_support()
        };
        // The row's room: the list's 4px, or the scrollbar's on the right, then the row's 8px and its 2px
        // ring, 4px of it reached over by the headings; inside, the gap between cells.
        // Each heading reaches 4px past its cells, over the gap, so its text stands where theirs does: at
        // their left, or for the sizes, at their right.
        div()
            .flex_none()
            .h_6()
            .pl_2p5()
            .pr(scaled(LIST_END + 6.))
            .flex()
            .items_center()
            .border_b_1()
            .border_color(p.border)
            .text_xs()
            .children(check_all)
            // The search results' items are in all sorts of folders, shown under their names: they sort by
            // those too, from a heading beside the name's, the rest of the room left bare.
            .map(|d| {
                if search {
                    d.child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .flex()
                            .child(heading(Sort::Name, "sort-by-name").flex_none())
                            .child(heading(Sort::Location, "sort-by-location").flex_none()),
                    )
                } else {
                    d.child(heading(Sort::Name, "sort-by-name").flex_1().min_w_0())
                }
            })
            .when(shown.modified, |d| {
                d.child(heading(Sort::Modified, "sort-by-modified").w(scaled(MODIFIED_WIDTH + MODIFIED_TRAIL + CELL_GAP)).flex_none())
            })
            .when(shown.size, |d| d.child(heading(Sort::Size, "sort-by-size").w(scaled(SIZE_WIDTH + CELL_GAP)).flex_none()))
            .child(div().w(scaled(CHEVRON + CELL_GAP)).flex_none())
            .into_any_element()
    }

    /// The checkbox heading the rows' own, over them: checked while every row shown is picked, a click
    /// then picks none, and otherwise all. Disabled while there are no rows. A Tab stop, as the library's
    /// checkbox is: Space presses it.
    fn check_all(&self, index: usize) -> impl IntoElement + use<> {
        let c = &self.state.columns[index];
        let (id, empty, all) = (c.id, c.entries.is_empty(), c.all_selected());
        div()
            .flex_none()
            .h_full()
            // Where the rows' checkboxes stand, then the gap to their names less the heading's own 4px.
            .ml_1()
            .mr_1()
            .w_4()
            .flex()
            .items_center()
            .justify_center()
            .child(
                Checkbox::new(("check-all", id))
                    .small()
                    .accessibility_label(words::select_all())
                    .checked(all)
                    .disabled(empty)
                    .on_click(self.tell(move |_: &bool| ColumnsEvent::CheckAll(id))),
            )
    }
}
