//! The file menu and the fields' menus.
use super::*;

#[gpui_kit::test]
fn offers_the_explorer_menu_only_for_items_in_one_folder(cx: &mut TestAppContext) {
    let results = vec![file(r"D:\a\x.txt"), file(r"D:\a\y.txt"), file(r"D:\b\z.txt"), file(r"\\nas\share\w.txt")];
    let fake = Arc::new(Fake::default().with_results(results));
    let ui = open(cx, fake);
    ui.input(cx, "x");
    ui.press(cx, "enter");
    let reasons = |cx: &mut TestAppContext| ui.read_app(cx, |v, app| (v.reasons(app).shell, v.reasons(app).copy));
    assert_eq!(ui.selected(cx, 1), [r"D:\a\x.txt"]);
    assert_eq!(reasons(cx), (None, None));
    ui.press(cx, "shift-down");
    assert_eq!(ui.selected(cx, 1), [r"D:\a\x.txt", r"D:\a\y.txt"]);
    assert_eq!(reasons(cx), (None, None));
    ui.press(cx, "ctrl-a");
    assert_eq!(reasons(cx), (Some("同じフォルダーの項目を選んだときに使えます"), None));
}

#[gpui_kit::test]
fn acts_from_the_menu_on_the_row_right_clicked_leaving_the_selection(cx: &mut TestAppContext) {
    let (fake, ui) = in_work(cx);
    ui.act(cx, |window, cx| window.right_click(row(r"D:\work\c.txt"), cx));
    settle(cx);
    assert!(ui.read(cx, |v| v.menu().is_some()));
    assert_eq!(ui.selected(cx, 2), [r"D:\work\a.txt"]);
    ui.click(cx, "menu-copy");
    assert_eq!(texts(&fake.clipboard.lock().unwrap().paths), [r"D:\work\c.txt"]);
    assert!(ui.read(cx, |v| v.menu().is_none()));
    // The Windows menu for the folder itself, from its empty space.
    let work = ui.read(cx, |v| v.front.state.columns[2].id);
    ui.act(cx, |window, cx| window.right_click(("column", work), cx));
    settle(cx);
    ui.click(cx, "menu-windows");
    assert_eq!(*fake.menus.lock().unwrap(), [(vec![], r"D:\work".to_owned())]);
    assert!(ui.columns_focused(cx));
}

#[gpui_kit::test]
fn acts_from_the_menu_on_the_row_right_clicked_over_the_selection_or_none(cx: &mut TestAppContext) {
    let (fake, ui) = in_work(cx);
    let dialog_paths = |ui: &Ui, cx: &mut TestAppContext| {
        ui.read_app(cx, |v, app| match v.overlays.dialog() {
            Some(crate::dialogs::Dialog::Name(dialog)) => texts(&dialog.read(app).request().paths),
            _ => Vec::new(),
        })
    };
    let menu = |ui: &Ui, cx: &mut TestAppContext, path: &str, id: &str| {
        ui.act(cx, |window, cx| window.right_click(row(path), cx));
        settle(cx);
        ui.click(cx, id.to_owned());
    };
    // Another row than the selection: the rename is the one right-clicked's.
    menu(&ui, cx, r"D:\work\c.txt", "menu-rename");
    assert_eq!(dialog_paths(&ui, cx), [r"D:\work\c.txt"]);
    ui.press(cx, "escape");
    assert_eq!(ui.selected(cx, 2), [r"D:\work\a.txt"]);
    // Nothing selected in the column: the commands are on all the same.
    ui.view.update(cx, |v, cx| {
        v.front.update(cx, |front, _| front.state.columns[2].selected.clear());
        cx.notify();
    });
    settle(cx);
    assert!(ui.selected(cx, 2).is_empty());
    menu(&ui, cx, r"D:\work\b.txt", "menu-copy");
    assert_eq!(texts(&fake.clipboard.lock().unwrap().paths), [r"D:\work\b.txt"]);
    menu(&ui, cx, r"D:\work\b.txt", "menu-recycle");
    let asked = fake.operations.lock().unwrap().last().unwrap().clone();
    assert_eq!((asked.kind, asked.paths), (Operation::Recycle, vec![PathBuf::from(r"D:\work\b.txt")]));
}

#[gpui_kit::test]
fn copies_the_path_of_a_folder_column_and_opens_it_in_a_tab_from_its_empty_space(cx: &mut TestAppContext) {
    let (fake, ui) = in_work(cx);
    let work = ui.read(cx, |v| v.front.state.columns[2].id);
    let empty_space = |cx: &mut TestAppContext| {
        ui.act(cx, |window, cx| window.right_click(("column", work), cx));
        settle(cx);
    };
    empty_space(cx);
    let on = ui.lines_on(cx);
    assert!(on.contains(&"新しいタブで開く".to_owned()) && on.contains(&"パスをコピー".to_owned()));
    ui.click(cx, "menu-copy-path");
    settle(cx);
    assert_eq!(*fake.text.lock().unwrap(), r"D:\work");
    // Narrowed, it opens so in a tab of its own, behind this one.
    ui.view.update(cx, |v, cx| {
        v.front.update(cx, |front, _| front.state.set_narrowing(2, Some("b")));
        cx.notify();
    });
    empty_space(cx);
    ui.click(cx, "menu-open-tab");
    assert_eq!(ui.read(cx, |v| (v.tabs.len(), v.tabs.current())), (2, 0));
    ui.press(cx, "ctrl-tab");
    settle(cx);
    let last = ui.read(cx, |v| v.front.state.columns.last().map(|c| (text(&c.path), c.narrow.as_ref().map(|f| f.text().to_owned()))));
    assert_eq!(last, Some((r"D:\work".to_owned(), Some("b".to_owned()))));
    assert_eq!(
        ui.read(cx, |v| v.front.state.columns.last().unwrap().entries.iter().map(|e| text(&e.path)).collect::<Vec<_>>()),
        [r"D:\work\b.txt"]
    );
}

#[gpui_kit::test]
fn copies_the_path_of_a_folder_column_and_opens_it_in_a_tab_by_keys_with_nothing_picked(cx: &mut TestAppContext) {
    let (fake, ui) = in_work(cx);
    ui.view.update(cx, |v, cx| {
        v.front.update(cx, |front, _| {
            let c = &mut front.state.columns[2];
            c.selected.clear();
            c.focused = None;
            c.highlight = None;
        });
        cx.notify();
    });
    settle(cx);
    assert_eq!(ui.read(cx, |v| v.front.state.active), 2);
    assert_eq!(ui.read_app(cx, |v, app| v.reasons(app).copy_path), None);
    ui.press(cx, "ctrl-shift-c");
    settle(cx);
    assert_eq!(*fake.text.lock().unwrap(), r"D:\work");
    ui.press(cx, "ctrl-enter");
    ui.press(cx, "ctrl-tab");
    settle(cx);
    assert_eq!(ui.read(cx, |v| v.front.state.columns.last().map(|c| text(&c.path))), Some(r"D:\work".to_owned()));
}

#[gpui_kit::test]
fn walks_the_file_menu_by_keys_and_closes_it_on_escape(cx: &mut TestAppContext) {
    let (fake, ui) = in_work(cx);
    ui.press(cx, "shift-f10");
    assert!(ui.read(cx, |v| v.menu().is_some()));
    // ↓ lights the first line, then passes over those that are off.
    ui.press(cx, "down");
    ui.press(cx, "down");
    ui.press(cx, "down");
    ui.press(cx, "down");
    ui.press(cx, "enter");
    assert_eq!(texts(&fake.clipboard.lock().unwrap().paths), [r"D:\work\a.txt"]);
    assert!(ui.read(cx, |v| v.menu().is_none()));
    assert!(ui.columns_focused(cx));
    ui.press(cx, "shift-f10");
    ui.press(cx, "escape");
    assert!(ui.read(cx, |v| v.menu().is_none()));
    assert!(ui.columns_focused(cx));
}

fn send_targets(fake: &Fake) {
    *fake.send_targets.lock().unwrap() = vec![
        SendTarget {
            name: "圧縮 (zip 形式) フォルダー".into(), path: r"C:\SendTo\Compressed (zipped) Folder.ZFSendToTarget".into()
        },
        SendTarget { name: "USB".into(), path: r"C:\SendTo\USB.lnk".into() },
    ];
}

/// The lines of the file menu's "送る": whether it is on, and those of its menu.
fn send_lines(ui: &Ui, cx: &mut TestAppContext) -> (bool, Vec<String>) {
    ui.read_app(cx, |v, app| {
        let lines = v.menu_lines(app);
        let send = lines.iter().find(|l| l.id == ElementId::from("menu-send-to")).expect("送る");
        (send.off.is_none(), send.sub.iter().flatten().map(|l| l.text.to_string()).collect())
    })
}

#[gpui_kit::test]
fn offers_what_send_to_holds_once_read_and_only_for_something_picked(cx: &mut TestAppContext) {
    let (fake, ui) = in_work(cx);
    ui.press(cx, "shift-f10");
    assert_eq!(send_lines(&ui, cx), (false, vec![]));
    ui.press(cx, "escape");
    // Read afresh as the menu opens, and shown in it once read.
    send_targets(&fake);
    ui.press(cx, "shift-f10");
    settle(cx);
    assert_eq!(send_lines(&ui, cx), (true, vec!["圧縮 (zip 形式) フォルダー".to_owned(), "USB".to_owned()]));
    ui.press(cx, "escape");
    // From the folder's empty space, nothing is sent.
    let work = ui.read(cx, |v| v.front.state.columns[2].id);
    ui.act(cx, |window, cx| window.right_click(("column", work), cx));
    settle(cx);
    assert!(!send_lines(&ui, cx).0);
}

#[gpui_kit::test]
fn opens_nothing_beside_send_to_pointed_at_while_it_is_off(cx: &mut TestAppContext) {
    let (fake, ui) = in_work(cx);
    send_targets(&fake);
    let work = ui.read(cx, |v| v.front.state.columns[2].id);
    ui.act(cx, |window, cx| window.right_click(("column", work), cx));
    settle(cx);
    assert!(!send_lines(&ui, cx).0);
    ui.act(cx, |window, cx| window.hover("menu-send-to", cx));
    settle(cx);
    assert!(ui.act(cx, |window, _| {
        window.try_find(crate::file_menu::send_to_id(Path::new(r"C:\SendTo\Compressed (zipped) Folder.ZFSendToTarget"))).is_none()
    }));
    ui.press(cx, "escape");
    // On, pointed at, it opens its menu beside it.
    use gpui_kit::test::TestQueryExt;
    ui.act(cx, |window, cx| window.right_click(row(r"D:\work\c.txt"), cx));
    settle(cx);
    assert!(send_lines(&ui, cx).0);
    let send = ui.act(cx, |window, _| window.find_by_label("送る").path().last().cloned().expect("送る"));
    ui.act(cx, |window, cx| window.within("menu").hover(send, cx));
    settle(cx);
    assert!(ui.act(cx, |window, _| {
        window.try_find(crate::file_menu::send_to_id(Path::new(r"C:\SendTo\Compressed (zipped) Folder.ZFSendToTarget"))).is_some()
    }));
}

#[gpui_kit::test]
fn sends_by_keys_from_the_file_menu(cx: &mut TestAppContext) {
    let (fake, ui) = in_work(cx);
    send_targets(&fake);
    ui.press(cx, "shift-f10");
    settle(cx);
    // Under the open lines, it opens its own menu to the right, on its first line.
    for key in ["down", "down", "down", "down", "right", "down", "enter"] {
        ui.press(cx, key);
    }
    settle(cx);
    assert_eq!(*fake.sent.lock().unwrap(), [(r"C:\SendTo\USB.lnk".to_owned(), vec![r"D:\work\a.txt".to_owned()], false)]);
    assert!(ui.read(cx, |v| v.menu().is_none()));
    assert!(ui.columns_focused(cx));
}

#[gpui_kit::test]
fn keeps_the_window_while_a_send_runs(cx: &mut TestAppContext) {
    let (fake, ui) = in_work(cx);
    send_targets(&fake);
    let close = |cx: &mut TestAppContext| ui.view.update(cx, |v, cx| v.may_close(cx));
    ui.view.update(cx, |v, cx| {
        v.operations.update(cx, |operations, _| operations.set_send_targets(fake.send_targets()));
        v.send_to(r"C:\SendTo\USB.lnk".into(), false, cx);
    });
    // Its drop runs in this process: closing now would cut it off.
    assert!(!close(cx));
    settle(cx);
    assert!(ui.toasts(cx).iter().any(|t| t.contains("「送る」の処理中です")));
    assert_eq!(fake.sent.lock().unwrap().len(), 1);
    assert!(close(cx));
}

#[gpui_kit::test]
fn lets_go_of_what_a_send_with_shift_may_move_until_it_returns(cx: &mut TestAppContext) {
    let (fake, ui) = in_work(cx);
    send_targets(&fake);
    let carried = |cx: &mut TestAppContext| ui.read(cx, |v| v.watching.carried.values().flatten().cloned().collect::<Vec<_>>());
    ui.view.update(cx, |v, cx| {
        v.operations.update(cx, |operations, _| operations.set_send_targets(fake.send_targets()));
        v.send_to(r"C:\SendTo\USB.lnk".into(), true, cx);
    });
    assert_eq!(carried(cx), [colet_core::paths::path_key(Path::new(r"D:\work\a.txt"))]);
    settle(cx);
    assert_eq!(fake.sent.lock().unwrap().len(), 1);
    assert!(carried(cx).is_empty());
    // Copied, nothing leaves its place.
    ui.view.update(cx, |v, cx| v.send_to(r"C:\SendTo\USB.lnk".into(), false, cx));
    assert!(carried(cx).is_empty());
}

#[gpui_kit::test]
fn sends_results_from_several_folders_moved_with_shift(cx: &mut TestAppContext) {
    let fake = Arc::new(Fake::default().with_results(vec![file(r"D:\a\x.txt"), file(r"D:\b\y.txt")]));
    send_targets(&fake);
    let ui = open(cx, fake.clone());
    ui.input(cx, "x");
    ui.press(cx, "enter");
    ui.press(cx, "ctrl-a");
    ui.press(cx, "shift-f10");
    settle(cx);
    assert!(send_lines(&ui, cx).0);
    // Past "開く", over the lines off for items from several folders.
    ui.press(cx, "down");
    ui.press(cx, "down");
    ui.press(cx, "right");
    settle(cx);
    ui.click_with(cx, crate::file_menu::send_to_id(Path::new(r"C:\SendTo\Compressed (zipped) Folder.ZFSendToTarget")), Modifiers::shift());
    let sent = fake.sent.lock().unwrap().clone();
    let all = vec![r"D:\a\x.txt".to_owned(), r"D:\b\y.txt".to_owned()];
    assert_eq!(sent, [(r"C:\SendTo\Compressed (zipped) Folder.ZFSendToTarget".to_owned(), all, true)]);
}

#[gpui_kit::test]
fn opens_the_file_menu_on_the_menu_key_and_closes_it_on_either_menu_key(cx: &mut TestAppContext) {
    let (_, ui) = in_work(cx);
    ui.press(cx, "menu");
    assert!(ui.read(cx, |v| v.menu().is_some()));
    ui.press(cx, "menu");
    assert!(ui.read(cx, |v| v.menu().is_none()));
    assert!(ui.columns_focused(cx));
    ui.press(cx, "shift-f10");
    ui.press(cx, "shift-f10");
    assert!(ui.read(cx, |v| v.menu().is_none()));
    assert!(ui.columns_focused(cx));
    // A field's menu closes on it too.
    ui.press(cx, "ctrl-f");
    ui.input(cx, "a");
    ui.press(cx, "menu");
    assert!(ui.read(cx, |v| v.text_menu().is_some()));
    ui.press(cx, "menu");
    assert!(ui.read(cx, |v| v.overlays.popup().is_none()));
    assert!(ui.search_field_focused(cx));
}

#[gpui_kit::test]
fn drops_the_menu_keys_menu_from_under_the_focused_row_or_else_the_heading(cx: &mut TestAppContext) {
    let (_, ui) = in_work(cx);
    let drawn = |cx: &mut TestAppContext, id: ElementId| ui.act(cx, |window, _| window.find(id).bounds());
    let at = |cx: &mut TestAppContext| ui.read(cx, |v| v.menu().map(|menu| menu.at)).unwrap();
    // Dropped from the lower edge of `under`, a little in from its left: what is said to be under it.
    let drops_from = |at: gpui_kit::Point<gpui_kit::Pixels>, under: Bounds<gpui_kit::Pixels>| {
        at.x > under.left() && at.x < under.right() && at.y > under.center().y && at.y <= under.bottom()
    };
    // Under the row with the keys.
    let a = drawn(cx, row(r"D:\work\a.txt"));
    ui.press(cx, "menu");
    let under_row = at(cx);
    assert!(drops_from(under_row, a), "{under_row:?} under {a:?}");
    ui.press(cx, "escape");
    // An empty folder has no row with the keys: under its heading, not under the row left behind.
    ui.press(cx, "left");
    ui.press(cx, "up");
    ui.press(cx, "right");
    let other = ui.read(cx, |v| {
        assert_eq!(v.front.state.columns[v.front.state.active].path, Path::new(r"D:\other"));
        v.front.state.columns[v.front.state.active].id
    });
    let heading = drawn(cx, ("head", other).into());
    ui.press(cx, "menu");
    let under_heading = at(cx);
    assert!(drops_from(under_heading, heading), "{under_heading:?} under {heading:?}");
}

#[gpui_kit::test]
fn closes_the_menu_and_returns_the_keys_when_its_column_vanishes(cx: &mut TestAppContext) {
    let (fake, ui) = in_work(cx);
    ui.press(cx, "shift-f10");
    fake.remove(Path::new(r"D:\work"));
    // Gone, it is named along with the folder that held it.
    ui.folders_changed(cx, Changes::Paths(HashSet::from([r"D:\".into(), r"D:\work".into()])));
    settle(cx);
    ui.act(cx, |_, _| ());
    assert_eq!(ui.read(cx, |v| v.front.state.columns.len()), 2);
    assert!(ui.read(cx, |v| v.menu().is_none()));
    assert!(ui.columns_focused(cx));
    assert!(fake.menus.lock().unwrap().is_empty());
}

#[gpui_kit::test]
fn dismisses_a_removed_columns_menu_before_another_frame(cx: &mut TestAppContext) {
    let (_, ui) = in_work(cx);
    ui.press(cx, "shift-f10");
    ui.view.update(cx, |v, cx| {
        v.front.update(cx, |front, _| front.state.select(1, vec![r"D:\other".into()]));
        v.changed(cx);
        assert!(v.menu().is_none());
    });
    assert!(cx.update_window(ui.window, |_, window, cx| ui.view.read(cx).columns_focus.is_focused(window)).unwrap());
}

#[gpui_kit::test]
fn dismissing_a_removed_columns_menu_keeps_focus_given_to_a_field(cx: &mut TestAppContext) {
    let (_, ui) = in_work(cx);
    ui.press(cx, "shift-f10");
    ui.act(cx, |window, cx| {
        ui.view.update(cx, |v, cx| {
            v.front.update(cx, |front, _| front.state.select(1, vec![r"D:\other".into()]));
            v.changed(cx);
            v.focus_search(window, cx);
        })
    });
    assert!(
        cx.update_window(ui.window, |_, window, cx| { ui.view.read(cx).search_field(cx).read(cx).focus_handle(cx).is_focused(window) })
            .unwrap()
    );
    assert!(ui.read(cx, |v| v.menu().is_none()));
}

#[gpui_kit::test]
fn refuses_a_stale_menu_even_when_another_column_takes_its_index(cx: &mut TestAppContext) {
    let (fake, ui) = in_work(cx);
    ui.press(cx, "shift-f10");
    ui.act(cx, |window, cx| {
        ui.view.update(cx, |v, cx| {
            let column = v.menu().unwrap().column;
            v.front.update(cx, |front, _| front.state.select(1, vec![r"D:\other".into()]));
            assert_ne!(v.front.read(cx).state.columns[2].id, column);
            v.show_shell_menu(window, cx);
        })
    });
    assert!(fake.menus.lock().unwrap().is_empty());
    assert!(ui.read(cx, |v| v.menu().is_none() && !v.overlays.has_menu()));
    assert!(ui.columns_focused(cx));
}

#[gpui_kit::test]
fn showing_the_shell_menu_directly_returns_the_keys_to_its_column(cx: &mut TestAppContext) {
    let (fake, ui) = in_work(cx);
    ui.press(cx, "shift-f10");
    ui.act(cx, |window, cx| ui.view.update(cx, |v, cx| v.show_shell_menu(window, cx)));
    settle(cx);
    assert_eq!(fake.menus.lock().unwrap().len(), 1);
    assert!(ui.read(cx, |v| v.menu().is_none() && !v.overlays.has_menu()));
    assert!(ui.columns_focused(cx));
}

#[gpui_kit::test]
fn edits_the_search_field_from_its_menu(cx: &mut TestAppContext) {
    let ui = open(cx, Arc::new(Fake::default().with_results(vec![])));
    let search = ui.read_app(cx, |v, cx| v.search_field(cx));
    // Empty, and nothing on the clipboard: only undoing is on. Esc gives the keys back to the field.
    ui.right_click_field(cx, &search);
    assert!(ui.read(cx, |v| v.text_menu().is_some()));
    assert_eq!(ui.lines_on(cx), ["元に戻す"]);
    ui.press(cx, "escape");
    assert!(ui.read(cx, |v| v.overlays.popup().is_none()));
    assert!(ui.has_focus(cx, &search));
    ui.input(cx, "cat");
    ui.press(cx, "ctrl-a");
    ui.right_click_field(cx, &search);
    assert_eq!(ui.lines_on(cx), ["元に戻す", "切り取り", "コピー", "削除", "すべて選択"]);
    // The field still counts as having the keys, its text picked, while its menu has them.
    assert!(ui.search_focused(cx));
    assert_eq!(search.read_with(cx, |input, _| input.selected_range()), 0..3);
    ui.click(cx, "text-cut");
    assert_eq!(ui.field(cx), "");
    assert_eq!(clipboard_text(cx).as_deref(), Some("cat"));
    assert!(ui.has_focus(cx, &search));
    // What is on the clipboard now pastes.
    ui.right_click_field(cx, &search);
    assert!(ui.lines_on(cx).contains(&"貼り付け".to_owned()));
    ui.click(cx, "text-paste");
    assert_eq!(ui.field(cx), "cat");
    ui.right_click_field(cx, &search);
    ui.click(cx, "text-undo");
    assert_eq!(ui.field(cx), "");
}

#[gpui_kit::test]
fn opens_a_fields_menu_from_the_keys(cx: &mut TestAppContext) {
    let ui = open(cx, Arc::new(Fake::default().with_results(vec![])));
    let search = ui.read_app(cx, |v, cx| v.search_field(cx));
    ui.input(cx, "cat");
    ui.press(cx, "shift-f10");
    assert!(ui.read(cx, |v| v.text_menu().is_some()));
    ui.press(cx, "down");
    // Down passes over what is off, to picking all.
    ui.press(cx, "down");
    ui.press(cx, "enter");
    assert!(ui.read(cx, |v| v.overlays.popup().is_none()));
    assert!(ui.has_focus(cx, &search));
    assert_eq!(search.read_with(cx, |input, _| input.selected_range()), 0..3);
    // Deleting from it takes the text picked.
    ui.press(cx, "menu");
    assert!(ui.read(cx, |v| v.text_menu().is_some()));
    ui.click(cx, "text-delete");
    assert_eq!(ui.field(cx), "");
}

#[gpui_kit::test]
fn copies_from_a_dialogs_field_with_its_menu_over_the_dialog(cx: &mut TestAppContext) {
    let (_, ui) = in_work(cx);
    ui.press(cx, "f2");
    let input = ui.name_dialog(cx).read_with(cx, |dialog, _| dialog.input().clone());
    ui.press(cx, "ctrl-a");
    ui.right_click_field(cx, &input);
    assert!(ui.read(cx, |v| v.text_menu().is_some_and(|menu| menu.input == input)));
    ui.click(cx, "text-copy");
    assert_eq!(clipboard_text(cx).as_deref(), Some("a.txt"));
    assert!(ui.read(cx, |v| v.overlays.has_dialog()));
    assert!(ui.has_focus(cx, &input));
    // The menu key in the field opens it too, and Esc closes only the menu.
    ui.press(cx, "shift-f10");
    assert!(ui.read(cx, |v| v.text_menu().is_some()));
    ui.press(cx, "escape");
    assert!(ui.read(cx, |v| v.overlays.popup().is_none() && v.overlays.has_dialog()));
    assert!(ui.has_focus(cx, &input));
}

#[gpui_kit::test]
fn keeps_what_is_picked_in_a_field_and_its_caret_on_a_right_click_anywhere_in_it(cx: &mut TestAppContext) {
    let ui = open(cx, Arc::new(Fake::default().with_results(vec![])));
    let search = ui.read_app(cx, |v, cx| v.search_field(cx));
    ui.input(cx, "cat");
    ui.press(cx, "home");
    ui.press(cx, "shift-right");
    ui.press(cx, "shift-right");
    // Past the text picked, which a field of Windows' own leaves as it is.
    ui.right_click_field(cx, &search);
    assert!(ui.read(cx, |v| v.text_menu().is_some()));
    assert_eq!(search.read_with(cx, |input, _| input.selected_range()), 0..2);
    ui.click(cx, "text-copy");
    assert_eq!(clipboard_text(cx).as_deref(), Some("ca"));
    // With nothing picked, the caret stays where it was.
    ui.press(cx, "right");
    ui.press(cx, "left");
    ui.right_click_field(cx, &search);
    ui.press(cx, "escape");
    assert_eq!(search.read_with(cx, |input, _| input.selected_range()), 1..1);
}

#[gpui_kit::test]
fn takes_the_keys_into_a_field_right_clicked_from_elsewhere_with_what_it_had_picked(cx: &mut TestAppContext) {
    let (_, ui) = in_work(cx);
    let search = ui.read_app(cx, |v, cx| v.search_field(cx));
    ui.press(cx, "ctrl-f");
    ui.input(cx, "cat");
    ui.act(cx, |window, cx| search.update(cx, |input, cx| input.select_all(window, cx)));
    ui.press(cx, "down");
    assert!(!ui.has_focus(cx, &search));
    ui.right_click_field(cx, &search);
    assert!(ui.read(cx, |v| v.text_menu().is_some_and(|menu| menu.input == search)));
    assert_eq!(search.read_with(cx, |input, _| input.selected_range()), 0..3);
    ui.press(cx, "escape");
    assert!(ui.has_focus(cx, &search));
}

#[gpui_kit::test]
fn keeps_the_keys_in_the_menu_from_a_row_or_the_folder_s_empty_space(cx: &mut TestAppContext) {
    let (_, ui) = in_work(cx);
    let work = ui.read(cx, |v| v.front.state.columns[2].id);
    for target in [row(r"D:\work\c.txt"), ElementId::from(("column", work))] {
        ui.act(cx, |window, cx| window.right_click(target.clone(), cx));
        settle(cx);
        let view = ui.view.clone();
        assert!(ui.act(cx, |window, cx| view.read(cx).overlays.menu_has_keys(window, cx)));
        // What is typed over the menu goes nowhere, not on in the column's field.
        ui.input(cx, "b");
        let typed = ui.view.read_with(cx, |v, cx| v.front.read(cx).narrow_fields.get(&work).map(|f| f.input.read(cx).value().to_string()));
        assert_eq!(typed.unwrap_or_default(), "");
        assert!(ui.read(cx, |v| v.menu().is_some()));
        ui.press(cx, "escape");
    }
}

/// Pressed again while its menu is open, a button closes it and leaves it closed: the press outside
/// the menu that closes it is not taken for one that opens it again.
#[gpui_kit::test]
fn closes_the_menus_from_the_buttons_that_opened_them(cx: &mut TestAppContext) {
    let (_, ui) = in_work(cx);
    let work = ui.read(cx, |v| v.front.state.columns[2].id);
    ui.press_and_release(cx, ("column-sort", work));
    assert_eq!(ui.read(cx, |v| v.column_sort_open()), Some(work));
    ui.press_and_release(cx, ("column-sort", work));
    assert_eq!(ui.read(cx, |v| v.column_sort_open()), None);
    assert!(ui.columns_focused(cx));
    ui.press_and_release(cx, "search-filter");
    assert!(ui.read(cx, |v| v.filter_open()));
    ui.press_and_release(cx, "search-filter");
    assert!(!ui.read(cx, |v| v.filter_open()));
    ui.press_and_release(cx, "history-button");
    assert!(ui.read(cx, |v| v.overlays.is_history_open()));
    ui.press_and_release(cx, "history-button");
    assert!(ui.read(cx, |v| !v.overlays.is_history_open()));
    assert!(ui.columns_focused(cx));
    // Pressed once more, each opens again.
    ui.press_and_release(cx, ("column-sort", work));
    assert_eq!(ui.read(cx, |v| v.column_sort_open()), Some(work));
}

/// Every menu's lines are found by the first letters of their names, the ones Colet draws among them.
#[gpui_kit::test]
fn finds_a_menus_line_by_the_first_letters_of_its_name(cx: &mut TestAppContext) {
    // The file menu's: the send targets, beside it.
    let (fake, ui) = in_work(cx);
    send_targets(&fake);
    ui.press(cx, "shift-f10");
    settle(cx);
    for key in ["down", "down", "down", "down", "right", "u", "enter"] {
        ui.press(cx, key);
    }
    settle(cx);
    assert_eq!(*fake.sent.lock().unwrap(), [(r"C:\SendTo\USB.lnk".to_owned(), vec![r"D:\work\a.txt".to_owned()], false)]);

    // The search filters', past the one in use; a letter none starts with stays where it is.
    let fake = Fake::default().with_results(vec![]);
    fake.settings.lock().unwrap().filters =
        ["Pictures", "Movies"].map(|name| SearchFilter { name: name.into(), query: "ext:x".into() }).to_vec();
    let fake = Arc::new(fake);
    let ui = open(cx, fake.clone());
    ui.press(cx, "ctrl-shift-f");
    ui.press(cx, "m");
    ui.press(cx, "enter");
    let chosen = || fake.settings.lock().unwrap().tabs[0].filter.clone();
    assert_eq!(chosen().as_deref(), Some("Movies"));
    ui.press(cx, "ctrl-shift-f");
    ui.press(cx, "z");
    ui.press(cx, "enter");
    assert_eq!(chosen().as_deref(), Some("Movies"));

    // The trail's, whose lines are the folders folded off it.
    let (fake, chain) = deep_chain();
    let ui = open(cx, Arc::new(fake));
    cx.simulate_window_resize(ui.window, size(px(560.), px(800.)));
    ui.click_in(cx, "home", row(r"D:\"));
    for _ in 0..chain.len() {
        ui.press(cx, "right");
    }
    ui.press_and_release(cx, "crumb-fold");
    let (name, column) = ui.read(cx, |v| v.crumbs.folded.last().map(|c| (c.name.to_string(), c.column))).expect("nothing folded");
    for letter in name.chars() {
        ui.press(cx, &letter.to_string());
    }
    ui.press(cx, "enter");
    assert_eq!(ui.read(cx, |v| v.front.state.columns[v.front.state.active].id), column, "{name}");
}

/// Each menu dropped from a button stands just under it, lined up with the side it drops on, whatever the
/// button's height.
#[gpui_kit::test]
fn drops_each_menu_just_under_its_button(cx: &mut TestAppContext) {
    let under = |ui: &Ui, cx: &mut TestAppContext, button: ElementId, menu: &'static str, left: bool| {
        let (button, menu) = ui.act(cx, |window, _| (window.find(button).bounds(), window.within(menu).find("popup-menu").bounds()));
        assert_eq!(menu.top(), button.bottom() + px(4.), "{menu:?} under {button:?}");
        if left {
            assert_eq!(menu.left(), button.left());
        } else {
            assert_eq!(menu.right(), button.right());
        }
    };
    let (_, ui) = in_work(cx);
    let work = ui.read(cx, |v| v.front.state.columns[2].id);
    ui.press_and_release(cx, ("column-sort", work));
    under(&ui, cx, ("column-sort", work).into(), "column-sort-menu", false);
    ui.press(cx, "escape");
    ui.press_and_release(cx, "search-filter");
    under(&ui, cx, "search-filter".into(), "search-filter-menu", true);
    ui.press(cx, "escape");

    let (fake, chain) = deep_chain();
    let ui = open(cx, Arc::new(fake));
    cx.simulate_window_resize(ui.window, size(px(560.), px(800.)));
    ui.click_in(cx, "home", row(r"D:\"));
    for _ in 0..chain.len() {
        ui.press(cx, "right");
    }
    // Near the window's right edge, a menu dropped to the right of its button's left edge is moved in to
    // keep its margin from the edge rather than run off it.
    ui.press_and_release(cx, "crumb-fold");
    let (button, menu) =
        ui.act(cx, |window, _| (window.find("crumb-fold").bounds(), window.within("crumb-menu").find("popup-menu").bounds()));
    assert_eq!(menu.top(), button.bottom() + px(4.));
    assert!(button.left() + menu.size.width > px(560. - crate::view::MENU_MARGIN));
    assert_eq!(menu.right(), px(560. - crate::view::MENU_MARGIN));
}

/// A button that opens a menu, or the history, stays pressed for as long as what it opened is open, and
/// tells so, then lets go of it once that closes.
#[gpui_kit::test]
fn holds_each_menu_s_button_pressed_while_its_menu_is_open(cx: &mut TestAppContext) {
    let expanded = |ui: &Ui, cx: &mut TestAppContext, button: &ElementId| ui.act(cx, |window, _| window.find(button.clone()).expanded());
    let (_, ui) = in_work(cx);
    let work = ui.read(cx, |v| v.front.state.columns[2].id);
    for button in [ElementId::from(("column-sort", work)), "search-filter".into(), "history-button".into()] {
        assert_eq!(expanded(&ui, cx, &button), Some(false), "{button:?} shut");
        ui.press_and_release(cx, button.clone());
        assert_eq!(expanded(&ui, cx, &button), Some(true), "{button:?} open");
        ui.press_and_release(cx, button.clone());
        assert_eq!(expanded(&ui, cx, &button), Some(false), "{button:?} shut again");
    }

    let (fake, chain) = deep_chain();
    let ui = open(cx, Arc::new(fake));
    cx.simulate_window_resize(ui.window, size(px(560.), px(800.)));
    ui.click_in(cx, "home", row(r"D:\"));
    for _ in 0..chain.len() {
        ui.press(cx, "right");
    }
    let fold = ElementId::from("crumb-fold");
    assert_eq!(expanded(&ui, cx, &fold), Some(false));
    ui.press_and_release(cx, fold.clone());
    assert_eq!(expanded(&ui, cx, &fold), Some(true));
    ui.press_and_release(cx, fold.clone());
    assert_eq!(expanded(&ui, cx, &fold), Some(false));
}

#[test]
fn tells_apart_send_to_items_whose_names_differ_only_by_an_unpaired_surrogate() {
    use std::os::windows::ffi::OsStringExt;
    // One holding half a surrogate pair, which Windows allows, and one holding U+FFFD, as it shows.
    let half = PathBuf::from(std::ffi::OsString::from_wide(&[u16::from(b'C'), u16::from(b':'), u16::from(b'\\'), 0xD800]));
    let replaced = PathBuf::from("C:\\\u{FFFD}");
    assert_ne!(crate::file_menu::send_to_id(&half), crate::file_menu::send_to_id(&replaced));
}

/// Each line of the file menu shows the key `bind_keys` gives its action, read from the keymap: a line
/// no key does shows none.
#[gpui_kit::test]
fn shows_the_keys_bound_to_the_file_menus_lines(cx: &mut TestAppContext) {
    let (_, ui) = in_work(cx);
    ui.press(cx, "shift-f10");
    let key = |key: &str| Some(key.to_owned());
    assert_eq!(
        ui.hints_on(cx),
        [
            ("menu-open", key("Enter")),
            ("menu-open-tab", key("Ctrl+Enter")),
            ("menu-explorer", None),
            ("menu-send-to", None),
            ("menu-copy", key("Ctrl+C")),
            ("menu-cut", key("Ctrl+X")),
            ("menu-paste", key("Ctrl+V")),
            ("menu-copy-path", key("Ctrl+Shift+C")),
            ("menu-rename", key("F2")),
            ("menu-new-folder", key("Ctrl+Shift+N")),
            ("menu-recycle", key("Delete")),
            ("menu-properties", key("Alt+Enter")),
            ("menu-windows", None),
        ]
        .map(|(id, key)| (id.to_owned(), key))
    );
}

/// A text field's menu shows the field's own keys, as GPUI Base binds them, and as Windows's menus show
/// them: Ctrl+X, not the Shift+Delete bound before it to the same.
#[gpui_kit::test]
fn shows_a_fields_own_keys_in_its_menu(cx: &mut TestAppContext) {
    let ui = open(cx, Arc::new(Fake::default().with_results(vec![])));
    let search = ui.read_app(cx, |v, cx| v.search_field(cx));
    ui.right_click_field(cx, &search);
    let hints: Vec<_> = ui.hints_on(cx).into_iter().map(|(_, hint)| hint.unwrap_or_default()).collect();
    assert_eq!(hints, ["Ctrl+Z", "Ctrl+X", "Ctrl+C", "Ctrl+V", "Delete", "Ctrl+A"]);
}

/// The keys written in `source`'s words, as Windows writes them ("Ctrl+Shift+F", "F5"), each key of an
/// arrow pair on its own ("Ctrl+↑↓" is Ctrl+Up and Ctrl+Down). A modifier with a mouse press ("Ctrl+click")
/// names no key, and is left out.
fn keys_written(source: &str) -> Vec<String> {
    let in_key = |c: char| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '←' | '→' | '↑' | '↓');
    let mut keys = Vec::new();
    for word in source.split(|c: char| !in_key(c)) {
        let (modifiers, key) = match word.rsplit_once('+') {
            Some((modifiers, key)) if modifiers.split('+').all(|m| matches!(m, "Ctrl" | "Alt" | "Shift")) => (Some(modifiers), key),
            Some(_) => continue,
            None => (None, word),
        };
        let function_key = key.strip_prefix('F').is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
        let arrows: Vec<&str> = key
            .chars()
            .map(|c| match c {
                '←' => Some("Left"),
                '→' => Some("Right"),
                '↑' => Some("Up"),
                '↓' => Some("Down"),
                _ => None,
            })
            .collect::<Option<_>>()
            .unwrap_or_default();
        let named = match modifiers {
            // A key alone is told from a word only by being a function key.
            None if function_key => vec![key],
            None => continue,
            Some(_) if !arrows.is_empty() => arrows,
            // A word, as "click"; not a key.
            Some(_) if key.is_empty() || key.starts_with(|c: char| c.is_ascii_lowercase()) => continue,
            Some(_) => vec![key],
        };
        keys.extend(named.into_iter().map(|key| modifiers.map_or_else(|| key.to_owned(), |m| format!("{m}+{key}"))));
    }
    keys
}

/// Every key the words name, in the tips, the keys' list and the notices, is one `bind_keys` binds, so a key
/// rebound there is not left written as it was. Colet's own keys only: the words name none of the text
/// fields', and a key the fields bind would hide one Colet no longer does (Ctrl+C is the fields' copy too).
#[gpui_kit::test]
fn writes_only_keys_that_are_bound(cx: &mut TestAppContext) {
    use gpui_kit::{Keystroke, component::kbd::Kbd};
    let bound: std::collections::HashSet<String> = cx.update(|cx| {
        crate::app::bind_keys(cx);
        let keymap = cx.key_bindings();
        let keymap = keymap.borrow();
        keymap
            .bindings()
            .filter_map(|binding| binding.keystrokes().first().cloned())
            .map(|stroke| Kbd::format(&Keystroke { modifiers: *stroke.modifiers(), key: stroke.key().into(), key_char: None }))
            .collect()
    });
    let written = keys_written(include_str!("../words.rs"));
    // The reading itself finds the keys, alone, paired and among other words.
    assert_eq!(
        keys_written("戻る（Alt+←）, Ctrl+Shift+↑↓ / Ctrl+Shift+クリック, Ctrl+click, F5で更新, Ctrl+/, 0x{code:08X}, a+b"),
        ["Alt+Left", "Ctrl+Shift+Up", "Ctrl+Shift+Down", "F5", "Ctrl+/"]
    );
    assert!(written.len() > 30, "found {written:?}");
    let unbound: Vec<_> = written.iter().filter(|key| !bound.contains(*key)).collect();
    assert!(unbound.is_empty(), "written but not bound: {unbound:?}");
}
