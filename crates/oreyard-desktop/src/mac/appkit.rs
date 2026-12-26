//! The few things Oreyard asks macOS (AppKit) itself, past GPUI.
//!
//! Quitting from the Dock, logging out or shutting down asks the app "may I quit?" first.
//! GPUI doesn't answer that question, so macOS would end Oreyard at once and leave its
//! servers running with nothing to stop them. So Oreyard teaches GPUI's app delegate the
//! answer: "not yet" while a world is on, then "now" once every world is saved.
//!
//! It calls Objective-C, which Rust can't check, hence the `unsafe`.

use std::ffi::c_char;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, Sel};
use objc2::{class, msg_send, sel};

// macOS's answers to "may I quit?" (`NSApplicationTerminateReply`).
/// Yes, quit now.
const QUIT_NOW: usize = 1;
/// Wait: the app says yes later, with `replyToApplicationShouldTerminate:`.
const QUIT_LATER: usize = 2;

/// A world is on, or Oreyard is busy with one: quitting has to wait for it.
static BUSY: AtomicBool = AtomicBool::new(false);
/// Oreyard has stopped everything and quits now: the next "may I quit?" is a yes.
static DONE: AtomicBool = AtomicBool::new(false);
/// macOS was told to wait, and waits for the yes.
static WAITING: AtomicBool = AtomicBool::new(false);
/// Starts Oreyard's own safe quit.
static ASK_TO_QUIT: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// Teaches GPUI's app delegate to answer "may I quit?". Must run before the app starts, so
/// macOS sees the answer when GPUI hands it the delegate. `false` if it couldn't be done.
pub fn hook_quit() -> bool {
    // GPUI made this class when the program loaded.
    let Some(delegate) = AnyClass::get(c"GPUIApplicationDelegate") else {
        return false;
    };
    let answer: extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) -> usize = may_i_quit;
    // SAFETY: the class exists and has no method of this name yet (`class_addMethod` refuses
    // to replace one). The function takes and returns what the type text says: an object
    // and a selector (`@:`), one object (`@`), and an unsigned 64-bit number (`Q`, macOS's
    // `NSUInteger`). Objective-C calls methods through a plain function pointer, which is
    // what `Imp` is, so changing the pointer's type is fine.
    let added = unsafe {
        objc2::ffi::class_addMethod(
            (delegate as *const AnyClass).cast_mut(),
            sel!(applicationShouldTerminate:),
            std::mem::transmute::<
                extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) -> usize,
                Imp,
            >(answer),
            c"Q@:@".as_ptr().cast::<c_char>(),
        )
    };
    added.as_bool()
}

/// What starts Oreyard's own safe quit when macOS asks to quit.
pub fn when_asked_to_quit(ask: impl Fn() + Send + Sync + 'static) {
    let _ = ASK_TO_QUIT.set(Box::new(ask));
}

/// Whether a world is on, or Oreyard is busy with one.
pub fn set_busy(busy: bool) {
    BUSY.store(busy, Ordering::Relaxed);
}

/// Whether macOS asked "may I quit?" and is waiting for the yes.
pub fn macos_is_waiting() -> bool {
    WAITING.load(Ordering::Relaxed)
}

/// Oreyard has stopped everything: the next "may I quit?" is a yes.
pub fn set_done() {
    DONE.store(true, Ordering::Relaxed);
}

/// Tells the waiting macOS yes. macOS then ends the app at once, running GPUI's own goodbye,
/// which needs the app free: so call this outside any update of the app.
pub fn say_yes() {
    set_done();
    // SAFETY: on the main thread (the app's own), to the one app object, with a plain
    // yes. That's what AppKit asks for after "wait".
    unsafe {
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let _: () = msg_send![app, replyToApplicationShouldTerminate: Bool::YES];
    }
}

/// macOS's own "About Oreyard" box: the name, version and icon from the app's Info.plist.
pub fn show_about() {
    // SAFETY: on the main thread (menus run there), to the one app object; the argument is
    // the sender, which may be nil.
    unsafe {
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let nobody: *mut AnyObject = std::ptr::null_mut();
        let _: () = msg_send![app, orderFrontStandardAboutPanel: nobody];
    }
}

/// macOS asks "may I quit?". Yes if nothing is on or Oreyard is done; otherwise Oreyard
/// starts its own quit, which stops every world, and macOS waits for it.
extern "C-unwind" fn may_i_quit(
    _delegate: *mut AnyObject,
    _cmd: Sel,
    _app: *mut AnyObject,
) -> usize {
    if DONE.load(Ordering::Relaxed) || !BUSY.load(Ordering::Relaxed) {
        return QUIT_NOW;
    }
    let Some(ask) = ASK_TO_QUIT.get() else {
        return QUIT_NOW;
    };
    if !WAITING.swap(true, Ordering::Relaxed) {
        ask();
    }
    QUIT_LATER
}
