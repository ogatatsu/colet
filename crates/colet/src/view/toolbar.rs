//! The bar along the top: back, forward and refresh, the search filters' button and the search field, and
//! the address, each drawn by its own feature. The whole app's buttons stand at the foot of home's pane
//! ([`super::home_foot`]).
use super::*;
use crate::words;

impl Colet {
    fn icon_button(id: &'static str, name: &'static str, label: &'static str, tip: &'static str, enabled: bool) -> Button {
        Button::new(id).ghost().icon(glyph(name)).accessibility_label(label).tooltip(tip).disabled(!enabled)
    }

    pub(super) fn render_toolbar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.palette();
        let (back, forward) = (self.front.read(cx).state.can_go_back(), self.front.read(cx).state.can_go_forward());
        let filter_button = self.filter_button(window, cx);
        let search_box = self.render_search_box(window, cx);
        let address = self.render_address(window, cx);
        let back = Self::icon_button("back", "arrow-left", words::window::back(), words::window::back_key(), back)
            .on_click(cx.listener(|this, _, window, cx| this.back(window, cx)));
        let back = self.ringed(back, "back", RingAt::Edge, window, cx);
        let forward = Self::icon_button("forward", "arrow-right", words::window::forward(), words::window::forward_key(), forward)
            .on_click(cx.listener(|this, _, window, cx| this.forward(window, cx)));
        let forward = self.ringed(forward, "forward", RingAt::Edge, window, cx);
        let refresh = Self::icon_button("refresh", "refresh-cw", words::refresh(), words::window::refresh_key(), true)
            .on_click(cx.listener(|this, _, _, cx| this.refresh(cx)));
        let refresh = self.ringed(refresh, "refresh", RingAt::Edge, window, cx);
        div()
            .h_12()
            .flex_none()
            .px_3()
            .flex()
            .items_center()
            .gap_2()
            .border_b_1()
            .border_color(p.border)
            .child(div().flex().flex_none().gap_0p5().child(back).child(forward).child(refresh))
            .child(filter_button)
            .child(search_box)
            .child(self.field_resizer(cx))
            .child(address)
            .into_any_element()
    }
}
