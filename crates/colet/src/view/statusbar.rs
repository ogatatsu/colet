//! The status bar along the bottom.
use super::*;
use colet_state::HomeKey;

use crate::loading::Engine;
use crate::words;

impl Colet {
    /// The bar along the bottom. What does not fit gives way in turn: the place first, then the engine's
    /// name down to its dot, then what is picked, cut short. The count and the history's button stay whole.
    pub(super) fn render_statusbar(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.palette();
        let history = self.history_button(window, cx);
        let active = &self.front.read(cx).state.columns[self.front.read(cx).state.active];
        let place = match active.kind {
            Kind::Folder => shown(&active.path),
            Kind::Search if active.error.is_some() => words::status::cannot_search().into(),
            Kind::Search if active.unread() => words::status::searching().into(),
            Kind::Search => words::search_results().into(),
            Kind::Home => words::home().into(),
        };
        // How many it holds, as its heading says it, kept beside what is picked of them.
        let count = crate::columns::count_said(active);
        // What a filter hides is not counted, nor acted on.
        let shown_selected = active.shown_selected();
        // Only one picked row is looked up: each is a search through the rows, done on every frame.
        let picked = match shown_selected.as_ref() {
            [path] => active.entry(path),
            _ => None,
        };
        let detail = match picked {
            _ if shown_selected.len() > 1 => words::status::selected(shown_selected.len()),
            Some(entry) => {
                // What no size is known of says nothing of it, rather than a bare "—".
                let what = if entry.directory {
                    Some(words::folder().into())
                } else if HomeKey::of(&entry.path).is_search() {
                    Some(words::status::saved_search().into())
                } else {
                    entry.size.map(|size| time::size(Some(size)))
                };
                match (what, entry.modified.and_then(time::date_time)) {
                    (Some(what), Some(when)) => words::status::with_time(&what, when),
                    (Some(what), None) => what,
                    (None, when) => when.unwrap_or_default(),
                }
            }
            _ => String::new(),
        };
        let engine = self.loading.read(cx).engine();
        let (name, title) = engine.describe();
        let (color, dot) = match engine {
            Engine::Unknown | Engine::Connecting => (p.text_faint, None),
            Engine::Connected(_) => (p.text_faint, Some(p.accent)),
            Engine::Failed(_) => (p.danger, Some(p.danger)),
        };
        // In a row of their own, for the gaps between them: the bar's own are narrower.
        let right = div()
            .min_w_0()
            .flex()
            .items_center()
            .gap_4()
            .when_some(count, |d, count| {
                d.child(div().id("count").role(Role::Status).aria_label(count.clone()).flex_none().child(count).test_support())
            })
            .when(!detail.is_empty(), |d| {
                d.child(
                    div()
                        .id("detail")
                        .role(Role::Status)
                        .aria_label(detail.clone())
                        .min_w_0()
                        .flex_shrink_1()
                        .truncate()
                        .tip(detail.clone())
                        .child(detail)
                        .test_support(),
                )
            })
            .child(
                gives_way(div().id("engine"))
                    .min_w_2()
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .text_color(color)
                    .tip(title)
                    .child(
                        div()
                            .flex_none()
                            .size_2()
                            .rounded(cx.theme().radius_full())
                            .border_1()
                            .border_color(dot.unwrap_or(p.text_faint))
                            .when_some(dot, |d, c| d.bg(c)),
                    )
                    .child(div().min_w_0().truncate().child(name))
                    .test_support(),
            )
            .child(div().flex_none().child(history));
        StatusBar::new()
            .h(scaled(metrics::STATUS_BAR_HEIGHT))
            .flex_none()
            .px_3()
            .gap_4()
            .text_sm()
            .child(
                div()
                    .id("place")
                    .role(Role::Status)
                    .aria_label(place.clone())
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis_start()
                    .child(place)
                    .test_support(),
            )
            .right(right)
            .into_any_element()
    }
}
