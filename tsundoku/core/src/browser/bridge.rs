//! The app's end of the hand-over: each helper's connection (the pipe), speaking the extension's messages, which the
//! helper passes on unchanged.
//!
//! - `helper` (the helper's own first word): which browser started it.
//! - `hello`: the extension's version, the browser's, its mode. Answered with the app's version and the extension it
//!   ships, so the extension can say when it's older.
//! - `offer`: a download the browser has. Noted in Seen, looked at (`look`), answered with whether it's strictly
//!   the file and why not.
//! - `decision`: how long the answer took to reach the extension, or that it didn't in time.
//! - `browserFinished`, and `event`s: a download the browser finished or stopped, one it never offered.
//!
//! The extension can also answer the app's questions (`getCookies`), which this step never asks.

use std::fs;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ts_rs::TS;

use super::frames::{read_frame, write_frame};
use super::look::{self, LeftReason, LookAnswer, reason_in_words};
use super::offer::Offer;
use super::registration::HelperRegistration;
use super::seen::{BrowserOutcome, SeenDownload, SeenList};
use crate::app_info::compare_versions;
use crate::atomic_file::write_atomically;
use crate::debug_log::{self, Area};
use crate::site_limits::now_ms;

/// The file in the extension's folder that keeps the last browser connected.
const LAST_CONNECTION_FILE: &str = "last-connection.json";
/// The reason Firefox gives a download the person cancelled.
const CANCELLED_BY_USER: &str = "USER_CANCELED";

/// A browser that connected through the helper.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BrowserConnection {
    /// The browser's program, as "Zen", when the helper could tell.
    pub browser: Option<String>,
    /// What the browser tells extensions it is, as "Firefox 161.0.1".
    pub engine: Option<String>,
    /// The extension's version.
    pub extension: Option<String>,
    /// The extension's mode then: "off" or "look".
    pub mode: Option<String>,
    /// When it said hello, in milliseconds since 1970.
    #[ts(type = "number")]
    pub at: i64,
}

/// Where the hand-over stands, for Settings → Browser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BrowserStatus {
    /// Whether the browser can start this copy as its helper.
    pub helper: HelperRegistration,
    /// Why the app can't hear the helper, when its pipe couldn't be made.
    pub pipe_error: Option<String>,
    /// The last browser that said hello.
    pub last: Option<BrowserConnection>,
    /// Whether a browser is connected now.
    pub connected: bool,
    /// The extension this app ships.
    pub extension: ShippedExtension,
    /// The extension that connected last is older than the one this app ships.
    pub extension_outdated: bool,
}

impl BrowserStatus {
    pub fn new(
        helper: HelperRegistration,
        pipe_error: Option<String>,
        last: Option<BrowserConnection>,
        connected: bool,
        extension: ShippedExtension,
    ) -> Self {
        let extension_outdated = last
            .as_ref()
            .and_then(|last| last.extension.as_deref())
            .is_some_and(|installed| {
                compare_versions(installed, &extension.version) == std::cmp::Ordering::Less
            });
        Self {
            helper,
            pipe_error,
            last,
            connected,
            extension,
            extension_outdated,
        }
    }
}

/// The extension this app ships, packed in the data folder (`extension::write`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ShippedExtension {
    pub version: String,
    /// The packed file's path, unless writing it failed.
    pub file: Option<String>,
    /// Why writing it failed.
    pub error: Option<String>,
}

/// What the bridge tells the app.
pub trait BridgeListener: Send + Sync {
    /// A download in Seen changed.
    fn seen(&self, download: &SeenDownload);
    /// A browser connected or left.
    fn connections_changed(&self);
}

/// The app's end of every helper's connection.
pub struct Bridge {
    seen: SeenList,
    listener: Arc<dyn BridgeListener>,
    client: Client,
    app_version: String,
    /// The version of the extension this app ships, for the extension to compare with its own.
    shipped_extension: Option<String>,
    last_file: PathBuf,
    last: Mutex<Option<BrowserConnection>>,
    open: AtomicUsize,
}

impl Bridge {
    /// A bridge keeping its last connection in `folder` (the data folder's `browser-extension`).
    pub fn new(
        folder: PathBuf,
        app_version: String,
        shipped_extension: Option<String>,
        listener: Arc<dyn BridgeListener>,
    ) -> reqwest::Result<Arc<Self>> {
        let last_file = folder.join(LAST_CONNECTION_FILE);
        let last = fs::read(&last_file)
            .ok()
            .and_then(|kept| serde_json::from_slice(&kept).ok());
        Ok(Arc::new(Self {
            seen: SeenList::default(),
            listener,
            client: look::client()?,
            app_version,
            shipped_extension,
            last_file,
            last: Mutex::new(last),
            open: AtomicUsize::new(0),
        }))
    }

    /// What the browser offered, newest first.
    pub fn seen(&self) -> Vec<SeenDownload> {
        self.seen.list()
    }

    /// The last browser that said hello, kept across restarts.
    pub fn last_connection(&self) -> Option<BrowserConnection> {
        self.last
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Whether a helper is connected now.
    pub fn is_connected(&self) -> bool {
        self.open.load(Ordering::SeqCst) > 0
    }

    /// Listens on the pipe named `name` from a thread of its own, serving each helper on a thread of its own. Fails
    /// when the pipe can't be made (another copy has it).
    #[cfg(windows)]
    pub fn listen(self: &Arc<Self>, name: &str) -> io::Result<()> {
        let mut server = super::pipe::PipeServer::create(name)?;
        let bridge = Arc::clone(self);
        thread::spawn(move || {
            while let Ok(pipe) = server.accept() {
                let bridge = Arc::clone(&bridge);
                thread::spawn(move || bridge.serve(Arc::new(pipe)));
            }
        });
        Ok(())
    }

    /// Serves one helper's connection until it closes.
    pub fn serve<C>(self: &Arc<Self>, connection: Arc<C>)
    where
        C: Send + Sync + 'static,
        for<'a> &'a C: Read + Write,
    {
        self.open.fetch_add(1, Ordering::SeqCst);
        self.listener.connections_changed();
        let mut browser = None;
        while let Ok(Some(message)) = read_frame(&mut &*connection) {
            let Ok(message) = serde_json::from_slice::<Value>(&message) else {
                continue;
            };
            self.handle(&message, &connection, &mut browser);
        }
        self.open.fetch_sub(1, Ordering::SeqCst);
        self.listener.connections_changed();
    }

    fn handle<C>(
        self: &Arc<Self>,
        message: &Value,
        connection: &Arc<C>,
        browser: &mut Option<String>,
    ) where
        C: Send + Sync + 'static,
        for<'a> &'a C: Read + Write,
    {
        // An answer to one of the app's questions, which this step never asks.
        if message.get("replyTo").is_some() {
            return;
        }
        let id = message.get("id").cloned();
        let text = |name: &str| message.get(name).and_then(Value::as_str).map(str::to_owned);
        match message
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default()
        {
            "helper" => *browser = text("browser"),
            "hello" => {
                self.hello(message, browser.clone());
                let answer = json!({
                    "app": "Tsundoku",
                    "version": self.app_version,
                    "extension": self.shipped_extension,
                });
                reply(connection, id, answer);
            }
            "offer" => {
                let Some(offer) = message
                    .get("offer")
                    .cloned()
                    .and_then(|offer| serde_json::from_value::<Offer>(offer).ok())
                else {
                    reply(connection, id, json!({ "error": "not an offer" }));
                    return;
                };
                // Noted at once, so what the browser says of it next finds it.
                self.changed(Some(self.seen.offered(&offer, now_ms())));
                let bridge = Arc::clone(self);
                let connection = Arc::clone(connection);
                // A look may take seconds: the next messages don't wait for it.
                thread::spawn(move || {
                    let answer = bridge.looked(&offer);
                    reply(&connection, id, answer);
                });
            }
            "decision" => {
                if let Some(offer) = text("offerId") {
                    let answered = message.get("answered").and_then(Value::as_bool) == Some(true);
                    let ms = message.get("ms").and_then(Value::as_u64);
                    self.changed(self.seen.decided(&offer, ms.filter(|_| answered)));
                }
            }
            "browserFinished" => {
                if let Some(offer) = text("offerId") {
                    let size = message.get("bytes").and_then(Value::as_u64);
                    self.changed(
                        self.seen
                            .browser_ended(&offer, BrowserOutcome::Finished { size }),
                    );
                }
            }
            "event" => self.event(message),
            _ => {
                if id.is_some() {
                    reply(connection, id, json!({ "error": "unknown message" }));
                }
            }
        }
    }

    fn hello(&self, message: &Value, browser: Option<String>) {
        let engine = message.get("browser").and_then(|info| {
            let name = info.get("name").and_then(Value::as_str)?;
            let version = info
                .get("version")
                .and_then(Value::as_str)
                .unwrap_or_default();
            Some(format!("{name} {version}").trim().to_owned())
        });
        let text = |name: &str| message.get(name).and_then(Value::as_str).map(str::to_owned);
        let connection = BrowserConnection {
            browser,
            engine,
            extension: text("extension"),
            mode: text("mode"),
            at: now_ms(),
        };
        debug_log::write(
            Area::Browser,
            format_args!(
                "{} connected, with the extension {} in {}",
                connection
                    .browser
                    .as_deref()
                    .or(connection.engine.as_deref())
                    .unwrap_or("A browser"),
                connection.extension.as_deref().unwrap_or("?"),
                connection.mode.as_deref().unwrap_or("?"),
            ),
        );
        if let Ok(kept) = serde_json::to_vec(&connection)
            && let Some(folder) = self.last_file.parent()
        {
            let _ = fs::create_dir_all(folder);
            let _ = write_atomically(&self.last_file, &kept);
        }
        *self.last.lock().unwrap_or_else(PoisonError::into_inner) = Some(connection);
        self.listener.connections_changed();
    }

    /// Looks at an offer and answers the extension.
    fn looked(&self, offer: &Offer) -> Value {
        let look = look::look(&self.client, offer);
        self.changed(self.seen.looked(&offer.id, &look.answer));
        let (matched, reason) = match &look.answer {
            LookAnswer::File { .. } => (true, "the file".to_owned()),
            LookAnswer::Left(reason) => (false, reason_in_words(reason)),
        };
        json!({
            "match": matched,
            "reason": reason,
            "status": look.status,
            "ms": u64::try_from(look.took.as_millis()).unwrap_or(u64::MAX),
        })
    }

    fn event(&self, message: &Value) {
        let data = message.get("data").cloned().unwrap_or(Value::Null);
        let text = |name: &str| data.get(name).and_then(Value::as_str).map(str::to_owned);
        match message
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
        {
            "notOffered" => {
                let (Some(id), Some(url)) = (text("id"), text("url")) else {
                    return;
                };
                let method = text("method").unwrap_or_else(|| "POST".to_owned());
                self.changed(Some(self.seen.not_offered(
                    id,
                    &url,
                    text("name").unwrap_or_default(),
                    LeftReason::Form { method },
                    now_ms(),
                )));
            }
            "browserInterrupted" => {
                if let Some(offer) = text("offerId") {
                    let outcome = if text("error").as_deref() == Some(CANCELLED_BY_USER) {
                        BrowserOutcome::Cancelled
                    } else {
                        BrowserOutcome::Failed
                    };
                    self.changed(self.seen.browser_ended(&offer, outcome));
                }
            }
            _ => {}
        }
    }

    fn changed(&self, download: Option<SeenDownload>) {
        if let Some(download) = download {
            self.listener.seen(&download);
        }
    }
}

/// Answers a question, naming it as the extension expects (`replyTo`).
fn reply<C>(connection: &Arc<C>, id: Option<Value>, answer: Value)
where
    for<'a> &'a C: Write,
{
    let Some(id) = id else {
        return;
    };
    let mut answer = answer;
    if let Some(fields) = answer.as_object_mut() {
        fields.insert("replyTo".to_owned(), id);
    }
    // The helper may have left meanwhile: nothing to answer then.
    let _ = write_frame(&mut &**connection, answer.to_string().as_bytes());
}

#[cfg(test)]
mod tests {
    use std::net::{TcpListener, TcpStream};
    use std::time::{Duration, Instant};

    use super::*;
    use crate::browser::SeenVerdict;
    use crate::hosts::test_server::{Reply, TestServer};

    #[derive(Default)]
    struct Heard {
        seen: Mutex<Vec<SeenDownload>>,
        changes: AtomicUsize,
    }

    impl BridgeListener for Heard {
        fn seen(&self, download: &SeenDownload) {
            self.seen.lock().unwrap().push(download.clone());
        }
        fn connections_changed(&self) {
            self.changes.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// A bridge serving one connection over the loopback address, as the pipe would, and the helper's end of it.
    fn connected(folder: &std::path::Path) -> (Arc<Bridge>, Arc<Heard>, TcpStream) {
        let heard = Arc::new(Heard::default());
        let bridge = Bridge::new(
            folder.to_path_buf(),
            "0.2.86".to_owned(),
            Some("0.1.0".to_owned()),
            Arc::clone(&heard) as Arc<dyn BridgeListener>,
        )
        .unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let helper = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (app_end, _) = listener.accept().unwrap();
        let serving = Arc::clone(&bridge);
        thread::spawn(move || serving.serve(Arc::new(app_end)));
        helper
            .set_read_timeout(Some(Duration::from_secs(20)))
            .unwrap();
        (bridge, heard, helper)
    }

    fn send(helper: &TcpStream, message: Value) {
        write_frame(&mut &*helper, message.to_string().as_bytes()).unwrap();
    }

    fn answer(helper: &TcpStream) -> Value {
        let message = read_frame(&mut &*helper).unwrap().unwrap();
        serde_json::from_slice(&message).unwrap()
    }

    fn wait_for(what: impl Fn() -> bool) {
        let until = Instant::now() + Duration::from_secs(10);
        while !what() {
            assert!(Instant::now() < until, "never happened");
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn offer(id: &str, url: &str, size: u64) -> Value {
        json!({
            "id": id, "via": "headers", "url": url, "firstUrl": url, "name": "file.zip", "size": size,
            "kind": "application/zip", "why": "attachment", "page": "https://example.com/post", "frame": "main_frame",
            "storeId": "firefox-default", "headers": [{ "name": "Cookie", "value": "a=1" }],
        })
    }

    #[test]
    fn greets_looks_and_notes_what_the_browser_did() {
        let folder = tempfile::tempdir().unwrap();
        let server = TestServer::start(|request| match request.path.as_str() {
            "/file.zip" => Reply::new(200, vec![1u8; 300]).with("Content-Type", "application/zip"),
            _ => Reply::new(410, "Gone"),
        });
        let (bridge, heard, helper) = connected(folder.path());
        wait_for(|| bridge.is_connected());

        send(&helper, json!({ "type": "helper", "browser": "Zen" }));
        send(
            &helper,
            json!({ "id": "e1", "type": "hello", "extension": "0.1.0", "mode": "look",
                    "browser": { "name": "Firefox", "version": "161.0.1" } }),
        );
        let greeting = answer(&helper);
        assert_eq!(greeting["replyTo"], "e1");
        assert_eq!(greeting["version"], "0.2.86");
        assert_eq!(greeting["extension"], "0.1.0");
        let last = bridge.last_connection().unwrap();
        assert_eq!(last.browser.as_deref(), Some("Zen"));
        assert_eq!(last.engine.as_deref(), Some("Firefox 161.0.1"));
        assert_eq!(last.mode.as_deref(), Some("look"));

        send(
            &helper,
            json!({ "id": "e2", "type": "offer", "mode": "look", "offer": offer("o1", &server.url("/file.zip"), 300) }),
        );
        let verdict = answer(&helper);
        assert_eq!(verdict["replyTo"], "e2");
        assert_eq!(verdict["match"], true);
        assert_eq!(verdict["status"], 200);
        send(
            &helper,
            json!({ "id": "e3", "type": "offer", "mode": "look", "offer": offer("o2", &server.url("/once"), 300) }),
        );
        let refused = answer(&helper);
        assert_eq!(refused["match"], false);
        assert_eq!(refused["reason"], "refused (410)");

        send(
            &helper,
            json!({ "type": "decision", "offerId": "o1", "cancelled": false, "answered": true, "ms": 40 }),
        );
        send(
            &helper,
            json!({ "type": "browserFinished", "offerId": "o1", "bytes": 300 }),
        );
        send(
            &helper,
            json!({ "type": "event", "name": "browserInterrupted", "data": { "offerId": "o2", "error": "USER_CANCELED" } }),
        );
        send(
            &helper,
            json!({ "type": "event", "name": "notOffered",
                    "data": { "id": "n1", "url": "https://forms.example.org/send", "name": "answer.pdf", "method": "POST" } }),
        );
        wait_for(|| bridge.seen().len() == 3 && bridge.seen()[2].browser.is_some());
        let seen = bridge.seen();
        assert_eq!(seen[0].id, "n1");
        assert_eq!(
            seen[0].verdict,
            SeenVerdict::Left {
                reason: LeftReason::Form {
                    method: "POST".to_owned()
                }
            }
        );
        assert_eq!(seen[1].id, "o2");
        assert_eq!(seen[1].browser, Some(BrowserOutcome::Cancelled));
        assert_eq!(seen[2].id, "o1");
        assert_eq!(seen[2].verdict, SeenVerdict::WouldTake);
        assert_eq!(seen[2].answered_in, Some(40));
        assert_eq!(
            seen[2].browser,
            Some(BrowserOutcome::Finished { size: Some(300) })
        );
        assert!(!heard.seen.lock().unwrap().is_empty());

        // Unknown questions are answered, so the extension doesn't wait.
        send(&helper, json!({ "id": "e9", "type": "whatever" }));
        assert_eq!(answer(&helper)["error"], "unknown message");

        // The helper leaves: not connected, and the last browser is kept for the next start.
        drop(helper);
        wait_for(|| !bridge.is_connected());
        let kept = Bridge::new(
            folder.path().to_path_buf(),
            "0.2.86".to_owned(),
            None,
            Arc::new(Heard::default()),
        )
        .unwrap();
        assert_eq!(kept.last_connection(), Some(last));
        assert!(kept.seen().is_empty(), "Seen is never kept");
        let written = fs::read_to_string(folder.path().join(LAST_CONNECTION_FILE)).unwrap();
        assert!(!written.contains("a=1"), "{written}");
        assert!(heard.changes.load(Ordering::SeqCst) >= 3);
    }

    #[test]
    fn says_when_the_installed_extension_is_older() {
        let shipped = |version: &str| ShippedExtension {
            version: version.to_owned(),
            file: None,
            error: None,
        };
        let last = |extension: Option<&str>| BrowserConnection {
            browser: Some("Zen".to_owned()),
            engine: None,
            extension: extension.map(str::to_owned),
            mode: Some("look".to_owned()),
            at: 0,
        };
        let status = |installed, ships| {
            BrowserStatus::new(
                HelperRegistration::Registered,
                None,
                Some(last(installed)),
                false,
                shipped(ships),
            )
            .extension_outdated
        };
        assert!(status(Some("0.1.0"), "0.1.1"));
        assert!(!status(Some("0.1.1"), "0.1.1"));
        assert!(!status(Some("0.2.0"), "0.1.9"));
        assert!(!status(None, "0.1.1"));
    }
}
