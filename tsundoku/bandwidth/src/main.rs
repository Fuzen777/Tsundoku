//! The service's program: `run` when Windows starts it, `install` and `uninstall` as admin, from the app. It ends with
//! Windows' own error code, which the app says.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
fn main() {
    use tsundoku_bandwidth::{service, setup};

    let result = match std::env::args().nth(1).as_deref() {
        Some("run") => service::run(),
        Some("install") => setup::install(),
        Some("uninstall") => setup::uninstall(),
        _ => Err(std::io::Error::from(std::io::ErrorKind::InvalidInput)),
    };
    if let Err(error) = result {
        eprintln!("{error}");
        std::process::exit(error.raw_os_error().unwrap_or(1));
    }
}

#[cfg(not(windows))]
fn main() {}
