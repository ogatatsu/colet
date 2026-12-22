//! The dialogs that edit a favorite or a saved search, each an entity of its own.
//!
//! Each owns its fields and the choices made in it, and whether what it holds can be kept against the
//! settings it opened with. It changes nothing itself: what is to be kept is told as a [`HomeChange`]
//! through [`DialogEvent::Keep`], and the dialog closes.
use std::rc::Rc;

use colet_core::{
    entry::{Order, Sort},
    paths::{folder_name, shown},
};
use gpui_kit::base::input::InputState;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::HomeChange;
use colet_state::narrowing;

use crate::words;
use crate::{
    dialogs::{
        Choice, DialogEvent, DialogLook, DialogParts, Pick, dialog_field, field, field_problem, label, push, radio_group, right_press_menu,
    },
    metrics,
    search_filters::filter_tool_id,
    settings::{Favorite, SavedSearch, Settings},
    stops::{OrderChoice, Stop, Stops},
    theme::ActivePalette,
};

/// A favorite's name and narrowing, found by those it had as the dialog opened; its folder stays.
pub struct FavoriteDialog {
    original: Favorite,
    name: Entity<InputState>,
    narrow: Entity<InputState>,
    /// The settings as the dialog opened: the favorites an edit cannot become.
    settings: Rc<Settings>,
    _fields: Vec<Subscription>,
}

impl EventEmitter<DialogEvent<HomeChange>> for FavoriteDialog {}

impl FavoriteDialog {
    /// Edits `original`, one of `settings`' favorites; the keys go to its name.
    pub fn new(original: Favorite, settings: Rc<Settings>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (name, by_name) = dialog_field(original.name.clone(), shown(folder_name(&original.path)), Self::submit, window, cx);
        let (narrow, by_narrow) = dialog_field(original.narrow.clone().unwrap_or_default(), words::none(), Self::submit, window, cx);
        name.update(cx, |input, cx| input.focus(window, cx));
        Self { original, name, narrow, settings, _fields: vec![by_name, by_narrow] }
    }

    /// Its fields, in their order.
    pub fn fields(&self) -> Vec<Entity<InputState>> {
        vec![self.name.clone(), self.narrow.clone()]
    }

    /// The favorite as the dialog now has it, its name and narrowing as they are kept.
    fn edited(&self, cx: &App) -> Favorite {
        Favorite {
            path: self.original.path.clone(),
            name: self.name.read(cx).value().trim().to_owned(),
            narrow: narrowing(&self.narrow.read(cx).value()),
        }
    }

    /// Why the edited favorite cannot be kept as it stands, if it cannot: narrowed as another favorite of its
    /// folder is, it would be that one.
    pub fn problem(&self, cx: &App) -> Option<&'static str> {
        let edited = self.edited(cx);
        let other = edited.narrow != self.original.narrow && self.settings.favorite(&edited.path, edited.narrow.as_deref()).is_some();
        other.then_some(words::home::favorite_exists())
    }

    fn submit(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if self.problem(cx).is_some() {
            return;
        }
        cx.emit(DialogEvent::Keep(HomeChange::EditFavorite { original: self.original.clone(), to: self.edited(cx) }));
        cx.emit(DialogEvent::Close);
    }

    /// Its title, contents and buttons.
    pub fn parts(&self, look: &DialogLook, window: &Window, cx: &mut Context<Self>) -> DialogParts {
        let p = cx.palette();
        let radii = metrics::Radii::of(window, cx);
        let problem = self.problem(cx);
        let name = &self.name;
        let content = div()
            .flex()
            .flex_col()
            .gap_3()
            .child(div().text_xs().text_color(p.text_faint).child(words::home::folder_of(shown(&self.original.path))))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(label(p, words::name()))
                    .child(field(p, name, look.has_keys(name, window, cx), radii.md, right_press_menu(name, cx)))
                    .child(div().text_xs().text_color(p.text_faint).child(words::home::favorite_name_hint())),
            )
            .child(narrow_field(&self.narrow, problem, look, window, cx));
        let buttons = vec![
            ("cancel", push("cancel", words::cancel(), false, true).on_click(cx.listener(|_, _, _, cx| cx.emit(DialogEvent::Close)))),
            (
                "save-favorite",
                push("save-favorite", words::save(), true, problem.is_none())
                    .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
            ),
        ];
        (words::home::edit_favorite().into(), content, buttons)
    }
}

/// A saved search's name, query, filter, narrowing and order, found by those it had as the dialog opened.
pub struct SavedSearchDialog {
    original: SavedSearch,
    name: Entity<InputState>,
    query: Entity<InputState>,
    narrow: Entity<InputState>,
    filter: Option<String>,
    order: Order,
    /// The settings as the dialog opened: the filters to choose from, and the searches an edit cannot become.
    settings: Rc<Settings>,
    stops: Stops,
    _fields: Vec<Subscription>,
}

impl EventEmitter<DialogEvent<HomeChange>> for SavedSearchDialog {}

impl SavedSearchDialog {
    /// Edits `original`, one of `settings`' saved searches; the keys go to its name.
    pub fn new(original: SavedSearch, settings: Rc<Settings>, stops: Stops, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (name, by_name) = dialog_field(original.name.clone(), original.query.clone(), Self::submit, window, cx);
        let (query, by_query) = dialog_field(original.query.clone(), "", Self::submit, window, cx);
        let (narrow, by_narrow) = dialog_field(original.narrow.clone().unwrap_or_default(), words::none(), Self::submit, window, cx);
        name.update(cx, |input, cx| input.focus(window, cx));
        let (filter, order) = (original.filter.clone(), original.order);
        Self { original, name, query, narrow, filter, order, settings, stops, _fields: vec![by_name, by_query, by_narrow] }
    }

    /// Its fields, in their order.
    pub fn fields(&self) -> Vec<Entity<InputState>> {
        vec![self.name.clone(), self.query.clone(), self.narrow.clone()]
    }

    /// The filter the search is to run within.
    fn pick_filter(&mut self, chosen: Option<String>, cx: &mut Context<Self>) {
        self.filter = chosen;
        cx.notify();
    }

    /// The order the search's results are to be listed in, as `choice` makes it.
    fn pick_order(&mut self, choice: OrderChoice, cx: &mut Context<Self>) {
        choice.apply(&mut self.order);
        cx.notify();
    }

    /// The saved search as the dialog now has it, its name and narrowing as they are kept.
    fn edited(&self, cx: &App) -> SavedSearch {
        SavedSearch {
            name: self.name.read(cx).value().trim().to_owned(),
            query: self.query.read(cx).value().to_string(),
            filter: self.filter.clone(),
            narrow: narrowing(&self.narrow.read(cx).value()),
            order: self.order,
        }
    }

    /// Why the edited search cannot be saved as it stands, if it cannot; empty when no word is needed.
    fn problem(&self, cx: &App) -> Option<&'static str> {
        let edited = self.edited(cx);
        if edited.query.trim().is_empty() {
            Some("")
        } else if edited.identity() != self.original.identity()
            && self.settings.saved(&edited.query, edited.filter.as_deref(), edited.narrow.as_deref(), edited.order).is_some()
        {
            Some(words::home::search_saved_already())
        } else {
            None
        }
    }

    fn submit(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if self.problem(cx).is_some() {
            return;
        }
        cx.emit(DialogEvent::Keep(HomeChange::EditSearch { original: self.original.clone(), to: self.edited(cx) }));
        cx.emit(DialogEvent::Close);
    }

    /// The order a saved search lists its results in: what it sorts by, the way it runs, and whether folders
    /// come first, each a row of choices as the sort order's menu has them.
    fn order_field(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let p = cx.palette();
        let order = self.order;
        let mut row = |id: &'static str, label: &'static str, choices: Vec<(OrderChoice, &'static str)>| {
            let choices = choices
                .into_iter()
                .map(|(choice, text)| {
                    let pick: Pick<Self> = Rc::new(move |this, _, cx| this.pick_order(choice, cx));
                    let item = ElementId::NamedChild(std::sync::Arc::new(id.into()), SharedString::from(text));
                    Choice::new(item, text, Stop::EditSearchOrder(choice), choice.is_in(order), pick)
                })
                .collect();
            radio_group(&self.stops, id, label, choices, window, cx)
        };
        let by = Sort::ALL.into_iter().map(|by| (OrderChoice::By(by), words::sort_name(by))).collect();
        let direction = [false, true].into_iter().map(|d| (OrderChoice::Descending(d), words::direction(d))).collect();
        let folders =
            vec![(OrderChoice::FoldersFirst(true), words::home::folders_first()), (OrderChoice::FoldersFirst(false), words::home::mixed())];
        let (by, direction, folders) = (
            row("edit-search-sort", words::home::sort_by(), by),
            row("edit-search-direction", words::home::direction(), direction),
            row("edit-search-folders", words::home::folders(), folders),
        );
        div().flex().flex_col().gap_1().child(label(p, words::sort_order())).child(by).child(direction).child(folders)
    }

    /// The search's choice of filter, none first.
    fn filter_field(&self, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let choices: Vec<Option<String>> =
            std::iter::once(None).chain(self.settings.filters.iter().map(|f| Some(f.name.clone()))).collect();
        let filters = choices
            .into_iter()
            .map(|choice| {
                let text = choice.clone().unwrap_or_else(|| words::none().into());
                let id = match &choice {
                    Some(name) => filter_tool_id("edit-search-filter", name),
                    None => "edit-search-filter-none".into(),
                };
                let picked = choice.clone();
                let pick: Pick<Self> = Rc::new(move |this, _, cx| this.pick_filter(picked.clone(), cx));
                let is_chosen = choice == self.filter;
                Choice::new(id, text, Stop::EditSearchFilter(choice), is_chosen, pick)
            })
            .collect();
        radio_group(&self.stops, "edit-search-filters", words::search_filter(), filters, window, cx)
    }

    /// Its title, contents and buttons.
    pub fn parts(&self, look: &DialogLook, window: &Window, cx: &mut Context<Self>) -> DialogParts {
        let p = cx.palette();
        let radii = metrics::Radii::of(window, cx);
        let problem = self.problem(cx);
        let (name, query) = (&self.name, &self.query);
        let filters = self.filter_field(window, cx);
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
                    .child(field(p, name, look.has_keys(name, window, cx), radii.md, right_press_menu(name, cx)))
                    .child(div().text_xs().text_color(p.text_faint).child(words::home::search_name_hint())),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(label(p, words::query()))
                    .child(field(p, query, look.has_keys(query, window, cx), radii.md, right_press_menu(query, cx)))
                    .when_some(problem.filter(|p| !p.is_empty()), |d, problem| d.child(field_problem(p, problem))),
            )
            .child(div().flex().flex_col().gap_1().child(label(p, words::search_filter())).child(filters))
            .child(narrow_field(&self.narrow, None, look, window, cx))
            .child(self.order_field(window, cx));
        let buttons = vec![
            ("cancel", push("cancel", words::cancel(), false, true).on_click(cx.listener(|_, _, _, cx| cx.emit(DialogEvent::Close)))),
            (
                "save-search",
                push("save-search", words::save(), true, problem.is_none())
                    .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
            ),
        ];
        (words::home::edit_search().into(), content, buttons)
    }
}

/// The field for what a favorite or saved search opens narrowed to, and why it cannot be kept, if it
/// cannot.
fn narrow_field<T: EventEmitter<DialogEvent<HomeChange>>>(
    input: &Entity<InputState>,
    problem: Option<&'static str>,
    look: &DialogLook,
    window: &Window,
    cx: &mut Context<T>,
) -> Div {
    let p = cx.palette();
    let radii = metrics::Radii::of(window, cx);
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(label(p, words::narrowing()))
        .child(field(p, input, look.has_keys(input, window, cx), radii.md, right_press_menu(input, cx)))
        .child(match problem {
            Some(problem) => field_problem(p, problem),
            None => div().text_xs().text_color(p.text_faint).child(words::home::narrow_hint()),
        })
}
