//! The status bar along the bottom.
use super::*;
use crate::loading::Engine;
use crate::words;

/// The most the search engine's dot and name take of the bar: a longer name is cut short.
const ENGINE_MAX: f32 = 200.;
/// How much sooner the engine's name gives way than what is picked: wholly, before that loses any to see.
const ENGINE_GIVES_WAY: f32 = 1000.;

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
                let what = if entry.directory { words::folder().into() } else { time::size(entry.size) };
                match entry.modified.and_then(time::date_time) {
                    Some(when) => words::status::with_time(&what, when),
                    None => what,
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
            .when_some(count, |bar, count| {
                bar.right(div().id("count").role(Role::Status).aria_label(count.clone()).flex_none().child(count).test_support())
            })
            .when(!detail.is_empty(), |bar| {
                bar.right(div().id("detail").min_w_0().flex_shrink_1().truncate().tip(detail.clone()).child(detail).test_support())
            })
            .right(
                div()
                    .id("engine")
                    .min_w_2()
                    .max_w(scaled(ENGINE_MAX))
                    .map(|mut d| {
                        d.style().flex_shrink = Some(ENGINE_GIVES_WAY);
                        d
                    })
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
            .right(div().flex_none().child(history))
            .into_any_element()
    }
}
