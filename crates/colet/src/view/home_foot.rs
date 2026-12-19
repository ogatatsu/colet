//! The strip along the foot of home's pane: the whole app's buttons, its preferences and its keys' list.
//! It stands level with the status bar beside it and looks as it does, so one band runs along the
//! window's foot, parted only by the line between home and the columns.
use gpui_kit::component::Sizable as _;

use super::*;
use crate::words;

impl Colet {
    fn foot_button(id: &'static str, name: &'static str, label: &'static str, tip: &'static str) -> Button {
        Button::new(id).ghost().xsmall().icon(glyph(name)).accessibility_label(label).tooltip(tip)
    }

    pub(super) fn render_home_foot(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.palette();
        let preferences = Self::foot_button("preferences", "settings", words::settings(), words::settings())
            .on_click(cx.listener(|this, _, window, cx| this.open_preferences(window, cx)));
        let preferences = self.ringed(preferences, "preferences", RingAt::Edge, window, cx);
        let shortcuts = Self::foot_button("shortcuts", "keyboard", words::shortcuts::keys(), words::shortcuts::keys_key())
            .on_click(cx.listener(|this, _, window, cx| this.open_shortcuts(window, cx)));
        let shortcuts = self.ringed(shortcuts, "shortcuts", RingAt::Edge, window, cx);
        // Outside home's pane, so a press here leaves the column worked in and the keys where they are.
        // The line on its right carries on the pane's own, down to the window's foot.
        div()
            .id("home-foot")
            .flex_none()
            .border_r_1()
            .border_color(p.border)
            .child(StatusBar::new().h(scaled(metrics::STATUS_BAR_HEIGHT)).px_2().gap_0p5().child(preferences).child(shortcuts))
            .test_support()
            .into_any_element()
    }
}
