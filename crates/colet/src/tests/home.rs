//! Favorites and saved searches in home, and dragging them.
use super::*;

#[gpui_kit::test]
fn says_a_saved_search_is_one_and_gives_its_name_room_before_its_filters(cx: &mut TestAppContext) {
    let fake = Arc::new(Fake::default());
    {
        let mut settings = fake.settings.lock().unwrap();
        settings.sidebar_width = crate::app::SIDEBAR_WIDTHS.0;
        settings.filters = vec![SearchFilter { name: "画像と写真のファイル".into(), query: "ext:jpg".into() }];
        settings.saved_searches = vec![SavedSearch {
            name: "今週に変えたもののうち大事なもの".into(),
            query: "dm:thisweek".into(),
            filter: Some("画像と写真のファイル".into()),
            narrow: None,
            order: Order::default(),
        }];
    }
    let ui = open(cx, fake);
    let key = HomeKey::search("dm:thisweek", Some("画像と写真のファイル"), None, Order::default()).key();
    let (home, badge) = (ui.bounds_of(cx, row(&key)), ui.bounds_of(cx, row_part(&key, "within")));
    // The badge gives way to the least it goes, the name taking the rest.
    assert_eq!(badge.size.width, px(32.), "{badge:?} {home:?}");
    assert!(badge.right() <= home.right(), "{badge:?} {home:?}");
    ui.click(cx, row(&key));
    let detail = ui.act(cx, |window, _| window.find("detail").label().map(str::to_owned));
    assert_eq!(detail.as_deref(), Some("保存した検索"));
}

#[gpui_kit::test]
fn makes_a_folder_a_favorite_with_its_star_and_ctrl_d_and_lists_it_at_home(cx: &mut TestAppContext) {
    let fake = Arc::new(drive_d());
    let ui = open(cx, fake.clone());
    ui.click(cx, row(r"D:\"));
    ui.press(cx, "right");
    ui.press(cx, "right");
    let work = ui.read(cx, |v| v.front.state.columns[2].id);
    ui.click(cx, ("star", work));
    assert_eq!(favorite_texts(&fake.settings.lock().unwrap().favorites), [r"D:\work"]);
    // Home lists it first, under its own heading.
    assert_eq!(ui.read(cx, |v| v.front.state.columns[0].entries[0].path.to_str().unwrap().to_owned()), r"D:\work");
    ui.press(cx, "ctrl-d");
    assert!(fake.settings.lock().unwrap().favorites.is_empty());
    ui.press(cx, "ctrl-d");
    assert_eq!(favorite_texts(&fake.settings.lock().unwrap().favorites), [r"D:\work"]);
    // Taken off from its menu in home.
    ui.act(cx, |window, cx| window.within("home").right_click(row(r"D:\work"), cx));
    settle(cx);
    ui.click(cx, "menu-favorite");
    assert!(fake.settings.lock().unwrap().favorites.is_empty());
    assert!(ui.read(cx, |v| v.menu().is_none()));
}

#[gpui_kit::test]
fn keeps_a_folder_narrowed_as_a_favorite_of_its_own_and_opens_it_narrowed(cx: &mut TestAppContext) {
    use crate::settings::Favorite;
    use colet_state::HomeKey;
    let fake = Arc::new(Fake {
        roots: vec![Entry::folder(r"D:\", "データ (D:)")],
        ..Fake::default()
            .with_folders(&[(r"D:\", vec![folder(r"D:\work")]), (r"D:\work", vec![file(r"D:\work\a.pdf"), file(r"D:\work\b.txt")])])
    });
    let ui = open(cx, fake.clone());
    ui.click(cx, row(r"D:\"));
    ui.press(cx, "right");
    ui.press(cx, "right");
    let work = ui.read(cx, |v| v.front.state.columns[2].id);
    ui.click(cx, ("star", work));
    // Narrowed, the star is another favorite's, kept with the narrowing as it would be typed again.
    ui.input(cx, "  pdf  ");
    let kept =
        |ui: &Ui, cx: &mut TestAppContext| ui.read(cx, |v| v.stored.settings().is_favorite(&v.front.state.favorite_key_of(work).unwrap()));
    assert!(!kept(&ui, cx));
    ui.click(cx, ("star", work));
    assert!(kept(&ui, cx));
    let narrowed = Favorite { narrow: Some("pdf".into()), ..Favorite::new(r"D:\work") };
    assert_eq!(fake.settings.lock().unwrap().favorites, [Favorite::new(r"D:\work"), narrowed.clone()]);
    let key = HomeKey::favorite(Path::new(r"D:\work"), Some("pdf")).key();
    let homes = ui.read(cx, |v| v.front.state.columns[0].entries.iter().map(|e| e.path.clone()).collect::<Vec<_>>());
    assert!(homes.contains(&key) && homes.contains(&PathBuf::from(r"D:\work")), "{homes:?}");
    // Opened from home, it lists what the narrowing lets through, its field showing it; the other, all.
    let opened = |ui: &Ui, cx: &mut TestAppContext| {
        let (id, shown) = ui.read(cx, |v| {
            let c = v.front.state.columns.last().unwrap();
            (c.id, c.entries.iter().map(|e| text(&e.path)).collect::<Vec<_>>())
        });
        (shown, ui.view.read_with(cx, |v, cx| v.front.read(cx).narrow_fields[&id].input.read(cx).value().to_string()))
    };
    ui.click_in(cx, "home", row(r"D:\work"));
    assert_eq!(opened(&ui, cx), (vec![r"D:\work\a.pdf".to_owned(), r"D:\work\b.txt".to_owned()], String::new()));
    ui.click_in(cx, "home", row(&key));
    assert_eq!(opened(&ui, cx), (vec![r"D:\work\a.pdf".to_owned()], "pdf".to_owned()));
    // F2 there edits it, rather than renaming its folder.
    ui.press(cx, "f2");
    let fields = ui.read_app(cx, |v, app| match v.overlays.dialog() {
        Some(crate::dialogs::Dialog::EditFavorite(dialog)) => Some(dialog.read(app).fields()),
        _ => None,
    });
    let [name, narrow] = <[_; 2]>::try_from(fields.expect("the favorite's edit")).unwrap();
    let set = |ui: &Ui, cx: &mut TestAppContext, input: &Entity<gpui_kit::base::input::InputState>, text: &str| {
        let (input, text) = (input.clone(), text.to_owned());
        ui.act(cx, |window, cx| input.update(cx, |input, cx| input.set_value(text, window, cx)));
        settle(cx);
    };
    // Narrowed as the other is, it would be that one again.
    set(&ui, cx, &narrow, " ");
    assert!(ui.read_app(cx, |v, app| match v.overlays.dialog() {
        Some(crate::dialogs::Dialog::EditFavorite(dialog)) => dialog.read(app).problem(app).is_some(),
        _ => false,
    }));
    set(&ui, cx, &name, "書類");
    set(&ui, cx, &narrow, "txt");
    ui.click(cx, "save-favorite");
    let edited = Favorite { name: "書類".into(), narrow: Some("txt".into()), ..Favorite::new(r"D:\work") };
    assert_eq!(fake.settings.lock().unwrap().favorites, [Favorite::new(r"D:\work"), edited]);
    // Taken off, its name and narrowing go too, and it says so.
    let key = HomeKey::favorite(Path::new(r"D:\work"), Some("txt")).key();
    ui.act(cx, |window, cx| window.within("home").right_click(row(&key), cx));
    settle(cx);
    ui.click(cx, "menu-favorite");
    assert_eq!(fake.settings.lock().unwrap().favorites, [Favorite::new(r"D:\work")]);
    assert!(ui.toasts(cx).iter().any(|t| t.contains("「書類」をお気に入りから外しました")), "{:?}", ui.toasts(cx));
}

#[gpui_kit::test]
fn saves_a_search_narrowed_apart_and_runs_it_narrowed(cx: &mut TestAppContext) {
    let fake = Arc::new(Fake::default().with_results(vec![file(r"D:\a.pdf"), file(r"D:\b.pdf")]));
    let ui = open(cx, fake.clone());
    ui.input(cx, "ext:pdf");
    rest(&ui, cx);
    ui.press(cx, "down");
    let results = ui.read(cx, |v| v.front.state.columns[1].id);
    ui.input(cx, "a");
    ui.click(cx, ("star", results));
    let saved = fake.settings.lock().unwrap().saved_searches.clone();
    assert_eq!(
        saved,
        [SavedSearch { name: String::new(), query: "ext:pdf".into(), filter: None, narrow: Some("a".into()), order: Order::default() }]
    );
    // Run from home, the results are narrowed as they were kept.
    ui.press(cx, "escape");
    ui.click_in(cx, "home", row(HomeKey::search("ext:pdf", None, Some("a"), Order::default()).key()));
    let (narrowing, id) = ui.read(cx, |v| (v.front.state.search_narrowing(), v.front.state.columns[1].id));
    assert_eq!(narrowing.as_deref(), Some("a"));
    assert_eq!(ui.view.read_with(cx, |v, cx| v.front.read(cx).narrow_fields[&id].input.read(cx).value().to_string()), "a");
}

#[gpui_kit::test]
fn saves_a_search_and_runs_it_from_home_keeping_the_keys_there(cx: &mut TestAppContext) {
    let fake = Arc::new(Fake { roots: vec![Entry::folder(r"D:\", "D:")], ..Fake::default() }.with_results(vec![file(r"D:\a.pdf")]));
    let ui = open(cx, fake.clone());
    ui.input(cx, "ext:pdf");
    rest(&ui, cx);
    let results = ui.read(cx, |v| v.front.state.columns[1].id);
    ui.click(cx, ("star", results));
    assert_eq!(
        fake.settings.lock().unwrap().saved_searches,
        [SavedSearch { name: String::new(), query: "ext:pdf".into(), filter: None, narrow: None, order: Order::default() }]
    );
    ui.press(cx, "ctrl-f");
    ui.press(cx, "escape");
    assert_eq!(ui.field(cx), "");
    ui.click(cx, row(HomeKey::search("ext:pdf", None, None, Order::default()).key()));
    assert_eq!(ui.read(cx, |v| v.front.state.query.clone()), "ext:pdf");
    assert_eq!(ui.field(cx), "ext:pdf");
    assert!(ui.home_focused(cx));
    assert_eq!(ui.read(cx, |v| v.front.state.columns[1].entries.len()), 1);
    // ↓ in home moves on to the next place, leaving the search.
    ui.press(cx, "down");
    assert_eq!(ui.read(cx, |v| v.front.state.query.clone()), "");
    assert_eq!(ui.field(cx), "");
}

#[gpui_kit::test]
fn unsaves_a_search_with_ctrl_d_and_says_so(cx: &mut TestAppContext) {
    let fake = Arc::new(Fake::default().with_results(vec![file(r"D:\a.pdf")]));
    fake.settings.lock().unwrap().saved_searches =
        vec![SavedSearch { name: "PDF".into(), query: "ext:pdf".into(), filter: None, narrow: None, order: Order::default() }];
    let ui = open(cx, fake.clone());
    ui.input(cx, "ext:pdf");
    ui.press(cx, "ctrl-d");
    assert!(fake.settings.lock().unwrap().saved_searches.is_empty());
    assert!(ui.toasts(cx).iter().any(|t| t.contains("「PDF」を保存した検索から外しました")), "{:?}", ui.toasts(cx));
    // Nothing typed: nothing to save, and it says why.
    ui.press(cx, "escape");
    ui.press(cx, "ctrl-d");
    assert!(ui.toasts(cx).iter().any(|t| t.contains("検索語を入力すると保存できます")));
}

#[gpui_kit::test]
fn edits_a_saved_searchs_name_and_query_with_f2(cx: &mut TestAppContext) {
    let fake = Arc::new(Fake::default().with_results(vec![file(r"D:\a.pdf")]));
    fake.settings.lock().unwrap().saved_searches = vec![
        SavedSearch { name: String::new(), query: "ext:pdf".into(), filter: None, narrow: None, order: Order::default() },
        SavedSearch { name: String::new(), query: "dm:today".into(), filter: None, narrow: None, order: Order::default() },
    ];
    let ui = open(cx, fake.clone());
    ui.click(cx, row(HomeKey::search("ext:pdf", None, None, Order::default()).key()));
    ui.press(cx, "f2");
    let (name, query) = ui.read_app(cx, |v, app| match v.overlays.dialog() {
        Some(crate::dialogs::Dialog::EditSearch(dialog)) => {
            let fields = dialog.read(app).fields();
            (fields[0].clone(), fields[1].clone())
        }
        _ => panic!("no dialog"),
    });
    // A query already saved cannot be taken.
    ui.act(cx, |window, cx| query.update(cx, |input, cx| input.set_value("dm:today", window, cx)));
    ui.click(cx, "save-search");
    assert!(ui.read(cx, |v| v.overlays.has_dialog()));
    ui.act(cx, |window, cx| {
        name.update(cx, |input, cx| input.set_value("PDF", window, cx));
        query.update(cx, |input, cx| input.set_value("ext:pdf dm:thisweek", window, cx));
    });
    ui.click(cx, "save-search");
    assert!(ui.read(cx, |v| !v.overlays.has_dialog()));
    assert_eq!(
        fake.settings.lock().unwrap().saved_searches[0],
        SavedSearch { name: "PDF".into(), query: "ext:pdf dm:thisweek".into(), filter: None, narrow: None, order: Order::default() }
    );
    // The search showing stays as it was, and home picks nothing, the row it picked gone.
    assert_eq!(ui.read(cx, |v| v.front.state.query.clone()), "ext:pdf");
    assert_eq!(ui.field(cx), "ext:pdf");
    assert!(ui.read(cx, |v| v.front.state.columns[0].selected.is_empty()));
    // Escape closes the dialog without a change.
    ui.click(cx, row(HomeKey::search("ext:pdf dm:thisweek", None, None, Order::default()).key()));
    ui.press(cx, "f2");
    ui.press(cx, "escape");
    assert!(ui.read(cx, |v| !v.overlays.has_dialog()));
}

#[gpui_kit::test]
fn runs_a_saved_search_from_enter_and_double_click_without_sending_it_to_the_shell(cx: &mut TestAppContext) {
    let fake = Arc::new(Fake::default().with_results(vec![file(r"D:\a.pdf")]));
    fake.settings.lock().unwrap().saved_searches =
        vec![SavedSearch { name: "PDF".into(), query: "ext:pdf".into(), filter: None, narrow: None, order: Order::default() }];
    let ui = open(cx, fake.clone());
    // ↓ from the field picks it in home standing alone, which runs it.
    ui.press(cx, "down");
    assert_eq!(ui.field(cx), "ext:pdf");
    // ← from other results lands on no row in home, and ↓ from the field back there leaves the results
    // be; ↓ in home picks it, which runs it.
    ui.press(cx, "ctrl-f");
    ui.press(cx, "ctrl-a");
    ui.input(cx, "a");
    ui.press(cx, "down");
    ui.press(cx, "left");
    assert_eq!(ui.read(cx, |v| v.front.state.query.clone()), "a");
    ui.press(cx, "ctrl-f");
    ui.press(cx, "down");
    assert!(ui.home_focused(cx));
    assert_eq!(ui.read(cx, |v| v.front.state.query.clone()), "a");
    assert_eq!(ui.read(cx, |v| v.front.state.columns[0].focused.clone()), None);
    ui.press(cx, "down");
    assert_eq!(ui.read(cx, |v| v.front.state.query.clone()), "ext:pdf");
    assert_eq!(ui.field(cx), "ext:pdf");
    assert!(ui.home_focused(cx));
    assert!(fake.opened.lock().unwrap().is_empty());
    ui.press(cx, "ctrl-f");
    ui.press(cx, "escape");
    ui.act(cx, |window, cx| window.double_click(row(HomeKey::search("ext:pdf", None, None, Order::default()).key()), cx));
    settle(cx);
    assert_eq!(ui.field(cx), "ext:pdf");
    assert!(fake.opened.lock().unwrap().is_empty());
}

#[gpui_kit::test]
fn brings_homes_focused_row_into_view_across_all_three_headings(cx: &mut TestAppContext) {
    let fake =
        Arc::new(Fake { roots: vec![folder(r"D:\")], ..Fake::default().with_folders(&[(r"D:\", vec![]), (r"D:\favorite", vec![])]) });
    {
        let mut settings = fake.settings.lock().unwrap();
        settings.favorites = vec![r"D:\favorite".into()];
        settings.saved_searches = (0..50)
            .map(|i| SavedSearch { name: String::new(), query: format!("query{i}"), filter: None, narrow: None, order: Default::default() })
            .collect();
    }
    let ui = open(cx, fake);
    ui.press(cx, "down");
    ui.press(cx, "end");
    assert_eq!(ui.selected(cx, 0), [r"D:\"]);
    // The scroll asked for as the row was focused is taken at the next frame, which finding it draws.
    assert!(ui.act(cx, |window, _| window.within("home-rows").find(row(r"D:\")).visible()));
    assert!(ui.read(cx, |v| v.front.scrolls.home.offset().y < px(0.)));
    ui.press(cx, "home");
    assert_eq!(ui.selected(cx, 0), [r"D:\favorite"]);
    assert!(ui.act(cx, |window, _| window.within("home-rows").find(row(r"D:\favorite")).visible()));
    assert!(ui.home_focused(cx));
}

#[gpui_kit::test]
fn opens_a_favorite_renamed_elsewhere_to_another_case_and_keeps_it_in_the_disks_case(cx: &mut TestAppContext) {
    use crate::settings::Favorite;
    let fake = Arc::new(Fake {
        roots: vec![Entry::folder(r"D:\", "データ (D:)")],
        ..Fake::default().with_folders(&[
            (r"D:\", vec![folder(r"D:\work")]),
            (r"D:\work", vec![folder(r"D:\work\sub")]),
            (r"D:\work\sub", vec![file(r"D:\work\sub\a.txt")]),
        ])
    });
    let ui = open(cx, fake.clone());
    // Kept as they were named before Explorer lowered them; the second is the first in another case.
    ui.view.update(cx, |v, cx| v.update_settings(|s| s.favorites = vec![Favorite::new(r"D:\WORK\Sub"), Favorite::new(r"D:\Work")], cx));
    settle(cx);
    ui.click(cx, row(r"D:\WORK\Sub"));
    settle(cx);
    // It opens, each folder on the way picked in the disk's case.
    assert!(ui.toasts(cx).is_empty(), "{:?}", ui.toasts(cx));
    let columns: Vec<String> = ui.read(cx, |v| v.front.state.columns.iter().skip(1).map(|c| text(&c.path)).collect());
    assert_eq!(columns, [r"D:\", r"D:\work", r"D:\work\sub"]);
    assert_eq!(ui.selected(cx, 1), [r"D:\work"]);
    assert_eq!(ui.selected(cx, 2), [r"D:\work\sub"]);
    assert_eq!(ui.read(cx, |v| v.front.state.columns[3].entries.len()), 1);
    // Kept so from now on, with the other favorite, the folder above it, whatever its case.
    assert_eq!(favorite_texts(&fake.settings.lock().unwrap().favorites), [r"D:\work\sub", r"D:\work"]);
    assert_eq!(ui.selected(cx, 0), [r"D:\work\sub"]);
}

#[gpui_kit::test]
fn drags_a_favorite_to_a_new_place_among_the_favorites(cx: &mut TestAppContext) {
    let (fake, ui) = ordered_home(cx);
    let (a, c) = (ui.home_row(cx, r"D:\a"), ui.home_row(cx, r"D:\c"));
    ui.hold_drag(cx, c.center(), upper(a));
    // The line goes above the row it would go before; the row carried fades.
    assert_eq!(ui.read_app(cx, |v, cx| v.home_drag.read(cx).landing().and_then(|l| l.before.clone())).as_deref(), Some(Path::new(r"D:\a")));
    ui.let_go(cx, upper(a));
    assert_eq!(favorite_texts(&fake.settings.lock().unwrap().favorites), [r"D:\c", r"D:\a", r"D:\b"]);
    let home: Vec<String> = ui.read(cx, |v| v.front.state.columns[0].entries.iter().take(3).map(|e| text(&e.path)).collect());
    assert_eq!(home, [r"D:\c", r"D:\a", r"D:\b"]);
    // Neither picked nor opened.
    assert!(ui.selected(cx, 0).is_empty());
    assert_eq!(ui.read(cx, |v| v.front.state.columns.len()), 1);
    assert!(ui.read_app(cx, |v, cx| v.home_drag.read(cx).carried().is_none() && v.home_drag.read(cx).landing().is_none()));
}

#[gpui_kit::test]
fn drags_a_favorite_first_over_its_heading_and_last_below_its_rows(cx: &mut TestAppContext) {
    let (fake, ui) = ordered_home(cx);
    // Over the heading above the first favorite, it goes first.
    let (a, c) = (ui.home_row(cx, r"D:\a"), ui.home_row(cx, r"D:\c"));
    let heading = point(a.center().x, a.top() - px(10.));
    ui.hold_drag(cx, c.center(), heading);
    assert_eq!(ui.read_app(cx, |v, cx| v.home_drag.read(cx).landing().and_then(|l| l.before.clone())).as_deref(), Some(Path::new(r"D:\a")));
    ui.let_go(cx, heading);
    assert_eq!(favorite_texts(&fake.settings.lock().unwrap().favorites), [r"D:\c", r"D:\a", r"D:\b"]);
    // In the gap below the last, before the saved searches' heading, it goes last.
    let (c, b) = (ui.home_row(cx, r"D:\c"), ui.home_row(cx, r"D:\b"));
    let gap = point(b.center().x, b.bottom() + px(4.));
    ui.hold_drag(cx, c.center(), gap);
    assert_eq!(ui.read_app(cx, |v, cx| v.home_drag.read(cx).landing().cloned()), Some(crate::home::Landing { before: None }));
    ui.let_go(cx, gap);
    assert_eq!(favorite_texts(&fake.settings.lock().unwrap().favorites), [r"D:\a", r"D:\b", r"D:\c"]);
}

#[gpui_kit::test]
fn drags_a_saved_search_below_the_last_without_running_it(cx: &mut TestAppContext) {
    let (fake, ui) = ordered_home(cx);
    let (one, two) = (ui.home_row(cx, "search:one"), ui.home_row(cx, "search:two"));
    ui.hold_drag(cx, one.center(), lower(two));
    assert_eq!(ui.read_app(cx, |v, cx| v.home_drag.read(cx).landing().cloned()), Some(crate::home::Landing { before: None }));
    ui.let_go(cx, lower(two));
    let queries: Vec<String> = fake.settings.lock().unwrap().saved_searches.iter().map(|s| s.query.clone()).collect();
    assert_eq!(queries, ["two", "one"]);
    assert!(fake.queries().is_empty());
}

#[gpui_kit::test]
fn offers_in_home_only_what_its_rows_can_do(cx: &mut TestAppContext) {
    let (_, ui) = ordered_home(cx);
    let lines = |ui: &Ui, cx: &mut TestAppContext| {
        ui.read_app(cx, |v, app| {
            v.menu_lines(app).into_iter().map(|l| format!("{}{}", if l.group { "| " } else { "" }, l.text)).collect::<Vec<_>>()
        })
    };
    let menu = |ui: &Ui, cx: &mut TestAppContext, path: &str| {
        ui.press(cx, "escape");
        ui.act(cx, |window, cx| window.within("home").right_click(row(path), cx));
        settle(cx);
    };
    // Nothing picked, the menu key opens nothing.
    ui.press(cx, "shift-f10");
    assert!(ui.read(cx, |v| v.menu().is_none()));
    menu(&ui, cx, r"D:\a");
    assert_eq!(
        lines(&ui, cx),
        [
            "開く",
            "新しいタブで開く",
            "エクスプローラーで表示",
            "| パスをコピー",
            "| 編集…",
            "お気に入りを解除",
            "| プロパティ",
            "その他のオプションを確認"
        ]
    );
    menu(&ui, cx, r"D:\");
    assert_eq!(
        lines(&ui, cx),
        [
            "開く",
            "新しいタブで開く",
            "エクスプローラーで表示",
            "| パスをコピー",
            "| お気に入りに追加",
            "| プロパティ",
            "その他のオプションを確認"
        ]
    );
    menu(&ui, cx, "search:one");
    assert_eq!(lines(&ui, cx), ["開く", "新しいタブで開く", "| 検索文字列をコピー", "| 編集…", "保存した検索を解除"]);
    // Nor do the keys copy from home.
    ui.press(cx, "escape");
    ui.click(cx, row(r"D:\a"));
    ui.press(cx, "left");
    ui.press(cx, "ctrl-c");
    assert!(ui.toasts(cx).iter().any(|t| t == "「コピー」はホームでは使えません。"), "{:?}", ui.toasts(cx));
}

#[gpui_kit::test]
fn leaves_the_order_as_it_was_when_let_go_outside_its_own_kind(cx: &mut TestAppContext) {
    let (fake, ui) = ordered_home(cx);
    let (a, one) = (ui.home_row(cx, r"D:\a"), ui.home_row(cx, "search:one"));
    ui.hold_drag(cx, a.center(), upper(one));
    assert_eq!(ui.read_app(cx, |v, cx| v.home_drag.read(cx).landing().cloned()), None);
    ui.let_go(cx, upper(one));
    assert_eq!(favorite_texts(&fake.settings.lock().unwrap().favorites), [r"D:\a", r"D:\b", r"D:\c"]);
    // Nor over the columns.
    let (c, columns) = (ui.home_row(cx, r"D:\c"), point(px(900.), px(300.)));
    ui.hold_drag(cx, c.center(), columns);
    ui.let_go(cx, columns);
    assert_eq!(favorite_texts(&fake.settings.lock().unwrap().favorites), [r"D:\a", r"D:\b", r"D:\c"]);
    assert!(ui.read_app(cx, |v, cx| v.home_drag.read(cx).carried().is_none()));
}

#[gpui_kit::test]
fn puts_down_a_drag_in_home_with_escape(cx: &mut TestAppContext) {
    let (fake, ui) = ordered_home(cx);
    let (a, c) = (ui.home_row(cx, r"D:\a"), ui.home_row(cx, r"D:\c"));
    ui.hold_drag(cx, c.center(), upper(a));
    assert!(ui.read_app(cx, |v, cx| v.home_drag.read(cx).landing().is_some()));
    ui.press(cx, "escape");
    assert!(ui.read_app(cx, |v, cx| v.home_drag.read(cx).carried().is_none() && v.home_drag.read(cx).landing().is_none()));
    ui.let_go(cx, upper(a));
    assert_eq!(favorite_texts(&fake.settings.lock().unwrap().favorites), [r"D:\a", r"D:\b", r"D:\c"]);
}

#[gpui_kit::test]
fn scrolls_home_while_a_drag_is_held_at_its_bottom_edge(cx: &mut TestAppContext) {
    let fake = Arc::new(Fake { roots: vec![folder(r"D:\")], ..Fake::default().with_folders(&[(r"D:\", vec![])]) });
    fake.settings.lock().unwrap().saved_searches = (0..50)
        .map(|i| SavedSearch { name: String::new(), query: format!("query{i}"), filter: None, narrow: None, order: Default::default() })
        .collect();
    let ui = open(cx, fake.clone());
    let list = ui.act(cx, |window, _| window.find("home-rows").bounds());
    let first = ui.home_row(cx, "search:query0");
    let edge = point(first.center().x, list.bottom() - px(4.));
    ui.hold_drag(cx, first.center(), edge);
    cx.executor().advance_clock(Duration::from_millis(500));
    cx.run_until_parked();
    assert!(ui.read(cx, |v| v.front.scrolls.home.offset().y < px(0.)));
    // Let go there, it lands among the rows scrolled to.
    ui.let_go(cx, edge);
    assert_ne!(fake.settings.lock().unwrap().saved_searches[0].query, "query0");
}

#[gpui_kit::test]
fn saves_a_search_with_its_filter_and_runs_it_within_it(cx: &mut TestAppContext) {
    let fake = Arc::new(with_filters(Fake::default().with_results(vec![file(r"D:\cat.jpg")])));
    let ui = open(cx, fake.clone());
    ui.click(cx, "search-filter");
    ui.click(cx, crate::search_filters::filter_tool_id("filter", "画像"));
    ui.press(cx, "ctrl-f");
    ui.input(cx, "cat");
    ui.press(cx, "ctrl-d");
    let saved = |filter: Option<&str>| SavedSearch {
        name: String::new(),
        query: "cat".into(),
        filter: filter.map(Into::into),
        narrow: None,
        order: Order::default(),
    };
    assert_eq!(fake.settings.lock().unwrap().saved_searches, [saved(Some("画像"))]);
    // The same query with no filter is another search, saved apart.
    ui.click(cx, "search-filter");
    ui.click(cx, "filter-none");
    assert_eq!(ui.read(cx, |v| (v.front.state.query.clone(), v.front.state.search_filter.clone())), ("cat".into(), None));
    ui.press(cx, "ctrl-f");
    ui.press(cx, "ctrl-d");
    assert_eq!(fake.settings.lock().unwrap().saved_searches, [saved(Some("画像")), saved(None)]);
    // Run from home, it chooses its filter again.
    ui.click(cx, row(HomeKey::search("cat", Some("画像"), None, Order::default()).key()));
    assert_eq!(fake.settings.lock().unwrap().tabs[0].filter.as_deref(), Some("画像"));
    assert_eq!(last_query(&fake), "<ext:jpg;png> <cat>");
    // Back, the filter of the search before comes back with it.
    ui.press(cx, "alt-left");
    assert_eq!(ui.read(cx, |v| v.front.state.search_filter.clone()), None);
    assert_eq!(fake.settings.lock().unwrap().tabs[0].filter, None);
    // Its query alone is copied.
    ui.click(cx, row(HomeKey::search("cat", Some("画像"), None, Order::default()).key()));
    ui.press(cx, "ctrl-shift-c");
    assert_eq!(*fake.text.lock().unwrap(), "cat");
}

#[gpui_kit::test]
fn changes_the_filter_a_saved_search_runs_within_from_its_edit(cx: &mut TestAppContext) {
    let fake = Arc::new(with_filters(Fake::default().with_results(vec![file(r"D:\cat.jpg")])));
    fake.settings.lock().unwrap().saved_searches =
        vec![SavedSearch {
            name: String::new(), query: "cat".into(), filter: Some("画像".into()), narrow: None, order: Order::default()
        }];
    let ui = open(cx, fake.clone());
    ui.click(cx, row(HomeKey::search("cat", Some("画像"), None, Order::default()).key()));
    ui.press(cx, "f2");
    ui.click(cx, crate::search_filters::filter_tool_id("edit-search-filter", "動画"));
    ui.click(cx, "save-search");
    assert_eq!(fake.settings.lock().unwrap().saved_searches[0].filter.as_deref(), Some("動画"));
    // The search showing stays within the filter it ran within.
    assert_eq!(last_query(&fake), "<ext:jpg;png> <cat>");
    assert_eq!(fake.settings.lock().unwrap().tabs[0].filter.as_deref(), Some("画像"));
}

/// What the status bar says of where the work is.
fn status_place(ui: &Ui, cx: &mut TestAppContext) -> String {
    ui.act(cx, |window, _| window.try_find("place").and_then(|place| place.label().map(str::to_owned))).unwrap_or_default()
}

/// How wide home's pane is drawn.
fn home_width(ui: &Ui, cx: &mut TestAppContext) -> gpui_kit::Pixels {
    ui.act(cx, |window, _| window.find("sidebar").bounds().size.width)
}

#[gpui_kit::test]
fn keeps_home_out_beside_the_columns_wherever_the_keys_go(cx: &mut TestAppContext) {
    let fake = Arc::new(drive_d().with_results(vec![file(r"D:\abc.txt")]));
    let ui = open(cx, fake.clone());
    let width = home_width(&ui, cx);
    ui.click_in(cx, "home", row(r"D:\"));
    assert!(ui.home_focused(cx));
    assert_eq!(status_place(&ui, cx), crate::words::home());
    // The keys gone to the column beside it: home stands as it was.
    ui.press(cx, "right");
    assert!(ui.columns_focused(cx));
    assert_eq!(home_width(&ui, cx), width);
    // ← and Ctrl+0 bring the keys back to it.
    ui.press(cx, "left");
    assert!(ui.home_focused(cx));
    ui.press(cx, "right");
    ui.press(cx, "ctrl-0");
    assert!(ui.home_focused(cx));
    // The keys gone to the search field, home is still the column worked in, and the bar tells of it.
    ui.press(cx, "ctrl-f");
    assert!(ui.search_focused(cx) && ui.active(cx) == 0);
    assert_eq!(home_width(&ui, cx), width);
    assert_eq!(status_place(&ui, cx), crate::words::home());
    // Results beside it: still out.
    ui.input(cx, "abc");
    assert_eq!(home_width(&ui, cx), width);
}

#[gpui_kit::test]
fn frames_home_worked_in_whole(cx: &mut TestAppContext) {
    let fake = Arc::new(drive_d());
    let ui = open(cx, fake.clone());
    ui.click_in(cx, "home", row(r"D:\"));
    ui.press(cx, "right");
    assert!(ui.act(cx, |window, _| window.try_find("home-frame").is_none()));
    ui.press(cx, "ctrl-0");
    let (frame, pane) = ui.act(cx, |window, _| (window.find("home-frame").bounds(), window.find("sidebar").bounds()));
    // Round the whole pane, its top on the path bar's line, its right on the pane's own and its bottom on
    // the line of the strip under it, level with the columns' frames on the status bar's.
    assert_eq!((frame.left(), frame.right(), frame.bottom()), (pane.left(), pane.right() - px(1.), pane.bottom() + px(1.)));
    assert_eq!(frame.top(), pane.top() - px(1.));
    let (foot, status) = ui.act(cx, |window, _| (window.find("home-foot").bounds(), window.find("place").bounds()));
    assert_eq!(foot.top(), pane.bottom());
    assert!(foot.top() < status.top() && status.bottom() <= foot.bottom(), "{foot:?} {status:?}");
}

#[gpui_kit::test]
fn lets_go_of_the_strip_hovered_when_the_pointer_leaves_the_window_off_it(cx: &mut TestAppContext) {
    use gpui_kit::{MouseExitEvent, MouseMoveEvent, PlatformInput};
    let deep = file(r"D:\a\b\zeta.txt");
    let fake = Fake::default().with_results(vec![deep.clone()]).with_folders(&[
        (r"D:\", vec![folder(r"D:\a")]),
        (r"D:\a", vec![folder(r"D:\a\b")]),
        (r"D:\a\b", vec![deep.clone()]),
    ]);
    let ui = open(cx, Arc::new(fake));
    // The folders above a deep result folded away into the strip beside the results.
    ui.input(cx, "zeta");
    ui.click(cx, row(&deep.path));
    assert!(ui.act(cx, |window, _| window.try_find("unfold").is_some()));
    // Off the window on its left, as onto a taskbar there: what Windows' leaving now tells the window.
    let off = point(px(-5.), px(300.));
    let leave = |ui: &Ui, cx: &mut TestAppContext| {
        ui.act(cx, |window, cx| {
            let modifiers = Modifiers::default();
            window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position: off, pressed_button: None, modifiers }), cx);
            window.dispatch_event(PlatformInput::MouseExited(MouseExitEvent { position: off, pressed_button: None, modifiers }), cx);
        });
        settle(cx);
    };
    // Each quad drawn, as where it lies and what fills it.
    let painted = |ui: &Ui, cx: &mut TestAppContext| {
        ui.act(cx, |window, cx| {
            let scale = window.scale_factor();
            let hover = cx.palette().hover;
            let quads = window
                .painted_quads()
                .into_iter()
                .map(|q| (q.bounds.origin.x.0 / scale, q.bounds.origin.y.0 / scale, format!("{:?}", q.background)));
            (quads.collect::<Vec<_>>(), format!("{:?}", gpui_kit::Background::from(hover)))
        })
    };
    leave(&ui, cx);
    let (away, hover) = painted(&ui, cx);
    // The button laid over the whole strip starts where it does.
    let strip = ui.act(cx, |window, _| window.find("unfold").bounds());
    // Under the pointer: the strip lit, and its tip out beside it.
    ui.act(cx, |window, cx| window.hover("unfold", cx));
    cx.executor().advance_clock(Duration::from_secs(1));
    settle(cx);
    let (over, _) = painted(&ui, cx);
    let lit = |quads: &[(f32, f32, String)]| {
        quads.iter().any(|(x, y, fill)| *fill == hover && *x == f32::from(strip.left()) && *y == f32::from(strip.top()))
    };
    // Anything else drawn that was not there away from it: the tip, which starts over the strip's edge.
    let tip = |quads: &[(f32, f32, String)]| {
        quads.iter().filter(|q| !away.contains(q)).any(|(x, y, _)| (*x, *y) != (f32::from(strip.left()), f32::from(strip.top())))
    };
    assert!(!lit(&away) && lit(&over), "the strip lit under the pointer");
    assert!(tip(&over), "its tip out beside it");
    // Left off it to outside the window: neither stays.
    leave(&ui, cx);
    let (left, _) = painted(&ui, cx);
    assert!(!lit(&left), "the strip still lit");
    assert!(!tip(&left), "its tip still out");
}

#[gpui_kit::test]
fn lets_go_of_the_favorite_it_opened_once_the_columns_leave_it(cx: &mut TestAppContext) {
    let fake = Arc::new(Fake {
        roots: vec![folder(r"D:\")],
        ..Fake::default().with_folders(&[
            (r"D:\", vec![folder(r"D:\work"), folder(r"D:\other")]),
            (r"D:\work", vec![]),
            (r"D:\other", vec![]),
        ])
    });
    fake.settings.lock().unwrap().favorites = vec![r"D:\work".into()];
    let ui = open(cx, fake);
    ui.click(cx, row(r"D:\work"));
    assert_eq!(ui.read(cx, |v| v.front.state.folded_away()), 1);
    // Open still, deeper or not, home stands by its pick.
    assert_eq!(ui.read(cx, |v| v.front.state.opened_from_home()), Some(2));
    // Another folder picked in the drive folded above it: home's pick is kept, but leads nowhere open now,
    // so it is not lit as what the columns came from, and the tab is named for the column worked in.
    ui.click(cx, "unfold");
    ui.click(cx, row(r"D:\other"));
    assert_eq!(ui.selected(cx, 0), [r"D:\work"]);
    assert_eq!(ui.read(cx, |v| v.front.state.opened_from_home()), None);
    let name = ui.read(cx, |v| crate::tabs::title(&v.front.state, v.stored.settings()).name);
    assert_eq!(name, "D:");
}
