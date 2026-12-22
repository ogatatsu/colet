//! The settings kept between starts, and the preferences.
use super::*;
use gpui_kit::test::TestQueryExt;

#[gpui_kit::test]
fn never_writes_over_settings_it_could_not_read(cx: &mut TestAppContext) {
    let fake = Arc::new(Fake::default().with_results(vec![file(r"D:\a.pdf")]));
    *fake.unreadable.lock().unwrap() = Some(LoadError { message: "設定を読み込めません".into(), kept: true });
    let ui = open(cx, fake.clone());
    assert!(ui.toasts(cx).iter().any(|t| t == "設定を読み込めません。"), "{:?}", ui.toasts(cx));
    ui.input(cx, "ext:pdf");
    ui.press(cx, "ctrl-d");
    // Kept for the session, but the file stays as it was.
    assert_eq!(ui.read(cx, |v| v.stored.settings().saved_searches.len()), 1);
    // Nor as the window closes.
    assert!(ui.view.update(cx, |v, _| v.flush_settings()).is_ok());
    assert_eq!(fake.saves.load(Ordering::Relaxed), 0);
}

#[gpui_kit::test]
fn saves_afresh_once_a_broken_file_is_put_aside(cx: &mut TestAppContext) {
    let fake = Arc::new(Fake::default().with_results(vec![file(r"D:\a.pdf")]));
    *fake.unreadable.lock().unwrap() = Some(LoadError { message: "壊れていました".into(), kept: false });
    let ui = open(cx, fake.clone());
    ui.input(cx, "ext:pdf");
    ui.press(cx, "ctrl-d");
    assert_eq!(fake.settings.lock().unwrap().saved_searches.len(), 1);
}

#[gpui_kit::test]
fn keeps_the_widths_it_is_left_with_and_starts_with_them(cx: &mut TestAppContext) {
    let fake = Arc::new(Fake::default());
    fake.settings.lock().unwrap().sidebar_width = 300.;
    let ui = open(cx, fake.clone());
    assert_eq!(ui.read(cx, |v| v.widths.sidebar), 300.);
    let edge = ui.act(cx, |window, _| window.find("sidebar-resizer").bounds().center());
    ui.act(cx, |window, cx| window.drag(edge, point(edge.x + px(20.), edge.y), cx));
    settle(cx);
    assert_eq!(fake.settings.lock().unwrap().sidebar_width, 320.);
}

#[gpui_kit::test]
fn opens_the_preferences_with_the_language_taking_the_keys(cx: &mut TestAppContext) {
    let fake = Arc::new(Fake::default().with_results(vec![file(r"D:\x.txt")]));
    let ui = open(cx, fake.clone());
    ui.input(cx, "x");
    ui.click(cx, "preferences");
    assert!(ui.read(cx, |v| matches!(v.overlays.dialog(), Some(crate::dialogs::Dialog::Preferences(_)))));
    // The language chosen, the first group, takes the keys, there being no field to type in.
    assert!(ui.act(cx, |window, cx| ui.view.update(cx, |v, cx| v.stop(Stop::Language(Language::System), cx).is_focused(window))));
    ui.click(cx, "close-preferences");
    assert!(ui.read(cx, |v| !v.overlays.has_dialog()));
}

#[gpui_kit::test]
fn speaks_the_language_picked_in_the_preferences_at_once_and_keeps_it(cx: &mut TestAppContext) {
    let fake = Arc::new(Fake::default());
    let ui = open(cx, fake.clone());
    let placeholder =
        |ui: &Ui, cx: &mut TestAppContext| ui.read_app(cx, |v, app| v.search_field(app).read(app).presentation().placeholder().to_string());
    assert_eq!(placeholder(&ui, cx), "Everythingで検索（Ctrl+F）");
    ui.click(cx, "preferences");
    assert!(ui.act(cx, |window, _| !window.find_all_by_label("システム").is_empty()));
    ui.click(cx, ("language", Language::English as usize));
    settle(cx);
    assert_eq!(fake.settings.lock().unwrap().language, Language::English);
    // The dialog it was picked in says it at once, and the fields' placeholders with it.
    assert!(ui.act(cx, |window, _| !window.find_all_by_label("System").is_empty()));
    assert_eq!(placeholder(&ui, cx), "Search with Everything (Ctrl+F)");
    // Each language goes by its own name, whatever is spoken.
    assert!(ui.act(cx, |window, _| !window.find_all_by_label("日本語").is_empty()));
    ui.click(cx, ("language", Language::Japanese as usize));
    assert!(ui.act(cx, |window, _| !window.find_all_by_label("システム").is_empty()));
    assert_eq!(placeholder(&ui, cx), "Everythingで検索（Ctrl+F）");
    assert_eq!(fake.settings.lock().unwrap().language, Language::Japanese);
}

#[gpui_kit::test]
fn a_tab_behind_takes_the_language_picked_meanwhile_in_its_fields(cx: &mut TestAppContext) {
    let (_, ui) = in_work(cx);
    let placeholders = |ui: &Ui, cx: &mut TestAppContext| {
        ui.read_app(cx, |v, app| {
            v.front.narrow_fields.values().map(|f| f.input.read(app).presentation().placeholder().to_string()).collect::<HashSet<_>>()
        })
    };
    assert_eq!(placeholders(&ui, cx), HashSet::from(["絞り込む".to_owned()]));
    // Picked with another tab in front, and this one brought back.
    ui.press(cx, "ctrl-t");
    ui.act(cx, |window, cx| ui.view.update(cx, |v, cx| v.set_language(Language::English, window, cx)));
    ui.press(cx, "ctrl-tab");
    assert_eq!(ui.read(cx, |v| v.front.state.columns.len()), 3);
    assert_eq!(placeholders(&ui, cx), HashSet::from(["Narrow by name".to_owned()]));
}

#[gpui_kit::test]
fn speaks_what_windows_shows_itself_in_until_one_is_picked(cx: &mut TestAppContext) {
    let fake = Arc::new(Fake { english_windows: AtomicBool::new(true), ..Fake::default() });
    let ui = open(cx, fake.clone());
    assert!(ui.act(cx, |window, _| !window.find_all_by_label("Settings").is_empty()));
    // Picked, Japanese is spoken whatever Windows shows itself in.
    ui.click(cx, "preferences");
    ui.click(cx, ("language", Language::Japanese as usize));
    assert!(ui.act(cx, |window, _| !window.find_all_by_label("設定").is_empty()));
    // And so again on the next start.
    let settings = fake.settings.lock().unwrap().clone();
    let again = Arc::new(Fake { english_windows: AtomicBool::new(true), settings: Mutex::new(settings), ..Fake::default() });
    let ui = open(cx, again);
    assert!(ui.act(cx, |window, _| !window.find_all_by_label("設定").is_empty()));
}

#[gpui_kit::test]
fn fixes_the_theme_from_the_preferences_at_once_and_keeps_it(cx: &mut TestAppContext) {
    let fake = Arc::new(Fake::default());
    let ui = open(cx, fake.clone());
    // A test window's appearance is light, as Windows set light.
    assert_eq!(cx.read(|cx| cx.palette().bg), Palette::light().bg);
    ui.click(cx, "preferences");
    ui.click(cx, ("theme", Theme::Dark as usize));
    assert_eq!(cx.read(|cx| cx.palette().bg), Palette::dark().bg);
    // The components draw in it too.
    assert!(cx.read(|cx| gpui_kit::component::Theme::global(cx).is_dark()));
    assert_eq!(fake.settings.lock().unwrap().theme, Theme::Dark);
    ui.click(cx, ("theme", Theme::Light as usize));
    assert_eq!(cx.read(|cx| cx.palette().bg), Palette::light().bg);
    assert!(!cx.read(|cx| gpui_kit::component::Theme::global(cx).is_dark()));
    assert_eq!(fake.settings.lock().unwrap().theme, Theme::Light);
    // Back to following Windows, light here.
    ui.click(cx, ("theme", Theme::Dark as usize));
    ui.click(cx, ("theme", Theme::System as usize));
    assert_eq!(cx.read(|cx| cx.palette().bg), Palette::light().bg);
    assert_eq!(fake.settings.lock().unwrap().theme, Theme::System);
    // From the keys, as a stop for Tab.
    let dark = ui.read(cx, |v| v.stops.get(&Stop::Theme(Theme::Dark)).unwrap());
    ui.act(cx, |window, cx| dark.focus(window, cx));
    ui.press(cx, "space");
    assert_eq!(ui.read(cx, |v| v.stored.settings().theme), Theme::Dark);
    let light = ui.read(cx, |v| v.stops.get(&Stop::Theme(Theme::Light)).unwrap());
    ui.act(cx, |window, cx| light.focus(window, cx));
    ui.press(cx, "enter");
    assert_eq!(ui.read(cx, |v| v.stored.settings().theme), Theme::Light);
}

#[gpui_kit::test]
fn moves_among_the_themes_with_the_arrows_and_tabs_past_them_at_once(cx: &mut TestAppContext) {
    let fake = Arc::new(Fake::default());
    let ui = open(cx, fake.clone());
    ui.click(cx, "preferences");
    let theme = |t: Theme| ElementId::from(("theme", t as usize));
    // Past the languages, the first group, to the theme chosen.
    assert!(ui.has_keys(cx, ("language", Language::System as usize)));
    ui.press(cx, "tab");
    assert!(ui.has_keys(cx, theme(Theme::System)));
    // The arrows pick as they go, round from the last to the first.
    ui.press(cx, "right");
    assert!(ui.has_keys(cx, theme(Theme::Light)));
    assert_eq!(fake.settings.lock().unwrap().theme, Theme::Light);
    ui.press(cx, "down");
    ui.press(cx, "right");
    assert!(ui.has_keys(cx, theme(Theme::System)));
    ui.press(cx, "left");
    assert!(ui.has_keys(cx, theme(Theme::Dark)));
    assert_eq!(ui.read(cx, |v| v.stored.settings().theme), Theme::Dark);
    // Tab leaves the group for what follows it; back, it lands on the theme chosen.
    ui.press(cx, "tab");
    assert!(Theme::ALL.iter().all(|t| !ui.has_keys(cx, theme(*t))));
    ui.press(cx, "shift-tab");
    assert!(ui.has_keys(cx, theme(Theme::Dark)));
    // From the first of the themes too, past those after it, not onto the next.
    ui.press(cx, "right");
    assert!(ui.has_keys(cx, theme(Theme::System)));
    ui.press(cx, "tab");
    assert!(Theme::ALL.iter().all(|t| !ui.has_keys(cx, theme(*t))));
    ui.press(cx, "shift-tab");
    assert!(ui.has_keys(cx, theme(Theme::System)));
}

#[gpui_kit::test]
fn opens_in_the_theme_kept_whatever_windows_is_set_to(cx: &mut TestAppContext) {
    let fake = Arc::new(Fake::default());
    fake.settings.lock().unwrap().theme = Theme::Dark;
    let _ui = open(cx, fake);
    assert_eq!(cx.read(|cx| cx.palette().bg), Palette::dark().bg);
}

#[gpui_kit::test]
fn the_final_settings_save_supersedes_debounced_saves(cx: &mut TestAppContext) {
    let fake = Arc::new(Fake::default());
    let ui = open(cx, fake.clone());
    let before = fake.saves.load(Ordering::Relaxed);
    ui.view.update(cx, |v, cx| {
        v.update_settings(|s| s.favorites = vec!["older".into()], cx);
        v.update_settings(|s| s.favorites = vec!["latest".into()], cx);
        v.flush_settings().unwrap();
    });
    settle(cx);
    assert_eq!(favorite_texts(&fake.settings.lock().unwrap().favorites), ["latest"]);
    assert_eq!(fake.saves.load(Ordering::Relaxed), before + 1);
}

#[gpui_kit::test]
fn draws_everything_at_the_size_chosen_at_once_and_keeps_it(cx: &mut TestAppContext) {
    let fake = Arc::new(Fake::default());
    let ui = open(cx, fake.clone());
    let drawn = |ui: &Ui, cx: &mut TestAppContext| {
        ui.act(cx, |window, _| (window.rem_size(), f32::from(window.find("sidebar").bounds().size.width)))
    };
    assert_eq!(drawn(&ui, cx), (px(16.), 240.));
    ui.click(cx, "preferences");
    ui.click(cx, ("zoom", 150usize));
    // The text and home's pane grow together; the width kept stays as given at 100%.
    assert_eq!(drawn(&ui, cx), (px(24.), 360.));
    assert_eq!(ui.read(cx, |v| v.widths.sidebar), 240.);
    assert_eq!(fake.settings.lock().unwrap().zoom, 150);
    // From the keys, as a stop for Tab.
    let back = ui.read(cx, |v| v.stops.get(&Stop::Zoom(100)).unwrap());
    ui.act(cx, |window, cx| back.focus(window, cx));
    ui.press(cx, "space");
    assert_eq!(drawn(&ui, cx), (px(16.), 240.));
    assert_eq!(fake.settings.lock().unwrap().zoom, 100);
}

#[gpui_kit::test]
fn opens_at_the_size_kept(cx: &mut TestAppContext) {
    let fake = Arc::new(Fake::default());
    fake.settings.lock().unwrap().zoom = 125;
    let ui = open(cx, fake);
    assert_eq!(ui.act(cx, |window, _| window.rem_size()), px(20.));
    // The notices keep clear of the status bar as it grows: (30 + 12) at 125%.
    assert_eq!(cx.read(|cx| gpui_kit::component::Theme::global(cx).notification.margins.bottom), px(52.5));
}

#[gpui_kit::test]
fn takes_its_colors_from_the_library_s_theme_however_it_changes(cx: &mut TestAppContext) {
    let _ui = open(cx, Arc::new(Fake::default()));
    // One source: the library's mode picks Colet's colors, with nothing of Colet's own to fall behind.
    for (mode, palette) in
        [(gpui_kit::component::ThemeMode::Dark, Palette::dark()), (gpui_kit::component::ThemeMode::Light, Palette::light())]
    {
        cx.update(|cx| gpui_kit::component::Theme::change(mode, None, cx));
        assert_eq!(cx.read(|cx| cx.palette().bg), palette.bg, "{mode:?}");
        assert_eq!(cx.read(|cx| cx.palette().accent), palette.accent, "{mode:?}");
    }
}

#[gpui_kit::test]
fn the_library_draws_in_colet_s_font_in_either_mode(cx: &mut TestAppContext) {
    let _ui = open(cx, Arc::new(Fake::default()));
    // Its tips, menus, dialogs and notices draw outside Colet's elements, in the theme's font, which a
    // change of mode loads afresh from its config.
    let font = |cx: &mut TestAppContext| cx.read(|cx| gpui_kit::component::Theme::global(cx).font_family.to_string());
    let ours = crate::metrics::FONT_UI;
    assert_eq!(font(cx), ours);
    for mode in [gpui_kit::component::ThemeMode::Dark, gpui_kit::component::ThemeMode::Light] {
        cx.update(|cx| gpui_kit::component::Theme::change(mode, None, cx));
        settle(cx);
        assert_eq!(font(cx), ours, "{mode:?}");
    }
}

#[gpui_kit::test]
fn lists_the_keys_apart_from_the_preferences(cx: &mut TestAppContext) {
    let (_, ui) = in_work(cx);
    ui.click(cx, "shortcuts");
    assert!(ui.read(cx, |v| matches!(v.overlays.dialog(), Some(crate::dialogs::Dialog::Shortcuts))));
    // The close button takes the keys, there being nothing else to press.
    assert!(ui.act(cx, |window, cx| ui.view.update(cx, |v, cx| v.stop("close-shortcuts", cx).is_focused(window))));
    ui.click(cx, "close-shortcuts");
    assert!(ui.read(cx, |v| !v.overlays.has_dialog()));
    // The preferences no longer list them.
    ui.click(cx, "preferences");
    let shown = ui.act(cx, |window, _| window.try_find("close-shortcuts").is_some());
    assert!(!shown);
}

#[gpui_kit::test]
fn opens_and_closes_the_keys_with_ctrl_slash(cx: &mut TestAppContext) {
    let (_, ui) = in_work(cx);
    assert!(ui.columns_focused(cx));
    ui.press(cx, "ctrl-/");
    assert!(ui.read(cx, |v| matches!(v.overlays.dialog(), Some(crate::dialogs::Dialog::Shortcuts))));
    ui.press(cx, "ctrl-/");
    assert!(ui.read(cx, |v| !v.overlays.has_dialog()));
    // The keys go back where they were.
    assert!(ui.columns_focused(cx));
    // As Esc closes it.
    ui.press(cx, "ctrl-/");
    ui.press(cx, "escape");
    assert!(ui.read(cx, |v| !v.overlays.has_dialog()));
    assert!(ui.columns_focused(cx));
}

#[gpui_kit::test]
fn leaves_the_keys_shut_over_a_menu_or_another_dialog(cx: &mut TestAppContext) {
    let (_, ui) = in_work(cx);
    ui.press(cx, "shift-f10");
    assert!(ui.read(cx, |v| v.overlays.has_menu()));
    ui.press(cx, "ctrl-/");
    assert!(ui.read(cx, |v| v.overlays.has_menu() && !v.overlays.has_dialog()));
    ui.press(cx, "escape");
    ui.click(cx, "preferences");
    ui.press(cx, "ctrl-/");
    assert!(ui.read(cx, |v| matches!(v.overlays.dialog(), Some(crate::dialogs::Dialog::Preferences(_)))));
}
