//! The field of each column, narrowing it to some names: the fields themselves, kept in step with the
//! columns, and what Colet does as they are typed in, left, cleared and escaped.
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    time::Duration,
};

use gpui_kit::base::input::{InputEvent, InputState};
use gpui_kit::*;

use crate::words;
use crate::{
    app::Colet,
    state::{ColumnId, Kind, narrow_words},
    tabs::Front,
    theme::ActivePalette,
};

/// The field narrowing a column, and what it last narrowed it to: the column lifting the filter on
/// its own, for what was made or pasted there, tells from that, not from text typed and yet to be told.
pub struct NarrowField {
    pub input: Entity<InputState>,
    applied: String,
    _changes: Subscription,
}

/// The columns' fields, by column.
#[derive(Default)]
pub struct NarrowFields {
    fields: HashMap<ColumnId, NarrowField>,
}

impl NarrowFields {
    pub fn get(&self, id: &ColumnId) -> Option<&NarrowField> {
        self.fields.get(id)
    }

    /// The field of the column `id`, its text field alone.
    pub fn input(&self, id: ColumnId) -> Option<Entity<InputState>> {
        self.fields.get(&id).map(|field| field.input.clone())
    }

    pub fn contains_key(&self, id: &ColumnId) -> bool {
        self.fields.contains_key(id)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&ColumnId, &NarrowField)> {
        self.fields.iter()
    }

    pub fn values(&self) -> impl Iterator<Item = &NarrowField> {
        self.fields.values()
    }

    /// The column `id` is narrowed to `text` now, as it was typed in its field.
    fn applied(&mut self, id: ColumnId, text: &str) {
        if let Some(field) = self.fields.get_mut(&id) {
            field.applied = text.into();
        }
    }

    /// The column `id` lists all again: its field empties.
    fn clear(&mut self, id: ColumnId, window: &mut Window, cx: &mut App) {
        if let Some(field) = self.fields.get_mut(&id) {
            field.applied.clear();
            field.input.update(cx, |input, cx| input.set_value("", window, cx));
        }
    }

    /// Each column has its field, holding what it is narrowed to: a field is made for a column new here,
    /// goes with one gone, empties where a new folder or a paste lifted the filter, and takes the narrowing
    /// a favorite or saved search opened with. `columns` are the columns' ids, each with the text it is
    /// narrowed to, if it is.
    fn sync(&mut self, columns: &[(ColumnId, Option<String>)], window: &mut Window, cx: &mut Context<Colet>) {
        let kept: HashSet<ColumnId> = columns.iter().map(|(id, _)| *id).collect();
        self.fields.retain(|id, _| kept.contains(id));
        for (id, narrow) in columns {
            let id = *id;
            match self.fields.get_mut(&id) {
                Some(field) => match narrow {
                    None if !field.applied.is_empty() => {
                        field.applied.clear();
                        field.input.update(cx, |input, cx| input.set_value("", window, cx));
                    }
                    Some(text) if *text != field.applied => {
                        field.applied = text.clone();
                        field.input.update(cx, |input, cx| input.set_value(text.clone(), window, cx));
                    }
                    _ => {}
                },
                None => {
                    let text = narrow.clone().unwrap_or_default();
                    let input = cx
                        .new(|cx| InputState::new(window, cx).placeholder(words::column::narrow_placeholder()).default_value(text.clone()));
                    cx.palette().style_input(&input, cx);
                    let subscription = cx.subscribe_in(&input, window, move |this: &mut Colet, input, event, window, cx| match event {
                        InputEvent::Change => {
                            let text = input.read(cx).value().to_string();
                            this.narrow(id, &text, cx);
                        }
                        InputEvent::PressEnter { .. } => this.open_from_narrow_field(id, window, cx),
                        InputEvent::Focus | InputEvent::Blur => cx.notify(),
                    });
                    self.fields.insert(id, NarrowField { input, applied: text, _changes: subscription });
                }
            }
        }
    }
}

/// Narrowing a column: its state, its field and its scroll, kept in step.
impl Front {
    /// Narrows the column `id` to the names holding `text`, as typed in its field, and its focused row is
    /// brought in sight again. The column's kind, or none when it is gone.
    pub fn narrow(&mut self, id: ColumnId, text: &str) -> Option<Kind> {
        let index = self.state.index_of(id)?;
        self.state.set_narrowing(index, Some(text));
        self.narrow_fields.applied(id, text);
        self.scrolls.rows.moved(id);
        Some(self.state.columns[index].kind)
    }

    /// The column `id` lists all again, its field empty, and its focused row is brought in sight again. The
    /// column's kind, or none when it is gone.
    pub fn clear_narrowing(&mut self, id: ColumnId, window: &mut Window, cx: &mut App) -> Option<Kind> {
        let index = self.state.index_of(id)?;
        self.state.set_narrowing(index, None);
        self.narrow_fields.clear(id, window, cx);
        self.scrolls.rows.moved(id);
        Some(self.state.columns[index].kind)
    }
}

impl NarrowFields {
    /// The fields of a tab brought to the front take the language and the theme as they are now: made
    /// while it was in front before, they missed what changed while it was behind.
    pub fn redress(&self, window: &mut Window, cx: &mut App) {
        for field in self.fields.values() {
            field.input.update(cx, |input, cx| input.set_placeholder(words::column::narrow_placeholder(), window, cx));
            cx.palette().style_input(&field.input, cx);
        }
    }
}

impl Colet {
    /// Keeps the columns' fields in step with the columns; see [`NarrowFields::sync`].
    pub fn sync_narrow_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The fields come out of the tab while they are made: each reports to Colet, not to the tab.
        let front = self.front.read(cx);
        let columns: Vec<(ColumnId, Option<String>)> =
            front.state.columns.iter().map(|c| (c.id, c.narrow.as_ref().map(|f| f.text().to_owned()))).collect();
        let mut fields = self.front.update(cx, |front, _| std::mem::take(&mut front.narrow_fields));
        fields.sync(&columns, window, cx);
        self.front.update(cx, |front, _| front.narrow_fields = fields);
    }

    /// What is typed in the rows goes on in their column's field, which takes the keys: after what it
    /// holds, as a word of its own. What an IME is composing, `marked` with its caret, is handed on as it
    /// is, so the field takes the rest of it. A space alone starts nothing.
    pub fn type_into_narrowing(&mut self, text: &str, marked: Option<Option<Range<usize>>>, window: &mut Window, cx: &mut Context<Self>) {
        if text.trim().is_empty() {
            return;
        }
        let id = self.front.read(cx).state.active_id();
        self.sync_narrow_fields(window, cx);
        let Some(input) = self.front.read(cx).narrow_fields.input(id) else { return };
        crate::columns::put_in_field(&input, text, marked, window, cx);
        self.changed(cx);
    }

    /// Backspace in the rows takes the last char off their column's field, which takes the keys; false
    /// while it holds none.
    pub fn trim_narrowing(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let id = self.front.read(cx).state.active_id();
        let Some(input) = self.front.read(cx).narrow_fields.input(id) else { return false };
        let mut held = input.read(cx).value().to_string();
        if held.pop().is_none() {
            return false;
        }
        input.update(cx, |input, cx| {
            input.set_value(held.clone(), window, cx);
            input.focus(window, cx);
        });
        self.narrow(id, &held, cx);
        true
    }

    /// Narrows the column `id` to the names holding `text`, as it is typed.
    pub fn narrow(&mut self, id: ColumnId, text: &str, cx: &mut Context<Self>) {
        let Some(kind) = self.front.update(cx, |front, _| front.narrow(id, text)) else { return };
        // Everything narrows the results, asked as the search field asks it: once typing pauses, for the
        // text still there.
        if kind == Kind::Search {
            let text = text.to_owned();
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_millis(150)).await;
                this.update(cx, |this, cx| {
                    let Some(index) = this.front.read(cx).state.index_of(id) else { return };
                    // Spaces alone, no words, ask for all as an empty field does.
                    let applied = this.front.read(cx).state.columns[index].narrow.as_ref().map_or("", |f| f.text());
                    if applied == text || applied.is_empty() && narrow_words(&text).is_empty() {
                        this.load(id, 0, true, cx);
                    }
                })
                .ok();
            })
            .detach();
        }
        self.changed(cx);
    }

    /// From the field into the rows it lets through, landing on the first while none is picked.
    pub fn leave_narrow_field(&mut self, id: ColumnId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.front.read(cx).state.index_of(id) else { return };
        self.front.update(cx, |front, _| front.state.set_active(index));
        self.focus_active(window, cx);
    }

    /// ↓ or Enter in a field picks the row the keys were on, or the first it lets through, as a click does,
    /// and the keys go there; a row picked already, among others too, is not picked again. With none let
    /// through, the field keeps the keys.
    pub fn open_from_narrow_field(&mut self, id: ColumnId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.front.read(cx).state.index_of(id) else { return };
        let c = &self.front.read(cx).state.columns[index];
        let shown = c.focused.clone().filter(|path| c.entry(path).is_some());
        let Some(path) = shown.or_else(|| c.entries.first().map(|e| e.path.clone())) else { return };
        if c.selected.holds(&path) {
            self.front.update(cx, |front, _| front.state.focus(index, path));
            self.leave_narrow_field(id, window, cx);
        } else {
            self.pick(id, path, window, cx);
        }
    }

    /// Lists all again and empties the field; the keys go back to the rows.
    pub fn clear_narrowing(&mut self, id: ColumnId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(kind) = self.front.update(cx, |front, cx| front.clear_narrowing(id, window, cx)) else { return };
        if kind == Kind::Search {
            self.load(id, 0, true, cx);
        }
        self.leave_narrow_field(id, window, cx);
    }

    /// Esc in the field: clears what it holds, or, empty, goes back to the rows.
    pub fn escape_narrow_field(&mut self, id: ColumnId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(input) = self.front.read(cx).narrow_fields.input(id) else { return };
        if input.read(cx).value().is_empty() {
            // Back to the rows picking nothing new, as Esc from the address field does.
            let Some(index) = self.front.read(cx).state.index_of(id) else { return };
            self.front.update(cx, |front, _| front.state.set_active(index));
            self.come_back_to_active(window, cx);
        } else {
            input.update(cx, |input, cx| input.set_value("", window, cx));
            self.narrow(id, "", cx);
        }
    }
}

impl std::ops::Index<&ColumnId> for NarrowFields {
    type Output = NarrowField;

    fn index(&self, id: &ColumnId) -> &NarrowField {
        &self.fields[id]
    }
}
