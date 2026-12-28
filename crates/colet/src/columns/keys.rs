//! What the columns take from the keyboard: the keys that move through the rows and between columns,
//! act on what is picked or open it, what is typed in the rows, which goes to their column's field, and
//! the fields themselves. Drawn by the tab in front, for home's pane as for the columns; what the keys ask
//! for is told to Colet (see [`super::events`]). Whether a key is taken here or passed on to a field or a
//! button among the rows is settled as it comes, from where the keys are.

use std::ops::Range;

use colet_state::{ColumnId, Kind};
use gpui_kit::base::input::{self, Input, InputState};
use gpui_kit::component::{
    Sizable,
    button::{Button, ButtonVariants},
};
use gpui_kit::*;

use crate::words;
use crate::{
    app::*,
    columns::{ColumnsEvent, ColumnsLook},
    metrics::{self, scaled},
    stops::Stop,
    tabs::Front,
    theme::ActivePalette,
    view::*,
};

/// What a key in the columns asks of Colet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ColumnKey {
    /// The keys move this many rows, picking the row they land on.
    Step(isize),
    /// The keys go to the column on the right, or on the left.
    MoveColumn {
        right: bool,
    },
    /// The keys move this many rows, picking on the way; `add`ing to what is picked.
    ExtendStep {
        by: isize,
        add: bool,
    },
    /// The keys alone move this many rows, picking nothing.
    FocusStep(isize),
    /// The row the keys are on is picked, or no longer.
    TogglePicked,
    Rename,
    Copy {
        cut: bool,
    },
    Paste,
    CopyPaths,
    Properties,
    NewFolder,
    Recycle {
        for_good: bool,
    },
    SelectAll,
    QuickLook,
    /// The menu, under the row the keys are on.
    OpenMenu,
    /// What is picked opens, or the row the keys are on.
    OpenItem,
    /// The row the keys are on opens in a tab of its own, behind this one.
    OpenInNewTab,
    /// The last char comes off the field of the column worked in.
    TrimNarrowing,
    /// The field of the column worked in is cleared.
    ClearNarrowing,
}

/// Where the keys are on the rows, home's or the columns', rather than on a field or a button among them.
#[derive(Clone)]
pub(crate) struct RowsFocus {
    pub home: FocusHandle,
    pub columns: FocusHandle,
}

impl RowsFocus {
    pub(crate) fn has_keys(&self, window: &Window) -> bool {
        self.home.is_focused(window) || self.columns.is_focused(window)
    }
}

impl Colet {
    /// Where the keys are on the rows.
    pub(crate) fn rows_focus(&self) -> RowsFocus {
        RowsFocus { home: self.home_focus.clone(), columns: self.columns_focus.clone() }
    }
}

impl Front {
    /// `key` told on `A`, a key that moves through the rows or between columns, while the keys are on the
    /// rows. On a field or a button among them, it is theirs to take or leave: it moves nothing.
    fn on_rows<A: Action>(&self, look: &ColumnsLook, el: Stateful<Div>, key: ColumnKey) -> Stateful<Div> {
        let (rows, tell) = (look.rows_focus.clone(), self.telling(ColumnsEvent::Key(key)));
        el.on_action(move |_: &A, window, cx| {
            if rows.has_keys(window) {
                tell.tell(cx);
            } else {
                cx.propagate();
            }
        })
    }

    /// `key` told on `A`, wherever the keys are among the rows.
    fn on_key<A: Action>(&self, el: Stateful<Div>, key: ColumnKey) -> Stateful<Div> {
        el.on_action(self.tell(move |_: &A| ColumnsEvent::Key(key)))
    }

    /// `key` told on `A` while `taken`, of the tab in front as the key comes; otherwise it passes on.
    fn on_key_if<A: Action>(&self, el: Stateful<Div>, key: ColumnKey, taken: impl Fn(&Front, &App) -> bool + 'static) -> Stateful<Div> {
        let (me, tell) = (self.me.clone(), self.telling(ColumnsEvent::Key(key)));
        el.on_action(move |_: &A, _, cx| {
            let front = me.as_ref().and_then(WeakEntity::upgrade);
            if front.is_some_and(|front| taken(front.read(cx), cx)) {
                tell.tell(cx);
            } else {
                cx.propagate();
            }
        })
    }

    /// The keys that move through a column and between them, for home's pane and the columns alike.
    pub(crate) fn column_keys(&self, look: &ColumnsLook, el: Stateful<Div>) -> Stateful<Div> {
        use ColumnKey as K;
        let el = el.key_context(COLUMNS);
        let el = self.on_rows::<SelectPrevious>(look, el, K::Step(-1));
        let el = self.on_rows::<SelectNext>(look, el, K::Step(1));
        let el = self.on_rows::<SelectPageUp>(look, el, K::Step(-10));
        let el = self.on_rows::<SelectPageDown>(look, el, K::Step(10));
        let el = self.on_rows::<SelectFirst>(look, el, K::Step(-isize::MAX / 2));
        let el = self.on_rows::<SelectLast>(look, el, K::Step(isize::MAX / 2));
        let el = self.on_rows::<ColumnLeft>(look, el, K::MoveColumn { right: false });
        let el = self.on_rows::<ColumnRight>(look, el, K::MoveColumn { right: true });
        // Shift+↑↓ pick on the way, Ctrl moves the keys alone, both together add.
        let el = self.on_rows::<ExtendUp>(look, el, K::ExtendStep { by: -1, add: false });
        let el = self.on_rows::<ExtendDown>(look, el, K::ExtendStep { by: 1, add: false });
        let el = self.on_rows::<AddUp>(look, el, K::ExtendStep { by: -1, add: true });
        let el = self.on_rows::<AddDown>(look, el, K::ExtendStep { by: 1, add: true });
        let el = self.on_rows::<FocusPrevious>(look, el, K::FocusStep(-1));
        let el = self.on_rows::<FocusNext>(look, el, K::FocusStep(1));
        let el = self.on_rows::<FocusPageUp>(look, el, K::FocusStep(-10));
        let el = self.on_rows::<FocusPageDown>(look, el, K::FocusStep(10));
        let el = self.on_rows::<FocusFirst>(look, el, K::FocusStep(-isize::MAX / 2));
        let el = self.on_rows::<FocusLast>(look, el, K::FocusStep(isize::MAX / 2));
        let el = self.on_rows::<TogglePicked>(look, el, K::TogglePicked);
        let el = self.on_key::<RenameItem>(el, K::Rename);
        let el = self.on_key::<CopyItems>(el, K::Copy { cut: false });
        let el = self.on_key::<CutItems>(el, K::Copy { cut: true });
        let el = self.on_key::<PasteItems>(el, K::Paste);
        let el = self.on_key::<CopyPaths>(el, K::CopyPaths);
        let el = self.on_key::<ShowProperties>(el, K::Properties);
        let el = self.on_key::<NewFolder>(el, K::NewFolder);
        let el = self.on_key::<RecycleItems>(el, K::Recycle { for_good: false });
        let el = self.on_key::<RecycleItemsForGood>(el, K::Recycle { for_good: true });
        let el = self.on_key::<SelectAll>(el, K::SelectAll);
        // A field types it, a button is pressed by it.
        let el = self.on_rows::<QuickLook>(look, el, K::QuickLook);
        let el = self.on_key::<OpenMenu>(el, K::OpenMenu);
        // A button among the rows is pressed by it, as by space.
        let stops = look.stops.keys();
        let tell = self.telling(ColumnsEvent::Key(K::OpenItem));
        let el = el.on_action(move |_: &OpenItem, window, cx| {
            if stops.has_keys(window) {
                cx.propagate();
            } else {
                tell.tell(cx);
            }
        });
        // The row the keys are on opens in a tab of its own, behind this one; with none, the folder
        // column's own folder.
        let el = self.on_key::<OpenInNewTab>(el, K::OpenInNewTab);
        // Backspace takes a char off the field while it holds any, and Esc clears it while it narrows;
        // otherwise they pass on.
        let el = self.on_key_if::<TrimNarrowing>(el, K::TrimNarrowing, |front, cx| {
            front.narrow_fields.input(front.state.active_id()).is_some_and(|input| !input.read(cx).value().is_empty())
        });
        self.on_key_if::<ClearNarrowing>(el, K::ClearNarrowing, |front, _| front.state.columns[front.state.active].is_narrowed())
    }

    /// While `focus`, the rows', has the keys, what is typed there goes to their column's field.
    pub(crate) fn takes_text(&self, focus: &FocusHandle) -> impl IntoElement {
        let (focus, me) = (focus.clone(), self.me.as_ref().and_then(WeakEntity::upgrade));
        canvas(
            |_, _, _| {},
            move |bounds, _, window, cx| {
                if let Some(me) = me {
                    window.handle_input(&focus, ElementInputHandler::new(bounds, me), cx);
                }
            },
        )
        .absolute()
        .size_full()
    }

    /// For the element round `input`, ahead of the field: a right press opens its menu with the keys in it,
    /// as [`Colet::right_press_menu`] does for Colet's own fields.
    fn right_press_menu(&self, input: &Entity<InputState>) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
        let (field, me) = (input.downgrade(), self.me.clone());
        move |event, window, cx| {
            if event.button != MouseButton::Right {
                return;
            }
            let Some(input) = field.upgrade() else { return };
            cx.stop_propagation();
            input.update(cx, |input, cx| input.focus(window, cx));
            if let Some(me) = &me {
                me.update(cx, |_, cx| cx.emit(ColumnsEvent::TextMenu { input, at: event.position })).ok();
            }
        }
    }

    /// The field narrowing the column `id` to the names holding what is typed there.
    pub(crate) fn column_narrow_field(
        &self,
        look: &ColumnsLook,
        id: ColumnId,
        narrowed: bool,
        input: &Entity<InputState>,
        window: &Window,
        cx: &App,
    ) -> Div {
        let p = cx.palette();
        let radii = metrics::Radii::of(window, cx);
        let focused = look.has_keys(input, window, cx);
        let has_text = !input.read(cx).value().is_empty();
        let clear = has_text.then(|| {
            let clear = Button::new(("clear-filter", id))
                .ghost()
                .xsmall()
                .icon(glyph("x"))
                .accessibility_label(words::column::clear_filter())
                .tooltip(words::column::clear_filter_key())
                .on_click(self.tell(move |_: &ClickEvent| ColumnsEvent::ClearField(id)));
            look.stops.ringed(clear, Stop::ClearFilter(id), RingAt::Edge, window, cx)
        });
        // Ringed as the search field is; the ring lies over the gaps around.
        frame(p, focused, radii.md).m(scaled(-RING_ROOM)).child(
            div()
                .id(("filter", id))
                .w_full()
                .h(scaled(metrics::SMALL_CONTROL_HEIGHT))
                .pl_2()
                .pr_0p5()
                .flex()
                .items_center()
                .gap_2()
                .bg(p.surface)
                .border_1()
                .border_color(p.border_strong)
                .rounded(scaled(radii.md))
                // Accented while it has the keys, or narrows the rows from out of them.
                .child(icon(NARROW_GLYPH, metrics::INLINE_GLYPH, if focused || narrowed { p.accent } else { p.text_muted }))
                .child(div().flex_1().min_w_0().capture_any_mouse_down(self.right_press_menu(input)).child(Input::new(input)))
                // ↓ picks a row it lets through, as a click does, going there; Esc clears it, then goes there too.
                .capture_action(self.tell_alone(move |_: &input::MoveDown| ColumnsEvent::FieldDown(id)))
                .on_action(self.tell_alone(move |_: &input::Escape| ColumnsEvent::FieldEscape(id)))
                // ← and → past the text's ends stay here, not going on to the next column; Enter does
                // as ↓ does.
                .on_action(|_: &input::MoveLeft, _, cx| cx.stop_propagation())
                .on_action(|_: &input::MoveRight, _, cx| cx.stop_propagation())
                .on_action(|_: &input::Enter, _, cx| cx.stop_propagation())
                .children(clear)
                .test_support(),
        )
    }
}

impl Front {
    /// What is typed in the rows goes on in the column worked in's field, which takes the keys there and
    /// then, so what is typed next goes to it: see [`Colet::type_into_narrowing`]. The field not made yet,
    /// Colet makes it and puts the text in it.
    fn type_in(&mut self, text: &str, marked: Option<Option<Range<usize>>>, window: &mut Window, cx: &mut Context<Self>) {
        if text.trim().is_empty() {
            return;
        }
        let Some(input) = self.narrow_fields.input(self.state.active_id()) else {
            cx.emit(ColumnsEvent::Typed { text: text.to_string(), caret: marked });
            return;
        };
        put_in_field(&input, text, marked, window, cx);
        cx.emit(ColumnsEvent::TypedIn);
    }

    /// Where what is typed in the rows goes, as last drawn: the end of the text in the column worked in's
    /// own field. Out of sight, it is at the edge nearest it: the field's for a text longer than it, the
    /// view's for a column the columns are scrolled away from, which typing brings back on screen.
    pub(crate) fn typed_at(&self, window: &mut Window, cx: &mut App) -> Option<Bounds<Pixels>> {
        let input = self.narrow_fields.input(self.state.active_id())?;
        let (mut at, field) = input.update(cx, |input, cx| {
            let end = input.value().encode_utf16().count();
            Some((input.bounds_for_range(end..end, input.text_bounds()?, window, cx)?, input.input_bounds()))
        })?;
        let mut keep_in = |shown: Bounds<Pixels>| {
            at.origin.x = at.origin.x.min(shown.right() - at.size.width).max(shown.left());
        };
        keep_in(field);
        if self.state.active >= self.first_scrolling() {
            keep_in(self.scrolls.sideways.scroll.bounds());
        }
        Some(at)
    }
}

/// Where Windows was last told that what is typed in the rows goes, and the display's scale it was told at.
pub(crate) type ImeTold = (Bounds<Pixels>, f32);

impl Colet {
    /// While the rows have the keys, Windows is told where what is typed goes each time that moves, as a
    /// field tells it of its caret. It shows the IME's mode there as the window comes to the front, before
    /// anything is typed and too soon to be told then: left untold, it shows it at the field that last had
    /// the keys.
    pub(crate) fn tells_ime(&self) -> impl IntoElement {
        let tell = self.listener(|this, _: &(), window, cx| {
            // The keys elsewhere, what has them tells of itself: back in the rows, they tell again.
            let at = if this.keys_in_column(window) { this.front.clone().update(cx, |front, cx| front.typed_at(window, cx)) } else { None };
            let at = at.map(|at| (at, window.scale_factor()));
            if at != this.ime_told {
                this.ime_told = at;
                if at.is_some() {
                    window.invalidate_character_coordinates();
                }
            }
        });
        canvas(|_, _, _| {}, move |_, _, window, cx| tell(&(), window, cx)).absolute().size_0()
    }
}

/// `text` goes on in `input`, after what it holds as a word of its own, and the field takes the keys;
/// what an IME is composing, `marked` with its caret, is handed on as it is, so the field takes the rest.
pub(crate) fn put_in_field(
    input: &Entity<InputState>,
    text: &str,
    marked: Option<Option<Range<usize>>>,
    window: &mut Window,
    cx: &mut App,
) {
    input.update(cx, |input, cx| {
        let held = colet_state::room_for_a_word(&input.value());
        input.set_value(held, window, cx);
        input.focus(window, cx);
        match marked {
            Some(caret) => input.replace_and_mark_text_in_range(None, text, caret, window, cx),
            None => input.replace_text_in_range(None, text, window, cx),
        }
    });
    // The IME's panel goes on under the field's caret, now the field's to tell.
    window.invalidate_character_coordinates();
}

/// What is typed in the rows goes to the column worked in's field, which takes the keys.
impl EntityInputHandler for Front {
    fn text_for_range(&mut self, _: Range<usize>, _: &mut Option<Range<usize>>, _: &mut Window, _: &mut Context<Self>) -> Option<String> {
        None
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        Some(UTF16Selection { range: 0..0, reversed: false })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        None
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {}

    // A paste in the rows pastes files, from its keys.
    fn paste(&mut self, _: ClipboardItem, _: &mut Window, _: &mut Context<Self>) {}

    // Space with the IME on comes here as the space it types, not as the key: QuickLook all the same.
    fn replace_text_in_range(&mut self, _: Option<Range<usize>>, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !text.is_empty() && text.trim().is_empty() {
            cx.emit(ColumnsEvent::Key(ColumnKey::QuickLook));
            return;
        }
        self.type_in(text, None, window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        caret: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.type_in(text, Some(caret), window, cx);
    }

    // Where the IME shows its panel and its mode: see [`Front::typed_at`].
    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        _: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        self.typed_at(window, cx)
    }

    fn character_index_for_point(&mut self, _: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        None
    }
}

impl Colet {
    /// Does what a key in the columns asks.
    pub(crate) fn on_column_key(&mut self, key: ColumnKey, window: &mut Window, cx: &mut Context<Self>) {
        use ColumnKey as K;
        match key {
            K::Step(by) => self.step(by, window, cx),
            K::MoveColumn { right } => self.move_column(right, window, cx),
            K::ExtendStep { by, add } => self.extend_step(by, add, window, cx),
            K::FocusStep(by) => self.focus_step(by, cx),
            K::TogglePicked => {
                self.front.update(cx, |front, _| front.state.toggle_focused());
                // A saved search picked alone in home runs, which the field shows.
                self.sync_search_field(window, cx);
                self.changed(cx);
            }
            K::Rename => self.ask_rename(window, cx),
            K::Copy { cut } => self.copy(cut, cx),
            K::Paste => self.paste(cx),
            K::CopyPaths => self.copy_paths(cx),
            K::Properties => self.show_properties(cx),
            K::NewFolder => self.ask_new_folder(window, cx),
            K::Recycle { for_good } => self.delete_picked(for_good, cx),
            // Home picks one row at a time: Ctrl+A picks nothing there, and Shift moves as the arrows do.
            K::SelectAll => {
                if !self.front.read(cx).state.in_home() {
                    self.front.update(cx, |front, _| front.state.select_all(front.state.active));
                    self.changed(cx);
                }
            }
            K::QuickLook => self.quick_look(cx),
            K::OpenMenu => {
                // Under the focused row, as from the keyboard; or the column's top.
                // Neither drawn only before the first frame: the window's corner, which the menu is kept in from.
                let at = self.key_menu.at(self.scale(cx)).unwrap_or_default();
                self.open_menu(self.front.read(cx).state.active_id(), None, at, window, cx);
            }
            K::OpenItem => {
                let c = &self.front.read(cx).state.columns[self.front.read(cx).state.active];
                // Several picked open together, as the menu's 開く does.
                if c.shown_selected().len() > 1 {
                    self.open_picked(window, cx);
                } else if let Some(path) = c.focused.clone() {
                    let id = c.id;
                    self.open(id, &path, window, cx);
                }
            }
            K::OpenInNewTab => {
                let c = &self.front.read(cx).state.columns[self.front.read(cx).state.active];
                let own = (c.kind == Kind::Folder).then(|| c.path.clone());
                if let Some(path) = c.focused.clone().or_else(|| c.highlight.clone()).or(own) {
                    let id = c.id;
                    self.open_in_tab(id, &path, cx);
                }
            }
            K::TrimNarrowing => {
                self.trim_narrowing(window, cx);
            }
            K::ClearNarrowing => {
                let id = self.front.read(cx).state.active_id();
                self.clear_narrowing(id, window, cx);
            }
        }
    }
}
