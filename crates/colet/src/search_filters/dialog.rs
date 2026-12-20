//! The search filters' dialog: the list, one filter added or edited, and the deletion asked about.
//!
//! [`FiltersDialog`] owns which of them shows, the fields of the edit and whether what they hold can be kept.
//! It changes nothing itself: what is to be kept is told through [`FiltersEvent::Change`], which Colet keeps
//! in the settings and has the tabs follow, handing the settings back through
//! [`FiltersDialog::set_settings`].
use std::rc::Rc;

use gpui_kit::base::input::{InputEvent, InputState};
use gpui_kit::component::{
    Disableable, Sizable,
    button::{Button, ButtonVariants},
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::{FilterChange, filter_tool_id};
use crate::words;
use crate::{
    dialogs::{DialogParts, field, field_problem, label, push},
    metrics,
    settings::{SearchFilter, Settings},
    stops::{FilterTool, Stop, Stops},
    theme::ActivePalette,
    view::RingAt,
};

/// The search filters, to add to, put in order, edit or delete.
pub struct FiltersDialog {
    page: Page,
    /// The settings as Colet last handed them: the filters listed, and the names an edit cannot take.
    settings: Rc<Settings>,
    stops: Stops,
    /// The keys' place in the dialog while no field has them: the list, and the deletion asked about.
    focus: FocusHandle,
    /// What the edit's fields tell: let go of as the edit ends.
    _fields: Vec<Subscription>,
}

/// Which of the dialog's pages shows.
enum Page {
    List,
    Edit(FilterEdit),
    /// The deletion of the filter named so, asked about first.
    Delete(String),
}

/// A filter being added, or edited, found by the name it had as the edit began.
pub struct FilterEdit {
    pub original: Option<String>,
    pub name: Entity<InputState>,
    pub query: Entity<InputState>,
}

/// What is done in the dialog that is Colet's to do.
pub enum FiltersEvent {
    /// The filters are to change so: kept in the settings, and followed by what names them.
    Change(FilterChange),
    /// The dialog is closed.
    Close,
    /// A field's menu, at `at`, opened by a right press on it.
    TextMenu { input: Entity<InputState>, at: Point<Pixels> },
}

impl EventEmitter<FiltersEvent> for FiltersDialog {}

/// What the dialog is drawn with that Colet holds.
pub struct FiltersLook {
    /// The field whose menu is open, which keeps its ring while the menu has the keys.
    pub text_menu: Option<Entity<InputState>>,
}

impl FiltersDialog {
    /// The list of `settings`' filters. `focus` takes the keys while no field has them.
    pub fn new(settings: Rc<Settings>, stops: Stops, focus: FocusHandle) -> Self {
        Self { page: Page::List, settings, stops, focus, _fields: Vec::new() }
    }

    /// The settings as they are now that Colet kept a change.
    pub fn set_settings(&mut self, settings: Rc<Settings>, cx: &mut Context<Self>) {
        self.settings = settings;
        cx.notify();
    }

    /// The filter being added or edited, if one is.
    pub fn editing(&self) -> Option<&FilterEdit> {
        match &self.page {
            Page::Edit(edit) => Some(edit),
            _ => None,
        }
    }

    /// The filter whose deletion is asked about, if one is.
    #[cfg(test)]
    pub fn deleting(&self) -> Option<&str> {
        match &self.page {
            Page::Delete(name) => Some(name),
            _ => None,
        }
    }

    /// The fields of the page showing, in their order.
    pub fn fields(&self) -> Vec<Entity<InputState>> {
        self.editing().map(|edit| vec![edit.name.clone(), edit.query.clone()]).unwrap_or_default()
    }

    /// Esc: from an edit or a deletion back to the list. False on the list, which Esc closes.
    pub fn step_back(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if matches!(self.page, Page::List) {
            return false;
        }
        self.show_list(window, cx);
        true
    }

    /// The list, back from an edit or a deletion asked about.
    fn show_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.page = Page::List;
        self._fields.clear();
        self.focus.focus(window, cx);
        cx.notify();
    }

    /// Edits the filter named `original`, or adds one.
    fn edit(&mut self, original: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let found = original.as_deref().and_then(|name| self.settings.filters.iter().find(|f| f.name == name)).cloned().unwrap_or_default();
        let name = cx.new(|cx| InputState::new(window, cx).placeholder(words::search::filter_name_placeholder()).default_value(found.name));
        let query = cx.new(|cx| InputState::new(window, cx).placeholder("ext:jpg;png;gif").default_value(found.query));
        self._fields = [&name, &query]
            .into_iter()
            .map(|input| {
                cx.palette().style_input(input, cx);
                cx.subscribe_in(input, window, |this: &mut Self, _, event, window, cx| match event {
                    InputEvent::PressEnter { .. } => this.submit(window, cx),
                    InputEvent::Change | InputEvent::Focus | InputEvent::Blur => cx.notify(),
                })
            })
            .collect();
        name.update(cx, |input, cx| input.focus(window, cx));
        self.page = Page::Edit(FilterEdit { original, name, query });
        cx.notify();
    }

    /// Why the edited filter cannot be kept as it stands, if it cannot; empty when no word is needed.
    fn problem(&self, cx: &App) -> Option<&'static str> {
        let edit = self.editing()?;
        let name = edit.name.read(cx).value().trim().to_owned();
        if name.is_empty() || edit.query.read(cx).value().trim().is_empty() {
            Some("")
        } else if edit.original.as_deref() != Some(name.as_str()) && self.settings.filter_query(&name).is_some() {
            Some(words::search::filter_exists())
        } else {
            None
        }
    }

    /// Keeps the filter edited, and goes back to the list.
    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.problem(cx).is_some() {
            return;
        }
        let Some(edit) = self.editing() else { return };
        let to = SearchFilter { name: edit.name.read(cx).value().trim().to_owned(), query: edit.query.read(cx).value().trim().to_owned() };
        let change = match edit.original.clone() {
            None => FilterChange::Add(to),
            Some(from) => FilterChange::Edit { from, to },
        };
        cx.emit(FiltersEvent::Change(change));
        self.show_list(window, cx);
    }

    /// Asks before the filter named `name` goes.
    fn ask_delete(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        self.page = Page::Delete(name);
        self.focus.focus(window, cx);
        cx.notify();
    }

    /// Deletes the filter asked about, and goes back to the list.
    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Page::Delete(name) = &self.page else { return };
        cx.emit(FiltersEvent::Change(FilterChange::Delete(name.clone())));
        self.show_list(window, cx);
    }

    /// For the element round `input`, ahead of the field: a right press opens its menu, the keys in the
    /// field, as [`crate::app::Colet::right_press_menu`] does for Colet's own fields.
    fn right_press_menu(
        &self,
        input: &Entity<InputState>,
        cx: &Context<Self>,
    ) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
        let (field, me) = (input.downgrade(), cx.weak_entity());
        move |event, window, cx| {
            if event.button != MouseButton::Right {
                return;
            }
            let Some(input) = field.upgrade() else { return };
            cx.stop_propagation();
            input.update(cx, |input, cx| input.focus(window, cx));
            me.update(cx, |_, cx| cx.emit(FiltersEvent::TextMenu { input, at: event.position })).ok();
        }
    }

    /// The field has the keys, or its menu has them for it.
    fn has_keys(input: &Entity<InputState>, look: &FiltersLook, window: &Window, cx: &App) -> bool {
        input.read(cx).focus_handle(cx).is_focused(window) || look.text_menu.as_ref() == Some(input)
    }

    /// The page showing: its title, contents and buttons.
    pub fn parts(&self, look: &FiltersLook, window: &Window, cx: &mut Context<Self>) -> DialogParts {
        // Each drawn by a function of its own, as the dialogs are (see `Colet::dialog_parts`).
        match &self.page {
            Page::List => self.list(window, cx),
            Page::Edit(edit) => self.edit_page(edit, look, window, cx),
            Page::Delete(name) => self.delete_page(name, cx),
        }
    }

    /// A search filter added or edited.
    fn edit_page(&self, edit: &FilterEdit, look: &FiltersLook, window: &Window, cx: &mut Context<Self>) -> DialogParts {
        let p = cx.palette();
        let radii = metrics::Radii::of(window, cx);
        let FilterEdit { name, query, .. } = edit;
        let problem = self.problem(cx);
        let content = div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(label(p, words::name()))
                    .child(field(p, name, Self::has_keys(name, look, window, cx), radii.md, self.right_press_menu(name, cx)))
                    .when_some(problem.filter(|p| !p.is_empty()), |d, problem| d.child(field_problem(p, problem))),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(label(p, words::query()))
                    .child(field(p, query, Self::has_keys(query, look, window, cx), radii.md, self.right_press_menu(query, cx)))
                    .child(div().text_xs().text_color(p.text_faint).child(words::search::filter_query_hint())),
            );
        let buttons = vec![
            (
                "cancel",
                push("cancel", words::cancel(), false, true).on_click(cx.listener(|this, _, window, cx| this.show_list(window, cx))),
            ),
            (
                "save-filter",
                push("save-filter", words::save(), true, problem.is_none())
                    .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
            ),
        ];
        (if edit.original.is_none() { words::search::add_filter() } else { words::search::edit_filter() }, content, buttons)
    }

    /// Whether the search filter `name` is to go.
    fn delete_page(&self, name: &str, cx: &mut Context<Self>) -> DialogParts {
        let p = cx.palette();
        let users = self.settings.filter_users(name);
        let content = div()
            .flex()
            .flex_col()
            .gap_2()
            .text_sm()
            .child(words::search::ask_delete_filter(name))
            .when(users > 0, |d| d.child(div().text_xs().text_color(p.text_muted).child(words::search::filter_users(users))));
        let buttons = vec![
            (
                "cancel",
                push("cancel", words::cancel(), false, true).on_click(cx.listener(|this, _, window, cx| this.show_list(window, cx))),
            ),
            (
                "delete-filter",
                // Destructive: drawn as danger, not as the primary commit.
                push("delete-filter", words::delete(), false, true)
                    .danger()
                    .on_click(cx.listener(|this, _, window, cx| this.delete(window, cx))),
            ),
        ];
        (words::search::delete_filter(), content, buttons)
    }

    /// One of the tools on the filter `name`, ringed: its id and its stop named after the filter, not its
    /// place, so both go with it as the list is put in another order.
    fn tool(&self, tool: FilterTool, name: &str, button: Button, window: &Window, cx: &App) -> Div {
        self.stops.ringed(button, Stop::Filter(tool, name.to_owned()), RingAt::Edge, window, cx)
    }

    /// The search filters, in their order.
    fn list(&self, window: &Window, cx: &mut Context<Self>) -> DialogParts {
        let p = cx.palette();
        let filters = self.settings.filters.clone();
        let default = self.settings.default_filter.clone();
        let last = filters.len().saturating_sub(1);
        let rows: Vec<AnyElement> = filters
            .into_iter()
            .enumerate()
            .map(|(i, f)| {
                let name = f.name.clone();
                let change = |change: fn(String) -> FilterChange| {
                    let name = name.clone();
                    cx.listener(move |_: &mut Self, _: &ClickEvent, _, cx| cx.emit(FiltersEvent::Change(change(name.clone()))))
                };
                let is_default = default.as_deref() == Some(f.name.as_str());
                let (default_glyph, default_label) = if is_default {
                    ("circle-check", words::search::undefault(&f.name))
                } else {
                    ("circle", words::search::make_default(&f.name))
                };
                let toggle_default = change(FilterChange::ToggleDefault);
                let up = change(|name| FilterChange::Move { name, by: -1 });
                let down = change(|name| FilterChange::Move { name, by: 1 });
                let (edit_name, delete_name) = (name.clone(), name.clone());
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .py_1()
                    .border_b_1()
                    .border_color(p.border)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .flex()
                                    .items_baseline()
                                    .gap_2()
                                    .min_w_0()
                                    .child(div().truncate().text_sm().child(f.name.clone()))
                                    .when(is_default, |d| {
                                        d.child(div().flex_none().text_xs().text_color(p.text_muted).child(words::default()))
                                    }),
                            )
                            .child(
                                div().truncate().text_xs().text_color(p.text_muted).font_family(metrics::FONT_CODE).child(f.query.clone()),
                            ),
                    )
                    .child(self.tool(
                        FilterTool::Default,
                        &name,
                        tool(filter_tool_id("filter-default", &name), default_glyph, default_label, true).on_click(toggle_default),
                        window,
                        cx,
                    ))
                    .child(
                        self.tool(
                            FilterTool::Up,
                            &name,
                            tool(filter_tool_id("filter-up", &name), "arrow-up", words::search::move_up(&name), i > 0)
                                .when(i > 0, |d| d.on_click(up)),
                            window,
                            cx,
                        ),
                    )
                    .child(
                        self.tool(
                            FilterTool::Down,
                            &name,
                            tool(filter_tool_id("filter-down", &name), "arrow-down", words::search::move_down(&name), i < last)
                                .when(i < last, |d| d.on_click(down)),
                            window,
                            cx,
                        ),
                    )
                    .child(
                        self.tool(
                            FilterTool::Edit,
                            &name,
                            tool(filter_tool_id("filter-edit", &name), "pencil-line", words::search::edit_named(&name), true)
                                .on_click(cx.listener(move |this, _, window, cx| this.edit(Some(edit_name.clone()), window, cx))),
                            window,
                            cx,
                        ),
                    )
                    .child(
                        self.tool(
                            FilterTool::Delete,
                            &name,
                            tool(filter_tool_id("filter-delete", &name), "trash", words::search::delete_named(&name), true)
                                .on_click(cx.listener(move |this, _, window, cx| this.ask_delete(delete_name.clone(), window, cx))),
                            window,
                            cx,
                        ),
                    )
                    .into_any_element()
            })
            .collect();
        let content =
            div().flex().flex_col().gap_2().child(div().text_xs().text_color(p.text_muted).child(words::search::filters_about())).child(
                if rows.is_empty() {
                    div().py_2().text_xs().text_color(p.text_faint).child(words::search::no_filters()).into_any_element()
                } else {
                    div().flex().flex_col().children(rows).into_any_element()
                },
            );
        let buttons = vec![
            (
                "add-filter",
                push("add-filter", words::search::add(), false, true)
                    .on_click(cx.listener(|this, _, window, cx| this.edit(None, window, cx))),
            ),
            (
                "close-filters",
                push("close-filters", words::close(), false, true).on_click(cx.listener(|_, _, _, cx| cx.emit(FiltersEvent::Close))),
            ),
        ];
        (words::search_filter(), content, buttons)
    }
}

/// A small button with a glyph, for each filter in the list.
fn tool(id: ElementId, glyph: &'static str, label: String, enabled: bool) -> Button {
    Button::new(id).ghost().small().icon(crate::view::glyph(glyph)).accessibility_label(label.clone()).tooltip(label).disabled(!enabled)
}
