//! The order each column is listed in: the default, or one of its own, a folder's kept for every tab and
//! the search results' kept with the tab; set from the column's heading, its order's menu, or the
//! headings of its rows.
use colet_core::entry::{Order, Sort};
use colet_state::{Column, ColumnId, Kind, State};
use gpui_kit::*;

use crate::words;
use crate::{
    app::Colet,
    menus::{Line, Popup, choice},
    sorts::Sorts,
};

/// What a line of a column's order's menu does.
#[derive(Clone, Debug, PartialEq)]
pub enum OrderCommand {
    /// A sort for the column.
    Sort(ColumnId, Sort),
    Direction(ColumnId, bool),
    /// Folders before files, or mixed in with them.
    FoldersFirst(ColumnId, bool),
    /// The column goes back to the default order.
    Unsort(ColumnId),
}

/// The order a tab's columns are listed in, given `sorts`, the folders' orders kept for every tab. A trait
/// of Colet's on the tab's state, which knows nothing of the orders kept.
pub trait Orders {
    /// The order the column `c` is listed in: its own, or the default.
    fn order_of(&self, c: &Column, sorts: &Sorts) -> Order;

    /// The order the column `c` is given apart from the default: its folder's, kept for every tab, or the
    /// search results', this tab's own.
    fn own_order(&self, c: &Column, sorts: &Sorts) -> Option<Order>;

    /// The order of the column `id`, or the default when it is gone.
    fn order_for(&self, id: ColumnId, sorts: &Sorts) -> Order;
}

impl Orders for State {
    fn order_of(&self, c: &Column, sorts: &Sorts) -> Order {
        self.own_order(c, sorts).unwrap_or_default()
    }

    fn own_order(&self, c: &Column, sorts: &Sorts) -> Option<Order> {
        match c.kind {
            Kind::Home => None,
            Kind::Search => (self.search_order != Order::default()).then_some(self.search_order),
            Kind::Folder => sorts.folder(&c.path),
        }
    }

    fn order_for(&self, id: ColumnId, sorts: &Sorts) -> Order {
        self.index_of(id).map(|index| self.order_of(&self.columns[index], sorts)).unwrap_or_default()
    }
}

impl Colet {
    /// The order of the column `id` in the tab in front, or the default when it is gone.
    fn order_for(&self, id: ColumnId, cx: &App) -> Order {
        self.front.read(cx).state.order_for(id, self.stored.sorts())
    }

    /// Sorts the column `id` by `by`, keeping the way it runs.
    pub fn set_sort(&mut self, id: ColumnId, by: Sort, cx: &mut Context<Self>) {
        self.set_order(id, Order { by, ..self.order_for(id, cx) }, cx);
    }

    pub fn set_direction(&mut self, id: ColumnId, descending: bool, cx: &mut Context<Self>) {
        self.set_order(id, Order { descending, ..self.order_for(id, cx) }, cx);
    }

    /// Puts folders before files in the column `id`, or mixes them in.
    pub fn set_folders_first(&mut self, id: ColumnId, folders_first: bool, cx: &mut Context<Self>) {
        self.set_order(id, Order { folders_first, ..self.order_for(id, cx) }, cx);
    }

    /// Sorts the column `id` by the heading `by` pressed: the way it runs turned round when it already
    /// goes by it, or else as that heading starts, names and locations from A and sizes and times from
    /// the largest.
    pub fn sort_by_heading(&mut self, id: ColumnId, by: Sort, cx: &mut Context<Self>) {
        let order = self.order_for(id, cx);
        let descending = if order.by == by { !order.descending } else { !matches!(by, Sort::Name | Sort::Location) };
        self.set_order(id, Order { by, descending, ..order }, cx);
    }

    /// Gives the column `id` the order; a column given the default keeps no order of its own. The columns
    /// whose order this changes are listed again.
    pub fn set_order(&mut self, id: ColumnId, order: Order, cx: &mut Context<Self>) {
        if matches!(self.overlays.popup(), Some(Popup::ColumnSort(_))) {
            self.overlays.forget_popup();
        }
        let orders = |this: &Self, cx: &App| -> Vec<(ColumnId, Order)> {
            let state = &this.front.read(cx).state;
            state.columns.iter().filter(|c| c.kind != Kind::Home).map(|c| (c.id, state.order_of(c, this.stored.sorts()))).collect()
        };
        let before = orders(self, cx);
        let state = &self.front.read(cx).state;
        if let Some(index) = state.index_of(id) {
            let c = &state.columns[index];
            let own = (order != Order::default()).then_some(order);
            if c.kind == Kind::Search {
                self.front.update(cx, |front, _| front.state.set_search_order(order));
                // The tab keeps it between starts.
                self.keep_tabs(cx);
            } else if own != state.own_order(c, self.stored.sorts()) {
                let path = c.path.clone();
                self.update_sorts(|sorts| sorts.set_folder(&path, own), cx);
            }
        }
        for ((id, was), (_, is)) in before.into_iter().zip(orders(self, cx)) {
            if was != is {
                self.load(id, 0, true, cx);
            }
        }
        cx.notify();
    }
    // ---- The order's menu ----

    /// The column whose own order's menu is open, if one is.
    pub fn column_sort_open(&self) -> Option<ColumnId> {
        match self.overlays.popup() {
            Some(Popup::ColumnSort(id)) => Some(*id),
            _ => None,
        }
    }

    /// Opens the menu of the column `id`'s own order.
    pub fn open_column_sort(&mut self, id: ColumnId, window: &mut Window, cx: &mut Context<Self>) {
        self.overlays.set_popup(Popup::ColumnSort(id));
        self.show_menu(window, cx);
    }

    /// The lines of the column `id`'s order's menu: what it sorts by, the way it runs, whether folders come
    /// first, and going back to the default; none once the column is gone.
    pub(crate) fn order_lines(&self, id: ColumnId, cx: &App) -> Vec<Line> {
        let Some(column) = self.front.read(cx).state.index_of(id).map(|i| &self.front.read(cx).state.columns[i]) else { return Vec::new() };
        let target = column.id;
        let sort = self.front.read(cx).state.order_of(column, self.stored.sorts());
        // By location only the search results, whose items are in all sorts of folders.
        let search = column.kind == Kind::Search;
        let mut lines: Vec<Line> = Sort::ALL
            .into_iter()
            .filter(|by| search || by.for_folders())
            .map(|by| choice(words::sort_name(by), words::sort_name(by), OrderCommand::Sort(target, by), by == sort.by))
            .collect();
        let sorts = lines.len();
        lines.extend([false, true].map(|descending| {
            let label = words::direction(descending);
            choice(label, label, OrderCommand::Direction(target, descending), descending == sort.descending)
        }));
        lines[sorts].group = true;
        let first = sort.folders_first;
        lines.push(choice("folders-first", words::column::folders_first(), OrderCommand::FoldersFirst(target, !first), first).grouped());
        // A column given its own order goes back to the default from here.
        let own = self.front.read(cx).state.own_order(column, self.stored.sorts()).is_some();
        lines.push(
            Line { off: (!own).then_some(""), ..choice("unsort", words::column::unsort(), OrderCommand::Unsort(target), false) }.grouped(),
        );
        lines
    }

    /// Does what the line picked in a column's order's menu says.
    pub(crate) fn run_order_command(&mut self, command: OrderCommand, cx: &mut Context<Self>) {
        match command {
            OrderCommand::Sort(target, by) => self.set_sort(target, by, cx),
            OrderCommand::Direction(target, descending) => self.set_direction(target, descending, cx),
            OrderCommand::FoldersFirst(target, first) => self.set_folders_first(target, first, cx),
            OrderCommand::Unsort(id) => self.set_order(id, Order::default(), cx),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{ColumnId, Kind, Order, Orders, Sort, Sorts, State};

    #[test]
    fn lists_a_folder_in_its_kept_order_and_the_results_in_the_tab_s_own() {
        let mut state = State::opening(Path::new(r"D:\a"), true);
        let mut sorts = Sorts::default();
        let folder = state.columns.iter().find(|c| c.kind == Kind::Folder && c.path == Path::new(r"D:\a")).unwrap().id;
        let column = |state: &State, id| state.columns[state.index_of(id).unwrap()].clone();
        // Nothing kept: the default, and no order of its own.
        assert_eq!(state.own_order(&column(&state, folder), &sorts), None);
        assert_eq!(state.order_for(folder, &sorts), Order::default());
        // The folder's order is kept for it whatever case its path is written in.
        let by_size = Order { by: Sort::Size, descending: true, ..Order::default() };
        sorts.set_folder(Path::new(r"d:\A"), Some(by_size));
        assert_eq!(state.own_order(&column(&state, folder), &sorts), Some(by_size));
        assert_eq!(state.order_for(folder, &sorts), by_size);
        // Home has none; a column gone takes the default.
        assert_eq!(state.own_order(&state.columns[0].clone(), &sorts), None);
        assert_eq!(state.order_for(ColumnId::MAX, &sorts), Order::default());
        // The results go by the tab's own order, not by the folders'.
        let mut results = column(&state, folder);
        results.kind = Kind::Search;
        assert_eq!(state.own_order(&results, &sorts), None);
        state.search_order = by_size;
        assert_eq!(state.order_of(&results, &sorts), by_size);
    }
}
