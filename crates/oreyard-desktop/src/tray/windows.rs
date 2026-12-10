//! The tray icon on Windows, and what comes with it. Windows sends messages to an app's
//! windows, so this opens a hidden one, on a thread of its own, and answers what it's told:
//!
//! - the tray icon was clicked;
//! - the PC is shutting down: Windows is asked to wait until the worlds are saved;
//! - Oreyard was opened a second time: the one already running shows its window.
//!
//! It calls Windows' own functions, which Rust can't check, hence all the `unsafe`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use async_channel::Sender;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Shutdown::{ShutdownBlockReasonCreate, ShutdownBlockReasonDestroy};
use windows::Win32::System::Threading::SetProcessShutdownParameters;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result, w};

use super::{Item, TrayState};
use crate::{AppAction, logo};

/// The hidden window's kind, by which a second Oreyard finds the first one.
const WINDOW_CLASS: PCWSTR = w!("OreyardTray");

// Our own messages to the hidden window.
/// The pointer did something to the tray icon.
const ICON_USED: u32 = WM_APP + 1;
/// What the tray shows has changed.
const STATE_CHANGED: u32 = WM_APP + 2;
/// Oreyard was opened again.
const OPENED_AGAIN: u32 = WM_APP + 3;

/// What the hidden window needs. Windows calls [`on_message`] by itself and can't pass this
/// along, so it's kept here.
struct Shared {
    actions: Sender<AppAction>,
    state: Mutex<TrayState>,
    /// The message that says the taskbar is new (it crashed, or just started): put the icon
    /// back.
    taskbar_created: u32,
    /// Everything is done, and Oreyard is about to end.
    quitting: AtomicBool,
}

static SHARED: OnceLock<Shared> = OnceLock::new();

impl Shared {
    fn state(&self) -> TrayState {
        match self.state.lock() {
            Ok(state) => state.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    /// Is there a server to stop, or something to finish, before Oreyard can quit?
    fn busy(&self) -> bool {
        !self.quitting.load(Ordering::Relaxed)
            && self.state().servers.iter().any(|server| server.ours)
    }

    fn send(&self, action: AppAction) {
        let _ = self.actions.try_send(action);
    }
}

/// The running tray icon.
pub struct Tray {
    window: HiddenWindow,
}

/// The hidden window. Only its address is kept, and only to send it messages, which Windows
/// allows from any thread.
#[derive(Clone, Copy)]
struct HiddenWindow(isize);

impl HiddenWindow {
    fn handle(self) -> HWND {
        HWND(self.0 as *mut _)
    }
}

impl Tray {
    /// Shows the new state, if it differs from what the tray shows now.
    pub fn show(&self, state: TrayState) {
        let Some(shared) = SHARED.get() else { return };
        if let Ok(mut shown) = shared.state.lock() {
            if *shown == state {
                return;
            }
            *shown = state;
        }
        let _ = unsafe {
            PostMessageW(
                Some(self.window.handle()),
                STATE_CHANGED,
                WPARAM(0),
                LPARAM(0),
            )
        };
    }

    /// Takes the icon away. (Windows leaves it behind when an app just ends.)
    pub fn remove(&self) {
        if let Some(shared) = SHARED.get() {
            shared.quitting.store(true, Ordering::Relaxed);
        }
        // "Send" waits until it's done, unlike "Post".
        unsafe { SendMessageW(self.window.handle(), WM_CLOSE, None, None) };
    }
}

/// Starts the tray icon. `None` if it can't be made.
pub fn start(actions: Sender<AppAction>, state: TrayState) -> Option<Tray> {
    let shared = Shared {
        actions,
        state: Mutex::new(state),
        taskbar_created: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
        quitting: AtomicBool::new(false),
    };
    SHARED.set(shared).ok()?;

    // A window belongs to the thread that made it, so the thread makes it and tells us.
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || match unsafe { open_hidden_window() } {
        Ok(window) => {
            let _ = sender.send(HiddenWindow(window.0 as isize));
            unsafe { answer_messages() };
        }
        Err(error) => eprintln!("No tray icon: {error}"),
    });
    let window = receiver.recv().ok()?;
    Some(Tray { window })
}

/// Is Oreyard open already (maybe only in the tray)? Then this shows it.
pub fn show_if_open() -> bool {
    unsafe {
        let Ok(window) = FindWindowW(WINDOW_CLASS, PCWSTR::null()) else {
            return false;
        };
        // Windows only lets the app being used bring a window to the front. That's this one,
        // just opened: pass it on.
        let mut process = 0;
        GetWindowThreadProcessId(window, Some(&mut process));
        let _ = AllowSetForegroundWindow(process);
        PostMessageW(Some(window), OPENED_AGAIN, WPARAM(0), LPARAM(0)).is_ok()
    }
}

unsafe fn open_hidden_window() -> Result<HWND> {
    unsafe {
        let program = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(on_message),
            hInstance: program.into(),
            lpszClassName: WINDOW_CLASS,
            ..Default::default()
        });
        let window = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            WINDOW_CLASS,
            w!("Oreyard"),
            WINDOW_STYLE::default(),
            0,
            0,
            0,
            0,
            None,
            None,
            Some(program.into()),
            None,
        )?;
        put_icon(window, NIM_ADD);
        // When the PC shuts down, close Oreyard before other programs, the servers it runs
        // included: it stops those itself.
        let _ = SetProcessShutdownParameters(0x3ff, 0);
        Ok(window)
    }
}

unsafe fn answer_messages() {
    let mut message = MSG::default();
    unsafe {
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

/// Windows calls this with everything it has to tell the hidden window.
unsafe extern "system" fn on_message(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let Some(shared) = SHARED.get() else {
        return unsafe { DefWindowProcW(window, message, wparam, lparam) };
    };
    const DONE: LRESULT = LRESULT(0);
    unsafe {
        match message {
            ICON_USED => {
                match lparam.0 as u32 {
                    WM_LBUTTONUP => shared.send(AppAction::Show),
                    WM_RBUTTONUP => show_menu(window, shared),
                    _ => {}
                }
                DONE
            }
            STATE_CHANGED => {
                put_icon(window, NIM_MODIFY);
                DONE
            }
            OPENED_AGAIN => {
                shared.send(AppAction::Show);
                DONE
            }
            // The PC is shutting down. "No" (0) makes Windows wait, showing the reason, until
            // Oreyard has quit; then it goes on by itself. Or Oreyard's installer wants to put
            // a newer version in place, which waits without being asked.
            WM_QUERYENDSESSION => {
                let busy = shared.busy() && !for_installer(lparam);
                if busy {
                    let _ = ShutdownBlockReasonCreate(window, w!("Saving your Minecraft world…"));
                }
                shared.send(AppAction::Quit);
                LRESULT(if busy { 0 } else { 1 })
            }
            // It's going ahead, or not after all. When Windows is made to hurry it doesn't wait
            // as asked above, but Oreyard isn't closed before this is answered, or about five
            // seconds have passed: use them.
            WM_ENDSESSION => {
                if wparam.0 != 0 {
                    shared.send(AppAction::Quit);
                    let patience = if for_installer(lparam) { 25_000 } else { 4_500 };
                    wait_until_done(shared, Duration::from_millis(patience));
                }
                let _ = ShutdownBlockReasonDestroy(window);
                DONE
            }
            WM_CLOSE => {
                let _ = DestroyWindow(window);
                DONE
            }
            WM_DESTROY => {
                let _ = Shell_NotifyIconW(NIM_DELETE, &icon_data(window));
                PostQuitMessage(0);
                DONE
            }
            _ if message == shared.taskbar_created => {
                put_icon(window, NIM_ADD);
                DONE
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}

/// Is it an installer that wants Oreyard to quit, rather than the PC shutting down?
fn for_installer(lparam: LPARAM) -> bool {
    lparam.0 as u32 & ENDSESSION_CLOSEAPP != 0
}

/// Waits for Oreyard to stop its servers (it does that on another thread), but not for longer
/// than Windows would.
fn wait_until_done(shared: &Shared, patience: Duration) {
    let start = Instant::now();
    while shared.busy() && start.elapsed() < patience {
        thread::sleep(Duration::from_millis(50));
    }
}

/// Which icon in the tray: the one of this window.
fn icon_data(window: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: 1,
        ..Default::default()
    }
}

/// Puts the icon in the tray ([`NIM_ADD`]), or changes it ([`NIM_MODIFY`]).
unsafe fn put_icon(window: HWND, what: windows::Win32::UI::Shell::NOTIFY_ICON_MESSAGE) {
    let Some(shared) = SHARED.get() else { return };
    let state = shared.state();
    let mut data = icon_data(window);
    data.uFlags = NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
    data.uCallbackMessage = ICON_USED;
    // The text has room for 127 letters and the zero that ends it.
    let text: Vec<u16> = format!("Oreyard\n{}", state.summary())
        .encode_utf16()
        .collect();
    let length = text.len().min(data.szTip.len() - 1);
    data.szTip[..length].copy_from_slice(&text[..length]);
    unsafe {
        let icon = make_icon(state.any_on());
        if let Some(icon) = icon {
            data.uFlags |= NIF_ICON;
            data.hIcon = icon;
        }
        let _ = Shell_NotifyIconW(what, &data);
        // Windows keeps a copy of its own.
        if let Some(icon) = icon {
            let _ = DestroyIcon(icon);
        }
    }
}

/// The logo as a Windows icon, in the size the tray wants.
unsafe fn make_icon(on: bool) -> Option<HICON> {
    let size = u32::try_from(unsafe { GetSystemMetrics(SM_CXSMICON) })
        .ok()
        .filter(|size| *size > 0)
        .unwrap_or(16);
    let picture = logo::tray_picture(size, on)?;
    let mut png = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut png, image::ImageFormat::Png).ok()?;
    // This is the version number Windows wants here, whatever the picture.
    const ICON_VERSION: u32 = 0x0003_0000;
    unsafe {
        CreateIconFromResourceEx(
            &png.into_inner(),
            true,
            ICON_VERSION,
            size as i32,
            size as i32,
            LR_DEFAULTCOLOR,
        )
        .ok()
    }
}

/// Shows the menu at the pointer, and does what's chosen in it.
unsafe fn show_menu(window: HWND, shared: &Shared) {
    // Each line that does something gets a number: its place in this list, plus one, since
    // zero means nothing was chosen.
    let mut actions = Vec::new();
    unsafe {
        let Ok(menu) = build_menu(shared.state().menu(), &mut actions) else {
            return;
        };
        let mut pointer = POINT::default();
        let _ = GetCursorPos(&mut pointer);
        // Without this, clicking somewhere else wouldn't close the menu.
        let _ = SetForegroundWindow(window);
        let chosen = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            pointer.x,
            pointer.y,
            None,
            window,
            None,
        );
        // Destroys its submenus too.
        let _ = DestroyMenu(menu);
        if let Some(index) = usize::try_from(chosen.0)
            .ok()
            .and_then(|n| n.checked_sub(1))
            && index < actions.len()
        {
            shared.send(actions.swap_remove(index));
        }
    }
}

unsafe fn build_menu(items: Vec<Item>, actions: &mut Vec<AppAction>) -> Result<HMENU> {
    unsafe {
        let menu = CreatePopupMenu()?;
        for item in items {
            match item {
                Item::Action { label, action } => {
                    actions.push(action);
                    AppendMenuW(menu, MF_STRING, actions.len(), &menu_text(&label))?;
                }
                Item::Check {
                    label,
                    checked,
                    action,
                } => {
                    actions.push(action);
                    let check = if checked { MF_CHECKED } else { MF_UNCHECKED };
                    AppendMenuW(menu, MF_STRING | check, actions.len(), &menu_text(&label))?;
                }
                Item::Submenu { label, items } => {
                    let submenu = build_menu(items, actions)?;
                    AppendMenuW(menu, MF_POPUP, submenu.0 as usize, &menu_text(&label))?;
                }
                Item::Separator => AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null())?,
            }
        }
        Ok(menu)
    }
}

/// In a menu, `&` underlines the next letter; `&&` is a plain `&`.
fn menu_text(label: &str) -> HSTRING {
    label.replace('&', "&&").into()
}
