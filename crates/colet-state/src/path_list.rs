//! A column's rows and its picks, each a list kept in order, looked up by path rather than searched
//! through: a folder may list a hundred thousand, and what shows picked is asked on every frame.
use std::{
    borrow::Borrow,
    cell::OnceCell,
    collections::HashSet,
    fmt,
    hash::{Hash, Hasher},
    ops::{Deref, DerefMut},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use colet_core::entry::Entry;

/// What a [`PathList`] holds, by the path it is looked up by.
pub trait HasPath: Clone {
    fn path(&self) -> &Path;
}

impl HasPath for PathBuf {
    fn path(&self) -> &Path {
        self
    }
}

impl HasPath for Arc<Entry> {
    fn path(&self) -> &Path {
        &self.path
    }
}

/// One of a list's items in its set, the same as another by path, as paths are compared.
#[derive(Clone)]
struct ByPath<T>(T);

impl<T: HasPath> Hash for ByPath<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.path().hash(state);
    }
}

impl<T: HasPath> PartialEq for ByPath<T> {
    fn eq(&self, other: &Self) -> bool {
        self.0.path() == other.0.path()
    }
}

impl<T: HasPath> Eq for ByPath<T> {}

impl<T: HasPath> Borrow<Path> for ByPath<T> {
    fn borrow(&self) -> &Path {
        self.0.path()
    }
}

/// A list in its order, with a set of what it holds made the first time it is asked and let go of as
/// soon as the list is reached to change it, so it is never asked of what the list held before.
pub struct PathList<T: HasPath> {
    list: Vec<T>,
    set: OnceCell<HashSet<ByPath<T>>>,
    /// Which of all the lists it is, as it stands: another for each list made and each change, so what
    /// is told of it may be kept until it changes.
    generation: u64,
}

/// A generation no list has had.
fn next_generation() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

impl<T: HasPath> PathList<T> {
    fn set(&self) -> &HashSet<ByPath<T>> {
        // The first of two by one path is the one found, as a search through the list finds it.
        self.set.get_or_init(|| {
            let mut set = HashSet::with_capacity(self.list.len());
            for item in &self.list {
                if !set.contains(item.path()) {
                    set.insert(ByPath(item.clone()));
                }
            }
            set
        })
    }

    /// It holds an item by `path`.
    pub fn holds(&self, path: &Path) -> bool {
        !self.list.is_empty() && self.set().contains(path)
    }

    /// The first item it holds by `path`.
    pub fn find(&self, path: &Path) -> Option<&T> {
        if self.list.is_empty() {
            return None;
        }
        self.set().get(path).map(|item| &item.0)
    }

    /// Which list it is, as it stands: the same only while nothing changed it.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn into_vec(self) -> Vec<T> {
        self.list
    }
}

/// The list alone: the copy makes its own set if asked, as a location kept for the way back may never be.
impl<T: HasPath> Clone for PathList<T> {
    fn clone(&self) -> Self {
        self.list.clone().into()
    }
}

impl<T: HasPath> Default for PathList<T> {
    fn default() -> Self {
        Vec::new().into()
    }
}

impl<T: HasPath> From<Vec<T>> for PathList<T> {
    fn from(list: Vec<T>) -> Self {
        Self { list, set: OnceCell::new(), generation: next_generation() }
    }
}

impl<T: HasPath> From<PathList<T>> for Vec<T> {
    fn from(list: PathList<T>) -> Self {
        list.list
    }
}

impl<T: HasPath> FromIterator<T> for PathList<T> {
    fn from_iter<I: IntoIterator<Item = T>>(items: I) -> Self {
        Vec::from_iter(items).into()
    }
}

impl<T: HasPath> Deref for PathList<T> {
    type Target = Vec<T>;

    fn deref(&self) -> &Vec<T> {
        &self.list
    }
}

/// Reached to change, it lets go of its set, made again when next asked.
impl<T: HasPath> DerefMut for PathList<T> {
    fn deref_mut(&mut self) -> &mut Vec<T> {
        self.set.take();
        self.generation = next_generation();
        &mut self.list
    }
}

impl<'a, T: HasPath> IntoIterator for &'a PathList<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.list.iter()
    }
}

/// Reached to change each item, it lets go of its set.
impl<'a, T: HasPath> IntoIterator for &'a mut PathList<T> {
    type Item = &'a mut T;
    type IntoIter = std::slice::IterMut<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}

impl<T: HasPath + fmt::Debug> fmt::Debug for PathList<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.list.fmt(f)
    }
}

impl<T: HasPath + PartialEq> PartialEq for PathList<T> {
    fn eq(&self, other: &Self) -> bool {
        self.list == other.list
    }
}

impl<T: HasPath + PartialEq> PartialEq<Vec<T>> for PathList<T> {
    fn eq(&self, other: &Vec<T>) -> bool {
        self.list == *other
    }
}

impl<T: HasPath + PartialEq> PartialEq<[T]> for PathList<T> {
    fn eq(&self, other: &[T]) -> bool {
        self.list == other
    }
}

impl<T: HasPath + PartialEq> PartialEq<&[T]> for PathList<T> {
    fn eq(&self, other: &&[T]) -> bool {
        self.list == *other
    }
}

impl<T: HasPath + PartialEq, const N: usize> PartialEq<[T; N]> for PathList<T> {
    fn eq(&self, other: &[T; N]) -> bool {
        self.list == other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_by_path_and_forgets_what_it_held_once_changed() {
        let mut list: PathList<PathBuf> = vec![PathBuf::from(r"D:\a"), PathBuf::from(r"D:\b")].into();
        assert!(list.holds(Path::new(r"D:\b")) && !list.holds(Path::new(r"D:\c")));
        list.retain(|p| p != Path::new(r"D:\b"));
        list.push(r"D:\c".into());
        assert!(!list.holds(Path::new(r"D:\b")) && list.holds(Path::new(r"D:\c")));
        for p in list.iter_mut() {
            *p = p.join("x");
        }
        assert!(list.holds(Path::new(r"D:\a\x")) && !list.holds(Path::new(r"D:\a")));
        // As paths are compared, a slash either way is one.
        assert!(list.holds(Path::new("D:/a/x")));
    }
}
