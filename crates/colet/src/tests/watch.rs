//! Reloading what changes on disk or in Everything, and letting go of what an operation moves.
use super::*;
use colet_core::everything::PAGE;

#[gpui_kit::test]
fn reloads_only_the_folders_a_change_names(cx: &mut TestAppContext) {
    let fake = Arc::new(Fake {
        roots: vec![Entry::folder(r"D:\", "D:")],
        ..Fake::default().with_folders(&[(r"D:\", vec![folder(r"D:\a")]), (r"D:\a", vec![file(r"D:\a\x.txt")])])
    });
    let ui = open(cx, fake.clone());
    ui.click(cx, row(r"D:\"));
    ui.press(cx, "right");
    assert_eq!(ui.read(cx, |v| v.front.state.columns.len()), 3);
    fake.lists.lock().unwrap().clear();
    fake.folders.lock().unwrap().get_mut(r"D:\a").unwrap().push(file(r"D:\a\new.txt"));
    ui.folders_changed(cx, Changes::Paths(HashSet::from([PathBuf::from(r"D:\a")])));
    settle(cx);
    assert_eq!(*fake.lists.lock().unwrap(), [r"D:\a"]);
    assert_eq!(ui.read(cx, |v| v.front.state.columns[2].entries.len()), 2);
    // Any change, unnamed, reloads them all.
    ui.folders_changed(cx, Changes::All);
    settle(cx);
    let lists: HashSet<String> = fake.lists.lock().unwrap().iter().cloned().collect();
    assert!(lists.contains(r"D:\") && lists.contains(r"D:\a"), "{lists:?}");
}

/// A folder on disk that nothing changes while the tests run, nor its parent, which the watcher watches
/// too. A folder just made would not do: Windows sets the times of what holds it a moment later, and the
/// watcher would tell of it from its own thread in the middle of the test.
fn still_folder() -> String {
    concat!(env!("CARGO_MANIFEST_DIR"), r"\src\tests").to_owned()
}

#[gpui_kit::test]
fn lists_a_folder_once_its_watch_began_rather_than_before_and_again(cx: &mut TestAppContext) {
    // A folder on disk, which the watcher watches, beside one it cannot.
    let real = still_folder();
    let gone = r"Q:\not-there";
    let fake = Arc::new(Fake {
        roots: vec![Entry::folder(&real, "real"), Entry::folder(gone, "gone")],
        ..Fake::default().with_folders(&[(&real, vec![]), (gone, vec![])])
    });
    let ui = open(cx, fake.clone());
    ui.click(cx, row(real.as_str()));
    settle(cx);
    // Listed once watched, which tells of whatever changes after: once, not before and again after.
    assert_eq!(listings_of(&fake, &real), 1);
    ui.click(cx, row(gone));
    settle(cx);
    assert_eq!(listings_of(&fake, gone), 1);
}

#[gpui_kit::test]
fn lists_a_tab_s_folder_once_as_it_comes_back_to_the_front(cx: &mut TestAppContext) {
    let real = still_folder();
    let fake = Arc::new(Fake { roots: vec![Entry::folder(&real, "real")], ..Fake::default().with_folders(&[(&real, vec![])]) });
    let ui = open(cx, fake.clone());
    ui.click(cx, row(real.as_str()));
    settle(cx);
    ui.press(cx, "ctrl-t");
    let before = listings_of(&fake, &real);
    // Watched again as it comes to the front, and listed once that is done.
    ui.press(cx, "ctrl-tab");
    settle(cx);
    assert_eq!(listings_of(&fake, &real), before + 1);
}

#[gpui_kit::test]
fn shows_a_folder_read_again_before_its_first_listing_came_as_loading_not_empty(cx: &mut TestAppContext) {
    let fake =
        Arc::new(Fake { roots: vec![Entry::folder(r"D:\", "D:")], ..Fake::default().with_folders(&[(r"D:\", vec![file(r"D:\a.txt")])]) });
    let ui = open(cx, fake.clone());
    // Opened, and read again as the watch on it begins, before the first listing answers.
    ui.act(cx, |window, cx| window.click(row(r"D:\"), cx));
    let id = ui.read(cx, |v| v.front.state.columns[1].id);
    ui.view.update(cx, |v, cx| v.load(id, 0, true, cx));
    assert!(ui.read(cx, |v| v.front.state.columns[1].unread()));
    settle(cx);
    assert_eq!(ui.read(cx, |v| (v.front.state.columns[1].loading, v.front.state.columns[1].entries.len())), (false, 1));
}

#[gpui_kit::test]
fn keeps_saying_why_a_folder_could_not_be_listed_while_it_is_read_again(cx: &mut TestAppContext) {
    let fake = Arc::new(Fake { roots: vec![Entry::folder(r"Q:\", "Q:")], ..Fake::default() });
    let ui = open(cx, fake.clone());
    ui.click(cx, row(r"Q:\"));
    assert!(ui.read(cx, |v| v.front.state.columns[1].error.is_some()));
    // F5 keeps what it shows until the answer comes: the error, not an empty folder.
    ui.view.update(cx, |v, cx| v.refresh(cx));
    assert!(ui.read(cx, |v| v.front.state.columns[1].error.is_some()));
    fake.add(Path::new(r"Q:\"), file(r"Q:\a.txt"));
    settle(cx);
    assert_eq!(ui.read(cx, |v| (v.front.state.columns[1].error.is_some(), v.front.state.columns[1].entries.len())), (false, 1));
}

#[gpui_kit::test]
fn reloads_the_results_when_everything_says_they_changed(cx: &mut TestAppContext) {
    let fake = Arc::new(Fake::default().with_results(vec![file(r"D:\x.txt")]));
    let ui = open(cx, fake.clone());
    ui.input(cx, "x");
    let before = fake.queries().len();
    fake.results.lock().unwrap().push(file(r"D:\x2.txt"));
    fake.hear_change();
    for _ in 0..4 {
        settle(cx);
    }
    assert_eq!(fake.queries().len(), before + 1);
    assert_eq!(ui.read(cx, |v| v.front.state.columns[1].entries.len()), 2);
}

#[test]
fn lets_go_of_the_folders_at_or_inside_what_an_operation_moves() {
    let folders: Vec<PathBuf> = [r"D:\", r"D:\work", r"D:\work\a", r"D:\work\a\b", r"D:\work\ab"].into_iter().map(PathBuf::from).collect();
    let released = HashSet::from([colet_core::paths::path_key(Path::new(r"d:\WORK\a"))]);
    assert_eq!(texts(&crate::watching::kept_watching(folders.clone(), &released)), [r"D:\", r"D:\work", r"D:\work\ab"]);
    assert_eq!(crate::watching::kept_watching(folders.clone(), &HashSet::new()), folders);
}

#[gpui_kit::test]
fn watches_again_once_an_operation_ends(cx: &mut TestAppContext) {
    let (_, ui) = in_work(cx);
    ui.press(cx, "delete");
    assert!(ui.read_app(cx, |v, app| !v.operations.read(app).is_running() && v.watching.released.is_empty()));
}

#[gpui_kit::test]
fn refreshes_the_pages_in_sight_and_picked_after_a_change_overtaken_by_pagination(cx: &mut TestAppContext) {
    let fake = Arc::new(Fake::default().with_results((0..1211).map(|i| file(&format!(r"D:\{i:04}.txt"))).collect()));
    let ui = open(cx, fake.clone());
    ui.input(cx, "fixture");
    let id = ui.read(cx, |v| v.front.state.columns[1].id);
    ui.view.update(cx, |v, cx| {
        v.front.update(cx, |front, _| {
            let c = &mut front.state.columns[1];
            c.selected = vec![r"D:\0400.txt".into()].into();
            c.focused = c.selected.first().cloned();
        })
    });
    fake.results.lock().unwrap().remove(0);
    fake.hear_change();
    ui.view.update(cx, |v, cx| v.more(id, cx));
    for _ in 0..4 {
        settle(cx);
    }
    let paths = ui.read(cx, |v| v.front.state.columns[1].entries.iter().map(|e| text(&e.path)).collect::<Vec<_>>());
    assert!(!paths.contains(&r"D:\0000.txt".into()));
    assert_eq!(ui.selected(cx, 1), [r"D:\0400.txt"]);
    // The page the pick is on is read again, not the one loaded past it, which loads as the list nears it.
    assert_eq!(paths.len(), PAGE);
    assert_eq!(ui.read(cx, |v| v.front.state.columns[1].total), 1210);
    // A pick further down keeps every page up to it.
    ui.view.update(cx, |v, cx| {
        v.more(id, cx);
    });
    settle(cx);
    ui.view.update(cx, |v, cx| {
        v.front.update(cx, |front, _| {
            let c = &mut front.state.columns[1];
            c.selected = vec![r"D:\0700.txt".into()].into();
            c.focused = c.selected.first().cloned();
        })
    });
    fake.hear_change();
    for _ in 0..4 {
        settle(cx);
    }
    assert_eq!(ui.read(cx, |v| v.front.state.columns[1].entries.len()), PAGE * 2);
    assert_eq!(ui.selected(cx, 1), [r"D:\0700.txt"]);
}

#[gpui_kit::test]
fn sleeps_until_something_tells_it_of_a_change(cx: &mut TestAppContext) {
    let fake = Arc::new(Fake::default().with_results(vec![file(r"D:\x.txt")]));
    let ui = open(cx, fake.clone());
    ui.input(cx, "x");
    settle(cx);
    let asked = || fake.asked_changed.load(Ordering::Relaxed);
    let before = asked();
    // Nothing changes: nothing is asked, however long it sits.
    for _ in 0..8 {
        settle(cx);
    }
    assert_eq!(asked(), before);
    // The watch on the search tells: it is asked, and the results read again.
    let searched = fake.queries().len();
    fake.results.lock().unwrap().push(file(r"D:\x2.txt"));
    fake.hear_change();
    settle(cx);
    assert!(asked() > before);
    assert_eq!(fake.queries().len(), searched + 1);
}
