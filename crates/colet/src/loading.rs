//! What the columns are listed from: the listings out for each column, the search's reloads for what
//! Everything reports, and how the search engine answers. Its own entity: Colet says what to list, as a
//! [`Job`], and hears each answer as a [`LoadingEvent`], which tells a late answer from the latest.
use std::{
    collections::{HashMap, HashSet},
    ffi::OsString,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use colet_core::{
    entry::{Entry, Order},
    everything::{PAGE, SearchError},
    folders::ListError,
    paths::{path_key, shown},
    shell::Owner,
    watch::Changes,
};
use colet_state::{ColumnId, Kind};
use gpui_kit::{Context, EventEmitter, Task};

use crate::words;
use crate::{
    app::Colet,
    backend::{Disk, Search, SearchEngine},
    column_order::Orders,
    columns::PAGE_AHEAD,
    home::home_entries,
    notices::Tone,
    search_query::{everything_query, narrowed_query},
    settings::Settings,
    wake::Woken,
};

/// How long what changes is gathered, from the first change told, before it is taken in together.
const GATHER: Duration = Duration::from_millis(200);

/// How long a folder about to be watched waits for its watch before it is listed all the same.
const WATCH_WAIT: Duration = Duration::from_millis(100);

pub struct Loading {
    /// What the search results are asked of.
    search_engine: Arc<dyn SearchEngine>,
    /// What home's places and the folders are listed from.
    disk: Arc<dyn Disk>,
    /// The window a folder's listing asks for a password over.
    owner: Owner,
    last_request: u64,
    /// The columns listed at least once.
    listed: HashSet<ColumnId>,
    /// The latest listing still out for each column.
    pending: HashMap<ColumnId, u64>,
    /// What stops each folder's listing still out.
    cancels: HashMap<ColumnId, Arc<AtomicBool>>,
    pub search_refresh: SearchRefresh,
    engine: Engine,
    /// A search was sent since the last was let go of: Everything watches it until it is.
    searched: bool,
    /// The request of the last search sent or let go of: what the watch on Everything tells is of it.
    search_request: u64,
    /// The answers come and not yet taken: each the latest for its column or one overtaken, which the
    /// columns tell apart by its request, as a search's warning is said even when it went stale. The
    /// engine has taken in what they say of Everything already.
    answers: Vec<(Asked, Listing)>,
}

/// What to list for a column.
pub enum Job {
    /// Home's rows, from the settings as they are and the drives.
    Home(Settings),
    /// A page of the search; narrowed, `whole` is the query without the narrowing, counted along with the
    /// first page.
    Search { search: Search, whole: Option<String> },
    /// A folder, whole, in `sort`.
    Folder { path: PathBuf, sort: Order },
}

/// What a listing was asked for: the column, from where, and the request it went out as.
#[derive(Clone, Copy)]
pub struct Asked {
    pub id: ColumnId,
    pub kind: Kind,
    pub request: u64,
    pub offset: usize,
}

/// What a listing came back with.
pub struct Listed {
    pub entries: Vec<Entry>,
    /// How many in all, loaded or not.
    pub total: usize,
    /// For a search, what to warn of the Everything that answered it, once for each connection to it.
    pub warning: Option<String>,
    /// For a narrowed search's first page, how many it finds without the filter.
    pub whole: Option<usize>,
    /// For a search, the Everything that answered it: the engine takes it in before Colet hears.
    connection: Option<String>,
}

impl Listed {
    /// A listing loaded whole at once, as home's and a folder's are.
    fn all(entries: Vec<Entry>) -> Self {
        Listed { total: entries.len(), entries, connection: None, warning: None, whole: None }
    }
}

pub type Listing = Result<Listed, ListingError>;

/// A column could not be listed. Put in words only as the column takes it in, in the language spoken then.
#[derive(Debug)]
pub enum ListingError {
    Search(SearchError),
    /// A search asked after it came first, and it was not sent.
    Stale,
    Folder(ListError),
}

impl ListingError {
    /// Said as the column, or the status bar for a search, says it.
    pub fn said(&self) -> String {
        match self {
            ListingError::Search(error) => words::search::error(error),
            ListingError::Stale => words::search::stale().into(),
            ListingError::Folder(error) => words::column::list_error(error),
        }
    }
}

pub enum LoadingEvent {
    /// Answers came, to [`take`](Loading::take_answers) without copying what they list.
    Answered,
}

impl EventEmitter<LoadingEvent> for Loading {}

impl Loading {
    pub fn new(search_engine: Arc<dyn SearchEngine>, disk: Arc<dyn Disk>, owner: Owner) -> Self {
        Self {
            search_engine,
            disk,
            owner,
            last_request: 0,
            listed: HashSet::new(),
            pending: HashMap::new(),
            cancels: HashMap::new(),
            search_refresh: SearchRefresh::default(),
            engine: Engine::default(),
            searched: false,
            search_request: 0,
            answers: Vec::new(),
        }
    }

    /// The answers come since last taken, in the order they came.
    pub fn take_answers(&mut self) -> Vec<(Asked, Listing)> {
        std::mem::take(&mut self.answers)
    }

    // ---- The listings: each answer is told apart from those it was overtaken by ----

    /// True the first time `id` is asked about: it is to be listed.
    pub fn first(&mut self, id: ColumnId) -> bool {
        self.listed.insert(id)
    }

    /// A listing of `id` is out.
    pub fn is_loading(&self, id: ColumnId) -> bool {
        self.pending.contains_key(&id)
    }

    /// A listing of `id`, overtaking any still out: its number, to [`run`](Self::run) it by.
    pub fn start(&mut self, id: ColumnId) -> u64 {
        let request = self.next();
        self.pending.insert(id, request);
        request
    }

    /// A request number after every one before it.
    fn next(&mut self) -> u64 {
        self.last_request += 1;
        self.last_request
    }

    /// Lists `job` off the window's thread, as [`start`](Self::start) numbered it, and tells its answer.
    pub fn run(&mut self, asked: Asked, job: Job, cx: &mut Context<Self>) {
        let task: Task<Listing> = match job {
            Job::Home(settings) => {
                let disk = self.disk.clone();
                cx.background_executor().spawn(async move { Ok(Listed::all(home_entries(&settings, disk.roots()))) })
            }
            Job::Search { search, whole } => {
                self.searching(asked.request);
                let search_engine = self.search_engine.clone();
                cx.background_executor().spawn(async move {
                    let found = search_engine.search(search).map_err(ListingError::Search)?;
                    let found = found.ok_or(ListingError::Stale)?;
                    let whole = whole.and_then(|query| search_engine.count(&query).ok());
                    Ok(Listed {
                        entries: found.page.entries,
                        total: found.page.total,
                        connection: found.connection.as_ref().map(words::status::connection),
                        warning: found.warning.as_ref().map(words::search::slow),
                        whole,
                    })
                })
            }
            Job::Folder { path, sort } => {
                let (cancelled, owner, disk) = (self.cancel_before(asked.id), self.owner, self.disk.clone());
                cx.background_executor().spawn(async move {
                    let entries = disk.list(&path, sort, &cancelled, owner).map_err(ListingError::Folder)?;
                    Ok(Listed::all(entries))
                })
            }
        };
        cx.spawn(async move |this, cx| {
            let listing = task.await;
            this.update(cx, |this, cx| this.listed(asked, listing, cx)).ok();
        })
        .detach();
    }

    /// The answer to `asked` came: the engine takes in what it says of Everything, and Colet hears it.
    fn listed(&mut self, asked: Asked, mut listing: Listing, cx: &mut Context<Self>) {
        let current = self.answered(asked.id, asked.request);
        match &mut listing {
            Ok(listed) => self.search_answered(listed.connection.take(), current),
            Err(error) if asked.kind == Kind::Search && current => self.search_failed(error.said()),
            Err(_) => {}
        }
        self.answers.push((asked, listing));
        cx.emit(LoadingEvent::Answered);
        cx.notify();
    }

    /// What stops the folder listing of `id` just started; the one before it is stopped.
    fn cancel_before(&mut self, id: ColumnId) -> Arc<AtomicBool> {
        let cancelled = Arc::new(AtomicBool::new(false));
        if let Some(previous) = self.cancels.insert(id, cancelled.clone()) {
            previous.store(true, Ordering::Relaxed);
        }
        cancelled
    }

    /// The answer to `request` came: true when it is the latest for `id`, which is then no longer out.
    fn answered(&mut self, id: ColumnId, request: u64) -> bool {
        let current = self.pending.get(&id) == Some(&request);
        if current {
            self.pending.remove(&id);
        }
        current
    }

    /// Only the columns `live` holds: a column gone stops its listing, and a late answer finds no column
    /// and is dropped.
    pub fn keep(&mut self, live: &HashSet<ColumnId>) {
        self.cancels.retain(|id, cancelled| {
            let keep = live.contains(id);
            if !keep {
                cancelled.store(true, Ordering::Relaxed);
            }
            keep
        });
        self.listed.retain(|id| live.contains(id));
        self.pending.retain(|id, _| live.contains(id));
    }

    /// Lets go of every listing still out and the search's reload waiting, as another tab comes to the
    /// front.
    pub fn let_go(&mut self) {
        self.keep(&HashSet::new());
        self.search_refresh.cancel();
    }

    // ---- The search engine ----

    pub fn engine(&self) -> &Engine {
        &self.engine
    }

    /// A search is on its way as `request`: connecting, unless already connected.
    fn searching(&mut self, request: u64) {
        self.searched = true;
        self.search_request = request;
        if !matches!(self.engine, Engine::Connected(_)) {
            self.engine = Engine::Connecting;
        }
    }

    /// No search is in front: Everything stops watching the last one sent, and a search asked before
    /// this is not run. It comes back with the next.
    pub fn stop_searching(&mut self, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.searched) {
            return;
        }
        let request = self.next();
        self.search_request = request;
        let search_engine = self.search_engine.clone();
        cx.background_executor().spawn(async move { search_engine.stop_search(request) }).detach();
    }

    /// A search answered through `connection`, `current` when it is the latest for its column: one left
    /// behind still ends the wait for the connection.
    fn search_answered(&mut self, connection: Option<String>, current: bool) {
        if let Some(name) = connection.filter(|_| current || matches!(self.engine, Engine::Connecting)) {
            self.engine = Engine::Connected(name);
        }
    }

    /// Which search the watch on Everything is of: a number that changes with each sent or let go of.
    pub fn search_request(&self) -> u64 {
        self.search_request
    }

    /// The search engine could not be reached, or stopped answering.
    pub fn search_failed(&mut self, error: String) {
        self.engine = Engine::Failed(error);
    }
}

/// Whether a search has reached Everything; unknown until one has, since home needs none.
#[derive(Clone, Default)]
pub enum Engine {
    #[default]
    Unknown,
    /// A search is on its way while not connected, and may wait out a busy Everything.
    Connecting,
    Connected(String),
    Failed(String),
}

impl Engine {
    /// What the status bar shows, and what it says in full.
    pub fn describe(&self) -> (String, String) {
        match self {
            Engine::Unknown => (words::status::engine_unknown().into(), words::status::engine_unknown_tip().into()),
            Engine::Connecting => (words::status::engine_connecting().into(), words::status::engine_connecting_tip().into()),
            Engine::Connected(name) => (name.clone(), words::status::engine_connected(name)),
            Engine::Failed(error) => (words::status::engine_failed().into(), error.clone()),
        }
    }
}

/// Reloads of the search for the changes Everything reports: one waiting at a time, and at most one every
/// couple of seconds.
#[derive(Default)]
pub struct SearchRefresh {
    /// The reload waiting, by its number; none when none is.
    waiting: Option<u64>,
    /// The number the next reload to wait takes.
    next: u64,
    /// When the last one went.
    last: Option<Instant>,
}

impl SearchRefresh {
    const EVERY: Duration = Duration::from_secs(2);

    /// A reload is to wait its turn: its number and how long until it may go, or none when one is already
    /// waiting.
    pub fn wait(&mut self) -> Option<(u64, Duration)> {
        if self.waiting.is_some() {
            return None;
        }
        let reload = self.next;
        self.next += 1;
        self.waiting = Some(reload);
        Some((reload, self.last.map_or(Duration::ZERO, |at| Self::EVERY.saturating_sub(at.elapsed()))))
    }

    /// Whether `reload` is still the one waiting: one cancelled since, as another tab came to the front,
    /// is not to go, even with another waiting after it.
    pub fn is_waiting(&self, reload: u64) -> bool {
        self.waiting == Some(reload)
    }

    /// The reload waiting went now.
    pub fn went(&mut self) {
        self.waiting = None;
        self.last = Some(Instant::now());
    }

    /// The reload waiting is no longer to go.
    pub fn cancel(&mut self) {
        self.waiting = None;
    }
}

/// How many of the `loaded` results a search reads again from the first: the `in_sight` rows and a little
/// past them, and up to `last_kept`, the last row picked or holding the keys, in whole pages. What it had
/// loaded below them is let go of and read again as the list nears its end, so a change Everything reports
/// does not read thousands over.
pub fn reread_count(loaded: usize, last_kept: Option<usize>, in_sight: usize) -> usize {
    // Room for results that come in above the last kept row, so it is not pushed past the end.
    let needed = in_sight.max(last_kept.map_or(0, |at| at + 1)) + PAGE_AHEAD;
    needed.div_ceil(PAGE).max(1).saturating_mul(PAGE).min(PAGE.max(loaded))
}

// ---- What Colet does with them: asks for the listings, takes their answers, and follows the watches ----

impl Colet {
    /// Lists the column `id` from `offset` on; `quiet` keeps what it shows meanwhile.
    pub fn load(&mut self, id: ColumnId, offset: usize, quiet: bool, cx: &mut Context<Self>) {
        let Some(index) = self.front.read(cx).state.index_of(id) else { return };
        if offset > 0 && self.loading.read(cx).is_loading(id) {
            return;
        }
        let request = self.loading.update(cx, |loading, _| loading.start(id));
        self.front.update(cx, |front, _| front.state.load(id, request, quiet));
        let c = &self.front.read(cx).state.columns[index];
        let sort = self.front.read(cx).state.order_of(c, self.stored.sorts());
        let job = match c.kind {
            Kind::Home => Job::Home(self.stored.settings().clone()),
            Kind::Search => {
                let filter = self.front.read(cx).state.search_filter.as_deref().and_then(|name| self.stored.settings().filter_query(name));
                let whole = everything_query(&self.front.read(cx).state.query, filter);
                // Narrowed, the search is counted without it too, along with the first page.
                let (query, whole) = match &c.narrow {
                    Some(filter) => (narrowed_query(&whole, filter.text()), (offset == 0).then_some(whole)),
                    None => (whole, None),
                };
                // A refresh reloads the pages in sight and those the picked rows and the keys are on, so
                // they stay; the rest load again as the list nears its end.
                let count = if offset > 0 {
                    PAGE
                } else {
                    let in_sight = self.front.read(cx).scrolls.rows.rows_in_sight(id).unwrap_or(0);
                    let keep: HashSet<&Path> = c.selected.iter().chain(&c.focused).chain(&c.highlight).map(PathBuf::as_path).collect();
                    let last_kept = c.entries.iter().rposition(|e| keep.contains(e.path.as_path()));
                    reread_count(c.entries.len(), last_kept, in_sight)
                };
                Job::Search { search: Search { query, sort, offset, count, refresh: offset == 0, request }, whole }
            }
            Kind::Folder => Job::Folder { path: c.path.clone(), sort },
        };
        let asked = Asked { id, kind: c.kind, request, offset };
        self.loading.update(cx, |loading, cx| loading.run(asked, job, cx));
    }

    /// What the listings tell.
    pub(crate) fn on_loading_event(&mut self, event: &LoadingEvent, cx: &mut Context<Self>) {
        match event {
            LoadingEvent::Answered => {
                for (asked, listing) in self.loading.update(cx, |loading, _| loading.take_answers()) {
                    self.listed(asked, listing, cx);
                }
            }
        }
    }

    /// The answer to `asked` came.
    fn listed(&mut self, asked: Asked, listing: Listing, cx: &mut Context<Self>) {
        let Asked { id, request, offset, .. } = asked;
        let columns = self.front.read(cx).state.column_ids();
        match listing {
            Ok(Listed { entries, total, warning, whole, .. }) => {
                // Told even of a search gone stale: it is the connection's, said once.
                if let Some(warning) = warning {
                    self.notify(warning, Tone::Warning, cx);
                }
                if let Some(whole) = whole {
                    self.front.update(cx, |front, _| front.state.counted(id, request, whole));
                }
                self.front
                    .update(cx, |front, cx| front.state.page(id, request, entries, total, offset, self.operations.read(cx).departed()));
                self.front.update(cx, |front, _| front.placed(id, request));
                // What the listing showed held in another case than the disk's, as a favorite kept from
                // before a rename elsewhere, is kept in the disk's from now on.
                for (from, to) in self.front.update(cx, |front, _| front.state.take_respelled()) {
                    self.follow_move(&from, &to, cx);
                }
            }
            Err(error) => self.front.update(cx, |front, _| front.state.error(id, request, error.said())),
        }
        // An answer comes in its own time, often to a reload no one asked for: the columns stay where they
        // are scrolled, unless it opened or closed one of them.
        if self.front.read(cx).state.column_ids() == columns { self.changed_in_place(cx) } else { self.changed(cx) }
    }

    /// The tab come to the front lists all its columns again: what it showed stays meanwhile, and what it
    /// never listed shows as loading. What the tab before it still had out is let go of. Its folders are
    /// watched again first, and listed once watched.
    pub(crate) fn relist(&mut self, cx: &mut Context<Self>) {
        let columns: Vec<(ColumnId, bool)> = self.front.read(cx).state.columns.iter().map(|c| (c.id, c.request != 0)).collect();
        self.loading.update(cx, |loading, _| {
            loading.let_go();
            for (id, _) in &columns {
                loading.first(*id);
            }
        });
        self.watch_then_list(columns, cx);
    }

    /// Reloads every column, keeping what each shows meanwhile.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<ColumnId> = self.front.read(cx).state.columns.iter().map(|c| c.id).collect();
        for id in ids {
            self.load(id, 0, true, cx);
        }
        cx.notify();
    }

    /// The search results load their next page once the list nears its end.
    pub fn more(&mut self, id: ColumnId, cx: &mut Context<Self>) {
        let Some(index) = self.front.read(cx).state.index_of(id) else { return };
        if let Some(offset) = self.front.read(cx).state.columns[index].next_page() {
            self.load(id, offset, true, cx);
        }
    }

    // ---- Watching ----

    /// Watches the folders the columns could read, one level deep, as [`Watching::set`] does; a server's
    /// shares, which no change tells of, are read again with F5 only.
    ///
    /// [`Watching::set`]: crate::watching::Watching::set
    pub(crate) fn watch(&mut self, cx: &mut Context<Self>) -> Option<mpsc::Receiver<Vec<PathBuf>>> {
        let paths: Vec<PathBuf> = self
            .front
            .read(cx)
            .state
            .columns
            .iter()
            .filter(|c| c.kind == Kind::Folder && c.error.is_none() && !colet_core::paths::is_server(&c.path))
            .map(|c| c.path.clone())
            .collect();
        self.watching.set(paths, &self.wake).unwrap_or_else(|error| {
            self.notify(words::window::cannot_start_watching(&error), Tone::Error, cx);
            None
        })
    }

    /// Watches as [`watch`](Self::watch) does, then lists `columns`, each with whether it keeps what it
    /// shows meanwhile. A folder to be watched is listed once its watch began, which tells of whatever
    /// changes after: listed once, not before and again after. A watch slower than [`WATCH_WAIT`], as a
    /// share's may be, lets it be listed first, and again once watched, for what changed in between. A
    /// folder newly watched that was listed before, as one watched again after an operation, is listed
    /// again too.
    pub(crate) fn watch_then_list(&mut self, columns: Vec<(ColumnId, bool)>, cx: &mut Context<Self>) {
        let told = self.watch(cx);
        let (waiting, now): (Vec<_>, Vec<_>) = columns.into_iter().partition(|(id, _)| {
            told.is_some()
                && self.front.read(cx).state.index_of(*id).is_some_and(|i| {
                    let c = &self.front.read(cx).state.columns[i];
                    c.kind == Kind::Folder && self.watching.watches(&c.path)
                })
        });
        for (id, quiet) in now {
            self.load(id, 0, quiet, cx);
        }
        let Some(told) = told else { return };
        let watched = cx.background_executor().spawn(async move {
            match told.recv_timeout(WATCH_WAIT) {
                Ok(fresh) => Ok(fresh),
                Err(mpsc::RecvTimeoutError::Timeout) => Err(Some(told)),
                Err(mpsc::RecvTimeoutError::Disconnected) => Err(None),
            }
        });
        cx.spawn(async move |this, cx| {
            let late = match watched.await {
                Ok(fresh) => {
                    this.update(cx, |this, cx| this.list_once_watched(&waiting, &fresh, cx)).ok();
                    return;
                }
                Err(late) => late,
            };
            this.update(cx, |this, cx| {
                for &(id, quiet) in &waiting {
                    this.load(id, 0, quiet, cx);
                }
            })
            .ok();
            let Some(told) = late else { return };
            let fresh = cx.background_executor().spawn(async move { told.recv().unwrap_or_default() }).await;
            this.update(cx, |this, cx| this.list_folders_again(&fresh, &HashSet::new(), cx)).ok();
        })
        .detach();
    }

    /// The watch began on the folders `waiting` to be listed, and on `fresh`: those listed before it did
    /// are listed again, for what changed unseen.
    fn list_once_watched(&mut self, waiting: &[(ColumnId, bool)], fresh: &[PathBuf], cx: &mut Context<Self>) {
        for &(id, quiet) in waiting {
            self.load(id, 0, quiet, cx);
        }
        let listed: HashSet<ColumnId> = waiting.iter().map(|&(id, _)| id).collect();
        self.list_folders_again(fresh, &listed, cx);
    }

    /// Lists again quietly the folder columns showing one of `folders`, but those `except` holds.
    fn list_folders_again(&mut self, folders: &[PathBuf], except: &HashSet<ColumnId>, cx: &mut Context<Self>) {
        let folders: HashSet<OsString> = folders.iter().map(|path| path_key(path)).collect();
        let ids: Vec<ColumnId> = self
            .front
            .read(cx)
            .state
            .columns
            .iter()
            .filter(|c| c.kind == Kind::Folder && !except.contains(&c.id) && folders.contains(&path_key(&c.path)))
            .map(|c| c.id)
            .collect();
        for id in ids {
            self.load(id, 0, true, cx);
        }
    }

    /// The tab in front searches no more, as another without a search came to the front, or its search
    /// was cleared or closed: Everything stops watching the last search. It comes back with the next.
    pub(crate) fn stop_search_out_of_sight(&mut self, cx: &mut Context<Self>) {
        if self.front.read(cx).state.searches() {
            return;
        }
        self.loading.update(cx, |loading, cx| loading.stop_searching(cx));
    }

    /// Says which folders the watcher could list but not watch, each once.
    fn take_missed(&mut self, cx: &mut Context<Self>) {
        let fresh = self.watching.take_missed();
        if !fresh.is_empty() {
            let names = words::quoted_list(fresh.iter().map(|p| shown(colet_core::paths::folder_name(p))));
            self.notify(words::window::cannot_watch(names), Tone::Error, cx);
        }
    }

    /// Takes in what changed whenever `woken` is told, and sleeps in between: folder changes reload the
    /// columns showing them, and what the watch on Everything heard of the results. What comes within
    /// [`GATHER`] of the first is taken in with it, so a burst reloads once.
    pub(crate) fn listen(&mut self, woken: Woken, cx: &mut Context<Self>) {
        let changed = self.watching.changed.clone();
        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            // Asked again without being told, while a search held the watch on it.
            let mut ask_again = false;
            loop {
                if !ask_again && !woken.told().await {
                    return;
                }
                cx.background_executor().timer(GATHER).await;
                if this.update(cx, |this, cx| this.take_changes(cx)).is_err() {
                    return;
                }
                let batch = changed.lock().unwrap_or_else(|e| e.into_inner()).take();
                if batch != Changes::Nothing && this.update(cx, |this, cx| this.files_changed(batch, cx)).is_err() {
                    return;
                }
                let Ok(asked) = this.update(cx, |this, cx| this.loading.read(cx).search_request()) else {
                    return;
                };
                let backend = backend.clone();
                let result = cx.background_executor().spawn(async move { backend.search_changed() }).await;
                ask_again = matches!(result, Ok(None));
                let alive = this
                    .update(cx, |this, cx| match result {
                        Ok(Some(true)) => this.search_changed(cx),
                        Ok(Some(false) | None) => {}
                        // Heard of a search no longer in front, as it was let go of, or of one another was
                        // sent after while it was asked: the next search connects afresh if it must, and
                        // says itself what failed.
                        Err(_) if !this.front.read(cx).state.searches() || this.loading.read(cx).search_request() != asked => {}
                        Err(error) => {
                            let error = words::search::error(&error);
                            this.loading.update(cx, |loading, cx| {
                                loading.search_failed(error.clone());
                                cx.notify();
                            });
                            this.notify(error, Tone::Error, cx);
                        }
                    })
                    .is_ok();
                if !alive {
                    return;
                }
            }
        })
        .detach();
    }

    /// The folders that went unwatched, how the running operation's items ended so far, and what the
    /// clipboard now holds.
    fn take_changes(&mut self, cx: &mut Context<Self>) {
        self.take_missed(cx);
        self.operations.update(cx, |operations, cx| operations.take_changes(cx));
    }

    /// Reloads the folder columns whose listings changed.
    fn files_changed(&mut self, changes: Changes, cx: &mut Context<Self>) {
        let paths = match changes {
            Changes::Nothing => return,
            Changes::Paths(paths) => paths,
            Changes::All => {
                self.refresh(cx);
                return;
            }
        };
        let paths: Vec<PathBuf> = paths.into_iter().collect();
        self.list_folders_again(&paths, &HashSet::new(), cx);
    }

    /// A busy disk reports changes each second: the first reloads at once, then at most one every couple
    /// of seconds. One met by a reload in flight waits for it, as it may have read the results before.
    fn search_changed(&mut self, cx: &mut Context<Self>) {
        let Some((reload, wait)) = self.loading.update(cx, |loading, _| loading.search_refresh.wait()) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            loop {
                let busy = this
                    .update(cx, |this, cx| {
                        // Cancelled while it waited: the search in front now is another tab's, read afresh
                        // as it came to the front.
                        if !this.loading.read(cx).search_refresh.is_waiting(reload) {
                            return false;
                        }
                        let Some(search) = this.front.read(cx).state.columns.iter().find(|c| c.kind == Kind::Search).map(|c| c.id) else {
                            this.loading.update(cx, |loading, _| loading.search_refresh.cancel());
                            return false;
                        };
                        if this.loading.read(cx).is_loading(search) {
                            return true;
                        }
                        this.loading.update(cx, |loading, _| loading.search_refresh.went());
                        this.load(search, 0, true, cx);
                        false
                    })
                    .unwrap_or(false);
                if !busy {
                    return;
                }
                cx.background_executor().timer(Duration::from_millis(200)).await;
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reload_cancelled_while_it_waits_stays_cancelled_with_another_waiting() {
        let mut refresh = SearchRefresh::default();
        let (first, wait) = refresh.wait().unwrap();
        assert_eq!(wait, Duration::ZERO);
        assert!(refresh.wait().is_none());
        refresh.cancel();
        let (second, _) = refresh.wait().unwrap();
        assert!(!refresh.is_waiting(first));
        assert!(refresh.is_waiting(second));
        refresh.went();
        assert!(!refresh.is_waiting(second));
        // The next waits out the rest of the couple of seconds.
        assert!(refresh.wait().unwrap().1 > Duration::from_secs(1));
    }

    #[test]
    fn rereads_only_the_pages_in_sight_or_picked() {
        let loaded = PAGE * 20;
        // At the top: one page, however many were loaded.
        assert_eq!(reread_count(loaded, None, 30), PAGE);
        // Scrolled near a page's end: the next is read too, for what comes in above.
        assert_eq!(reread_count(loaded, None, PAGE * 3 - 10), PAGE * 4);
        // A row picked far down keeps every page up to it.
        assert_eq!(reread_count(loaded, Some(PAGE * 12), 30), PAGE * 13);
        // Never more than was loaded, and never less than a page.
        assert_eq!(reread_count(loaded, None, PAGE * 40), loaded);
        assert_eq!(reread_count(10, None, 0), PAGE);
    }
}
