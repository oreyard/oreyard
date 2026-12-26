//! The `oreyard` command on Windows: printing in the terminal it was typed in.
//!
//! Release builds are a Windows app ("windows" subsystem), not a console program, so Windows
//! gives them no console, even when started from one: whatever they print goes nowhere, and
//! they can't read what's typed. So the command joins the console of the terminal that started
//! it, and points the program's input and output at it. Input or output sent elsewhere
//! (`oreyard list > servers.txt`, `oreyard list | more`) stays where it was sent.
//!
//! Terminals don't wait for a Windows app to end, so the installer puts a small `oreyard.cmd`
//! on the PATH that starts this program and waits for it (`packaging/windows`).

use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_TYPE_UNKNOWN,
    GetFileType, OPEN_EXISTING,
};
use windows::Win32::System::Console::{
    ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_HANDLE,
    STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, SetConsoleCtrlHandler, SetStdHandle,
};
use windows::core::{PCWSTR, w};

/// Joins the console of the terminal this program was started from. Does nothing when it
/// already has one (debug builds are console programs) or when there's no terminal at all.
pub fn attach() {
    // SAFETY: plain calls into Windows, with no pointers of ours.
    if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) }.is_err() {
        return;
    }
    // Ctrl+C must reach `oreyard run`, which stops its server safely when it comes. A program
    // can be started with Ctrl+C switched off (`start /b` does that); this switches it on.
    // SAFETY: no handler routine is passed, only the switch.
    let _ = unsafe { SetConsoleCtrlHandler(None, false) };
    for (which, device) in [
        (STD_INPUT_HANDLE, w!("CONIN$")),
        (STD_OUTPUT_HANDLE, w!("CONOUT$")),
        (STD_ERROR_HANDLE, w!("CONOUT$")),
    ] {
        if !in_use(which)
            && let Ok(console) = open(device)
        {
            // SAFETY: `console` is a handle Windows just gave us, and it stays open.
            let _ = unsafe { SetStdHandle(which, console) };
        }
    }
}

/// Whether one of the program's input and outputs already goes somewhere: a file, a pipe or a
/// console.
fn in_use(which: STD_HANDLE) -> bool {
    // SAFETY: Windows checks the handle itself; a closed or made-up one is "unknown".
    match unsafe { GetStdHandle(which) } {
        Ok(handle) => (unsafe { GetFileType(handle) }) != FILE_TYPE_UNKNOWN,
        Err(_) => false,
    }
}

/// The console's keyboard (`CONIN$`) or screen (`CONOUT$`), opened for reading and writing,
/// which prompts and progress bars need.
fn open(device: PCWSTR) -> windows::core::Result<HANDLE> {
    // SAFETY: `device` is one of the two names above, ending in a zero like Windows wants.
    unsafe {
        CreateFileW(
            device,
            GENERIC_READ.0 | GENERIC_WRITE.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
    }
}
