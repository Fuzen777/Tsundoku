//! What Tsundoku says when it can't start. A failure while starting (a database it can't read, a WebView that won't
//! open…) used to close it without a word: Tauri panics on an error from `setup`, and a release build aborts on a
//! panic (`panic = "abort"`). Windows' own error box now says why first, then the app closes.

use std::panic;
use std::process;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

/// What the box says. The UI's texts are in strings.ts; this one shows outside it, so it lives here, in the same voice.
mod text {
    pub const TITLE: &str = "Tsundoku Couldn't Start";

    pub fn message(reason: &str) -> String {
        format!(
            "Tsundoku couldn't start and has to close.\n\n{reason}\n\nPress Ctrl+C to copy this message."
        )
    }
}

/// True until the app has started: a panic meanwhile is a failed start.
static STARTING: AtomicBool = AtomicBool::new(true);

/// Shows the box for a panic while starting, before the panic ends the app: Tauri's own failures, such as the window
/// it couldn't make. Called first thing in `run`; a panic once started is left as it was.
pub fn watch() {
    let default_hook = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        default_hook(info);
        // Once only, should another thread panic meanwhile.
        if STARTING.swap(false, Ordering::SeqCst) {
            let reason = info
                .payload()
                .downcast_ref::<&str>()
                .map(|reason| (*reason).to_owned())
                .or_else(|| info.payload().downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "Unknown error".to_owned());
            let reason = match info.location() {
                Some(location) => format!("{reason} ({location})"),
                None => reason,
            };
            show(&reason);
            process::exit(1);
        }
    }));
}

/// The app has started: a panic from now on isn't a failed start.
pub fn started() {
    STARTING.store(false, Ordering::SeqCst);
}

/// Says why Tsundoku couldn't start, then closes it.
pub fn fail(reason: &str) -> ! {
    STARTING.store(false, Ordering::SeqCst);
    eprintln!("Tsundoku couldn't start: {reason}");
    show(reason);
    process::exit(1);
}

/// Shows the box until it's closed, on a thread of its own: its modal loop then pumps none of the half-made window's
/// messages, which Tauri's event loop would otherwise get in the middle of starting.
fn show(reason: &str) {
    let message = text::message(reason);
    let _ = thread::spawn(move || message_box(&message)).join();
}

#[cfg(windows)]
fn message_box(message: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{
        MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MessageBoxW,
    };
    use windows::core::HSTRING;

    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(message),
            &HSTRING::from(text::TITLE),
            MB_OK | MB_ICONERROR | MB_SETFOREGROUND,
        );
    }
}

#[cfg(not(windows))]
fn message_box(_message: &str) {}
