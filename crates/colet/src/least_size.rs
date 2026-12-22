//! The smallest the window goes, which follows the zoom: at 200% the same toolbar and columns take twice
//! the window. GPUI takes a window's least size once, as it opens, and has no way to change it; the
//! window's own answer to Windows is added to instead.
use gpui_kit::{App, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
    UI::{
        HiDpi::GetDpiForWindow,
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            GetWindowRect, IsIconic, IsZoomed, MINMAXINFO, SWP_NOACTIVATE, SWP_NOZORDER, SendMessageW, SetWindowPos, WM_GETMINMAXINFO,
            WM_NCDESTROY,
        },
    },
};

use crate::app::MIN_WINDOW;

/// Tells this subclass of the window from any other.
const SUBCLASS: usize = 1;

/// The window goes no smaller than what it draws takes at `zoom` percent, nor asks for more than its
/// screen has; one smaller now grows to it. A window of the tests, which Windows knows nothing of, is let be.
pub fn follow_zoom(zoom: u16, window: &Window, cx: &App) {
    let Ok(RawWindowHandle::Win32(handle)) = HasWindowHandle::window_handle(window).map(|h| h.as_raw()) else { return };
    let hwnd = handle.hwnd.get();
    // SAFETY: `hwnd` is the window's own handle, on the thread that made it, and `least_size` stays for the
    // life of the program. Set again, only the zoom it is given changes.
    let _ = unsafe { SetWindowSubclass(HWND(hwnd as *mut _), Some(least_size), SUBCLASS, usize::from(zoom)) };
    // A window resized tells GPUI at once: not inside an update of it.
    cx.spawn(async move |_| grow(HWND(hwnd as *mut _))).detach();
}

/// `least`, the window's least size on the screen at 100% along one side, `at_100` of it the client area's at
/// 96 dpi, as it is at `zoom` percent on a screen of `dpi` with `room` for it.
fn at_zoom(least: i32, at_100: f32, zoom: usize, dpi: u32, room: i32) -> i32 {
    let more = at_100 * dpi as f32 / 96. * (zoom as f32 / 100. - 1.);
    (least + more.round() as i32).min(room)
}

/// The screen the window is on, but the taskbar.
fn work_area(hwnd: HWND) -> Option<RECT> {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: `info` lives through the call and says its own size; a window gone by now is on no screen but
    // the nearest to nowhere, which is one still.
    unsafe { GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info) }.as_bool().then_some(info.rcWork)
}

/// Answers for the window how small it goes, from what GPUI answered for 100%.
unsafe extern "system" fn least_size(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM, _: usize, zoom: usize) -> LRESULT {
    // SAFETY: called by Windows for the window this was set on, with the message's own parameters, which go
    // on as they came; for WM_GETMINMAXINFO `l` points to a MINMAXINFO that lives through the message.
    unsafe {
        let answer = DefSubclassProc(hwnd, message, w, l);
        match message {
            WM_GETMINMAXINFO => {
                if let Some(work) = work_area(hwnd) {
                    let (least, dpi) = (&mut (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize, GetDpiForWindow(hwnd));
                    least.x = at_zoom(least.x, MIN_WINDOW.0, zoom, dpi, work.right - work.left);
                    least.y = at_zoom(least.y, MIN_WINDOW.1, zoom, dpi, work.bottom - work.top);
                }
            }
            WM_NCDESTROY => _ = RemoveWindowSubclass(hwnd, Some(least_size), SUBCLASS),
            _ => {}
        }
        answer
    }
}

/// Grows the window to the least it now goes, where it is smaller, and moves it only as far as keeps it on
/// its screen. Maximized or minimized, Windows asks again as it is restored.
fn grow(hwnd: HWND) {
    let (mut now, mut info) = (RECT::default(), MINMAXINFO::default());
    // SAFETY: `now` and `info` live through the calls, which fail for a window gone by now.
    unsafe {
        if IsZoomed(hwnd).as_bool() || IsIconic(hwnd).as_bool() || GetWindowRect(hwnd, &mut now).is_err() {
            return;
        }
        SendMessageW(hwnd, WM_GETMINMAXINFO, None, Some(LPARAM(&raw mut info as isize)));
        let Some(work) = work_area(hwnd) else { return };
        let Some((x, y, width, height)) = grown(now, (info.ptMinTrackSize.x, info.ptMinTrackSize.y), work) else { return };
        let _ = SetWindowPos(hwnd, None, x, y, width, height, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

/// Where a window at `now` goes, and its size, to be `least` at least on the screen `work`; `None` where it
/// is as large already.
fn grown(now: RECT, least: (i32, i32), work: RECT) -> Option<(i32, i32, i32, i32)> {
    let (width, height) = (now.right - now.left, now.bottom - now.top);
    if width >= least.0 && height >= least.1 {
        return None;
    }
    // A side that does not grow stays where it is, even partly off the screen.
    let side = |at: i32, size: i32, least: i32, start: i32, end: i32| {
        if size >= least { (at, size) } else { (at.min(end - least).max(start), least) }
    };
    let (x, width) = side(now.left, width, least.0, work.left, work.right);
    let (y, height) = side(now.top, height, least.1, work.top, work.bottom);
    Some((x, y, width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goes_as_small_as_the_zoom_lets_it_within_the_screen() {
        // 720 at 96 dpi and a frame of 16.
        assert_eq!(at_zoom(736, 720., 100, 96, 1920), 736);
        assert_eq!(at_zoom(736, 720., 200, 96, 1920), 1456);
        assert_eq!(at_zoom(736, 720., 90, 96, 1920), 664);
        assert_eq!(at_zoom(1104, 720., 150, 144, 1920), 1644);
        // More than the screen has.
        assert_eq!(at_zoom(1104, 720., 200, 144, 1920), 1920);
    }

    #[test]
    fn grows_where_it_is_unless_that_runs_off_the_screen() {
        let rect = |left, top, right, bottom| RECT { left, top, right, bottom };
        let work = rect(0, 0, 1920, 1040);
        assert_eq!(grown(rect(100, 100, 1300, 880), (736, 480), work), None);
        assert_eq!(grown(rect(100, 50, 1300, 830), (1456, 960), work), Some((100, 50, 1456, 960)));
        assert_eq!(grown(rect(700, 200, 1900, 980), (1456, 960), work), Some((464, 80, 1456, 960)));
        // Only the side that grows moves.
        assert_eq!(grown(rect(-50, 200, 1500, 980), (1456, 960), work), Some((-50, 80, 1550, 960)));
    }
}
