//! The preferences: the language, the theme, the display size, and which hidden items show, in a dialog of
//! their own. Each is taken at once as it is picked, and kept. The keys are listed in a dialog of theirs
//! (`shortcuts.rs`).
//!
//! [`PreferencesDialog`] draws the choices as the settings have them, and tells the one picked as a
//! [`Preference`]. Colet takes it, as it reaches past the dialog (the words of every field, the window's
//! colors, the items each column lists), and hands the settings back.
use std::rc::Rc;

use gpui_kit::component::{Disableable, checkbox::Checkbox};
use gpui_kit::*;

use crate::words;
use crate::{
    app::Colet,
    dialogs::{Choice, Dialog, DialogEvent, DialogParts, Pick, label, push, radio_group},
    settings::{Language, Settings, Theme, ZOOMS},
    stops::{Stop, Stops},
    theme::ActivePalette,
};

/// A preference picked in the dialog.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Preference {
    Language(Language),
    Theme(Theme),
    /// The display size, in percent.
    Zoom(u16),
    /// The hidden items show, or stop showing.
    ToggleHidden,
    /// The protected operating system files show along with the hidden items, or stay out even then.
    ToggleProtected,
}

/// The preferences, each taken as it is picked.
pub struct PreferencesDialog {
    /// The settings as Colet last handed them: the choices made.
    settings: Rc<Settings>,
    stops: Stops,
}

impl EventEmitter<DialogEvent<Preference>> for PreferencesDialog {}

/// Picking a choice tells `preference`.
fn pick(preference: Preference) -> Pick<PreferencesDialog> {
    Rc::new(move |_, _, cx| cx.emit(DialogEvent::Keep(preference)))
}

impl PreferencesDialog {
    pub fn new(settings: Rc<Settings>, stops: Stops) -> Self {
        Self { settings, stops }
    }

    /// The settings as they are now that Colet took a preference.
    pub fn set_settings(&mut self, settings: Rc<Settings>, cx: &mut Context<Self>) {
        self.settings = settings;
        cx.notify();
    }

    /// The language, the theme, the display, and what shows.
    pub fn parts(&self, window: &Window, cx: &mut Context<Self>) -> DialogParts {
        let p = cx.palette();
        let settings = self.settings.clone();
        let languages = Language::ALL
            .into_iter()
            .map(|language| {
                let chosen = settings.language == language;
                Choice::new(
                    ("language", language as usize),
                    language.label(),
                    Stop::Language(language),
                    chosen,
                    pick(Preference::Language(language)),
                )
            })
            .collect();
        let languages = radio_group(&self.stops, "languages", words::language(), languages, window, cx);
        let themes = Theme::ALL
            .into_iter()
            .map(|theme| {
                let chosen = settings.theme == theme;
                Choice::new(("theme", theme as usize), theme.label(), Stop::Theme(theme), chosen, pick(Preference::Theme(theme)))
            })
            .collect();
        let themes = radio_group(&self.stops, "themes", words::theme(), themes, window, cx);
        let zooms = ZOOMS
            .into_iter()
            .map(|zoom| {
                let chosen = settings.zoom == zoom;
                Choice::new(("zoom", zoom as usize), format!("{zoom}%"), Stop::Zoom(zoom), chosen, pick(Preference::Zoom(zoom)))
            })
            .collect();
        let zooms = radio_group(&self.stops, "zooms", words::display_size(), zooms, window, cx);
        let (hidden, protected) = (cx.entity().downgrade(), cx.entity().downgrade());
        let content = div()
            .flex()
            .flex_col()
            .gap_3()
            // Taken at once as one is picked, and kept.
            .child(div().flex().flex_col().gap_1().child(label(p, words::language())).child(languages))
            .child(div().flex().flex_col().gap_1().child(label(p, words::theme())).child(themes))
            .child(div().flex().flex_col().gap_1().child(label(p, words::display_size())).child(zooms))
            // Taken at once, as the theme is. The protected items hang off the hidden ones: they count only
            // while those show, so they are set only then, and keep what was chosen meanwhile.
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(label(p, words::preferences::files()))
                    .child(Checkbox::new("show-hidden").label(words::preferences::show_hidden()).checked(settings.show_hidden).on_click(
                        move |_, _, cx| {
                            hidden.update(cx, |_, cx| cx.emit(DialogEvent::Keep(Preference::ToggleHidden))).ok();
                        },
                    ))
                    .child(
                        div().pl_6().child(
                            Checkbox::new("show-protected")
                                .label(words::preferences::show_protected())
                                .checked(settings.show_protected)
                                .disabled(!settings.show_hidden)
                                .on_click(move |_, _, cx| {
                                    protected.update(cx, |_, cx| cx.emit(DialogEvent::Keep(Preference::ToggleProtected))).ok();
                                }),
                        ),
                    ),
            );
        let buttons = vec![(
            "close-preferences",
            push("close-preferences", words::close(), false, true).on_click(cx.listener(|_, _, _, cx| cx.emit(DialogEvent::Close))),
        )];
        (words::settings().into(), content, buttons)
    }
}

impl Colet {
    pub fn open_preferences(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.begin_dialog(window, cx);
        let dialog = cx.new(|_| PreferencesDialog::new(self.stored.shared_settings(), self.stops.clone()));
        self.open_own_dialog(
            dialog,
            Dialog::Preferences,
            |this, preference, dialog, window, cx| this.take(*preference, dialog, window, cx),
            window,
            cx,
        );
        // The language now chosen, the first group, takes the keys, as a radio group's checked one does.
        self.stop(Stop::Language(self.stored.settings().language), cx).focus(window, cx);
    }

    /// Takes `preference` at once, and hands the settings back to `dialog`.
    fn take(&mut self, preference: Preference, dialog: &Entity<PreferencesDialog>, window: &mut Window, cx: &mut Context<Self>) {
        match preference {
            Preference::Language(language) => self.set_language(language, window, cx),
            Preference::Theme(theme) => self.set_theme(theme, window, cx),
            Preference::Zoom(zoom) => self.set_zoom(zoom, cx),
            Preference::ToggleHidden => self.toggle_hidden(cx),
            Preference::ToggleProtected => self.toggle_protected(cx),
        }
        let settings = self.stored.shared_settings();
        dialog.update(cx, |dialog, cx| dialog.set_settings(settings, cx));
    }

    /// Speaks `language` at once, and keeps it. A notice already up stays in the words it was given in.
    pub fn set_language(&mut self, language: Language, window: &mut Window, cx: &mut Context<Self>) {
        self.update_settings(|s| s.language = language, cx);
        self.speak(window, cx);
    }

    /// Speaks the language kept, in the fields' placeholders too: the rest is said afresh as it is drawn.
    fn speak(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        words::speak(self.stored.settings().language.spoken(self.backend.windows_speaks()));
        let search = self.search_field(cx);
        search.update(cx, |field, cx| field.set_placeholder(words::search::placeholder(), window, cx));
        let address = self.address.read(cx).field().clone();
        address.update(cx, |field, cx| field.set_placeholder(words::address::placeholder(), window, cx));
        for field in self.front.read(cx).narrow_fields.values().map(|field| field.input.clone()).collect::<Vec<_>>() {
            field.update(cx, |field, cx| field.set_placeholder(words::column::narrow_placeholder(), window, cx));
        }
        cx.notify();
    }

    /// Takes `theme`'s colors at once, and keeps it.
    pub fn set_theme(&mut self, theme: Theme, window: &mut Window, cx: &mut Context<Self>) {
        self.update_settings(|s| s.theme = theme, cx);
        self.apply_theme(window, cx);
    }

    /// Draws everything at `zoom` percent at once, and keeps it. The columns are brought to rest again
    /// at their new widths as the window is next laid out. The window grows to what it then takes.
    pub fn set_zoom(&mut self, zoom: u16, cx: &mut Context<Self>) {
        self.update_settings(|s| s.zoom = zoom, cx);
        crate::theme::set_zoom(zoom, cx);
        let id = cx.entity_id();
        cx.defer(move |cx| {
            cx.with_window(id, |window, cx| crate::least_size::follow_zoom(zoom, window, cx));
        });
        cx.notify();
    }
}
