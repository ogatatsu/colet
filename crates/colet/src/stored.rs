//! What Colet keeps between starts: the settings, among them the widths and where the window was left, and
//! the orders the columns are given apart from the default, each in a file of its own. Colet changes them
//! through here, which counts the changes so only the last of a burst is written, and writes both at once
//! as the window closes.
use std::{rc::Rc, time::Duration};

use gpui_kit::*;

use crate::{
    app::{Colet, Widths},
    kept_file::{Queued, SaveError, Saves},
    notices::Tone,
    settings::{KeptTab, Placement, Settings},
    sorts::Sorts,
};

pub struct Stored {
    /// Shared with what draws from them; changed through [`Rc::make_mut`], which copies only while a
    /// frame still holds the settings it was drawn with.
    settings: Rc<Settings>,
    settings_saves: Saves<Settings>,
    /// The orders the columns are given apart from the default, written as the settings are.
    sorts: Rc<Sorts>,
    sorts_saves: Saves<Sorts>,
    /// The settings could not be written as the window closed: the next close goes without them.
    unsaved_close: bool,
}

/// The change of a save to send a moment later, once a burst of changes is over; see
/// [`Stored::settings_save`] and [`Stored::sorts_save`].
pub type Change = u64;

impl Stored {
    pub fn new(settings: Settings, settings_saves: Saves<Settings>, sorts: Sorts, sorts_saves: Saves<Sorts>) -> Self {
        Self { settings: Rc::new(settings), settings_saves, sorts: Rc::new(sorts), sorts_saves, unsaved_close: false }
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn sorts(&self) -> &Sorts {
        &self.sorts
    }

    /// The settings as they are now, for what is drawn from them after Colet's frame is built: a later
    /// change leaves these be.
    pub fn shared_settings(&self) -> Rc<Settings> {
        self.settings.clone()
    }

    /// The columns' own orders as they are now, as [`Stored::shared_settings`] gives the settings.
    pub fn shared_sorts(&self) -> Rc<Sorts> {
        self.sorts.clone()
    }

    /// Changes the settings, settled as they are kept: the change to save a moment later, if they are
    /// written at all. Never over a file that could not be read.
    pub fn change_settings(&mut self, change: impl FnOnce(&mut Settings)) -> Option<Change> {
        let settings = Rc::make_mut(&mut self.settings);
        change(settings);
        settings.normalize();
        self.settings_saves.changed()
    }

    /// Changes the columns' own orders: the change to save a moment later, if they are written at all.
    pub fn change_sorts(&mut self, change: impl FnOnce(&mut Sorts)) -> Option<Change> {
        change(Rc::make_mut(&mut self.sorts));
        self.sorts_saves.changed()
    }

    /// The save of the settings as they are, if `change` is still the last.
    pub fn settings_save(&self, change: Change) -> Option<Queued> {
        self.settings_saves.save_if_last(change, &self.settings)
    }

    /// The save of the columns' orders as they are, if `change` is still the last.
    pub fn sorts_save(&self, change: Change) -> Option<Queued> {
        self.sorts_saves.save_if_last(change, &self.sorts)
    }

    /// Writes the settings and the columns' orders now, once the saves before are written; the saves still
    /// waiting out a burst are dropped.
    pub fn flush(&mut self) -> Result<(), SaveError> {
        let settings = self.settings_saves.save_now(&self.settings);
        let sorts = self.sorts_saves.save_now(&self.sorts);
        let settings = settings.map_or(Ok(()), Queued::written);
        let sorts = sorts.map_or(Ok(()), Queued::written);
        settings.and(sorts)
    }

    /// The tabs as they were kept, and the one in front, taken up once at start: they are kept again from
    /// the tabs open as the settings are next written.
    pub fn take_kept_tabs(&mut self) -> (Vec<KeptTab>, usize) {
        let settings = Rc::make_mut(&mut self.settings);
        (std::mem::take(&mut settings.tabs), settings.tab)
    }

    /// The last close could not write the settings: this one goes without them.
    pub fn is_unsaved_close(&self) -> bool {
        self.unsaved_close
    }

    /// A close could not write the settings: the next goes without them.
    pub fn give_up_saving_on_close(&mut self) {
        self.unsaved_close = true;
    }
}

/// Where the window opens again: on the display holding the middle of where it was left, which the window
/// must name or it opens on the primary one; otherwise centered on `primary`, as after that display was
/// unplugged. Either way it is kept within the display it opens on, and no smaller than the window goes at
/// `zoom` percent.
pub fn restore_bounds(
    placement: Placement,
    zoom: u16,
    displays: &[(DisplayId, Bounds<Pixels>)],
    primary: Option<DisplayId>,
) -> (Option<DisplayId>, Bounds<Pixels>) {
    let saved = Bounds::new(point(px(placement.x), px(placement.y)), size(px(placement.width), px(placement.height)));
    let held = displays.iter().find(|(_, d)| d.contains(&saved.center()));
    let Some(&(id, display)) = held.or_else(|| displays.iter().find(|(id, _)| Some(*id) == primary)).or(displays.first()) else {
        return (None, saved);
    };
    let least = |at_100: f32| at_100 * f32::from(zoom) / 100.;
    let (min_width, min_height) = (least(crate::app::MIN_WINDOW.0), least(crate::app::MIN_WINDOW.1));
    let size =
        size(saved.size.width.max(px(min_width)).min(display.size.width), saved.size.height.max(px(min_height)).min(display.size.height));
    let origin = if held.is_some() {
        point(
            saved.origin.x.clamp(display.left(), display.right() - size.width),
            saved.origin.y.clamp(display.top(), display.bottom() - size.height),
        )
    } else {
        display.center() - point(size.width / 2., size.height / 2.)
    };
    (Some(id), Bounds::new(origin, size))
}

impl Colet {
    /// Changes the settings and writes them a moment later, once a burst of changes (a drag) is over;
    /// never over a file that could not be read.
    pub fn update_settings(&mut self, change: impl FnOnce(&mut Settings), cx: &mut Context<Self>) {
        let listed = |s: &Settings| (s.favorites.clone(), s.saved_searches.clone());
        let before = listed(self.stored.settings());
        let saved = self.stored.change_settings(change);
        if before != listed(self.stored.settings()) {
            // Home lists them.
            let home = self.front.read(cx).state.columns[0].id;
            self.load(home, 0, true, cx);
        }
        cx.notify();
        if let Some(change) = saved {
            Self::save_later(cx, move |this| this.stored.settings_save(change));
        }
    }

    /// Changes the orders the columns are given apart from the default, and writes them as the settings
    /// are written.
    pub fn update_sorts(&mut self, change: impl FnOnce(&mut Sorts), cx: &mut Context<Self>) {
        let saved = self.stored.change_sorts(change);
        cx.notify();
        if let Some(change) = saved {
            Self::save_later(cx, move |this| this.stored.sorts_save(change));
        }
    }

    /// Sends the save `queue` makes a moment later, once a burst of changes (a drag) is over, and says
    /// if it fails; `queue` sends none when a later change has its own coming.
    fn save_later(cx: &mut Context<Self>, queue: impl FnOnce(&Self) -> Option<Queued> + 'static) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(250)).await;
            let Some(queued) = this.update(cx, |this, _| queue(this)).ok().flatten() else { return };
            let saved = cx.background_executor().spawn(async move { queued.written() }).await;
            if let Err(error) = saved {
                this.update(cx, |this, cx| this.notify(error.said(), Tone::Error, cx)).ok();
            }
        })
        .detach();
    }

    /// Writes the settings and the columns' orders now, as the window closes, once the saves before are
    /// written; the saves still waiting out a burst are dropped.
    pub fn flush_settings(&mut self) -> Result<(), SaveError> {
        self.stored.flush()
    }

    pub fn remember_window(&mut self, window: &Window, cx: &mut Context<Self>) {
        let (bounds, maximized) = match window.window_bounds() {
            WindowBounds::Windowed(bounds) => (bounds, false),
            WindowBounds::Maximized(bounds) | WindowBounds::Fullscreen(bounds) => (bounds, true),
        };
        let placement = Placement {
            x: f32::from(bounds.origin.x),
            y: f32::from(bounds.origin.y),
            width: f32::from(bounds.size.width),
            height: f32::from(bounds.size.height),
            maximized,
        };
        if self.stored.settings().window != Some(placement) {
            self.update_settings(|s| s.window = Some(placement), cx);
        }
    }

    /// A drag on an edge is over: keep the width it left.
    pub fn end_resize(&mut self, cx: &mut Context<Self>) {
        if !self.widths.end_resize() {
            return;
        }
        let Widths { sidebar, search, column, field, .. } = self.widths;
        self.update_settings(
            |s| {
                s.sidebar_width = sidebar;
                s.search_width = search;
                s.column_width = column;
                s.search_field_width = field;
            },
            cx,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{Placement, restore_bounds};
    use gpui_kit::{Bounds, DisplayId, point, px, size};

    #[test]
    fn reopens_on_the_display_it_was_left_on_or_centered_on_the_primary_one() {
        let primary = (DisplayId::new(1), Bounds::new(point(px(0.), px(0.)), size(px(1920.), px(1080.))));
        let second = (DisplayId::new(2), Bounds::new(point(px(1920.), px(0.)), size(px(1280.), px(720.))));
        let at = |x: f32, y: f32, width: f32, height: f32| Placement { x, y, width, height, maximized: false };
        let bounds = |x: f32, y: f32, w: f32, h: f32| Bounds::new(point(px(x), px(y)), size(px(w), px(h)));
        // Left on the second display, it opens there as it was.
        assert_eq!(
            restore_bounds(at(2000., 50., 800., 600.), 100, &[primary, second], Some(primary.0)),
            (Some(second.0), bounds(2000., 50., 800., 600.))
        );
        // Larger than that display now is, it is kept within it.
        assert_eq!(
            restore_bounds(at(2000., 0., 1600., 900.), 100, &[primary, second], Some(primary.0)),
            (Some(second.0), bounds(1920., 0., 1280., 720.))
        );
        // That display unplugged, it opens centered on the primary one with the size it had.
        assert_eq!(
            restore_bounds(at(2000., 50., 800., 600.), 100, &[primary], Some(primary.0)),
            (Some(primary.0), bounds(560., 240., 800., 600.))
        );
        // Left smaller than the window now goes, it opens at the least it goes, where it was.
        assert_eq!(
            restore_bounds(at(100., 100., 400., 300.), 100, &[primary], Some(primary.0)),
            (Some(primary.0), bounds(100., 100., 720., 480.))
        );
        // The least it goes follows the zoom, still within the display.
        assert_eq!(
            restore_bounds(at(100., 100., 800., 600.), 150, &[primary], Some(primary.0)),
            (Some(primary.0), bounds(100., 100., 1080., 720.))
        );
        assert_eq!(
            restore_bounds(at(2000., 50., 800., 600.), 200, &[primary, second], Some(primary.0)),
            (Some(second.0), bounds(1920., 0., 1280., 720.))
        );
    }
}
