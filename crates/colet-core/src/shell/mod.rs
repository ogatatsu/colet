//! The Windows shell: icons, the Explorer context menu, Send To, the properties dialog, and file operations with the
//! shell's own dialogs.
pub mod clipboard;
mod drag;
mod drop;
mod icon;
mod menu;
mod open;
mod operation;
mod properties;
mod send_to;

pub use drag::{Dragged, drag_button_down, drag_distance, drag_out, refuse_drops};
pub use drop::{Dropped, drop_clipboard, send_to};
pub use icon::{Icon, IconSource, icon};
pub use menu::{BUSY_ERROR as MENU_BUSY, MenuThread, ShowMenu};
pub use open::{open, reveal};
pub use operation::{Item, Operation, operate, operate_clipboard};
pub use send_to::{SendTarget, send_targets};

use std::path::{Path, PathBuf};

use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{ILFree, SHParseDisplayName};
use windows::core::HRESULT;

use crate::wide::Wide;

/// A window that owns the shell's dialogs, as its raw `HWND`.
pub type Owner = isize;

/// COM on this thread, single-threaded as the shell's UI objects need, for as long as it lives.
struct Apartment(HRESULT);

impl Apartment {
    fn enter() -> Self {
        // SAFETY: takes no pointers; each success is matched by the CoUninitialize in drop, on this thread.
        Self(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) })
    }
    fn result(&self) -> windows::core::Result<()> {
        self.0.ok()
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0.is_ok() {
            // SAFETY: COM was entered on this thread by this value, which leaves it once.
            unsafe { CoUninitialize() };
        }
    }
}

/// OLE on this thread, as the clipboard's data objects need, for as long as it lives.
struct Ole;

impl Ole {
    fn enter() -> windows::core::Result<Self> {
        // SAFETY: takes no pointers (the reserved one is null); each success is matched by the OleUninitialize in
        // drop.
        unsafe { OleInitialize(None) }.map(|()| Self)
    }
}

impl Drop for Ole {
    fn drop(&mut self) {
        // SAFETY: OLE was entered on this thread by this value, which leaves it once.
        unsafe { OleUninitialize() };
    }
}

/// Item ID lists, freed when dropped.
struct Pidls(Vec<*mut ITEMIDLIST>);

impl Drop for Pidls {
    fn drop(&mut self) {
        for pidl in &self.0 {
            // SAFETY: each pidl came from SHParseDisplayName, is owned here alone and is freed once, as the list
            // goes.
            unsafe { ILFree(Some(*pidl)) };
        }
    }
}

impl Pidls {
    /// Each of `paths` parsed; those parsed before one that fails are freed all the same.
    fn parse_all(paths: &[PathBuf]) -> windows::core::Result<Self> {
        let mut pidls = Pidls(Vec::with_capacity(paths.len()));
        for path in paths {
            pidls.0.push(parse(path)?);
        }
        Ok(pidls)
    }
}

fn parse(path: &Path) -> windows::core::Result<*mut ITEMIDLIST> {
    let path = Wide::new(path);
    let mut pidl = std::ptr::null_mut();
    // SAFETY: `path` is a NUL-ended wide string that outlives the call, and `pidl` a place for the list it makes,
    // freed by the caller with ILFree.
    unsafe { SHParseDisplayName(path.get(), None, &mut pidl, 0, None)? };
    Ok(pidl)
}

#[cfg(test)]
pub(crate) mod fixtures {
    pub use super::drop::fixtures::*;
    pub use super::operation::fixtures::*;
}
