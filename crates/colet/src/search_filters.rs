//! The search filters: Everything queries a search is narrowed by, one at a time, chosen from the menu
//! beside the search field and kept in a dialog of their own.
//!
//! [`FiltersDialog`] owns the dialog and tells what is to change as a [`FilterChange`]. Colet owns the rest:
//! keeping the change in the settings, the filter chosen and the tabs following a filter renamed or gone,
//! and the menu.
use gpui_kit::*;

use crate::words;
use crate::{
    app::Colet,
    dialogs::Dialog,
    menus::{Line, Popup, choice, line},
    settings::{SearchFilter, Settings},
};

mod dialog;

pub use dialog::{FiltersDialog, FiltersEvent, FiltersLook};

/// A change to the search filters, as the dialog asks it.
#[derive(Clone, Debug, PartialEq)]
pub enum FilterChange {
    /// A filter added, at the end.
    Add(SearchFilter),
    /// The filter named `from` is `to` now.
    Edit { from: String, to: SearchFilter },
    /// The filter so named goes.
    Delete(String),
    /// The filter `name` moves up (`by` -1) or down (1) the menu by one; past either end, it stays.
    Move { name: String, by: isize },
    /// The filter so named becomes the default, or, the default already, none is.
    ToggleDefault(String),
}

impl FilterChange {
    /// Makes the change in `settings`, with what names the filter in them following: the saved searches
    /// and the default take a filter's new name, and the default goes with its filter.
    pub fn apply(&self, settings: &mut Settings) {
        match self {
            FilterChange::Add(filter) => settings.filters.push(filter.clone()),
            FilterChange::Edit { from, to } => {
                if let Some(filter) = settings.filters.iter_mut().find(|f| &f.name == from) {
                    *filter = to.clone();
                }
                let follow = |named: &mut Option<String>| {
                    if named.as_ref() == Some(from) {
                        *named = Some(to.name.clone());
                    }
                };
                for saved in &mut settings.saved_searches {
                    follow(&mut saved.filter);
                }
                follow(&mut settings.default_filter);
            }
            FilterChange::Delete(name) => {
                settings.filters.retain(|f| &f.name != name);
                if settings.default_filter.as_ref() == Some(name) {
                    settings.default_filter = None;
                }
            }
            FilterChange::Move { name, by } => {
                let Some(at) = settings.filters.iter().position(|f| &f.name == name) else { return };
                let to = at as isize + by;
                if (0..settings.filters.len() as isize).contains(&to) {
                    settings.filters.swap(at, to as usize);
                }
            }
            FilterChange::ToggleDefault(name) => {
                let to = (settings.default_filter.as_ref() != Some(name)).then(|| name.clone());
                settings.default_filter = to;
            }
        }
    }
}

/// The tool `tool` on the search filter `name`: named after the filter, not its place, so it goes with the
/// filter as the list is put in another order, as its stop does.
pub(crate) fn filter_tool_id(tool: &'static str, name: &str) -> ElementId {
    ElementId::NamedChild(std::sync::Arc::new(tool.into()), SharedString::from(name.to_owned()))
}

impl Colet {
    /// The filter a tab opened afresh starts with.
    pub fn default_filter(&self) -> Option<String> {
        self.stored.settings().default_filter.clone()
    }

    /// Opens the dialog of the filters, on their list.
    pub fn open_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.take_menu();
        self.begin_dialog(window, cx);
        let focus = self.overlays.dialog_focus().clone();
        let dialog = cx.new(|_| FiltersDialog::new(self.stored.shared_settings(), self.stops.clone(), focus.clone()));
        // Its pages are drawn in the window's dialog, from Colet's.
        self.overlays.listen_in_dialog(cx.observe(&dialog, |_, _, cx| cx.notify()));
        self.overlays.listen_in_dialog(cx.subscribe_in(&dialog, window, |this, dialog, event, window, cx| match event {
            FiltersEvent::Change(change) => this.keep_filter_change(change, dialog, cx),
            FiltersEvent::Close => this.close_dialog(window, cx),
            FiltersEvent::TextMenu { input, at } => this.open_text_menu(input.clone(), *at, window, cx),
        }));
        self.show_dialog(Dialog::Filters(dialog), cx);
        focus.focus(window, cx);
        cx.notify();
    }

    /// Keeps `change` in the settings, handing them back to `dialog`. A filter renamed is followed, in every
    /// tab, by the filter chosen and the way back and forth, and the results within it ask again for its new
    /// query; one gone leaves them without it.
    fn keep_filter_change(&mut self, change: &FilterChange, dialog: &Entity<FiltersDialog>, cx: &mut Context<Self>) {
        let before = match change {
            FilterChange::Edit { from, .. } => self.stored.settings().filter_query(from).map(str::to_owned),
            _ => None,
        };
        self.update_settings(|s| change.apply(s), cx);
        match change {
            FilterChange::Edit { from, to } => {
                if *from != to.name {
                    self.rename_filter_in_tabs(from, Some(&to.name), cx);
                }
                if before.as_deref() != Some(to.query.as_str())
                    && self.front.read(cx).state.search_filter.as_deref() == Some(to.name.as_str())
                {
                    self.front.update(cx, |front, _| front.state.reset_search());
                }
                self.changed(cx);
            }
            FilterChange::Delete(name) => {
                self.rename_filter_in_tabs(name, None, cx);
                self.changed(cx);
            }
            FilterChange::Add(_) | FilterChange::Move { .. } | FilterChange::ToggleDefault(_) => {}
        }
        let settings = self.stored.shared_settings();
        dialog.update(cx, |dialog, cx| dialog.set_settings(settings, cx));
    }
}

/// What a line of the search filters' menu does.
#[derive(Clone, Debug, PartialEq)]
pub enum FilterCommand {
    /// The search filter to search within, or none.
    Choose(Option<String>),
    /// The dialog of the filters opens.
    Edit,
}

impl Colet {
    pub fn filter_open(&self) -> bool {
        matches!(self.overlays.popup(), Some(Popup::Filters { .. }))
    }

    /// Opens the search filters' menu.
    pub fn open_filter_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let from_search = match self.overlays.popup() {
            Some(&Popup::Filters { from_search }) => from_search,
            _ => self.search_has_keys(window, cx),
        };
        self.overlays.set_popup(Popup::Filters { from_search });
        self.show_menu(window, cx);
    }

    /// The search filters' menu: none, each filter, the default marked, and editing them.
    pub(crate) fn filter_lines(&self, cx: &App) -> Vec<Line> {
        let chosen = self.chosen_filter(cx);
        let chosen = chosen.as_deref();
        let mut lines = vec![choice("filter-none", words::none(), FilterCommand::Choose(None), chosen.is_none())];
        let default = self.stored.settings().default_filter.as_deref();
        lines.extend(self.stored.settings().filters.iter().map(|f| Line {
            note: (default == Some(f.name.as_str())).then_some(words::default()),
            ..choice(
                filter_tool_id("filter", &f.name),
                f.name.clone(),
                FilterCommand::Choose(Some(f.name.clone())),
                chosen == Some(f.name.as_str()),
            )
        }));
        lines.push(line("edit-filters", "pencil-line", words::search::edit_filters(), None, None, FilterCommand::Edit).grouped());
        lines
    }

    /// Does what the line picked in the search filters' menu says.
    pub(crate) fn run_filter_command(&mut self, command: FilterCommand, window: &mut Window, cx: &mut Context<Self>) {
        match command {
            FilterCommand::Choose(name) => self.choose_filter(name, cx),
            FilterCommand::Edit => self.open_filters(window, cx),
        }
    }
}

#[cfg(test)]
mod tests {
    // By name: the glob would bring gpui-kit's `test` over the standard one.
    use super::FilterChange;
    use crate::settings::{SavedSearch, SearchFilter, Settings};

    fn filter(name: &str, query: &str) -> SearchFilter {
        SearchFilter { name: name.into(), query: query.into() }
    }

    fn names(settings: &Settings) -> Vec<&str> {
        settings.filters.iter().map(|f| f.name.as_str()).collect()
    }

    #[test]
    fn a_filter_renamed_takes_what_named_it_along() {
        let mut settings =
            Settings { filters: vec![filter("画像", "ext:jpg")], default_filter: Some("画像".into()), ..Default::default() };
        settings.saved_searches.push(SavedSearch { filter: Some("画像".into()), ..Default::default() });
        FilterChange::Edit { from: "画像".into(), to: filter("写真", "ext:jpg;png") }.apply(&mut settings);
        assert_eq!(settings.filters, [filter("写真", "ext:jpg;png")]);
        assert_eq!(settings.default_filter.as_deref(), Some("写真"));
        assert_eq!(settings.saved_searches[0].filter.as_deref(), Some("写真"));
    }

    #[test]
    fn a_filter_deleted_takes_the_default_with_it_and_moving_past_an_end_does_nothing() {
        let mut settings =
            Settings { filters: vec![filter("a", "1"), filter("b", "2")], default_filter: Some("b".into()), ..Default::default() };
        FilterChange::Move { name: "a".into(), by: -1 }.apply(&mut settings);
        FilterChange::Move { name: "b".into(), by: 1 }.apply(&mut settings);
        assert_eq!(names(&settings), ["a", "b"]);
        FilterChange::Move { name: "a".into(), by: 1 }.apply(&mut settings);
        assert_eq!(names(&settings), ["b", "a"]);
        FilterChange::Delete("b".into()).apply(&mut settings);
        assert_eq!(names(&settings), ["a"]);
        assert_eq!(settings.default_filter, None);
        FilterChange::ToggleDefault("a".into()).apply(&mut settings);
        assert_eq!(settings.default_filter.as_deref(), Some("a"));
        FilterChange::ToggleDefault("a".into()).apply(&mut settings);
        assert_eq!(settings.default_filter, None);
    }
}
