//! What Colet knows of the clipboard: the files on it, and its own writes still under way.
use std::{
    collections::HashSet,
    ffi::OsString,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};

use colet_core::{paths::path_key, shell::clipboard::ClipboardFiles};

use crate::{lane::Lane, tabs::TabId};

pub struct Clipboard {
    /// The files on it, marked in their rows until it changes.
    pub files: ClipboardFiles,
    /// Their paths by path key: another app may write them in another case.
    held: HashSet<OsString>,
    /// Set by the watch on it, and while it could not be read: read it again.
    changed: Arc<AtomicBool>,
    /// Copies and cuts still being put on it.
    writes: usize,
    /// The writes asked for so far, the last of them the one that lands last.
    asked: u64,
    /// Puts them on it one after another in the order asked, so an earlier copy never lands over a later,
    /// and reads it for a paste in its turn among them.
    lane: Lane,
    /// A paste asked for while they were: run once those asked before it are done, so it pastes them.
    paste_waiting: Option<Pasting>,
    /// That paste, its writes done, to run now.
    ready: Option<Pasting>,
}

/// A paste into `destination`, asked for in the tab `tab`, which picks what it pastes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paste {
    pub destination: PathBuf,
    pub tab: TabId,
}

/// A paste and what it pastes: the clipboard read on the lane in its turn, after the writes asked before
/// it and ahead of any asked after, so a copy or cut made while it waits is never what it pastes.
pub struct Pasting {
    pub paste: Paste,
    /// What the read found; disconnected when it panicked.
    pub files: mpsc::Receiver<Option<ClipboardFiles>>,
    /// The last write asked before it: what the clipboard holds as it is read, once written.
    after: u64,
    /// The writes asked before it not yet told of.
    pending: usize,
    /// Whether `after` was written, once told of.
    written: bool,
}

impl Default for Clipboard {
    /// Read once at start.
    fn default() -> Self {
        Self {
            files: ClipboardFiles::default(),
            held: HashSet::new(),
            changed: Arc::new(AtomicBool::new(true)),
            writes: 0,
            asked: 0,
            lane: Lane::default(),
            paste_waiting: None,
            ready: None,
        }
    }
}

impl Clipboard {
    /// What the watch on it tells of a change.
    pub fn changed_flag(&self) -> Arc<AtomicBool> {
        self.changed.clone()
    }

    /// It changed since last asked, or could not be read then.
    pub fn take_changed(&self) -> bool {
        self.changed.swap(false, Ordering::Relaxed)
    }

    /// Another app held it: read it again next time.
    pub fn read_again(&self) {
        self.changed.store(true, Ordering::Relaxed);
    }

    pub fn set_files(&mut self, files: ClipboardFiles) {
        self.held = files.paths.iter().map(|p| path_key(p)).collect();
        self.files = files;
    }

    /// `path` is among the files on it, whatever its case.
    pub fn holds(&self, path: &Path) -> bool {
        !self.held.is_empty() && self.held.contains(&path_key(path))
    }

    /// Queues `work` behind the writes before it: which write it is, and a receiver that hears how it
    /// went.
    pub fn write(&mut self, work: impl FnOnce() -> Result<(), String> + Send + 'static) -> (u64, mpsc::Receiver<Result<(), String>>) {
        self.writes += 1;
        self.asked += 1;
        (self.asked, self.lane.run(work))
    }

    /// The write `which` ended, `written` or not: whether that makes the paste waiting on it ready, to
    /// [`take`](Self::take_ready) now. It waits for all asked before it, and is let go of when the last of
    /// them failed, as the clipboard then holds what was there before it, never what it was meant to
    /// paste. They may be told of in another order than they ran; one asked after it is not waited for.
    pub fn write_ended(&mut self, which: u64, written: bool) -> bool {
        self.writes -= 1;
        let Some(waiting) = &mut self.paste_waiting else { return false };
        if which > waiting.after {
            return false;
        }
        waiting.pending -= 1;
        if which == waiting.after {
            waiting.written = written;
        }
        if waiting.pending > 0 {
            return false;
        }
        self.ready = self.paste_waiting.take().filter(|p| p.written);
        self.ready.is_some()
    }

    /// The paste its writes made ready.
    pub fn take_ready(&mut self) -> Option<Pasting> {
        self.ready.take()
    }

    /// `paste`, reading the clipboard with `read` in its turn: to run now, or none while writes asked
    /// before it are under way, as it waits for them, in place of one asked before it.
    pub fn paste(&mut self, paste: Paste, read: impl FnOnce() -> Option<ClipboardFiles> + Send + 'static) -> Option<Pasting> {
        let pasting = Pasting { paste, files: self.lane.run(read), after: self.asked, pending: self.writes, written: false };
        if self.writes > 0 {
            self.paste_waiting = Some(pasting);
            return None;
        }
        Some(pasting)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to(destination: &str, tab: TabId) -> Paste {
        Paste { destination: destination.into(), tab }
    }

    /// Asks for a paste into `destination` that reads the clipboard with `read`: the paste, when it is to
    /// run now.
    fn paste(
        clipboard: &mut Clipboard,
        destination: &str,
        tab: TabId,
        read: impl FnOnce() -> Option<ClipboardFiles> + Send + 'static,
    ) -> Option<Paste> {
        clipboard.paste(to(destination, tab), read).map(|p| p.paste)
    }

    fn ready(clipboard: &mut Clipboard) -> Option<Paste> {
        clipboard.take_ready().map(|p| p.paste)
    }

    /// Two writes, the first and then the second written or not as given, with a paste into `D:\to`
    /// asked while they run; they are told of the second first. What paste runs once both are told of.
    fn pasted_told_backwards(first: bool, second: bool) -> Option<Paste> {
        let mut clipboard = Clipboard::default();
        let (a, _) = clipboard.write(|| Ok(()));
        let (b, _) = clipboard.write(|| Ok(()));
        assert_eq!(paste(&mut clipboard, r"D:\to", 1, || None), None);
        assert!(!clipboard.write_ended(b, second));
        clipboard.write_ended(a, first);
        ready(&mut clipboard)
    }

    #[test]
    fn pastes_by_the_last_write_asked_not_the_last_told_of() {
        assert_eq!(pasted_told_backwards(false, true), Some(to(r"D:\to", 1)));
        assert_eq!(pasted_told_backwards(true, false), None);
    }

    #[test]
    fn keeps_the_last_paste_asked_while_writing_with_the_tab_it_was_asked_in() {
        let mut clipboard = Clipboard::default();
        let (a, _) = clipboard.write(|| Ok(()));
        assert_eq!(paste(&mut clipboard, r"D:\a", 1, || None), None);
        assert_eq!(paste(&mut clipboard, r"D:\b", 2, || None), None);
        assert!(clipboard.write_ended(a, true));
        assert_eq!(ready(&mut clipboard), Some(to(r"D:\b", 2)));
        assert_eq!(paste(&mut clipboard, r"D:\c", 3, || None), Some(to(r"D:\c", 3)));
    }

    /// Copy A, paste, cut B, all before A is written: the paste pastes A, read after A lands and before B
    /// does, and runs once A is written without waiting on B, nor going by how B went.
    #[test]
    fn pastes_what_was_copied_before_it_not_a_cut_asked_after() {
        let held = Arc::new(std::sync::Mutex::new(Vec::<PathBuf>::new()));
        let put = |paths: &'static [&'static str]| {
            let held = held.clone();
            move || {
                *held.lock().unwrap() = paths.iter().map(PathBuf::from).collect();
                Ok(())
            }
        };
        let read = {
            let held = held.clone();
            move || Some(ClipboardFiles { paths: held.lock().unwrap().clone(), ..Default::default() })
        };
        let mut clipboard = Clipboard::default();
        let (a, _) = clipboard.write(put(&[r"D:\A.txt"]));
        assert_eq!(paste(&mut clipboard, r"D:\X", 1, read), None);
        let (b, b_done) = clipboard.write(put(&[r"D:\B.txt"]));
        // B landed on the lane after the paste read it.
        assert_eq!(b_done.recv(), Ok(Ok(())));
        assert!(!clipboard.write_ended(b, false));
        assert!(clipboard.write_ended(a, true));
        let pasting = clipboard.take_ready().unwrap();
        assert_eq!(pasting.paste, to(r"D:\X", 1));
        assert_eq!(pasting.files.recv().unwrap().unwrap().paths, [PathBuf::from(r"D:\A.txt")]);
    }
}
