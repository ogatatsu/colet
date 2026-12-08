//! Widths, the columns sliding and scrolling, and what stays on screen.
use super::*;

#[gpui_kit::test]
fn widens_home_by_its_edge_within_its_bounds(cx: &mut TestAppContext) {
    let ui = open(cx, Arc::new(Fake::default()));
    let edge = ui.act(cx, |window, _| window.find("sidebar-resizer").bounds().center());
    ui.act(cx, |window, cx| window.drag(edge, point(edge.x + px(100.5), edge.y), cx));
    settle(cx);
    assert_eq!(ui.read(cx, |v| v.widths.sidebar), 341.);
    let edge = ui.act(cx, |window, _| window.find("sidebar-resizer").bounds().center());
    ui.act(cx, |window, cx| window.drag(edge, point(px(0.), edge.y), cx));
    settle(cx);
    assert_eq!(ui.read(cx, |v| v.widths.sidebar), 160.);
    assert_eq!(ui.read(cx, |v| v.state.columns[0].kind), Kind::Home);
}

#[gpui_kit::test]
fn ends_a_widening_let_go_of_off_the_window_once_the_pointer_comes_back(cx: &mut TestAppContext) {
    use gpui_kit::{InputEvent as _, MouseMoveEvent};
    let fake = Arc::new(Fake::default());
    let ui = open(cx, fake.clone());
    let edge = ui.act(cx, |window, _| window.find("sidebar-resizer").bounds().center());
    ui.hold_drag(cx, edge, point(edge.x + px(100.), edge.y));
    assert!(ui.read(cx, |v| v.widths.resizing().is_some()));
    // The button came up off the window, unheard; the pointer comes back with it up.
    ui.act(cx, |window, cx| {
        let modifiers = window.modifiers();
        let back = point(edge.x + px(200.), edge.y);
        window.dispatch_event(MouseMoveEvent { position: back, pressed_button: None, modifiers }.to_platform_input(), cx);
        window.render_frame(cx);
    });
    settle(cx);
    assert!(ui.read(cx, |v| v.widths.resizing().is_none()));
    assert_eq!(ui.read(cx, |v| v.widths.sidebar), 340.);
    assert_eq!(fake.settings.lock().unwrap().sidebar_width, 340.);
}

#[gpui_kit::test]
fn widens_the_search_field_by_the_chevron_beside_it_within_its_bounds_and_keeps_it(cx: &mut TestAppContext) {
    let fake = Arc::new(Fake::default());
    fake.settings.lock().unwrap().search_field_width = 300.;
    let ui = open(cx, fake.clone());
    let field = |ui: &Ui, cx: &mut TestAppContext| ui.act(cx, |window, _| window.find("search-box").bounds().size.width);
    let address = |ui: &Ui, cx: &mut TestAppContext| ui.act(cx, |window, _| window.find("address").bounds().size.width);
    let (field_before, address_before) = (field(&ui, cx), address(&ui, cx));
    let edge = ui.act(cx, |window, _| window.find("search-field-resizer").bounds().center());
    ui.act(cx, |window, cx| window.drag(edge, point(edge.x + px(100.4), edge.y), cx));
    settle(cx);
    // The field takes what the address gives.
    assert_eq!(ui.read(cx, |v| v.widths.field), 400.);
    assert_eq!(field(&ui, cx), field_before + px(100.));
    assert_eq!(address(&ui, cx), address_before - px(100.));
    assert_eq!(fake.settings.lock().unwrap().search_field_width, 400.);
    let edge = ui.act(cx, |window, _| window.find("search-field-resizer").bounds().center());
    ui.act(cx, |window, cx| window.drag(edge, point(px(0.), edge.y), cx));
    settle(cx);
    assert_eq!(ui.read(cx, |v| v.widths.field), crate::app::SEARCH_FIELD_WIDTHS.0);
    let edge = ui.act(cx, |window, _| window.find("search-field-resizer").bounds().center());
    ui.act(cx, |window, cx| window.drag(edge, point(edge.x + px(2000.), edge.y), cx));
    settle(cx);
    assert_eq!(ui.read(cx, |v| v.widths.field), crate::app::SEARCH_FIELD_WIDTHS.1);
}

#[gpui_kit::test]
fn widens_a_column_by_an_edge_astride_its_border_even_past_it(cx: &mut TestAppContext) {
    let ui = open(cx, Arc::new(drive_d()));
    ui.click(cx, row(r"D:\"));
    ui.press(cx, "right");
    ui.press(cx, "right");
    rest(&ui, cx);
    let drive = ui.read(cx, |v| v.state.columns[1].id);
    assert_eq!(ui.read(cx, |v| v.state.columns.len()), 3, "a column past the drive's");
    let before = ui.read(cx, |v| v.widths.column);
    let (column, edge) =
        ui.act(cx, |window, _| (window.find(("column", drive)).bounds(), window.within(("column", drive)).find("column-resizer").bounds()));
    // Half in the column, clear of its scrollbar; half over the next, which it is drawn above.
    assert!(edge.left() < column.right() && column.right() < edge.right(), "{edge:?} {column:?}");
    // Above the columns' scrollbar along the bottom, which keeps its presses.
    assert!(edge.bottom() <= column.bottom() - px(8.), "{edge:?} {column:?}");
    let past = point(column.right() + px(1.), edge.center().y);
    ui.act(cx, |window, cx| window.drag(past, point(past.x + px(40.), past.y), cx));
    settle(cx);
    assert_eq!(ui.read(cx, |v| v.widths.column), before + 40.);
}

#[gpui_kit::test]
fn leaves_the_edge_of_a_column_scrolled_out_of_view_unpressable(cx: &mut TestAppContext) {
    let (fake, chain) = deep_chain();
    // A width the view holds no whole number of, so an edge falls past its left.
    fake.settings.lock().unwrap().column_width = 296.;
    let ui = open(cx, Arc::new(fake));
    ui.click_in(cx, "home", row(r"D:\"));
    for _ in 0..chain.len() {
        ui.press(cx, "right");
    }
    rest(&ui, cx);
    let before = ui.read(cx, |v| v.widths.column);
    let ids: Vec<_> = ui.read(cx, |v| v.state.columns.iter().map(|c| c.id).collect());
    // The edge of a column the view has scrolled past, now under what lies left of the columns.
    let hidden = ui.act(cx, |window, _| {
        let view = window.find("columns-scroll").bounds();
        ids.iter().find_map(|&id| {
            window.try_find(("column", id))?;
            let edge = window.within(("column", id)).try_find("column-resizer")?.bounds();
            (edge.right() < view.left() && edge.left() > px(0.)).then(|| edge.center())
        })
    });
    let at = hidden.expect("an edge scrolled out of view");
    ui.act(cx, |window, cx| window.drag(at, point(at.x + px(40.), at.y), cx));
    settle(cx);
    assert_eq!(ui.read(cx, |v| v.widths.column), before);
}

#[gpui_kit::test]
fn leaves_no_room_to_scroll_once_the_columns_slide_back(cx: &mut TestAppContext) {
    // A chain deep enough to scroll the columns, and a favorite of one column beside it.
    let chain: Vec<String> = (1..=8).map(|n| format!(r"D:\{}", (1..=n).map(|k| format!("d{k}")).collect::<Vec<_>>().join(r"\"))).collect();
    let mut folders: Vec<(&str, Vec<Entry>)> = vec![(r"D:\", vec![folder(&chain[0]), folder(r"D:\fav")]), (r"D:\fav", vec![])];
    for (k, path) in chain.iter().enumerate() {
        folders.push((path, chain.get(k + 1).map(|next| vec![folder(next)]).unwrap_or_default()));
    }
    let fake = Fake { roots: vec![Entry::folder(r"D:\", "データ (D:)")], ..Fake::default().with_folders(&folders) };
    fake.settings.lock().unwrap().favorites = vec![r"D:\fav".into()];
    let ui = open(cx, Arc::new(fake));
    // The slide runs on the clock: frames a screen's refresh apart until it rests.
    let rest = |ui: &Ui, cx: &mut TestAppContext| {
        for _ in 0..120 {
            std::thread::sleep(Duration::from_millis(16));
            ui.act(cx, |_, _| ());
            settle(cx);
            if ui.read(cx, |v| v.scrolls.sideways.slide.is_none()) {
                break;
            }
        }
    };
    ui.click_in(cx, "home", row(r"D:\"));
    for _ in 0..chain.len() {
        ui.press(cx, "right");
    }
    rest(&ui, cx);
    assert!(ui.read(cx, |v| v.scrolls.sideways.scroll.offset().x) < px(0.), "the chain scrolls the columns");
    ui.show_home(cx);
    ui.click_in(cx, "home", row(r"D:\fav"));
    rest(&ui, cx);
    ui.act(cx, |_, _| ());
    assert_eq!(ui.read(cx, |v| v.scrolls.sideways.scroll.offset().x), px(0.));
    assert_eq!(ui.read(cx, |v| v.scrolls.sideways.scroll.max_offset().x), px(0.));
    assert!(!ui.read(cx, |v| v.on_screen().hidden_left()));
}

#[gpui_kit::test]
fn turns_the_wheel_down_a_column_without_moving_the_columns_or_shading_their_edges(cx: &mut TestAppContext) {
    let chain: Vec<String> = (1..=8).map(|n| format!(r"D:\{}", (1..=n).map(|k| format!("d{k}")).collect::<Vec<_>>().join(r"\"))).collect();
    let mut folders: Vec<(&str, Vec<Entry>)> = vec![(r"D:\", vec![folder(&chain[0]), folder(r"D:\fav")]), (r"D:\fav", vec![])];
    for (k, path) in chain.iter().enumerate() {
        folders.push((path, chain.get(k + 1).map(|next| vec![folder(next)]).unwrap_or_default()));
    }
    let fake = Fake { roots: vec![Entry::folder(r"D:\", "データ (D:)")], ..Fake::default().with_folders(&folders) };
    let ui = open(cx, Arc::new(fake));
    let rest = |ui: &Ui, cx: &mut TestAppContext| {
        for _ in 0..120 {
            std::thread::sleep(Duration::from_millis(16));
            ui.act(cx, |_, _| ());
            settle(cx);
            if ui.read(cx, |v| v.scrolls.sideways.slide.is_none()) {
                break;
            }
        }
    };
    ui.click_in(cx, "home", row(r"D:\"));
    for _ in 0..chain.len() {
        ui.press(cx, "right");
    }
    rest(&ui, cx);
    let at = ui.read(cx, |v| v.scrolls.sideways.scroll.offset().x);
    assert!(at < px(0.), "the chain scrolls the columns");
    // Down and up over a column scroll its rows; the columns stay where they rest.
    let column = ui.read(cx, |v| v.state.columns[v.state.active].id);
    for dy in [-120., 120.] {
        ui.act(cx, |window, cx| window.scroll(("column", column), ScrollDelta::Pixels(point(px(0.), px(dy))), cx));
        settle(cx);
        assert_eq!(ui.read(cx, |v| v.scrolls.sideways.scroll.offset().x), at);
    }
    // An offset past the bounds, as a wheel leaves it until the next layout, reads as where it will be drawn.
    ui.show_home(cx);
    ui.click_in(cx, "home", row(r"D:\"));
    rest(&ui, cx);
    ui.act(cx, |_, _| ());
    assert_eq!(ui.read(cx, |v| v.scrolls.sideways.scroll.max_offset().x), px(0.));
    ui.read(cx, |v| v.scrolls.sideways.scroll.set_offset(point(px(-300.), px(0.))));
    assert!(!ui.read(cx, |v| v.on_screen().hidden_left()));
}

#[gpui_kit::test]
fn leaves_the_columns_where_they_are_once_left_brings_the_keys_back_home(cx: &mut TestAppContext) {
    let (fake, chain) = deep_chain();
    let ui = open(cx, Arc::new(fake));
    ui.click_in(cx, "home", row(r"D:\"));
    for _ in 0..chain.len() {
        ui.press(cx, "right");
    }
    rest(&ui, cx);
    for _ in 1..chain.len() {
        ui.press(cx, "left");
    }
    rest(&ui, cx);
    assert_eq!(ui.read(cx, |v| v.state.active), 1, "the keys are on the first column");
    // Scrolled by hand short of the last column: going home would once have slid them to it.
    ui.read(cx, |v| v.scrolls.sideways.scroll.set_offset(point(px(-100.), px(0.))));
    ui.act(cx, |_, _| ());
    let at = ui.read(cx, |v| v.scrolls.sideways.scroll.offset().x);
    assert!(at < px(0.) && ui.read(cx, |v| v.scrolls.sideways.scroll.max_offset().x) > -at, "short of the last column");
    ui.press(cx, "left");
    assert_eq!(ui.read(cx, |v| v.state.active), 0, "the keys are home");
    rest(&ui, cx);
    assert_eq!(ui.read(cx, |v| v.scrolls.sideways.scroll.offset().x), at);
}

#[gpui_kit::test]
fn leaves_the_columns_where_they_were_scrolled_as_a_change_reloads_them(cx: &mut TestAppContext) {
    let (fake, chain) = deep_chain();
    let fake = Arc::new(fake);
    let ui = open(cx, fake.clone());
    ui.click_in(cx, "home", row(r"D:\"));
    for _ in 0..chain.len() {
        ui.press(cx, "right");
    }
    rest(&ui, cx);
    for _ in 1..chain.len() {
        ui.press(cx, "left");
    }
    rest(&ui, cx);
    assert_eq!(ui.read(cx, |v| v.state.active), 1, "the keys are on the first column");
    // Scrolled by hand to the last column, the one worked in out on the left.
    let end = ui.read(cx, |v| v.scrolls.sideways.scroll.max_offset().x);
    ui.read(cx, |v| v.scrolls.sideways.scroll.set_offset(point(-end, px(0.))));
    ui.act(cx, |_, _| ());
    let at = ui.read(cx, |v| v.scrolls.sideways.scroll.offset().x);
    assert!(at < px(0.));
    // Changes reload every column, as Everything's do the results: the columns stay where they were brought.
    for changes in [Changes::Paths(HashSet::from([PathBuf::from(&chain[0])])), Changes::All] {
        ui.folders_changed(cx, changes);
        settle(cx);
        rest(&ui, cx);
        assert_eq!(ui.read(cx, |v| v.scrolls.sideways.scroll.offset().x), at);
    }
    // A change that closes a column brings the one worked in back on screen.
    fake.folders.lock().unwrap().get_mut(chain[chain.len() - 2].as_str()).unwrap().clear();
    ui.folders_changed(cx, Changes::Paths(HashSet::from([PathBuf::from(&chain[chain.len() - 2])])));
    settle(cx);
    rest(&ui, cx);
    let active = ui.read(cx, |v| v.state.columns[v.state.active].id);
    let (column, view) = ui.act(cx, |window, _| (window.find(("column", active)).bounds(), window.find("columns-scroll").bounds()));
    assert!(column.left() >= view.left() - px(1.), "the column worked in slid back on screen");
}

#[gpui_kit::test]
fn slides_a_column_on_screen_once_a_press_in_its_header_or_its_empty_room_is_let_go(cx: &mut TestAppContext) {
    let (fake, chain) = deep_chain();
    // A width the view holds no whole number of, so the right edge cuts a column.
    fake.settings.lock().unwrap().column_width = 296.;
    let ui = open(cx, Arc::new(fake));
    ui.click_in(cx, "home", row(r"D:\"));
    for _ in 0..chain.len() {
        ui.press(cx, "right");
    }
    rest(&ui, cx);
    // Brought back to the start by hand: the column cut by the right edge, and how far it reaches past it.
    let cut = |ui: &Ui, cx: &mut TestAppContext| {
        ui.read(cx, |v| v.scrolls.sideways.scroll.set_offset(point(px(0.), px(0.))));
        ui.act(cx, |_, _| ());
        let ids: Vec<ColumnId> = ui.read(cx, |v| v.state.columns.iter().map(|c| c.id).collect());
        ui.act(cx, |window, _| {
            let edge = window.find("columns-scroll").bounds().right();
            ids.into_iter().find_map(|id| {
                let b = window.try_find(("column", id))?.bounds();
                (b.left() + px(40.) < edge && b.right() > edge).then_some(id)
            })
        })
        .expect("a column cut by the right edge")
    };
    for target in ["head", "column"] {
        let id = cut(&ui, cx);
        let index = ui.read(cx, |v| v.state.index_of(id).unwrap());
        let selected = ui.selected(cx, index);
        let at = if target == "head" { point(px(20.), px(10.)) } else { point(px(20.), px(300.)) };
        ui.act(cx, |window, cx| window.click_at((target, id), at, cx));
        settle(cx);
        rest(&ui, cx);
        assert_eq!(ui.active(cx), index, "{target}");
        let (column, view) = ui.act(cx, |window, _| (window.find(("column", id)).bounds(), window.find("columns-scroll").bounds()));
        assert!(column.right() <= view.right() + px(1.), "{target}: the column slid on screen");
        // Only gone to: what it had picked stays as it was.
        assert_eq!(ui.selected(cx, index), selected, "{target}");
    }
}

#[gpui_kit::test]
fn keeps_the_last_column_at_the_right_edge_as_the_window_is_resized(cx: &mut TestAppContext) {
    let (fake, chain) = deep_chain();
    let ui = open(cx, Arc::new(fake));
    ui.click_in(cx, "home", row(r"D:\"));
    for _ in 0..chain.len() {
        ui.press(cx, "right");
    }
    rest(&ui, cx);
    assert!(room_past_last(&ui, cx).abs() < 1.);
    for width in [1500., 1000., 1300.] {
        cx.simulate_window_resize(ui.window, size(px(width), px(800.)));
        // Already in the first frame laid out at the new size.
        let room = room_past_last(&ui, cx);
        assert!(room.abs() < 1., "{width}: {room}");
        settle(cx);
        assert!(room_past_last(&ui, cx).abs() < 1.);
        assert!(ui.read(cx, |v| v.scrolls.sideways.scroll.offset().x) < px(0.), "{width}: the columns still scroll");
    }
    // Brought short of the end by hand, the left edge stays as the window narrows.
    ui.read(cx, |v| v.scrolls.sideways.scroll.set_offset(point(px(-100.), px(0.))));
    ui.act(cx, |_, _| ());
    cx.simulate_window_resize(ui.window, size(px(1100.), px(800.)));
    ui.act(cx, |_, _| ());
    assert_eq!(ui.read(cx, |v| v.scrolls.sideways.scroll.offset().x), px(-100.));
}

#[gpui_kit::test]
fn keeps_the_last_column_at_the_right_edge_as_a_width_is_dragged(cx: &mut TestAppContext) {
    let (fake, chain) = deep_chain();
    let ui = open(cx, Arc::new(fake));
    ui.click_in(cx, "home", row(r"D:\"));
    for _ in 0..chain.len() {
        ui.press(cx, "right");
    }
    rest(&ui, cx);
    let last = ui.read(cx, |v| v.state.columns.last().unwrap().id);
    // The columns' width, both ways. Home's edge is there only while it is out, pushing the columns aside.
    for by in [60., -60.] {
        let edge = ui.act(cx, |window, _| window.within(("column", last)).find("column-resizer").bounds().center());
        ui.act(cx, |window, cx| window.drag(edge, point(edge.x + px(by), edge.y), cx));
        let room = room_past_last(&ui, cx);
        assert!(room.abs() < 1., "{by}: {room}");
        settle(cx);
    }
}

#[gpui_kit::test]
fn leaves_no_room_past_the_last_column_once_the_folders_folded_away_come_out(cx: &mut TestAppContext) {
    let deep = file(r"D:\a\b\c\d\zeta.txt");
    let fake = Arc::new(Fake::default().with_results(vec![deep.clone()]).with_folders(&[
        (r"D:\", vec![folder(r"D:\a")]),
        (r"D:\a", vec![folder(r"D:\a\b")]),
        (r"D:\a\b", vec![folder(r"D:\a\b\c")]),
        (r"D:\a\b\c", vec![folder(r"D:\a\b\c\d")]),
        (r"D:\a\b\c\d", vec![deep.clone()]),
    ]));
    let ui = open(cx, fake);
    ui.input(cx, "zeta");
    ui.click(cx, row(&deep.path));
    rest(&ui, cx);
    assert_eq!(ui.read(cx, |v| v.state.folded_away()), 4);
    ui.click(cx, "unfold");
    rest(&ui, cx);
    assert_eq!(ui.read(cx, |v| v.state.folded_away()), 0);
    assert!(ui.read(cx, |v| v.scrolls.sideways.scroll.offset().x) < px(0.), "the folders that came out scroll the columns");
    let room = room_past_last(&ui, cx);
    assert!(room.abs() < 1., "{room}");
}

#[gpui_kit::test]
fn slides_the_folders_brought_out_by_their_strip_in_from_the_left_as_far_as_the_anchor_allows(cx: &mut TestAppContext) {
    let ui = folded_deep(cx);
    allow_motion(cx);
    let anchor = ui.read(cx, |v| v.state.columns.len() - 1);
    let (before, _) = column_edges(&ui, cx, anchor);
    ui.click(cx, "unfold");
    // The anchor stays where it was drawn rather than leap aside for the folders: it has moved only as
    // far as the slide has gone.
    let (moved, _) = column_edges(&ui, cx, anchor);
    let gone = ui.read(cx, |v| v.scrolls.sideways.slide.as_ref().map(|s| s.origin - s.position)).expect("they slide");
    assert!((moved - before - gone).abs() < 1., "{before} {moved} {gone}");
    rest(&ui, cx);
    let (after, right) = column_edges(&ui, cx, anchor);
    assert!(after > moved, "the folders push the anchor right as they come in");
    // At rest the anchor ends at the right edge, with the folders above it in the room on its left.
    let edge = ui.act(cx, |window, _| f32::from(window.find("columns-scroll").bounds().right()));
    assert!((edge - right).abs() < 1., "{edge} {right}");
    assert!(ui.read(cx, |v| v.scrolls.sideways.scroll.offset().x) < px(0.), "they do not all fit");
}

#[gpui_kit::test]
fn leaves_the_columns_put_and_the_folders_out_on_the_left_with_no_room_past_the_last(cx: &mut TestAppContext) {
    let ui = folded_deep(cx);
    // Narrow enough that the anchor reaches past the right edge: no room past it.
    cx.simulate_window_resize(ui.window, size(px(688.), px(800.)));
    rest(&ui, cx);
    assert!(room_past_last(&ui, cx) < -1., "the anchor is cut on the right");
    let anchor = ui.read(cx, |v| v.state.columns.len() - 1);
    let before = column_edges(&ui, cx, anchor);
    ui.press(cx, "ctrl-u");
    assert_eq!(ui.read(cx, |v| v.state.folded_away()), 0);
    assert!(ui.read(cx, |v| v.scrolls.sideways.slide.is_none()), "nothing slides");
    let after = column_edges(&ui, cx, anchor);
    assert!((after.0 - before.0).abs() < 1. && (after.1 - before.1).abs() < 1., "{before:?} {after:?}");
    rest(&ui, cx);
    assert_eq!(column_edges(&ui, cx, anchor), after);
    assert!(ui.read(cx, |v| v.on_screen().hidden_left()), "the folders wait on the left");
}

#[gpui_kit::test]
fn leaves_the_columns_put_to_the_pixel_at_a_zoom_that_draws_them_a_fraction_wide(cx: &mut TestAppContext) {
    let deep = file(r"D:\a\b\c\d\zeta.txt");
    let fake = Fake::default().with_results(vec![deep.clone()]).with_folders(&[
        (r"D:\", vec![folder(r"D:\a")]),
        (r"D:\a", vec![folder(r"D:\a\b")]),
        (r"D:\a\b", vec![folder(r"D:\a\b\c")]),
        (r"D:\a\b\c", vec![folder(r"D:\a\b\c\d")]),
        (r"D:\a\b\c\d", vec![deep.clone()]),
    ]);
    // 287 at 125% is 358.75 pixels, which layout draws 358.5 wide.
    fake.settings.lock().unwrap().zoom = 125;
    fake.settings.lock().unwrap().column_width = 287.;
    let ui = open(cx, Arc::new(fake));
    cx.simulate_window_resize(ui.window, size(px(635.), px(800.)));
    ui.input(cx, "zeta");
    ui.click(cx, row(&deep.path));
    rest(&ui, cx);
    assert!(room_past_last(&ui, cx) < -1., "the anchor is cut on the right");
    let anchor = ui.read(cx, |v| v.state.columns.len() - 1);
    let before = column_edges(&ui, cx, anchor);
    ui.press(cx, "ctrl-u");
    assert_eq!(ui.read(cx, |v| v.state.folded_away()), 0);
    assert_eq!(column_edges(&ui, cx, anchor), before);
    rest(&ui, cx);
    assert_eq!(column_edges(&ui, cx, anchor), before);
}

#[gpui_kit::test]
fn slides_the_folders_in_exactly_the_room_at_a_zoom_that_draws_the_columns_a_fraction_wide(cx: &mut TestAppContext) {
    let deep = file(r"D:\a\b\c\d\zeta.txt");
    let fake = Fake::default().with_results(vec![deep.clone()]).with_folders(&[
        (r"D:\", vec![folder(r"D:\a")]),
        (r"D:\a", vec![folder(r"D:\a\b")]),
        (r"D:\a\b", vec![folder(r"D:\a\b\c")]),
        (r"D:\a\b\c", vec![folder(r"D:\a\b\c\d")]),
        (r"D:\a\b\c\d", vec![deep.clone()]),
    ]);
    // 287 at 90% is 258.3 pixels, which layout draws 258.5 wide.
    fake.settings.lock().unwrap().zoom = 90;
    fake.settings.lock().unwrap().column_width = 287.;
    let ui = open(cx, Arc::new(fake));
    cx.simulate_window_resize(ui.window, size(px(900.), px(800.)));
    ui.input(cx, "zeta");
    ui.click(cx, row(&deep.path));
    rest(&ui, cx);
    let room = room_past_last(&ui, cx);
    assert!(room > 1., "{room}");
    let anchor = ui.read(cx, |v| v.state.columns.len() - 1);
    let (before, _) = column_edges(&ui, cx, anchor);
    ui.press(cx, "ctrl-u");
    rest(&ui, cx);
    let (after, _) = column_edges(&ui, cx, anchor);
    assert_eq!(after - before, room);
    assert_eq!(room_past_last(&ui, cx), 0.);
}

#[gpui_kit::test]
fn stops_a_slide_under_way_once_the_folders_come_out_with_no_room_past_the_last(cx: &mut TestAppContext) {
    let ui = folded_deep(cx);
    cx.simulate_window_resize(ui.window, size(px(688.), px(800.)));
    rest(&ui, cx);
    assert!(room_past_last(&ui, cx) < -1., "the anchor is cut on the right");
    let anchor = ui.read(cx, |v| v.state.columns.len() - 1);
    let before = column_edges(&ui, cx, anchor);
    // The columns set sliding right, and the folders brought out before a frame of it is drawn.
    ui.view.update(cx, |v, cx| {
        let at = v.scrolls.sideways.offset();
        v.scrolls.sideways.slide = Some(crate::reveal::Slide::new(at, at, at - 60., None));
        v.state.unfold();
        cx.notify();
    });
    ui.act(cx, |_, _| ());
    assert!(ui.read(cx, |v| v.scrolls.sideways.slide.is_none()), "the slide stops");
    rest(&ui, cx);
    assert_eq!(column_edges(&ui, cx, anchor), before);
}

#[gpui_kit::test]
fn keeps_the_last_column_at_the_right_edge_as_the_size_changes_with_columns_drawn_a_fraction_wide(cx: &mut TestAppContext) {
    for width in [287., 293., 301., 311.] {
        let (fake, chain) = deep_chain();
        fake.settings.lock().unwrap().column_width = width;
        let ui = open(cx, Arc::new(fake));
        cx.simulate_window_resize(ui.window, size(px(1800.), px(900.)));
        ui.click_in(cx, "home", row(r"D:\"));
        for _ in 0..chain.len() {
            ui.press(cx, "right");
        }
        rest(&ui, cx);
        assert!(room_past_last(&ui, cx).abs() < 1.);
        // Sizes that draw a column a little wider than the last one did, so the end it rested over, reckoned
        // at the new size, would lie past where it was.
        for zoom in [110, 90, 125, 90, 175, 150, 90] {
            ui.view.update(cx, |v, cx| v.set_zoom(zoom, cx));
            rest(&ui, cx);
            let room = room_past_last(&ui, cx);
            assert!(room.abs() < 1., "{width} at {zoom}: {room}");
        }
    }
}

#[gpui_kit::test]
fn shades_no_right_edge_as_the_folders_come_out_beside_a_last_column_flush_with_it(cx: &mut TestAppContext) {
    let ui = folded_deep(cx);
    // Narrowed by the room past the anchor, which then ends flush with the right edge.
    let room = room_past_last(&ui, cx);
    let width = ui.act(cx, |window, _| f32::from(window.viewport_size().width));
    cx.simulate_window_resize(ui.window, size(px(width - room), px(800.)));
    rest(&ui, cx);
    assert!(room_past_last(&ui, cx).abs() < 1., "{}", room_past_last(&ui, cx));
    let shaded = |ui: &Ui, cx: &mut TestAppContext| ui.act(cx, |window, _| window.try_find("shade-right").is_some());
    assert!(!shaded(&ui, cx));
    // The frame the folders come out in, as it begins: built before any layout with the strip gone.
    let first = cx
        .update_window(ui.window, |_, window, cx| {
            ui.view.update(cx, |v, cx| {
                v.state.unfold();
                v.reveal(window, cx);
                v.on_screen().hidden_right()
            })
        })
        .unwrap();
    assert!(!first, "shaded in the frame the folders came out in");
    settle(cx);
    rest(&ui, cx);
    assert_eq!(ui.read(cx, |v| v.state.folded_away()), 0);
    assert!(!shaded(&ui, cx));
    assert!(room_past_last(&ui, cx).abs() < 1.);
}

#[gpui_kit::test]
fn slides_the_folders_in_only_as_far_as_the_room_past_the_last_column(cx: &mut TestAppContext) {
    let ui = folded_deep(cx);
    let anchor = ui.read(cx, |v| v.state.columns.len() - 1);
    let room = room_past_last(&ui, cx);
    let column = ui.read(cx, |v| v.widths.column);
    // Room for some of the four folders, not all of them.
    assert!(room > 1. && room < 4. * column, "{room}");
    let (before, _) = column_edges(&ui, cx, anchor);
    ui.click(cx, "unfold");
    rest(&ui, cx);
    let (after, _) = column_edges(&ui, cx, anchor);
    assert!((after - before - room).abs() < 1., "{before} {after} {room}");
    assert!(ui.read(cx, |v| v.on_screen().hidden_left()), "the rest wait on the left");
}

#[gpui_kit::test]
fn slides_a_folded_crumb_picked_in_from_the_left_until_it_is_on_screen(cx: &mut TestAppContext) {
    let ui = folded_deep(cx);
    allow_motion(cx);
    let anchor = ui.read(cx, |v| v.state.columns.len() - 1);
    let (before, _) = column_edges(&ui, cx, anchor);
    let third = crumb(&ui, cx, 3);
    ui.click(cx, third);
    assert_eq!(ui.active(cx), 3);
    let (moved, _) = column_edges(&ui, cx, anchor);
    let gone = ui.read(cx, |v| v.scrolls.sideways.slide.as_ref().map(|s| s.origin - s.position)).expect("they slide");
    assert!((moved - before - gone).abs() < 1., "{before} {moved} {gone}");
    rest(&ui, cx);
    // Only as far as shows the column gone into, whole; the drive's stays out on the left.
    let (left, _) = column_edges(&ui, cx, 3);
    let edge = ui.act(cx, |window, _| f32::from(window.find("columns-scroll").bounds().left()));
    assert!(left >= edge - 1., "{left} {edge}");
    assert!(ui.read(cx, |v| v.on_screen().hidden_left()));
}

#[gpui_kit::test]
fn turns_the_wheel_with_shift_to_send_the_columns_sideways_leaving_the_rows_under_it(cx: &mut TestAppContext) {
    let chain: Vec<String> = (1..=8).map(|n| format!(r"D:\{}", (1..=n).map(|k| format!("d{k}")).collect::<Vec<_>>().join(r"\"))).collect();
    let mut folders: Vec<(&str, Vec<Entry>)> = vec![(r"D:\", vec![folder(&chain[0])])];
    for (k, path) in chain.iter().enumerate() {
        folders.push((path, chain.get(k + 1).map(|next| vec![folder(next)]).unwrap_or_default()));
    }
    // The deepest folder holds more rows than its column shows.
    let files: Vec<Entry> = (0..100).map(|i| file(&format!(r"{}\f{i:03}.txt", chain[7]))).collect();
    folders.last_mut().unwrap().1 = files;
    let fake = Fake { roots: vec![Entry::folder(r"D:\", "データ (D:)")], ..Fake::default().with_folders(&folders) };
    let ui = open(cx, Arc::new(fake));
    ui.click_in(cx, "home", row(r"D:\"));
    for _ in 0..chain.len() {
        ui.press(cx, "right");
    }
    for _ in 0..120 {
        std::thread::sleep(Duration::from_millis(16));
        ui.act(cx, |_, _| ());
        settle(cx);
        if ui.read(cx, |v| v.scrolls.sideways.slide.is_none()) {
            break;
        }
    }
    let column = ui.read(cx, |v| v.state.columns.iter().find(|c| c.path == chain[7]).unwrap().id);
    let rows = |ui: &Ui, cx: &mut TestAppContext| ui.read(cx, |v| v.scrolls.rows.handles[&column].0.borrow().base_handle.offset().y);
    let columns = |ui: &Ui, cx: &mut TestAppContext| ui.read(cx, |v| v.scrolls.sideways.scroll.offset().x);
    let wheel = |ui: &Ui, cx: &mut TestAppContext, x: f32, y: f32| {
        ui.act(cx, |window, cx| window.scroll(("column", column), ScrollDelta::Lines(point(x, y)), cx));
        settle(cx);
    };
    // The wheel alone scrolls the rows, leaving the columns.
    let (top, at) = (rows(&ui, cx), columns(&ui, cx));
    assert!(at < px(0.), "the chain scrolls the columns");
    wheel(&ui, cx, 0., -3.);
    let down = rows(&ui, cx);
    assert!(down < top, "the rows scroll");
    assert_eq!(columns(&ui, cx), at);
    // With shift, as Windows sends it, the columns go sideways and the rows stay.
    wheel(&ui, cx, 3., 0.);
    assert!(columns(&ui, cx) > at, "the columns scroll");
    assert_eq!(rows(&ui, cx), down);
}

#[gpui_kit::test]
fn scrolls_a_column_s_last_row_clear_of_the_columns_scrollbar(cx: &mut TestAppContext) {
    let (fake, chain) = deep_chain();
    let deepest = chain.last().unwrap().clone();
    let files: Vec<Entry> = (0..80).map(|n| file(&format!(r"{deepest}\{n:02}.txt"))).collect();
    let last = files.last().unwrap().path.clone();
    for entry in files {
        fake.add(Path::new(&deepest), entry);
    }
    let ui = open(cx, Arc::new(fake));
    ui.click_in(cx, "home", row(r"D:\"));
    for _ in 0..=chain.len() {
        ui.press(cx, "right");
    }
    ui.press(cx, "end");
    rest(&ui, cx);
    let active = ui.active(cx);
    assert_eq!(ui.selected(cx, active), std::slice::from_ref(&last));
    let (view, bottom) = ui.act(cx, |window, _| (window.find("columns-scroll").bounds(), window.find(row(&last)).bounds().bottom()));
    // The columns scroll sideways, so their scrollbar lies over the bottom.
    assert!(ui.read(cx, |v| v.scrolls.sideways.scroll.max_offset().x) > px(0.));
    assert!(bottom <= view.bottom() - px(crate::view::SCROLLBAR_WIDTH), "{bottom:?} against {view:?}");
}

#[gpui_kit::test]
fn widens_home_by_as_much_as_the_pointer_moves_at_the_size_chosen(cx: &mut TestAppContext) {
    let fake = Arc::new(Fake::default());
    fake.settings.lock().unwrap().zoom = 125;
    let ui = open(cx, fake.clone());
    let edge = ui.act(cx, |window, _| window.find("sidebar-resizer").bounds().center());
    ui.act(cx, |window, cx| window.drag(edge, point(edge.x + px(100.), edge.y), cx));
    settle(cx);
    // Kept as at 100%, so it is as wide against the text whatever the size.
    assert_eq!(ui.read(cx, |v| v.widths.sidebar), 320.);
    assert_eq!(fake.settings.lock().unwrap().sidebar_width, 320.);
    assert_eq!(ui.act(cx, |window, _| f32::from(window.find("sidebar").bounds().size.width)), 400.);
}

#[gpui_kit::test]
fn narrows_home_in_a_window_the_size_chosen_leaves_too_narrow(cx: &mut TestAppContext) {
    let fake = Arc::new(Fake::default());
    fake.settings.lock().unwrap().zoom = 200;
    let ui = open(cx, fake.clone());
    // 1200 pixels hold 600 at 100%: home gives way to its least, so the rest keeps its own.
    assert_eq!(ui.act(cx, |window, _| f32::from(window.find("sidebar").bounds().size.width)), 2. * crate::app::SIDEBAR_WIDTHS.0);
    assert_eq!(ui.read(cx, |v| v.widths.sidebar), 240.);
}

#[gpui_kit::test]
fn keeps_the_last_column_at_the_right_edge_as_the_size_changes(cx: &mut TestAppContext) {
    let (fake, chain) = deep_chain();
    let ui = open(cx, Arc::new(fake));
    // Wide enough at 200% for the column worked in and the last beside it: narrower, the one worked in is
    // kept whole rather than the last flush.
    cx.simulate_window_resize(ui.window, size(px(1800.), px(900.)));
    ui.click_in(cx, "home", row(r"D:\"));
    for _ in 0..chain.len() {
        ui.press(cx, "right");
    }
    rest(&ui, cx);
    assert!(room_past_last(&ui, cx).abs() < 1.);
    let last = ui.read(cx, |v| v.state.columns.last().unwrap().id);
    for zoom in [150, 90, 200, 100] {
        ui.view.update(cx, |v, cx| v.set_zoom(zoom, cx));
        rest(&ui, cx);
        let room = room_past_last(&ui, cx);
        assert!(room.abs() < 1., "{zoom}: {room}");
        // Each column as wide as its width at 100% grown by the size.
        let width = ui.act(cx, |window, _| f32::from(window.find(("column", last)).bounds().size.width));
        let expected = ui.read(cx, |v| v.widths.column) * f32::from(zoom) / 100.;
        assert!((width - expected).abs() < 1., "{zoom}: {width} against {expected}");
    }
}

#[gpui_kit::test]
fn leaves_the_columns_where_they_are_as_home_comes_out_of_its_strip_and_goes_back(cx: &mut TestAppContext) {
    let (fake, chain) = deep_chain();
    let ui = open(cx, Arc::new(fake));
    ui.click_in(cx, "home", row(r"D:\"));
    for _ in 0..chain.len() {
        ui.press(cx, "right");
    }
    rest(&ui, cx);
    // Folded, the last column flush with the right edge.
    let at = ui.read(cx, |v| v.scrolls.sideways.scroll.offset().x);
    assert!(at < px(0.) && room_past_last(&ui, cx).abs() < 1.);
    assert!(ui.act(cx, |window, _| window.try_find("home-strip").is_some()));
    // Out, it pushes them aside: they stay scrolled as they were, cut and shaded on the right.
    ui.press(cx, "ctrl-0");
    rest(&ui, cx);
    assert!(ui.act(cx, |window, _| window.try_find("sidebar").is_some()));
    assert_eq!(ui.read(cx, |v| v.scrolls.sideways.scroll.offset().x), at);
    assert!(room_past_last(&ui, cx) < -1.);
    assert!(ui.act(cx, |window, _| window.try_find("shade-right").is_some()));
    // Back in, they are as they were.
    ui.press(cx, "right");
    rest(&ui, cx);
    assert!(ui.act(cx, |window, _| window.try_find("home-strip").is_some()));
    assert_eq!(ui.read(cx, |v| v.scrolls.sideways.scroll.offset().x), at);
    assert!(room_past_last(&ui, cx).abs() < 1.);
}

#[gpui_kit::test]
fn brings_home_out_of_its_strip_alike_whether_the_columns_still_slide_or_rest(cx: &mut TestAppContext) {
    let (fake, chain) = deep_chain();
    let ui = open(cx, Arc::new(fake));
    allow_motion(cx);
    ui.click_in(cx, "home", row(r"D:\"));
    for _ in 0..chain.len() {
        ui.press(cx, "right");
    }
    rest(&ui, cx);
    // Back to the first column, the slide over, then home.
    for _ in 1..chain.len() {
        ui.press(cx, "left");
    }
    rest(&ui, cx);
    ui.press(cx, "left");
    assert!(ui.home_focused(cx));
    rest(&ui, cx);
    let after = ui.read(cx, |v| v.scrolls.sideways.scroll.offset().x);
    // Out to the far column again, then back and home with the columns still sliding.
    for _ in 0..chain.len() {
        ui.press(cx, "right");
    }
    rest(&ui, cx);
    assert_ne!(ui.read(cx, |v| v.scrolls.sideways.scroll.offset().x), after);
    for _ in 1..chain.len() {
        ui.press(cx, "left");
    }
    assert!(ui.read(cx, |v| v.scrolls.sideways.slide.is_some()), "still sliding");
    ui.press(cx, "left");
    assert!(ui.home_focused(cx));
    rest(&ui, cx);
    // Where they stand as home comes out the slide, not the keys going home, decides.
    assert_eq!(ui.read(cx, |v| v.scrolls.sideways.scroll.offset().x), after);
    assert!(ui.act(cx, |window, _| window.try_find("sidebar").is_some()));
}

#[gpui_kit::test]
fn slides_the_columns_one_way_only_as_home_folds_back_into_its_strip(cx: &mut TestAppContext) {
    let (fake, chain) = deep_chain();
    let ui = open(cx, Arc::new(fake));
    allow_motion(cx);
    ui.click_in(cx, "home", row(r"D:\"));
    for _ in 0..chain.len() {
        ui.press(cx, "right");
    }
    rest(&ui, cx);
    let flush = ui.read(cx, |v| v.scrolls.sideways.offset());
    // Home out, the last column cut on the right; back into it, home folds as they go.
    ui.press(cx, "ctrl-0");
    rest(&ui, cx);
    assert!(room_past_last(&ui, cx) < -1.);
    ui.press(cx, "right");
    let mut seen = vec![ui.read(cx, |v| v.scrolls.sideways.offset())];
    for _ in 0..120 {
        std::thread::sleep(Duration::from_millis(16));
        ui.act(cx, |_, _| ());
        settle(cx);
        seen.push(ui.read(cx, |v| v.scrolls.sideways.offset()));
        if ui.read(cx, |v| v.scrolls.sideways.slide.is_none() && !v.home_pane.moving()) {
            break;
        }
    }
    let ways: Vec<f32> = seen.windows(2).map(|w| w[1] - w[0]).filter(|step| step.abs() >= 0.5).collect();
    assert!(ways.iter().all(|&s| s > 0.) || ways.iter().all(|&s| s < 0.), "one way only: {seen:?}");
    // Folded, the last column ends at the right edge again, where it stood before home came out.
    assert!(ui.act(cx, |window, _| window.try_find("home-strip").is_some()));
    assert!((seen.last().unwrap() - flush).abs() < 0.5 && room_past_last(&ui, cx).abs() < 1.);
}

/// Home out beside the last of a deep chain, the first column on screen cut on the left: its id, and a
/// point in what is left of it on screen, `down` from its top.
fn cut_behind_home(cx: &mut TestAppContext, down: f32) -> (Ui, ColumnId, gpui_kit::Point<gpui_kit::Pixels>) {
    let (fake, chain) = deep_chain();
    let ui = open(cx, Arc::new(fake));
    ui.click_in(cx, "home", row(r"D:\"));
    for _ in 0..chain.len() {
        ui.press(cx, "right");
    }
    rest(&ui, cx);
    ui.press(cx, "ctrl-0");
    rest(&ui, cx);
    let ids: Vec<ColumnId> = ui.read(cx, |v| v.state.columns.iter().map(|c| c.id).collect());
    let (id, at) = ui.act(cx, |window, _| {
        let left = window.find("columns-scroll").bounds().left();
        ids.iter()
            .filter_map(|&id| Some((id, window.try_find(("column", id))?.bounds())))
            .find(|(_, b)| b.left() < left - px(1.) && b.right() > left + px(20.))
            .map(|(id, b)| (id, point(left + px(10.), b.top() + px(down))))
            .expect("a column cut on the left")
    });
    (ui, id, at)
}

/// How far the column `id` starts past the columns' left edge: below 0, it is cut there.
fn past_left(ui: &Ui, cx: &mut TestAppContext, id: ColumnId) -> f32 {
    ui.act(cx, |window, _| f32::from(window.find(("column", id)).bounds().left() - window.find("columns-scroll").bounds().left()))
}

/// Frames a screen's refresh apart, `n` of them, with nothing else happening.
fn frames(ui: &Ui, cx: &mut TestAppContext, n: usize) {
    for _ in 0..n {
        std::thread::sleep(Duration::from_millis(16));
        ui.act(cx, |_, _| ());
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn keeps_home_out_under_a_press_and_brings_the_column_pressed_on_screen_as_it_is_let_go_of(cx: &mut TestAppContext) {
    use gpui_kit::{MouseButton, test::TestEventExt};
    let (ui, id, at) = cut_behind_home(cx, 80.);
    let cut = past_left(&ui, cx, id);
    assert!(cut < -1.);
    ui.act(cx, |window, cx| {
        window.pointer_move(at, None, cx);
        window.pointer_down(at, MouseButton::Left, cx);
    });
    // Held, it is worked in, the keys gone from home: home stays out, and nothing moves under the press.
    frames(&ui, cx, 30);
    assert_eq!(ui.read(cx, |v| v.state.columns[v.state.active].id), id);
    assert!(!ui.home_focused(cx));
    assert!(ui.act(cx, |window, _| window.try_find("sidebar").is_some()));
    assert_eq!(past_left(&ui, cx, id), cut);
    // Let go of, home folds and the column comes on screen whole.
    ui.act(cx, |window, cx| window.pointer_up(at, MouseButton::Left, cx));
    settle(cx);
    rest(&ui, cx);
    assert!(ui.act(cx, |window, _| window.try_find("home-strip").is_some()));
    assert!(past_left(&ui, cx, id) >= -1.);
}

#[gpui_kit::test]
fn brings_the_column_pressed_on_screen_as_home_folds_however_far_off_it_is_let_go_of(cx: &mut TestAppContext) {
    use gpui_kit::{InputEvent as _, MouseButton, MouseMoveEvent, test::TestEventExt};
    // Below its rows, where no drag out starts.
    let (ui, id, at) = cut_behind_home(cx, 300.);
    ui.act(cx, |window, cx| {
        window.pointer_move(at, None, cx);
        window.pointer_down(at, MouseButton::Left, cx);
    });
    frames(&ui, cx, 10);
    let away = point(at.x + px(400.), at.y);
    ui.act(cx, |window, cx| {
        window.pointer_move(away, Some(MouseButton::Left), cx);
        window.pointer_up(away, MouseButton::Left, cx);
    });
    settle(cx);
    rest(&ui, cx);
    assert!(ui.act(cx, |window, _| window.try_find("home-strip").is_some()));
    assert!(past_left(&ui, cx, id) >= -1.);
    // Let go of off the window, unheard: the pointer back with the button up lets home fold all the same.
    let (ui, id, at) = cut_behind_home(cx, 300.);
    ui.act(cx, |window, cx| {
        window.pointer_move(at, None, cx);
        window.pointer_down(at, MouseButton::Left, cx);
    });
    frames(&ui, cx, 10);
    ui.act(cx, |window, cx| {
        let modifiers = window.modifiers();
        window.dispatch_event(MouseMoveEvent { position: away, pressed_button: None, modifiers }.to_platform_input(), cx);
    });
    settle(cx);
    rest(&ui, cx);
    assert!(ui.act(cx, |window, _| window.try_find("home-strip").is_some()));
    assert!(past_left(&ui, cx, id) >= -1.);
}

#[gpui_kit::test]
fn brings_the_column_on_screen_as_home_folds_for_its_menu(cx: &mut TestAppContext) {
    use gpui_kit::{MouseButton, test::TestEventExt};
    let (ui, id, at) = cut_behind_home(cx, 300.);
    ui.act(cx, |window, cx| {
        window.pointer_move(at, None, cx);
        window.pointer_down(at, MouseButton::Right, cx);
        window.pointer_up(at, MouseButton::Right, cx);
    });
    settle(cx);
    assert!(ui.read(cx, |v| v.menu().is_some()));
    rest(&ui, cx);
    assert_eq!(ui.read(cx, |v| v.state.columns[v.state.active].id), id);
    assert!(ui.act(cx, |window, _| window.try_find("home-strip").is_some()));
    assert!(past_left(&ui, cx, id) >= -1.);
}

#[gpui_kit::test]
fn slides_once_to_leave_no_room_past_the_last_as_home_folds_after_the_folders_come_out(cx: &mut TestAppContext) {
    // The folders brought out with the keys in home, then → back to the column worked in: home folds,
    // the room it gives the view going to the columns in one slide, whether theirs is still under way.
    for still_sliding in [true, false] {
        let ui = folded_deep(cx);
        allow_motion(cx);
        ui.press(cx, "ctrl-0");
        rest(&ui, cx);
        assert!(ui.home_focused(cx));
        ui.press(cx, "ctrl-u");
        if !still_sliding {
            rest(&ui, cx);
        }
        assert_eq!(ui.read(cx, |v| v.scrolls.sideways.slide.is_some()), still_sliding);
        ui.press(cx, "right");
        // Where the columns stand, and where a slide under way makes for, after each sample. How far one
        // sample moves them is the clock's: frames held up under load each count up to two, and a sample
        // can take in several. So a leap is told by where the slide makes for, not by how far a sample goes.
        let sample = |ui: &Ui, cx: &mut TestAppContext| {
            ui.read(cx, |v| (v.scrolls.sideways.offset(), v.scrolls.sideways.slide.as_ref().map(|s| s.target)))
        };
        let mut seen = vec![sample(&ui, cx)];
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(16));
            ui.act(cx, |_, _| ());
            settle(cx);
            seen.push(sample(&ui, cx));
        }
        assert!(ui.act(cx, |window, _| window.try_find("home-strip").is_some()));
        let room = room_past_last(&ui, cx);
        assert!(room.abs() < 1., "{still_sliding}: {room}");
        assert!(ui.read(cx, |v| v.scrolls.sideways.slide.is_none()), "{still_sliding}: at rest: {seen:?}");
        let rest_at = seen.last().unwrap().0;
        // Set sliding as → is pressed, and all the way to where it comes to rest: a slide left making for
        // somewhere short of it would end there, and the next layout would leap the rest.
        assert!(seen[0].1.is_some(), "{still_sliding}: sliding: {seen:?}");
        assert!(
            seen.iter().filter_map(|&(_, target)| target).all(|target| (target - rest_at).abs() < 1.),
            "{still_sliding}: one slide, to where it rests: {seen:?}"
        );
        let steps: Vec<f32> = seen.windows(2).map(|w| w[1].0 - w[0].0).filter(|step| step.abs() >= 0.5).collect();
        assert!(steps.iter().all(|&s| s < 0.), "{still_sliding}: one way only: {seen:?}");
        // Every move the slide's: none after it has come to rest.
        assert!(
            seen.windows(2).all(|w| w[0].1.is_some() || (w[1].0 - w[0].0).abs() < 0.5),
            "{still_sliding}: no move once at rest: {seen:?}"
        );
    }
}

/// Frames a screen's refresh apart until home's pane and the columns are at rest, the right edge's shade
/// in each on only while the last column is cut there.
fn shades_the_right_edge_only_where_cut(ui: &Ui, cx: &mut TestAppContext, what: &str) {
    for _ in 0..40 {
        // Both from the one frame: each frame drawn steps home's pane on by the clock, so the room read off one
        // and the shade off the next would be a frame apart.
        let last = ui.read(cx, |v| v.state.columns.last().unwrap().id);
        let (room, shade) = ui.act(cx, |window, _| (room_past(window, last), window.try_find("shade-right").is_some()));
        assert!(if shade { room < -0.5 } else { room > -1.5 }, "{what}: shade {shade} with {room} past the last");
        if ui.read(cx, |v| v.scrolls.sideways.slide.is_none() && !v.home_pane.moving()) {
            return;
        }
        std::thread::sleep(Duration::from_millis(16));
        ui.act(cx, |_, _| ());
        settle(cx);
    }
}

#[gpui_kit::test]
fn shades_the_right_edge_only_where_cut_as_home_folds_and_comes_out(cx: &mut TestAppContext) {
    // Home folding as → leaves it, the columns sliding flush with the room it gives the view.
    for still_sliding in [true, false] {
        let ui = folded_deep(cx);
        allow_motion(cx);
        ui.press(cx, "ctrl-0");
        rest(&ui, cx);
        ui.press(cx, "ctrl-u");
        if !still_sliding {
            rest(&ui, cx);
        }
        ui.press(cx, "right");
        shades_the_right_edge_only_where_cut(&ui, cx, &format!("folding, still sliding {still_sliding}"));
    }
    // Home coming out beside a last column flush with the right edge, cutting it, and folding back.
    let (fake, chain) = deep_chain();
    let ui = open(cx, Arc::new(fake));
    allow_motion(cx);
    ui.click_in(cx, "home", row(r"D:\"));
    for _ in 0..chain.len() {
        ui.press(cx, "right");
    }
    rest(&ui, cx);
    ui.press(cx, "ctrl-0");
    shades_the_right_edge_only_where_cut(&ui, cx, "coming out");
    ui.press(cx, "right");
    shades_the_right_edge_only_where_cut(&ui, cx, "folding back");
}

#[gpui_kit::test]
fn leaves_the_columns_put_as_home_comes_out_beside_room_past_the_last(cx: &mut TestAppContext) {
    // A deep chain scrolled to its end, then a file picked a column back: the last column closes, the
    // first on screen still cut on the left and room left past the last.
    let chain: Vec<String> = (1..=8).map(|n| format!(r"D:\{}", (1..=n).map(|k| format!("d{k}")).collect::<Vec<_>>().join(r"\"))).collect();
    let files: Vec<String> = chain.iter().map(|p| format!(r"{p}\f.txt")).collect();
    let mut folders: Vec<(&str, Vec<Entry>)> = vec![(r"D:\", vec![folder(&chain[0])])];
    for (k, path) in chain.iter().enumerate() {
        let mut entries: Vec<Entry> = chain.get(k + 1).map(|next| vec![folder(next)]).unwrap_or_default();
        entries.push(file(&files[k]));
        folders.push((path, entries));
    }
    for by_click in [false, true] {
        let fake = Fake { roots: vec![Entry::folder(r"D:\", "データ (D:)")], ..Fake::default().with_folders(&folders) };
        let ui = open(cx, Arc::new(fake));
        allow_motion(cx);
        ui.click_in(cx, "home", row(r"D:\"));
        for _ in 0..chain.len() {
            ui.press(cx, "right");
        }
        rest(&ui, cx);
        ui.press(cx, "left");
        ui.press(cx, "down");
        rest(&ui, cx);
        assert!(ui.read(cx, |v| v.on_screen().hidden_left()));
        assert!(room_past_last(&ui, cx) > 1.);
        let at = ui.read(cx, |v| v.scrolls.sideways.offset());
        if by_click {
            ui.click(cx, "home-strip-button");
        } else {
            ui.press(cx, "ctrl-0");
        }
        // Out, it pushes them aside every frame of the way, to its very rest: they never leap flush.
        for _ in 0..60 {
            std::thread::sleep(Duration::from_millis(16));
            ui.act(cx, |_, _| ());
            settle(cx);
            assert_eq!(ui.read(cx, |v| v.scrolls.sideways.offset()), at, "by click {by_click}");
            if ui.read(cx, |v| v.scrolls.sideways.slide.is_none() && !v.home_pane.moving()) {
                break;
            }
        }
        assert!(ui.act(cx, |window, _| window.try_find("sidebar").is_some()));
        assert!(room_past_last(&ui, cx) > 1., "by click {by_click}: the room it leaves stays");
    }
}
