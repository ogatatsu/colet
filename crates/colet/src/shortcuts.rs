//! The keys, listed in a dialog of their own: opened from the toolbar, or by Ctrl+/, which closes it again.
use gpui_kit::*;

use crate::words;
use crate::{
    app::Colet,
    dialogs::{Dialog, DialogParts, push},
    metrics::{Scale, scaled},
    theme::ActivePalette,
    view::{SCROLLBAR_WIDTH, scrollbar},
};

/// How wide the keys' side of the list is: room for the longest in either language, "Ctrl+Shift+↑↓ / Ctrl+Shift+クリック",
/// which its English, "Ctrl+Shift+↑↓ / Ctrl+Shift+click", is narrower than.
const KEYS_WIDTH: f32 = 240.;

/// What of the window's height the list leaves to the rest of the dialog: the room round it, its title and
/// its button. No less than they take, or the library would scroll the list's box too.
const AROUND_LIST: f32 = 176.;

/// The least the list is cut to; in a window lower still, the dialog scrolls it.
const LIST_MIN: f32 = 96.;

/// How far ↑ or ↓ scrolls the list: some two lines.
const ARROW_STEP: f32 = 40.;

impl Colet {
    /// The close button takes the keys, there being nothing else in the dialog to press.
    pub fn open_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.begin_dialog(window, cx);
        self.overlays.reset_shortcuts_scroll();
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
    pub(crate) fn shortcuts_dialog(&self, window: &Window, cx: &mut Context<Self>) -> DialogParts {
        let scroll = self.overlays.shortcuts_scroll();
        shortcuts_parts(scroll, cx.listener(|this, _, window, cx| this.close_dialog(window, cx)), window, cx)
    }

    /// ↑, ↓, PageUp, PageDown, Home and End scroll the keys' list while it is open, the keys staying on its
    /// button. In any other dialog they go on.
    pub(crate) fn scroll_shortcuts(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.overlays.dialog(), Some(Dialog::Shortcuts)) || event.keystroke.modifiers.modified() {
            return;
        }
        let scroll = self.overlays.shortcuts_scroll();
        let (at, most) = (scroll.offset(), scroll.max_offset().y);
        let line = Scale::of(window).px(ARROW_STEP);
        // A page keeps some of the last in sight.
        let page = (scroll.bounds().size.height - line).max(line);
        // The offset runs from none at the top down to the most, below nothing.
        let to = match event.keystroke.key.as_str() {
            "up" => at.y + line,
            "down" => at.y - line,
            "pageup" => at.y + page,
            "pagedown" => at.y - page,
            "home" => px(0.),
            "end" => -most,
            _ => return,
        };
        scroll.set_offset(point(at.x, to.clamp(-most, px(0.))));
        cx.stop_propagation();
        cx.notify();
    }
}

/// The keys, under a heading for each kind of work, the dialog closed by `close`. Each line reads as a menu's
/// does: what it does first, in the text's own color, and its key after it, faint, so the list is scanned for
/// the work. The headings stand over the lines, in the text's color and heavier. Longer than the window has
/// room for, it scrolls by `scroll`, its scrollbar always in sight to say there is more. It reads nothing
/// else of Colet's, nor keeps anything, so it is drawn afresh rather than an entity of its own.
fn shortcuts_parts(
    scroll: &ScrollHandle,
    close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    window: &Window,
    cx: &App,
) -> DialogParts {
    let p = cx.palette();
    let scale = Scale::of(window);
    // One by one: an array of them all would lie whole on the stack, past what a debug build has.
    let list = div().flex().flex_col().gap_3().text_xs().children(words::shortcuts::shortcuts().iter().map(|&(heading, keys)| {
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
    let height = (window.viewport_size().height - scale.px(AROUND_LIST)).max(scale.px(LIST_MIN));
    let content = div()
        .relative()
        .child(
            div()
                .id("shortcuts-list")
                .max_h(height)
                .overflow_y_scroll()
                .track_scroll(scroll)
                // The keys' side ends clear of the scrollbar.
                .pr(scaled(SCROLLBAR_WIDTH))
                .child(list)
                .test_support(),
        )
        .child(div().absolute().inset_0().child(scrollbar(gpui_kit::base::Scrollbar::vertical(scroll), p, scale)));
    let buttons = vec![("close-shortcuts", push("close-shortcuts", words::close(), false, true).on_click(close))];
    (words::shortcuts::keys().into(), content, buttons)
}
