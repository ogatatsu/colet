//! The keys, listed in a dialog of their own: opened from the toolbar, or by Ctrl+/, which closes it again.
use gpui_kit::*;

use crate::words;
use crate::{
    app::Colet,
    dialogs::{Dialog, DialogParts, push},
    metrics::scaled,
    theme::ActivePalette,
};

/// How wide the keys' side of the list is: room for the longest in either language, "Ctrl+Shift+↑↓ / Ctrl+Shift+クリック",
/// which its English, "Ctrl+Shift+↑↓ / Ctrl+Shift+click", is narrower than.
const KEYS_WIDTH: f32 = 240.;

impl Colet {
    /// The close button takes the keys, there being nothing else in the dialog to press.
    pub fn open_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.begin_dialog(window, cx);
        self.show_dialog(Dialog::Shortcuts, cx);
        self.stop("close-shortcuts", cx).focus(window, cx);
        cx.notify();
    }

    /// Ctrl+/: opens the list, or closes it while it is open. Over another dialog or a menu it does
    /// nothing, as the window's other keys do.
    pub fn toggle_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.overlays.dialog() {
            Some(Dialog::Shortcuts) => self.close_dialog(window, cx),
            Some(_) => {}
            None if self.overlays.has_menu() => {}
            None => self.open_shortcuts(window, cx),
        }
    }

    /// The keys, listed, the dialog closed by its button.
    pub(crate) fn shortcuts_dialog(&self, cx: &mut Context<Self>) -> DialogParts {
        shortcuts_parts(cx.listener(|this, _, window, cx| this.close_dialog(window, cx)), cx)
    }
}

/// The keys, under a heading for each kind of work, the dialog closed by `close`. Each line reads as a menu's
/// does: what it does first, in the text's own color, and its key after it, faint, so the list is scanned for
/// the work. The headings stand over the lines, in the text's color and heavier. It reads nothing of Colet's,
/// nor keeps anything, so it is drawn afresh rather than an entity of its own.
fn shortcuts_parts(close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static, cx: &App) -> DialogParts {
    let p = cx.palette();
    // One by one: an array of them all would lie whole on the stack, past what a debug build has.
    let content = div().flex().flex_col().gap_3().text_xs().children(words::shortcuts::shortcuts().iter().map(|&(heading, keys)| {
        div().flex().flex_col().gap_1().child(div().text_color(p.text).font_weight(FontWeight::SEMIBOLD).child(heading)).children(
            keys.iter().map(|&(key, what)| {
                div()
                    .flex()
                    .gap_3()
                    // Wrapped in the room left, rather than cut at the dialog's edge.
                    .child(div().flex_1().min_w_0().text_color(p.text).child(what))
                    // As wide as the longest key, so none wraps, and the keys start on one line.
                    .child(div().w(scaled(KEYS_WIDTH)).flex_none().text_color(p.text_muted).child(key))
            }),
        )
    }));
    let buttons = vec![("close-shortcuts", push("close-shortcuts", words::close(), false, true).on_click(close))];
    (words::shortcuts::keys(), content, buttons)
}
