//! Whether Windows animates what it shows.
use windows::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW};
use windows::core::BOOL;

/// Whether Windows has its animations on: Settings' "Animation effects", which turned off asks apps to keep
/// what they show still. Not read, they are taken to be on, as Windows has them by default.
pub fn windows_animates() -> bool {
    let mut on = BOOL(1);
    let read =
        // SAFETY: `on` is a BOOL that lives through the call, as SPI_GETCLIENTAREAANIMATION writes.
        unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    read.is_err() || on.as_bool()
}
