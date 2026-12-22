//! Notices, dialogs and the narrowest window.
use super::*;

#[gpui_kit::test]
fn keeps_an_error_up_until_it_is_closed_and_lets_a_notice_go_on_its_own(cx: &mut TestAppContext) {
    let ui = open(cx, Arc::new(drive_d()));
    ui.view.update(cx, |v, cx| v.notify("失敗しました", crate::notices::Tone::Error, cx));
    ui.view.update(cx, |v, cx| v.notify("コピーしました", crate::notices::Tone::Info, cx));
    settle(cx);
    assert_eq!(ui.toasts(cx), ["失敗しました。", "コピーしました。"]);
    cx.executor().advance_clock(Duration::from_secs(10));
    settle(cx);
    assert_eq!(ui.toasts(cx), ["失敗しました。"]);
    // Its close button shows while the pointer is on it.
    ui.act(cx, |window, cx| window.hover(("toast", 1usize), cx));
    ui.click(cx, "close");
    settle(cx);
    assert!(ui.toasts(cx).is_empty(), "{:?}", ui.toasts(cx));
}

#[gpui_kit::test]
fn keeps_a_dialog_taller_than_the_window_within_it_its_buttons_in_reach(cx: &mut TestAppContext) {
    let ui = open(cx, Arc::new(Fake::default()));
    cx.simulate_window_resize(ui.window, size(px(1200.), px(500.)));
    // The keys' list, the longest of them.
    ui.click(cx, "shortcuts");
    let (list, close) = ui.act(cx, |window, _| (window.find("shortcuts-list").bounds(), window.find("close-shortcuts").bounds()));
    assert!(close.top() >= px(0.) && close.bottom() <= px(500.), "{close:?}");
    // What does not fit scrolls between the heading and the buttons, the list's box and its scrollbar whole.
    assert!(list.bottom() <= close.top(), "{list:?} {close:?}");
    let scrolled = |cx: &mut TestAppContext| {
        ui.read(cx, |v| {
            let scroll = v.overlays.shortcuts_scroll();
            (-scroll.offset().y, scroll.max_offset().y)
        })
    };
    let (at, most) = scrolled(cx);
    assert!(at == px(0.) && most > px(0.), "{at:?} of {most:?}");
    // The keys scroll it, though they are on the button, and stop at its ends.
    ui.press(cx, "down");
    let line = scrolled(cx).0;
    ui.press(cx, "pagedown");
    let page = scrolled(cx).0;
    assert!(px(0.) < line && line < page, "{line:?} {page:?}");
    ui.press(cx, "end");
    assert_eq!(scrolled(cx).0, most);
    ui.press(cx, "pagedown");
    assert_eq!(scrolled(cx).0, most);
    ui.press(cx, "up");
    assert!(scrolled(cx).0 < most);
    ui.press(cx, "home");
    assert_eq!(scrolled(cx).0, px(0.));
    // Opened again, it stands at its top.
    ui.press(cx, "end");
    ui.press(cx, "ctrl-/");
    ui.press(cx, "ctrl-/");
    assert_eq!(scrolled(cx).0, px(0.));
    ui.click(cx, "close-shortcuts");
    assert!(ui.read(cx, |v| !v.overlays.has_dialog()));
}

#[gpui_kit::test]
fn keeps_room_to_type_a_search_in_the_narrowest_window(cx: &mut TestAppContext) {
    let fake = drive_d();
    {
        let mut settings = fake.settings.lock().unwrap();
        settings.filters = vec![SearchFilter { name: "去年の夏に撮ったとても大きな写真".into(), query: "ext:jpg".into() }];
        settings.tabs = vec![crate::settings::KeptTab {
            filter: Some("去年の夏に撮ったとても大きな写真".into()), ..Default::default()
        }];
        // Home's pane dragged as wide as it goes.
        settings.sidebar_width = 480.;
        // And the search field.
        settings.search_field_width = 640.;
    }
    let ui = open(cx, Arc::new(fake));
    let (width, height) = crate::app::MIN_WINDOW;
    cx.simulate_window_resize(ui.window, size(px(width), px(height)));
    let (sidebar, field, filter, address, last) = ui.act(cx, |window, _| {
        let find = |id: &str| window.find(SharedString::from(id.to_owned())).bounds();
        (find("sidebar"), find("search-box"), find("search-filter"), find("address"), find("preferences"))
    });
    // The filter, the search and the address in a row, the address keeping room to press to type.
    assert!(filter.right() <= field.left() && field.right() < address.left(), "{filter:?} {field:?} {address:?}");
    assert!(address.size.width >= px(crate::app::ADDRESS_MIN - 6.), "{address:?}");
    // Home's pane gave way to its usual width, keeping the width it was dragged to.
    assert_eq!(sidebar.size.width, px(width - crate::app::MAIN_MIN));
    assert_eq!(ui.read(cx, |v| v.widths.sidebar), 480.);
    assert!(field.size.width >= px(crate::app::SEARCH_FIELD_WIDTHS.0 - 6.), "{field:?}");
    assert!(field.size.width < px(640.), "{field:?}");
    // The filter's name gave way, down to the funnel and the chevron; nothing is pushed past the edge.
    assert!(filter.size.width < px(200.) && filter.size.width >= px(60.), "{filter:?}");
    assert!(last.right() <= px(width), "{last:?}");
    // The hints where to start stay within the side beside home, clear of its padding.
    let (main, hints) = ui.act(cx, |window, _| {
        let hints: Vec<_> = ["ext:pdf", "dm:today", "size:>1gb"].map(|id| window.find(id).bounds()).into();
        (window.find("columns-scroll").bounds(), hints)
    });
    for hint in hints {
        assert!(hint.left() >= main.left() + px(24.) && hint.right() <= main.right() - px(24.), "{hint:?} in {main:?}");
    }
    // Wide again, the pane is as wide as it was dragged.
    cx.simulate_window_resize(ui.window, size(px(1200.), px(800.)));
    assert_eq!(ui.act(cx, |window, _| window.find("sidebar").bounds().size.width), px(480.));
}

#[gpui_kit::test]
fn keeps_the_history_in_reach_in_the_status_bar_of_the_narrowest_window(cx: &mut TestAppContext) {
    let sized = Entry { size: Some(367_525_888), modified: Some(0), ..file(r"D:\work\a.txt") };
    let fake = Fake {
        roots: vec![Entry::folder(r"D:\", "D:")],
        ..Fake::default().with_folders(&[(r"D:\", vec![folder(r"D:\work")]), (r"D:\work", vec![sized])])
    };
    let ui = open(cx, Arc::new(fake));
    ui.click(cx, row(r"D:\"));
    ui.press(cx, "right");
    ui.press(cx, "right");
    assert_eq!(ui.selected(cx, 2), [r"D:\work\a.txt"]);
    for zoom in [100, 200] {
        ui.view.update(cx, |v, cx| v.set_zoom(zoom, cx));
        let width = crate::app::MIN_WINDOW.0 * f32::from(zoom) / 100.;
        cx.simulate_window_resize(ui.window, size(px(width), px(960.)));
        let bounds = ui.act(cx, |window, _| ["count", "detail", "engine", "history-button"].map(|id| window.find(id).bounds()));
        // In a row, none over the next, and all within the window.
        let gap = px(16. * f32::from(zoom) / 100. - 0.5);
        assert!(bounds.windows(2).all(|b| b[0].right() + gap <= b[1].left()), "{zoom}: {bounds:?}");
        assert!(bounds[3].right() <= px(width), "{zoom}: {bounds:?}");
        // The engine keeps its dot.
        assert!(bounds[2].size.width >= px(8. * f32::from(zoom) / 100.), "{zoom}: {bounds:?}");
    }
}

#[gpui_kit::test]
fn stands_the_choices_of_a_dialog_under_their_labels(cx: &mut TestAppContext) {
    let ui = open(cx, Arc::new(Fake::default()));
    ui.click(cx, "preferences");
    // The labels start where the contents do.
    let content = ui.bounds_of(cx, "dialog-content").left();
    let choices = [
        ui.bounds_of(cx, ("language", crate::settings::Language::ALL[0] as usize)).left(),
        ui.bounds_of(cx, ("theme", crate::settings::Theme::ALL[0] as usize)).left(),
        ui.bounds_of(cx, "show-hidden").left(),
    ];
    assert_eq!(choices, [content; 3]);
}

#[gpui_kit::test]
fn leaves_the_window_keys_alone_in_a_dialog(cx: &mut TestAppContext) {
    let (_, ui) = in_work(cx);
    ui.press(cx, "ctrl-shift-n");
    let unchanged = |ui: &Ui, cx: &mut TestAppContext| {
        ui.read(cx, |v| {
            (v.overlays.has_dialog(), v.overlays.has_menu(), v.stored.settings().show_hidden, v.tabs.len(), v.front.state.columns.len())
        })
    };
    let before = unchanged(&ui, cx);
    assert!(before.0);
    for key in [
        "ctrl-h",
        "ctrl-0",
        "ctrl-u",
        "ctrl-d",
        "ctrl-shift-f",
        "ctrl-l",
        "ctrl-f",
        "ctrl-t",
        "ctrl-w",
        "ctrl-tab",
        "ctrl-shift-t",
        "f5",
        "ctrl-/",
    ] {
        ui.press(cx, key);
        assert_eq!(unchanged(&ui, cx), before, "{key} went past the dialog");
    }
    // Tab goes round the dialog, never back into the window under it.
    for key in ["tab", "tab", "tab", "tab", "shift-tab", "shift-tab", "shift-tab", "shift-tab"] {
        ui.press(cx, key);
        assert!(!ui.columns_focused(cx) && !ui.home_focused(cx) && !ui.search_focused(cx), "{key} left the dialog");
    }
}

#[gpui_kit::test]
fn a_frame_drawn_at_rest_asks_for_no_other(cx: &mut TestAppContext) {
    // Drawing readies only what lives for a frame (see `Colet::begin_frame`); only a slide under way asks
    // for the next one. Each act draws a frame first; what it asked for after it is counted here.
    let ui = open(cx, Arc::new(drive_d()));
    let asked = |ui: &Ui, cx: &mut TestAppContext| ui.act(cx, |window, cx| window.simulate_next_frame(cx));
    // What opening set going comes to rest.
    assert!((0..5).any(|_| asked(&ui, cx) == 0));
    ui.act(cx, |window, _| window.refresh());
    assert_eq!(asked(&ui, cx), 0);
    assert_eq!(asked(&ui, cx), 0);
}

#[gpui_kit::test]
fn keeps_still_while_windows_has_its_animations_off_and_follows_it_turning_them_on_while_away(cx: &mut TestAppContext) {
    let ui = open(cx, Arc::new(Fake::default()));
    assert!(cx.read(|cx| cx.reduce_motion()));
    // Turned on in Windows' Settings: read again as the window comes back to the front, not before.
    ui.fake.animates.store(true, Ordering::Relaxed);
    gpui_kit::VisualTestContext::from_window(ui.window, cx).deactivate_window();
    ui.act(cx, |_, _| ());
    assert!(cx.read(|cx| cx.reduce_motion()));
    ui.act(cx, |window, _| window.activate_window());
    settle(cx);
    assert!(!cx.read(|cx| cx.reduce_motion()));
}

#[gpui_kit::test]
fn moves_from_the_start_while_windows_has_its_animations_on(cx: &mut TestAppContext) {
    let _ui = open(cx, Arc::new(Fake { animates: AtomicBool::new(true), ..Fake::default() }));
    assert!(!cx.read(|cx| cx.reduce_motion()));
}
