//! The shell's icons for rows, asked off the UI thread and kept: files are asked by extension, so a
//! folder of thousands costs a handful of shell calls.
use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::Arc};

use colet_core::{
    entry::Entry,
    shell::{self, IconSource},
};
use gpui_kit::{App, EntityId, RenderImage};

/// Each icon asked for: `None` while it is on its way, or when the shell has none. Asked as rows are
/// drawn, which only read what draws them: what is asked is noted through a shared borrow. A clone is the
/// same cache, so what draws rows holds one of its own; each icon that comes redraws the entity named as
/// the cache was made.
#[derive(Clone)]
pub struct Icons {
    cache: Rc<RefCell<HashMap<IconSource, Option<Arc<RenderImage>>>>>,
    /// What draws the icons, redrawn as each comes.
    redraws: EntityId,
}

/// How many it keeps before starting over.
const LIMIT: usize = 4096;

/// Files that carry their own icon are asked for by path; everything else by extension.
pub fn source(entry: &Entry) -> IconSource {
    let drive = entry.path.as_os_str().len() == 3 && entry.path.as_os_str().as_encoded_bytes().ends_with(b":\\");
    if entry.directory {
        return if drive { IconSource::Item(entry.path.clone()) } else { IconSource::Folder };
    }
    let lower = entry.name.to_lowercase();
    if [".exe", ".lnk", ".ico", ".url"].iter().any(|ext| lower.ends_with(ext)) {
        return IconSource::Item(entry.path.clone());
    }
    match lower.rfind('.') {
        Some(dot) if dot > 0 => IconSource::Extension(lower[dot..].into()),
        _ => IconSource::Extension(String::new()),
    }
}

impl Icons {
    /// None asked for yet; `redraws` is redrawn as each icon comes.
    pub fn new(redraws: EntityId) -> Self {
        Self { cache: Rc::default(), redraws }
    }

    /// The icon for `entry`, or `None` while it is being asked for or when the shell has none.
    pub fn get(&self, entry: &Entry, cx: &App) -> Option<Arc<RenderImage>> {
        self.of(source(entry), cx)
    }

    /// The icon for `source`, as [`Icons::get`] gives an entry's.
    pub fn of(&self, source: IconSource, cx: &App) -> Option<Arc<RenderImage>> {
        let mut icons = self.cache.borrow_mut();
        if let Some(image) = icons.get(&source) {
            return image.clone();
        }
        if icons.len() >= LIMIT {
            icons.clear();
        }
        icons.insert(source.clone(), None);
        let key = source.clone();
        let task = cx.background_executor().spawn(async move {
            let icon = shell::icon(&source)?;
            let buffer = image::RgbaImage::from_raw(icon.width, icon.height, icon.bgra)?;
            Some(Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(buffer)])))
        });
        let (cache, redraws) = (self.cache.clone(), self.redraws);
        cx.spawn(async move |cx| {
            let image = task.await;
            cx.update(|cx| {
                cache.borrow_mut().insert(key, image);
                cx.notify(redraws);
            });
        })
        .detach();
        None
    }

    /// The icon for `source` if it has come, asking for nothing.
    pub fn peek(&self, source: &IconSource) -> Option<Arc<RenderImage>> {
        self.cache.borrow().get(source).cloned().flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_by_extension_but_by_path_for_self_iconed_files_and_drives() {
        let file = |name: &str| Entry { name: name.into(), path: format!(r"D:\{name}").into(), ..Entry::folder("", "") };
        let file = |name: &str| Entry { directory: false, ..file(name) };
        assert_eq!(source(&file("a.TXT")), IconSource::Extension(".txt".into()));
        assert_eq!(source(&file("README")), IconSource::Extension(String::new()));
        assert_eq!(source(&file(".gitignore")), IconSource::Extension(String::new()));
        assert_eq!(source(&file("app.exe")), IconSource::Item(r"D:\app.exe".into()));
        assert_eq!(source(&Entry::folder(r"D:\", "D:")), IconSource::Item(r"D:\".into()));
        assert_eq!(source(&Entry::folder(r"D:\a", "a")), IconSource::Folder);
    }
}
