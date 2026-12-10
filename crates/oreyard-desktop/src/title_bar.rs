//! Windows draws the bar above the window (the name, minimise, close). This gives it
//! Oreyard's dark colours, whatever the PC's own are.

use std::ffi::c_void;

use gpui::{Context, Rgba, Window};
use oreyard_ui::Theme;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{
    DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWINDOWATTRIBUTE, DwmSetWindowAttribute,
};

/// Makes the window's title bar dark, and keeps it that way.
pub fn make_dark<V: 'static>(window: &mut Window, cx: &mut Context<V>) {
    paint(window);
    // When the PC switches between light and dark, GPUI changes the bar to match: change it
    // back.
    cx.observe_window_appearance(window, |_view, window, _cx| paint(window))
        .detach();
}

fn paint(window: &Window) {
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return;
    };
    let window = HWND(handle.hwnd.get() as *mut c_void);
    let color = Rgba::from(Theme::dark().sidebar);
    let byte = |part: f32| (part * 255.).round() as u32;
    // Windows writes colours as blue, green, red.
    let color = byte(color.b) << 16 | byte(color.g) << 8 | byte(color.r);
    set(window, DWMWA_USE_IMMERSIVE_DARK_MODE, 1);
    // Windows 11 only; Windows 10 keeps its own dark grey.
    set(window, DWMWA_CAPTION_COLOR, color);
}

fn set(window: HWND, what: DWMWINDOWATTRIBUTE, value: u32) {
    let _ = unsafe {
        DwmSetWindowAttribute(
            window,
            what,
            (&raw const value).cast(),
            size_of::<u32>() as u32,
        )
    };
}
