//! The window's dialog: which one is open, its frame, and the parts every dialog is built of (a field, a
//! label, a button, a radio group). Each dialog's contents, title and buttons are drawn by the feature it
//! belongs to: a name by the file operations, a favorite or saved search by home, the search filters by
//! theirs, and the preferences by theirs.
use std::rc::Rc;

use gpui_kit::base::input::{Input, InputEvent, InputState};
use gpui_kit::component::{
    Disableable, Selectable, WindowExt,
    button::{Button, ButtonVariants},
    dialog::{Dialog as DialogFrame, DialogEntrance},
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::{
    app::Colet,
    home::{FavoriteDialog, SavedSearchDialog},
    metrics::{self, Scale, scaled},
    ops::NameDialog,
    preferences::PreferencesDialog,
    search_filters::FiltersDialog,
    stops::{Stop, Stops},
    theme::{ActivePalette, Palette},
    view::{RING_ROOM, RingAt},
};

/// The dialog open over the window, with what it is editing.
pub enum Dialog {
    /// A rename's new name, or a new folder's: the file operations'.
    Name(Entity<NameDialog>),
    /// A saved search being edited: home's.
    EditSearch(Entity<SavedSearchDialog>),
    /// A favorite's name and narrowing being edited: home's.
    EditFavorite(Entity<FavoriteDialog>),
    /// The search filters, to add to, put in order, edit or delete: their own.
    Filters(Entity<FiltersDialog>),
    /// The language, the theme, the display, and what shows: their own.
    Preferences(Entity<PreferencesDialog>),
    /// The keys, listed.
    Shortcuts,
    /// The files to open together, asked about first when they are many.
    Open { paths: Vec<std::path::PathBuf> },
}

impl Dialog {
    /// Its text fields, in their order.
    pub fn fields(&self, cx: &App) -> Vec<Entity<InputState>> {
        match self {
            Dialog::Name(dialog) => vec![dialog.read(cx).input().clone()],
            Dialog::EditSearch(dialog) => dialog.read(cx).fields(),
            Dialog::EditFavorite(dialog) => dialog.read(cx).fields(),
            Dialog::Filters(dialog) => dialog.read(cx).fields(),
            Dialog::Preferences(_) | Dialog::Shortcuts | Dialog::Open { .. } => Vec::new(),
        }
    }
}

/// How wide every dialog is: room for a filter's name and search side by side, and for the keys' list.
const DIALOG_WIDTH: f32 = 640.;

/// A field, ringed while it has the keys (`focused`), or its menu has them for it; `menu` opens that.
pub(crate) fn field(
    p: Palette,
    input: &Entity<InputState>,
    focused: bool,
    // The field's corners at 100%: the theme's `md`, from `metrics::Radii`.
    radius: f32,
    menu: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> Div {
    // The ring, two pixels in the focus color a pixel off the field; at the sides it lies over the dialog's
    // padding, so the field stands under its label.
    crate::view::frame(p, focused, radius).mx(scaled(-RING_ROOM)).child(
        div()
            .h(scaled(metrics::CONTROL_HEIGHT))
            .px_2p5()
            .flex()
            .items_center()
            .bg(p.surface)
            .border_1()
            .border_color(p.border_strong)
            .rounded(scaled(radius))
            // Its padding too, round the text.
            .capture_any_mouse_down(menu)
            .child(div().flex_1().min_w_0().child(Input::new(input))),
    )
}

/// A dialog's buttons, each with the name of the stop Tab reaches it by.
pub(crate) type Buttons = Vec<(&'static str, Button)>;

/// A dialog as its feature draws it: its title, what lies between the title and the buttons, and the
/// buttons.
pub(crate) type DialogParts = (SharedString, Div, Buttons);

/// What a dialog of its own, an entity a feature owns, tells Colet. `C` is the change it asks of what Colet
/// keeps, as the settings.
pub enum DialogEvent<C> {
    /// The change is to be kept.
    Keep(C),
    /// The dialog is closed.
    Close,
    /// A field's menu, at `at`, opened by a right press on it.
    TextMenu { input: Entity<InputState>, at: Point<Pixels> },
}

/// What a dialog of its own is drawn with that Colet holds.
pub struct DialogLook {
    /// The field whose menu is open, which keeps its ring while the menu has the keys.
    pub text_menu: Option<Entity<InputState>>,
}

impl DialogLook {
    /// The field has the keys, or its menu has them for it.
    pub fn has_keys(&self, input: &Entity<InputState>, window: &Window, cx: &App) -> bool {
        input.read(cx).focus_handle(cx).is_focused(window) || self.text_menu.as_ref() == Some(input)
    }
}

/// For the element round `input` in a dialog of its own, ahead of the field: a right press opens its menu,
/// the keys in the field, as [`Colet::right_press_menu`] does for Colet's own fields.
pub(crate) fn right_press_menu<T, C>(
    input: &Entity<InputState>,
    cx: &Context<T>,
) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static
where
    T: EventEmitter<DialogEvent<C>>,
    C: 'static,
{
    let (field, me) = (input.downgrade(), cx.weak_entity());
    move |event, window, cx| {
        if event.button != MouseButton::Right {
            return;
        }
        let Some(input) = field.upgrade() else { return };
        cx.stop_propagation();
        input.update(cx, |input, cx| input.focus(window, cx));
        me.update(cx, |_, cx| cx.emit(DialogEvent::TextMenu { input, at: event.position })).ok();
    }
}

/// A field of a dialog of its own, holding `value`, its Enter running `submit`; styled as Colet's fields
/// are. What it tells lasts as long as the subscription handed back.
pub(crate) fn dialog_field<T: 'static>(
    value: String,
    placeholder: impl Into<SharedString>,
    submit: fn(&mut T, &mut Window, &mut Context<T>),
    window: &mut Window,
    cx: &mut Context<T>,
) -> (Entity<InputState>, Subscription) {
    let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder).default_value(value));
    cx.palette().style_input(&input, cx);
    let subscription = cx.subscribe_in(&input, window, move |this: &mut T, _, event, window, cx| match event {
        InputEvent::PressEnter { .. } => submit(this, window, cx),
        InputEvent::Change | InputEvent::Focus | InputEvent::Blur => cx.notify(),
    });
    (input, subscription)
}

/// The name over a field or a group of choices.
pub(crate) fn label(p: Palette, text: &'static str) -> Div {
    div().text_xs().text_color(p.text_muted).child(text)
}

/// What is wrong with a field, under it: a sentence, ended as one, in the color of danger.
pub(crate) fn field_problem(p: Palette, text: &str) -> Div {
    div().text_xs().text_color(p.danger).child(crate::words::sentence(text))
}

/// A dialog's button. The primary one is the commit Enter makes from the dialog's field: Save, Open, the
/// new name. A dialog that commits nothing, as one that applies each choice as it is made or one only read,
/// has none: its Close is an ordinary button, though Enter on it closes it as on any button.
pub(crate) fn push(id: impl Into<ElementId>, text: impl Into<SharedString>, primary: bool, enabled: bool) -> Button {
    Button::new(id).label(text).when(primary, |b| b.primary()).disabled(!enabled)
}

/// What picking a choice of a [`radio_group`] does to `T`, the entity whose dialog it is in.
pub(crate) type Pick<T> = Rc<dyn Fn(&mut T, &mut Window, &mut Context<T>)>;

/// A choice of a [`radio_group`].
pub(crate) struct Choice<T> {
    id: ElementId,
    text: SharedString,
    stop: Stop,
    chosen: bool,
    pick: Pick<T>,
}

impl<T> Choice<T> {
    pub(crate) fn new(id: impl Into<ElementId>, text: impl Into<SharedString>, stop: Stop, chosen: bool, pick: Pick<T>) -> Self {
        Choice { id: id.into(), text: text.into(), stop, chosen, pick }
    }
}

/// How far an arrow moves among the choices of a radio group: back or on, whichever way they run.
fn arrow_step(keystroke: &Keystroke) -> Option<isize> {
    if keystroke.modifiers.modified() {
        return None;
    }
    match keystroke.key.as_str() {
        "left" | "up" => Some(-1),
        "right" | "down" => Some(1),
        _ => None,
    }
}

/// `choices` as a radio group named `label`, in the dialog of `T`, Tab reaching them through `stops`: the
/// chosen one bordered in the accent on a tint of it ([`Palette::chosen`]), so it stands off the others and
/// off the one under the pointer, which a pressed button's fill would not; and not as the primary button,
/// which is what Enter does in the dialog. Tab stops at the chosen one only, or the first while none is,
/// and the arrows move among them, picking as they go, as in a radio group.
pub(crate) fn radio_group<T: 'static>(
    stops: &Stops,
    id: &'static str,
    label: &'static str,
    choices: Vec<Choice<T>>,
    window: &Window,
    cx: &mut Context<T>,
) -> Stateful<Div> {
    let p = cx.palette();
    let tab_at = choices.iter().position(|c| c.chosen).unwrap_or(0);
    let order: Rc<[Stop]> = choices.iter().map(|c| c.stop.clone()).collect();
    let picks: Rc<[Pick<T>]> = choices.iter().map(|c| c.pick.clone()).collect();
    let buttons: Vec<Div> = choices
        .into_iter()
        .enumerate()
        .map(|(k, Choice { id, text, stop, chosen, pick })| {
            let ring_stop = stop.clone();
            let held = stops.clone();
            // Told to the button, not to the stop's handle: the button writes its own onto the handle it
            // is given as it is drawn.
            let button = Button::new(id)
                .label(text)
                // Over the selected look, which the button lays its caller's style on: the default
                // button keeps its border, so the chosen one is as wide as the others and none moves.
                .when(chosen, |b| b.bg(p.chosen).border_color(p.accent).text_color(p.text))
                .selected(chosen)
                .role(Role::RadioButton)
                .toggled(chosen)
                .tab_stop(k == tab_at)
                .on_click(cx.listener(move |this, _, window, cx| {
                    // The mouse leaves the keys in a field, where they are typed in; but on a choice, of
                    // this group or another, they go with the pick, so the ring never stays on one
                    // choice while another is picked, as Windows' own radio buttons take them.
                    if held.choice_has_keys(window) {
                        held.get_or_make(stop.clone(), cx).focus(window, cx);
                    }
                    pick(this, window, cx);
                }));
            stops.ringed(button, ring_stop, RingAt::Round, window, cx)
        })
        .collect();
    let stops = stops.clone();
    div()
        .id(id)
        .flex()
        .flex_wrap()
        .gap_0p5()
        // Under its label, as a field is: the rings of the first and last lie over the dialog's padding.
        .mx(scaled(-RING_ROOM))
        .role(Role::RadioGroup)
        .aria_label(label)
        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
            let Some(by) = arrow_step(&event.keystroke) else { return };
            let Some(at) = order.iter().position(|s| stops.get_or_make(s.clone(), cx).is_focused(window)) else { return };
            let to = (at as isize + by).rem_euclid(order.len() as isize) as usize;
            cx.stop_propagation();
            stops.get_or_make(order[to].clone(), cx).focus(window, cx);
            (picks[to])(this, window, cx);
        }))
        // Ringed as the fields are; the rings' room makes up most of the gaps.
        .children(buttons)
}

impl Colet {
    /// Opens `dialog`, a dialog of its own, as `wrap` holds it, and hears it until it closes: `keep` keeps
    /// the changes it asks, and Colet closes it and opens its fields' menus.
    pub(crate) fn open_own_dialog<T, C>(
        &mut self,
        dialog: Entity<T>,
        wrap: fn(Entity<T>) -> Dialog,
        keep: fn(&mut Colet, &C, &Entity<T>, &mut Window, &mut Context<Colet>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) where
        T: EventEmitter<DialogEvent<C>> + 'static,
        C: 'static,
    {
        // Its contents are drawn in the window's dialog, from Colet's.
        self.overlays.listen_in_dialog(cx.observe(&dialog, |_, _, cx| cx.notify()));
        self.overlays.listen_in_dialog(cx.subscribe_in(&dialog, window, move |this, dialog, event, window, cx| match event {
            DialogEvent::Keep(change) => keep(this, change, dialog, window, cx),
            DialogEvent::Close => this.close_dialog(window, cx),
            DialogEvent::TextMenu { input, at } => this.open_text_menu(input.clone(), *at, window, cx),
        }));
        self.show_dialog(wrap(dialog), cx);
        cx.notify();
    }
}

impl Colet {
    /// Lets go of what the dialog before listened to. Called first by whatever opens one, before it makes
    /// the fields the new dialog listens to, and before the keys go into it: where they are is where they go
    /// back to as it closes.
    pub(crate) fn begin_dialog(&mut self, window: &Window, cx: &App) {
        self.overlays.remember_keys(window, cx);
        self.overlays.forget_dialog_listeners();
    }

    /// Esc: a dialog of pages steps back to its first, and on it, as any other dialog does, closes.
    pub fn escape_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Dialog::Filters(dialog)) = self.overlays.dialog()
            && dialog.clone().update(cx, |dialog, cx| dialog.step_back(window, cx))
        {
            return;
        }
        self.close_dialog(window, cx);
    }

    /// Makes `dialog` the one open, in place of any before it; the window's dialog follows once this update
    /// is done.
    pub(crate) fn show_dialog(&mut self, dialog: Dialog, cx: &mut Context<Self>) {
        self.overlays.set_dialog(dialog);
        self.settle(cx);
    }

    /// The keys go back to where they were as the dialog opened, or the menu that opened it; the window's
    /// dialog closes once this update is done.
    pub fn close_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.overlays.close_dialog();
        self.restore_keys(window, cx);
        self.settle(cx);
        cx.notify();
    }

    /// Opens the window's dialog as [`Overlays::dialog`](crate::overlays::Overlays::dialog) comes, and
    /// closes it as that goes; the keys stay where Colet put them, in a field of the dialog or back in the
    /// columns.
    pub fn sync_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.overlays.take_dialog_change() else { return };
        let focused = window.focused(cx);
        if open {
            let colet = cx.weak_entity();
            window.open_dialog(cx, move |dialog, window, cx| match colet.upgrade() {
                Some(colet) => colet.update(cx, |this, cx| this.dialog_frame(dialog, window, cx)),
                None => dialog,
            });
        } else {
            window.close_dialog(cx);
        }
        if let Some(focused) = focused {
            focused.focus(window, cx);
        }
    }

    /// The open dialog's title, contents and buttons, as the feature it belongs to draws them.
    fn dialog_parts(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<DialogParts> {
        // Each drawn by a function of its own: in a debug build one function drawing them all takes the room
        // of every one of them at once, past what the window's thread has.
        // A dialog of its own is drawn by its entity, with what Colet holds that it is drawn with.
        let look = DialogLook { text_menu: self.text_menu().map(|menu| menu.input.clone()) };
        let parts = match self.overlays.dialog()? {
            Dialog::Name(dialog) => dialog.update(cx, |dialog, cx| dialog.parts(&look, window, cx)),
            Dialog::EditFavorite(dialog) => dialog.update(cx, |dialog, cx| dialog.parts(&look, window, cx)),
            Dialog::EditSearch(dialog) => dialog.update(cx, |dialog, cx| dialog.parts(&look, window, cx)),
            Dialog::Filters(dialog) => dialog.update(cx, |dialog, cx| dialog.parts(&look, window, cx)),
            Dialog::Preferences(dialog) => dialog.update(cx, |dialog, cx| dialog.parts(window, cx)),
            Dialog::Shortcuts => self.shortcuts_dialog(window, cx),
            Dialog::Open { paths } => {
                let count = paths.len();
                self.open_dialog(count, cx)
            }
        };
        Some(parts)
    }

    /// The dialog as the window draws it: the heading and the buttons stay, and what lies between scrolls
    /// when the window is too low. Esc steps back as [`Colet::escape_dialog`] does; the dialog closes only as
    /// [`Overlays::dialog`](crate::overlays::Overlays::dialog) goes.
    pub fn dialog_frame(&mut self, dialog: DialogFrame, window: &mut Window, cx: &mut Context<Self>) -> DialogFrame {
        // Closed, it is gone at once. Fading out it would lie over the whole window with nothing in it, and
        // take the keys from a press meant for what is under it; the library then sends them on to the next
        // button, whichever it is.
        let Some((title, content, buttons)) = self.dialog_parts(window, cx) else { return dialog.entrance(DialogEntrance::None) };
        // Each ringed round as the fields are, Tab reaching it through a stop of its id; the rings lie over
        // the gaps between them.
        let buttons: Vec<Div> =
            buttons.into_iter().map(|(key, button)| self.ringed(button, key, RingAt::Round, window, cx).m(scaled(-RING_ROOM))).collect();
        let colet = cx.weak_entity();
        dialog
            .w(Scale::of(window).px(DIALOG_WIDTH))
            .close_button(false)
            .overlay_closable(false)
            .on_cancel(move |_, window, cx| {
                colet.update(cx, |this, cx| this.escape_dialog(window, cx)).ok();
                false
            })
            // Enter is the fields' and the buttons' own: it goes on to whichever has the keys.
            .on_ok(|_, _, cx| {
                cx.propagate();
                false
            })
            .title(div().text_base().font_weight(FontWeight::SEMIBOLD).child(title.clone()))
            .child(
                div()
                    .id("dialog-content")
                    .test_support()
                    .aria_label(title)
                    .track_focus(self.overlays.dialog_focus())
                    // The window's dialog lies outside Colet's own elements: the menu key in its fields is heard here.
                    .on_action(cx.listener(|this, _: &crate::app::OpenTextMenu, window, cx| this.open_focused_text_menu(window, cx)))
                    // And Ctrl+/, which closes the keys' list, and over any other dialog does nothing.
                    .on_action(cx.listener(|this, _: &crate::app::ToggleShortcuts, window, cx| this.toggle_shortcuts(window, cx)))
                    .on_key_down(cx.listener(Self::scroll_shortcuts))
                    .child(content),
            )
            .footer(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    // The buttons lie outside the contents: Ctrl+/ from one is heard here, and the keys that
                    // scroll the keys' list.
                    .on_action(cx.listener(|this, _: &crate::app::ToggleShortcuts, window, cx| this.toggle_shortcuts(window, cx)))
                    .on_key_down(cx.listener(Self::scroll_shortcuts))
                    .children(buttons),
            )
            // A field's menu, over the dialog it is in.
            .children(self.render_menu(cx))
    }
}
