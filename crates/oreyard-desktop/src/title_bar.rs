//! Windows draws the bar above the window (the name, minimise, close). This gives it
//! Oreyard's colours, whatever the PC's own are.

use std::ffi::c_void;

use gpui::{App, Context, Rgba, Window};
use oreyard_ui::Theme;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{
    DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWINDOWATTRIBUTE, DwmSetWindowAttribute,
};

/// Gives the window's title bar the theme's colours, and keeps them there.
pub fn follow_theme<V: 'static>(window: &mut Window, cx: &mut Context<V>) {
    paint(window, cx);
    cx.observe_global_in::<Theme>(window, |_view, window, cx| paint(window, cx))
        .detach();
    // When the PC switches between light and dark, GPUI changes the bar to match: change it
    // back.
    cx.observe_window_appearance(window, |_view, window, cx| paint(window, cx))
        .detach();
}

fn paint(window: &Window, cx: &App) {
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return;
    };
    let window = HWND(handle.hwnd.get() as *mut c_void);
    let theme = Theme::of(cx);
    let color = Rgba::from(theme.rail);
    let byte = |part: f32| (part * 255.).round() as u32;
    // Windows writes colours as blue, green, red.
    let color = byte(color.b) << 16 | byte(color.g) << 8 | byte(color.r);
    set(
        window,
        DWMWA_USE_IMMERSIVE_DARK_MODE,
        u32::from(!theme.light),
    );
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
