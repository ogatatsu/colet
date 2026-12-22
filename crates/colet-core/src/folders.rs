//! What a folder holds, and the drives home lists.
use std::{
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use windows::Win32::{
    Foundation::ERROR_ACCESS_DENIED,
    Storage::FileSystem::{
        FILE_ATTRIBUTE_DIRECTORY, FIND_FIRST_EX_FLAGS, FindClose, FindExInfoBasic, FindExSearchNameMatch, FindFirstFileExW, GetDriveTypeW,
        GetLogicalDrives, GetVolumeInformationW, WIN32_FIND_DATAW,
    },
};

use crate::{
    entry::{Entry, Hiding, Marks, Order, hiding, sort_entries},
    network,
    paths::{ancestors, child, folder_name, from_wide, is_server, shown},
    shell::Owner,
    wide::Wide,
};

/// `path` as it is named on disk, each name in its own case, and whether it is a folder: a junction or
/// link to one is, as listed, and is not followed. `None` when any part of the way is not there or cannot
/// be reached. Inside a folder the user may not list, a name stays as typed: what it holds may still be open
/// to them. It touches the disk, for each folder on the way. A share that refuses the user as they
/// are signed in asks them to sign in over `owner`, as its listing does, unless `cancelled` is set first.
pub fn locate(path: &Path, owner: Owner, cancelled: &AtomicBool) -> Option<(PathBuf, bool)> {
    let chain = ancestors(path);
    // A server is no folder to look at: its shares are, below it, named as typed.
    let top = usize::from(is_server(chain.first()?));
    let Some(root) = chain.get(top) else {
        return network::answers(&chain[0]).then(|| (chain[0].clone(), true));
    };
    let mut found = root.clone();
    if !network::signing_in(&found, owner, cancelled, || std::fs::metadata(&found)).ok()?.is_dir() {
        return None;
    }
    let mut directory = true;
    for part in &chain[top + 1..] {
        let mut data = WIN32_FIND_DATAW::default();
        let name = Wide::new(part);
        // SAFETY: `name` is a NUL-ended wide string and `data` a place for what is found, both outliving the call;
        // the search handle is closed just below.
        let search = unsafe {
            FindFirstFileExW(
                name.get(),
                FindExInfoBasic,
                &mut data as *mut _ as *mut _,
                FindExSearchNameMatch,
                None,
                FIND_FIRST_EX_FLAGS(0),
            )
        };
        let attributes = match search {
            Ok(handle) => {
                // SAFETY: `handle` is the search just opened, closed once.
                unsafe { FindClose(handle) }.ok()?;
                found = child(&found, from_wide(&data.cFileName));
                data.dwFileAttributes
            }
            // The search lists the folder above, which may be refused while the item itself is not.
            Err(e) if e.code() == ERROR_ACCESS_DENIED.to_hresult() => {
                let attributes = std::fs::symlink_metadata(part).ok()?.file_attributes();
                found = child(&found, folder_name(part));
                attributes
            }
            Err(_) => return None,
        };
        directory = attributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
    }
    Some((found, directory))
}

/// Why a folder could not be listed. Its column says each in words of its own; these are for a developer.
#[derive(Debug, thiserror::Error)]
pub enum ListError {
    /// A newer listing, or its column's removal, made this one unnecessary.
    #[error("the listing was overtaken")]
    Stale,
    #[error("the path is not absolute")]
    NotAbsolute,
    #[error("cannot list the shares: {0}")]
    Shares(std::io::Error),
    #[error("cannot open the folder: {0}")]
    Open(std::io::Error),
    /// The listing broke off part way.
    #[error("the listing broke off: {0}")]
    BrokenOff(std::io::Error),
}

fn check(cancelled: &AtomicBool) -> Result<(), ListError> {
    if cancelled.load(Ordering::Relaxed) { Err(ListError::Stale) } else { Ok(()) }
}

/// Checks before asking the iterator for another item, including its metadata.
fn collect<T>(mut items: impl Iterator<Item = T>, cancelled: &AtomicBool) -> Result<Vec<T>, ListError> {
    let mut all = Vec::new();
    loop {
        check(cancelled)?;
        match items.next() {
            Some(item) => all.push(item),
            None => return Ok(all),
        }
    }
}

/// The items directly in `path`, sorted, or a server's shares; stops early, failing with [`ListError::Stale`], once
/// `cancelled` is set. A server that will not let the user in as they are asks them to sign in, in a
/// dialog of Windows' own over `owner`.
pub fn list(path: &Path, order: Order, cancelled: &AtomicBool, owner: Owner) -> Result<Vec<Entry>, ListError> {
    check(cancelled)?;
    if path.as_os_str().as_encoded_bytes().contains(&0) || !path.is_absolute() && !is_server(path) {
        return Err(ListError::NotAbsolute);
    }
    if is_server(path) {
        let mut shares = network::signing_in(path, owner, cancelled, || network::shares(path)).map_err(ListError::Shares)?;
        check(cancelled)?;
        sort_entries(&mut shares, order);
        return Ok(shares);
    }
    let items = network::signing_in(path, owner, cancelled, || std::fs::read_dir(path)).map_err(ListError::Open)?;
    // One for all its items: each would otherwise hold a copy of the same text.
    let parent: Arc<str> = shown(path).into();
    let entries = collect(
        items.map(|entry| {
            // Not one item unreadable, whose name it would still give, but the listing broken off: a part
            // of the folder shown as all of it would hide the rest.
            let entry = entry.map_err(ListError::BrokenOff)?;
            let p = entry.path();
            // The listing already holds each item's size, date and attributes; asking the item again
            // opens it, one by one. A link or junction is still asked, for what it points to, but hides as
            // its own attributes say, as in Explorer: "Documents and Settings" is hidden, "Users" not.
            let listed = entry.metadata();
            let item = match &listed {
                Ok(m) if !m.file_type().is_symlink() => Ok(Entry::from_metadata_in(&p, m, parent.clone())),
                Ok(m) => {
                    let hidden = hiding(&p, std::os::windows::fs::MetadataExt::file_attributes(m));
                    Entry::from_path(&p).map(|e| Entry { hidden, parent: parent.clone(), ..e })
                }
                Err(_) => Entry::from_path(&p).map(|e| Entry { parent: parent.clone(), ..e }),
            };
            // Keep an item it cannot read in sight: a failure must not silently hide it.
            Ok(item.unwrap_or_else(|_| Entry {
                name: shown(entry.file_name()),
                parent: parent.clone(),
                path: p.clone(),
                directory: entry.file_type().is_ok_and(|t| t.is_dir()),
                size: None,
                modified: None,
                // The listing's own record, which needs no access to the item.
                hidden: listed.as_ref().map_or(Hiding::Shown, |m| hiding(&p, std::os::windows::fs::MetadataExt::file_attributes(m))),
                marks: Marks::default(),
            }))
        }),
        cancelled,
    )?;
    let mut entries = entries.into_iter().collect::<Result<Vec<_>, ListError>>()?;
    check(cancelled)?;
    sort_entries(&mut entries, order);
    check(cancelled)?;
    Ok(entries)
}

/// The volume label, as Explorer shows it beside the letter. Asked only of local disks: a disconnected
/// network drive or an empty optical drive can keep the call waiting for seconds.
fn volume_label(root: &str) -> Option<String> {
    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;
    let root = Wide::new(root);
    // SAFETY: `root` is a NUL-ended wide string that outlives the call.
    if !matches!(unsafe { GetDriveTypeW(root.get()) }, DRIVE_REMOVABLE | DRIVE_FIXED) {
        return None;
    }
    let mut label = [0u16; 261];
    // SAFETY: `root` is a NUL-ended wide string and `label` a buffer the call is told the length of, both outliving
    // it.
    unsafe { GetVolumeInformationW(root.get(), Some(&mut label), None, None, None, None) }.ok()?;
    let len = label.iter().position(|&c| c == 0).unwrap_or(label.len());
    let label = String::from_utf16_lossy(&label[..len]);
    (!label.trim().is_empty()).then_some(label)
}

/// The drives, named as Explorer names them (`データ (D:)`); their columns keep the letter alone.
pub fn roots() -> Vec<Entry> {
    // SAFETY: takes no arguments.
    let mask = unsafe { GetLogicalDrives() };
    (0..26)
        .filter(|i| mask & (1 << i) != 0)
        .map(|i| {
            let letter = (b'A' + i as u8) as char;
            let path = format!("{letter}:\\");
            let name = match volume_label(&path) {
                Some(label) => format!("{label} ({letter}:)"),
                None => format!("{letter}:"),
            };
            Entry::folder(path, &name)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cancelled_listing_never_opens_the_folder() {
        assert!(matches!(list(Path::new("invalid path"), Order::default(), &AtomicBool::new(true), 0), Err(ListError::Stale)));
    }

    #[test]
    fn cancelling_while_listing_stops_before_the_next_item() {
        let cancelled = AtomicBool::new(false);
        let mut visited = 0;
        let items = (0..100).inspect(|&i| {
            visited += 1;
            if i == 2 {
                cancelled.store(true, Ordering::Relaxed);
            }
        });
        assert!(collect(items, &cancelled).is_err());
        assert_eq!(visited, 3);
    }

    #[test]
    fn lists_with_metadata_folders_first() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "data").unwrap();
        std::fs::create_dir(dir.path().join("z")).unwrap();
        let entries = list(dir.path(), Order::default(), &AtomicBool::new(false), 0).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name, "z");
        assert!(entries[0].directory);
        assert_eq!(entries[1].size, Some(4));
    }

    #[test]
    fn a_junction_hides_as_its_own_attributes_say_not_its_targets() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target");
        std::fs::create_dir(&target).unwrap();
        let run = |program: &str, args: &[&std::ffi::OsStr]| {
            assert!(std::process::Command::new(program).args(args).output().unwrap().status.success());
        };
        let (hidden, shown) = (dir.path().join("hidden link"), dir.path().join("shown link"));
        for link in [&hidden, &shown] {
            run("cmd", &["/C".as_ref(), "mklink".as_ref(), "/J".as_ref(), link.as_os_str(), target.as_os_str()]);
        }
        // On the link itself, not what it points to.
        run("attrib", &["+h".as_ref(), "+s".as_ref(), "/L".as_ref(), hidden.as_os_str()]);
        let entries = list(dir.path(), Order::default(), &AtomicBool::new(false), 0).unwrap();
        let hides = |name: &str| entries.iter().find(|e| e.name == name).unwrap().hidden.is_hidden();
        assert!(hides("hidden link"));
        assert!(!hides("shown link"));
        assert!(!hides("target"));
        assert!(entries.iter().all(|e| e.directory));
    }

    #[test]
    fn lists_a_name_that_is_not_text_as_the_item_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let odd = crate::paths::tests::unpaired(dir.path(), "a");
        let real = dir.path().join("a\u{FFFD}X");
        std::fs::write(&odd, "odd").unwrap();
        std::fs::write(&real, "real").unwrap();
        let entries = list(dir.path(), Order::default(), &AtomicBool::new(false), 0).unwrap();
        // Both show alike, yet each path still opens its own item.
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name, entries[1].name);
        let mut read: Vec<String> = entries.iter().map(|e| std::fs::read_to_string(&e.path).unwrap()).collect();
        read.sort();
        assert_eq!(read, ["odd", "real"]);
    }

    #[test]
    fn locates_a_path_in_the_case_it_is_named_on_disk_without_following_a_link() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("Mixed")).unwrap();
        std::fs::write(dir.path().join(r"Mixed\Inner.TXT"), "").unwrap();
        let (found, directory) = locate(&dir.path().join(r"mixed\inner.txt"), 0, &AtomicBool::new(false)).unwrap();
        assert!(found.to_string_lossy().ends_with(r"\Mixed\Inner.TXT"), "{found:?}");
        assert!(!directory);
        assert_eq!(crate::paths::path_key(&found), crate::paths::path_key(&dir.path().join(r"Mixed\Inner.TXT")));
        let (found, directory) = locate(&dir.path().join("MIXED"), 0, &AtomicBool::new(false)).unwrap();
        assert!(found.ends_with("Mixed") && directory);
        assert_eq!(locate(&dir.path().join(r"Mixed\gone"), 0, &AtomicBool::new(false)), None);
        assert_eq!(locate(&dir.path().join(r"gone\Inner.TXT"), 0, &AtomicBool::new(false)), None);
        assert_eq!(locate(Path::new(r"C:\"), 0, &AtomicBool::new(false)), Some((PathBuf::from(r"C:\"), true)));
        let link = dir.path().join("link");
        let made = std::process::Command::new("cmd")
            .args(["/C".as_ref(), "mklink".as_ref(), "/J".as_ref(), link.as_os_str(), dir.path().join("Mixed").as_os_str()])
            .output()
            .unwrap();
        assert!(made.status.success());
        let (found, directory) = locate(&dir.path().join(r"LINK\inner.txt"), 0, &AtomicBool::new(false)).unwrap();
        assert!(found.to_string_lossy().ends_with(r"\link\Inner.TXT"), "{found:?}");
        assert!(!directory);
    }

    #[test]
    fn locates_a_folder_open_to_the_user_inside_one_they_may_not_list() {
        let dir = tempfile::tempdir().unwrap();
        let closed = dir.path().join("Closed");
        std::fs::create_dir_all(closed.join(r"Open\Deep")).unwrap();
        std::fs::write(closed.join("file.txt"), "").unwrap();
        let user = format!("{}:(RD)", std::env::var("USERNAME").unwrap());
        let icacls = |args: &[&str]| {
            assert!(std::process::Command::new("icacls").arg(&closed).args(args).output().unwrap().status.success());
        };
        icacls(&["/deny", &user]);
        let refused = std::fs::read_dir(&closed).is_err();
        let find = |path: &str| locate(&closed.join(path), 0, &AtomicBool::new(false));
        let (open, deep, file, gone) = (find("Open"), find(r"Open\deep"), find("file.txt"), find("gone"));
        // Given back before anything is asserted, so the folder can be deleted.
        icacls(&["/remove:d", user.split(':').next().unwrap()]);
        assert!(refused);
        assert!(open.is_some_and(|(path, directory)| path.ends_with(r"Closed\Open") && directory));
        // Past it, names are read from the disk again.
        assert!(deep.is_some_and(|(path, directory)| path.to_string_lossy().ends_with(r"\Closed\Open\Deep") && directory));
        assert!(file.is_some_and(|(_, directory)| !directory));
        assert_eq!(gone, None);
    }

    #[test]
    fn lists_the_system_drive() {
        let drives = roots();
        let system = drives.iter().find(|d| d.path == Path::new("C:\\")).expect("C:");
        assert!(system.name.ends_with("C:)") || system.name == "C:", "{}", system.name);
    }
}
