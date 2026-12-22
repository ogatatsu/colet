//! Naming a new folder, or an item renamed: the dialog that asks, and whether the folder has the name
//! already, asked off the UI thread.
//!
//! [`NameDialog`] owns the field, what is wrong with the name in it, and the asking of the folder. The name
//! it settles on is told as the request to send through [`DialogEvent::Keep`]; Colet closes the dialog and
//! runs it.
use super::*;
use crate::dialogs::{DialogEvent, DialogLook, right_press_menu};
use crate::words;

impl Colet {
    /// F2: a rename, or for a saved search or favorite in home, its edit.
    pub fn ask_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (picked, reasons, entries) = (self.picked(cx), self.reasons(cx), self.picked_entries(cx));
        let at_home = self.action_column(cx).is_some_and(|c| c.kind == ColumnKind::Home);
        self.take_menu();
        if let [path] = picked.as_slice() {
            if HomeKey::of(path).is_search() {
                self.open_edit(path, window, cx);
                return;
            }
            if at_home && self.stored.settings().is_favorite(path) {
                self.open_favorite_edit(path, window, cx);
                return;
            }
        }
        if picked.is_empty() {
            return;
        }
        if let Some(reason) = reasons.rename {
            self.refuse(words::rename(), reason, cx);
            return;
        }
        let Some(entry) = entries.into_iter().next() else { return };
        // Like Explorer, the extension stays out of the selection.
        let end = if entry.directory { entry.name.len() } else { entry.name.rfind('.').filter(|&d| d > 0).unwrap_or(entry.name.len()) };
        let request = Request { kind: Kind::Rename, paths: vec![entry.path], destination: PathBuf::new(), name: entry.name };
        self.ask_name(request, end, window, cx);
    }

    pub fn ask_new_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.take_menu();
        if let Some(reason) = self.reasons(cx).paste {
            self.refuse(words::new_folder(), reason, cx);
            return;
        }
        let destination = self.destination(cx).unwrap_or_default();
        let name = words::ops::new_folder_name().to_owned();
        let end = name.len();
        self.ask_name(Request { kind: Kind::NewFolder, paths: Vec::new(), destination, name }, end, window, cx);
    }

    /// The name dialog for `request`, starting from its name with the first `select_end` bytes selected. The
    /// name settled on closes it, and is sent.
    pub(super) fn ask_name(&mut self, request: Request, select_end: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.begin_dialog(window, cx);
        let backend = self.backend.clone();
        let dialog = cx.new(|cx| NameDialog::new(request, select_end, backend, window, cx));
        self.open_own_dialog(
            dialog,
            Dialog::Name,
            |this, request, _, window, cx| {
                let request = request.clone();
                this.close_dialog(window, cx);
                this.run(request, cx);
            },
            window,
            cx,
        );
    }
}

/// A new folder's name, or an item's new name.
pub struct NameDialog {
    /// What is sent, by the name the dialog settles on.
    request: Request,
    input: Entity<InputState>,
    /// The name was pressed to be sent while it still lacked something; typing lets go of it.
    tried: bool,
    /// The name tried last that the rename's folder already has.
    taken: Option<String>,
    /// The name tried whose folder is being asked, off the UI thread, whether it has it already; typing lets
    /// go of it.
    checking: Option<String>,
    backend: backend::Shared,
    _field: Subscription,
}

impl EventEmitter<DialogEvent<Request>> for NameDialog {}

impl NameDialog {
    /// Asks the name for `request`, starting from its name with the first `select_end` bytes selected; the
    /// keys go to the field.
    pub fn new(request: Request, select_end: usize, backend: backend::Shared, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(request.name.clone()));
        let field = cx.subscribe_in(&input, window, |this: &mut Self, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => this.submit(window, cx),
            InputEvent::Change => {
                this.tried = false;
                // The answer on its way is about a name no longer there.
                this.checking = None;
                cx.notify();
            }
            InputEvent::Focus | InputEvent::Blur => cx.notify(),
        });
        cx.palette().style_input(&input, cx);
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.set_selected_range(0..select_end, cx);
        });
        Self { request, input, tried: false, taken: None, checking: None, backend, _field: field }
    }

    /// What is sent, by the name the dialog settles on.
    #[cfg(test)]
    pub fn request(&self) -> &Request {
        &self.request
    }

    pub fn input(&self) -> &Entity<InputState> {
        &self.input
    }

    /// The name the folder is being asked about, if one is.
    #[cfg(test)]
    pub fn checking(&self) -> Option<&str> {
        self.checking.as_deref()
    }

    /// Why the name in the dialog cannot be used, as it stands.
    pub fn problem(&self, cx: &App) -> Option<&'static str> {
        let name = self.input.read(cx).value();
        colet_core::operations::name_problem(&name, self.tried).map(words::ops::name_problem).or(self
            .taken
            .as_deref()
            .filter(|&taken| taken == name.as_ref())
            .map(|_| words::ops::name_taken()))
    }

    /// Enter, or the dialog's button: sends the name, unless it is wrong or the folder has it already.
    pub fn submit(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let name = self.input.read(cx).value().to_string();
        // Pressed again while the folder is asked about this very name: the answer sends it.
        if name.trim().is_empty() || self.checking.as_deref() == Some(name.as_str()) {
            return;
        }
        let request = &self.request;
        // Like Explorer, an unchanged name just closes the dialog: one that is not all text, as it was
        // shown, too, rather than renamed to what stood in for what is not.
        if request.kind == Kind::Rename && request.paths.first().is_some_and(|p| shown(folder_name(p)) == name) {
            cx.emit(DialogEvent::Close);
            return;
        }
        // Say what the name still lacks rather than send it.
        if colet_core::operations::name_problem(&name, true).is_some() {
            self.tried = true;
            cx.notify();
            return;
        }
        // Nor a name its folder already has, unless it is the item's own in another case. The folder is asked
        // off the UI thread, as a share can keep it waiting; the dialog stays up until it answers.
        if request.kind == Kind::Rename
            && let Some(path) = request.paths.first()
            && shown(folder_name(path)).to_lowercase() != name.to_lowercase()
            && let Some(parent) = parent_folder(path)
        {
            let target = child(parent, &name);
            self.checking = Some(name.clone());
            let backend = self.backend.clone();
            // Taken only when found: one that could not be told is sent, and the shell says what it finds.
            let asked =
                cx.background_executor().spawn(async move { matches!(backend.path_kind(&target), PathKind::Folder | PathKind::File) });
            // Closed before it answers, the dialog hears nothing.
            cx.spawn(async move |this, cx| {
                let exists = asked.await;
                this.update(cx, |this, cx| this.checked(name, exists, cx)).ok();
            })
            .detach();
            cx.notify();
            return;
        }
        self.send(name, cx);
    }

    /// The folder answered whether it has `name`: taken, the dialog says so; free, it is sent. Only while the
    /// dialog still waits on that name: typed on since, the answer is about nothing shown.
    fn checked(&mut self, name: String, exists: bool, cx: &mut Context<Self>) {
        if self.checking.as_deref() != Some(name.as_str()) {
            return;
        }
        self.checking = None;
        if exists {
            self.taken = Some(name);
            cx.notify();
            return;
        }
        self.send(name, cx);
    }

    fn send(&mut self, name: String, cx: &mut Context<Self>) {
        cx.emit(DialogEvent::Keep(Request { name, ..self.request.clone() }));
    }

    /// Its title, contents and buttons.
    pub fn parts(&self, look: &DialogLook, window: &Window, cx: &mut Context<Self>) -> DialogParts {
        let p = cx.palette();
        let radii = metrics::Radii::of(window, cx);
        let Request { kind, paths, destination, .. } = &self.request;
        let input = &self.input;
        let problem = self.problem(cx);
        let empty = input.read(cx).value().trim().is_empty();
        let checking = self.checking.is_some();
        // Where the name goes: a rename may come from the results, far from its folder.
        let (place, submit) = match kind {
            Kind::NewFolder => (words::ops::created_in(shown(destination)), words::ops::create()),
            _ => (
                words::ops::located_in(paths.first().and_then(|p| ancestors(p).into_iter().rev().nth(1)).map(shown).unwrap_or_default()),
                words::save(),
            ),
        };
        let content = div().flex().flex_col().gap_3().child(div().text_xs().text_color(p.text_faint).child(place)).child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(label(p, words::name()))
                .child(field(p, input, look.has_keys(input, window, cx), radii.md, right_press_menu(input, cx)))
                .when_some(problem, |d, problem| d.child(field_problem(p, problem))),
        );
        let buttons = vec![
            ("cancel", push("cancel", words::cancel(), false, true).on_click(cx.listener(|_, _, _, cx| cx.emit(DialogEvent::Close)))),
            // While the folder is asked whether the name is free, the press is in and waits.
            (
                "submit-name",
                push("submit-name", if checking { words::ops::checking() } else { submit }, true, !empty && problem.is_none() && !checking)
                    .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
            ),
        ];
        (if matches!(kind, Kind::NewFolder) { words::new_folder() } else { words::rename() }.into(), content, buttons)
    }
}
