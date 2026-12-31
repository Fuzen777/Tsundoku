//! The helper: Tsundoku's own exe, started by a browser through native messaging when the extension asks for it. It only passes messages between the browser (its standard input and output) and the running app (the
//! pipe), and never downloads: the browser ends it whenever its connection closes. When the app isn't running, it
//! starts it in the tray and tries again for a few seconds, then answers every question with "noApp".

use std::io;
use std::path::Path;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::frames::{read_frame, write_frame};
use super::pipe::{ConnectError, Pipe, pipe_name};
use super::registration::chromium_origin;
use crate::system::RunningProcess;

/// How long the helper waits for an app it started to listen.
const APP_START_WAIT: Duration = Duration::from_secs(10);
/// How often it tries meanwhile.
const RETRY_EVERY: Duration = Duration::from_millis(200);

/// Whether a launch's arguments are a browser starting the helper: Firefox-based browsers pass the path of the
/// helper's manifest, named after the helper (`registration::host_name`), then the extension's ID. Chromium-based ones
/// pass the extension's address, then their window.
pub fn started_by_browser(args: &[String], host: &str) -> bool {
    if args
        .get(1)
        .is_some_and(|origin| *origin == chromium_origin(host))
    {
        return true;
    }
    let manifest = format!("{host}.json");
    args.len() >= 3
        && args.get(1).is_some_and(|path| {
            Path::new(path)
                .file_name()
                .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case(&manifest))
        })
}

/// How the helper starts the app when it isn't running.
pub struct AppStart<'a> {
    pub exe: &'a Path,
    /// The app's own arguments: in the tray.
    pub args: &'a str,
    /// Starts it as File Explorer would, for a browser that is a packaged app (`start`).
    pub through_explorer: fn(&Path, &str) -> io::Result<()>,
}

impl AppStart<'_> {
    /// A packaged browser (Dia) runs its helpers inside its own package, where whatever is written to `AppData` and the
    /// registry stays private to it: an app started from there would see and keep its own copy of its data. So File
    /// Explorer starts the app then, and nothing does if it can't.
    fn start(&self) -> io::Result<()> {
        if browser_process().is_some_and(|browser| crate::system::is_packaged(browser.id)) {
            (self.through_explorer)(self.exe, self.args)
        } else {
            start_app(self.exe, self.args)
        }
    }
}

/// Runs the helper until either side closes, and answers the process's exit code. When the app isn't running, it's
/// started with `app`.
pub fn run(identifier: &str, app: &AppStart<'_>) -> i32 {
    let (sender, from_browser) = mpsc::channel::<Vec<u8>>();
    // What the browser sends is read from the start, so it never waits while the app is reached.
    thread::spawn(move || {
        let mut input = io::stdin().lock();
        while let Ok(Some(message)) = read_frame(&mut input) {
            if sender.send(message).is_err() {
                return;
            }
        }
    });
    let name = pipe_name(identifier);
    let mut first_message: Option<Vec<u8>> = None;
    let pipe = match Pipe::connect(&name) {
        Ok(pipe) => pipe,
        Err(ConnectError::NoApp) => {
            let Ok(first) = from_browser.recv() else {
                return 0;
            };
            if !should_launch_for_first_message(&first) {
                let mut output = io::stdout().lock();
                let _ = reply_no_app_message(&mut output, &first);
                drop(output);
                answer_no_app(&from_browser);
                return 0;
            }
            first_message = Some(first);
            let Some(pipe) = reach_app(&name, app) else {
                if let Some(first) = first_message.as_deref() {
                    let mut output = io::stdout().lock();
                    let _ = reply_no_app_message(&mut output, first);
                }
                answer_no_app(&from_browser);
                return 0;
            };
            pipe
        }
        Err(ConnectError::Other(_)) => {
            let Some(pipe) = reach_app(&name, app) else {
                answer_no_app(&from_browser);
                return 0;
            };
            pipe
        }
    };
    let pipe = std::sync::Arc::new(pipe);
    // The helper's own word first: which browser started it, which the extension can't tell.
    let browser = browser_process();
    let introduction = json!({
        "type": "helper",
        "browser": browser.as_ref().map(|browser| browser_named(&browser.name)),
        "opener": browser.and_then(|browser| crate::system::opener_of(browser.id)),
    });
    if write_frame(&mut &*pipe, introduction.to_string().as_bytes()).is_err() {
        if let Some(first) = first_message.as_deref() {
            let mut output = io::stdout().lock();
            let _ = reply_no_app_message(&mut output, first);
        }
        answer_no_app(&from_browser);
        return 0;
    }
    let to_app = std::sync::Arc::clone(&pipe);
    thread::spawn(move || {
        if let Some(message) = first_message
            && write_frame(&mut &*to_app, &message).is_err()
        {
            std::process::exit(0);
        }
        for message in from_browser {
            if write_frame(&mut &*to_app, &message).is_err() {
                break;
            }
        }
        // The browser closed its side, or the app's is gone: nothing more to pass on.
        std::process::exit(0);
    });
    let mut output = io::stdout().lock();
    while let Ok(Some(message)) = read_frame(&mut &*pipe) {
        if write_frame(&mut output, &message).is_err() {
            break;
        }
    }
    0
}

/// Whether the helper should start Tsundoku in the background when no pipe is listening for `message`:
/// quiet page-restyling, toast overlay forwarding, and popup status probes (`noLaunch: true`, `checkUrls`,
/// `downloadsSnapshot`, `subscribeDownloads`, `unsubscribeDownloads`, `showToast`) never launch Tsundoku on their own.
fn should_launch_for_first_message(message: &[u8]) -> bool {
    let Ok(parsed) = serde_json::from_slice::<Value>(message) else {
        return true;
    };
    if parsed.get("noLaunch").and_then(Value::as_bool) == Some(true) {
        return false;
    }
    !matches!(
        parsed.get("type").and_then(Value::as_str),
        Some(
            "checkUrls"
                | "linkActions"
                | "linkAction"
                | "downloadsSnapshot"
                | "subscribeDownloads"
                | "unsubscribeDownloads"
                | "showToast"
        )
    )
}

/// The app's pipe, starting the app when nothing listens and waiting a few seconds for it.
fn reach_app(name: &str, app: &AppStart<'_>) -> Option<Pipe> {
    let until = Instant::now() + APP_START_WAIT;
    let mut started = false;
    loop {
        match Pipe::connect(name) {
            Ok(pipe) => return Some(pipe),
            Err(ConnectError::NoApp) if !started => {
                started = true;
                if app.start().is_err() {
                    return None;
                }
            }
            Err(_) => {}
        }
        if Instant::now() >= until {
            return None;
        }
        thread::sleep(RETRY_EVERY);
    }
}

/// Replies `{ "replyTo": id, "error": "noApp" }` for a single message if it carried an `"id"`.
fn reply_no_app_message(output: &mut impl io::Write, message: &[u8]) -> bool {
    let Some(id) = serde_json::from_slice::<Value>(message)
        .ok()
        .and_then(|parsed| parsed.get("id").cloned())
    else {
        return true;
    };
    let answer = json!({ "replyTo": id, "error": "noApp" });
    write_frame(output, answer.to_string().as_bytes()).is_ok()
}

/// Answers each question the browser asked so far with "noApp", so the extension knows at once.
fn answer_no_app(from_browser: &Receiver<Vec<u8>>) {
    let mut output = io::stdout().lock();
    while let Ok(message) = from_browser.try_recv() {
        if !reply_no_app_message(&mut output, &message) {
            return;
        }
    }
}

/// The browser's own process, which started this one: the extension sees only the Firefox or Chromium underneath.
fn browser_process() -> Option<RunningProcess> {
    let processes = crate::system::processes();
    let process = |id: u32| processes.iter().find(|process| process.id == id);
    let parent = process(process(std::process::id())?.parent)?;
    // Some Chromium-based browsers start their helpers through a command prompt.
    if parent.name.eq_ignore_ascii_case("cmd.exe") {
        process(parent.parent).cloned()
    } else {
        Some(parent.clone())
    }
}

/// A browser's name from its program's file name ("zen.exe" is Zen).
fn browser_named(program: &str) -> String {
    let stem = program
        .rsplit_once('.')
        .map_or(program, |(stem, _)| stem)
        .to_ascii_lowercase();
    match stem.as_str() {
        "zen" => "Zen".to_owned(),
        "firefox" => "Firefox".to_owned(),
        "librewolf" => "LibreWolf".to_owned(),
        "waterfox" => "Waterfox".to_owned(),
        "floorp" => "Floorp".to_owned(),
        "mercury" => "Mercury".to_owned(),
        "msedge" => "Edge".to_owned(),
        _ => {
            let mut letters = stem.chars();
            letters.next().map_or_else(String::new, |first| {
                first.to_uppercase().chain(letters).collect()
            })
        }
    }
}

/// Starts the app with `args`, out of the browser's reach: it breaks away from the job the browser runs its helpers
/// in (which the browser ends with the helper), inherits none of the helper's handles (the browser's pipes would stay
/// open in it), and has no console.
fn start_app(exe: &Path, args: &str) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED};
    use windows_sys::Win32::System::Threading::{
        CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_PROCESS_GROUP, CREATE_UNICODE_ENVIRONMENT,
        CreateProcessW, DETACHED_PROCESS, PROCESS_INFORMATION, STARTUPINFOW,
    };

    let program: Vec<u16> = exe.as_os_str().encode_wide().chain([0]).collect();
    let start = |flags| -> io::Result<()> {
        let mut command: Vec<u16> = format!("\"{}\" {args}", exe.display())
            .encode_utf16()
            .chain([0])
            .collect();
        // SAFETY: zeroed STARTUPINFOW and PROCESS_INFORMATION are their documented starting states.
        let mut startup: STARTUPINFOW = unsafe { std::mem::zeroed() };
        startup.cb = size_of::<STARTUPINFOW>() as u32;
        // SAFETY: as above.
        let mut started: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: the program's path and the command line are NUL-terminated and outlive the call, which may write
        // into the command line; no handle is inherited; the process's handles are closed below.
        let made = unsafe {
            CreateProcessW(
                program.as_ptr(),
                command.as_mut_ptr(),
                ptr::null(),
                ptr::null(),
                0,
                flags | DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_UNICODE_ENVIRONMENT,
                ptr::null(),
                ptr::null(),
                &raw const startup,
                &raw mut started,
            )
        };
        if made == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: both handles were just made for this process and are closed once.
        unsafe {
            CloseHandle(started.hThread);
            CloseHandle(started.hProcess);
        }
        Ok(())
    };
    match start(CREATE_BREAKAWAY_FROM_JOB) {
        // A job that doesn't allow it: the app then lives as long as the browser lets it.
        Err(error) if error.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) => start(0),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_a_browser_starting_it() {
        let host = "io.github.fuzen777.tsundoku";
        let args = |list: &[&str]| list.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>();
        assert!(started_by_browser(
            &args(&[
                r"C:\Apps\Tsundoku\tsundoku.exe",
                r"C:\Apps\Tsundoku\data\browser-extension\io.github.fuzen777.tsundoku.json",
                "tsundoku@fuzen777",
            ]),
            host
        ));
        assert!(!started_by_browser(&args(&["tsundoku.exe"]), host));
        let from_chromium = args(&[
            r"C:\Apps\Tsundoku\tsundoku.exe",
            "chrome-extension://kkbhlfofkpfjocfcpmfbbogdpoealplg/",
            "--parent-window=0",
        ]);
        assert!(started_by_browser(&from_chromium, host));
        // The daily extension never reaches Tsundoku Dev, nor another extension either.
        assert!(!started_by_browser(&from_chromium, &format!("{host}.dev")));
        assert!(!started_by_browser(
            &args(&[
                "tsundoku.exe",
                "chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/"
            ]),
            host
        ));
        assert!(!started_by_browser(
            &args(&["tsundoku.exe", "--in-tray"]),
            host
        ));
        assert!(!started_by_browser(
            &args(&[
                "tsundoku.exe",
                r"C:\data\browser-extension\io.github.fuzen777.tsundoku.test.json",
                "tsundoku@fuzen777"
            ]),
            host
        ));
        assert!(!started_by_browser(
            &args(&["tsundoku.exe", "magnet:?xt=urn:btih:abc", "x"]),
            host
        ));
    }

    #[test]
    fn names_the_browser_by_its_program() {
        assert_eq!(browser_named("zen.exe"), "Zen");
        assert_eq!(browser_named("FIREFOX.EXE"), "Firefox");
        assert_eq!(browser_named("librewolf.exe"), "LibreWolf");
        assert_eq!(browser_named("someother.exe"), "Someother");
    }

    #[test]
    fn skips_launching_for_quiet_restyling_messages() {
        assert!(!should_launch_for_first_message(
            br#"{"id":"e1","type":"hello","noLaunch":true}"#
        ));
        assert!(!should_launch_for_first_message(
            br#"{"id":"e2","type":"checkUrls","urls":["https://example.com"]}"#
        ));
        assert!(!should_launch_for_first_message(
            br#"{"id":"e5","type":"downloadsSnapshot"}"#
        ));
        assert!(!should_launch_for_first_message(
            br#"{"id":"e6","type":"subscribeDownloads"}"#
        ));
        assert!(!should_launch_for_first_message(
            br#"{"id":"e7","type":"unsubscribeDownloads"}"#
        ));
        assert!(!should_launch_for_first_message(
            br#"{"id":"e8","type":"showToast","toast":{"tone":"success","title":"Taken by Tsundoku"}}"#
        ));
        assert!(should_launch_for_first_message(
            br#"{"id":"e3","type":"hello","enabled":true}"#
        ));
        assert!(should_launch_for_first_message(
            br#"{"id":"e4","type":"offer"}"#
        ));
        assert!(should_launch_for_first_message(b"not-json"));
    }
}
