//! The app's end of the hand-over: each helper's connection (the pipe), speaking the extension's messages, which the
//! helper passes on unchanged.
//!
//! - `helper` (the helper's own first word): which browser started it.
//! - `hello`: the extension's version, the browser's, its enabled state. Answered with the app's version, the
//!   extension it ships, and whether Take mode is enabled (`take`).
//! - `offer`: a download the browser has. Noted in Seen, probed (`look::probe`), and answered with `take`, `match`,
//!   `reason`, `status`, `ms`. In Take mode, a matching live `Response` is held briefly until `decision`.
//! - `decision`: how long the answer took, whether the browser's copy was cancelled (Take) or finished first (Adopt).
//! - `browserFinished`, and `event`s: a download the browser finished (adopted in Take mode unless excluded) or stopped,
//!   or a form it never offered.
//! - `getCookies` / `eraseDownload` / `config`: app-to-extension messages over active connections.

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread;
use std::time::Duration;

use reqwest::Url;
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ts_rs::TS;

use super::frames::{read_frame, write_frame};
use super::look::{self, LeftReason, LookAnswer, ProbeBody, reason_in_words};
use super::offer::{Offer, OfferVia, host_of};
use super::picked_folder;
use super::registration::HelperRegistration;
use super::seen::{BrowserOutcome, SEEN_KEPT, SeenDownload, SeenList};
use crate::app_info::compare_versions;
use crate::atomic_file::write_atomically;
use crate::debug_log::{self, Area};
use crate::downloads::{AdoptedDirect, BrowserCookies, TakenDirect};
use crate::pending::files::MAX_FILE_BYTES;
use crate::site_limits::now_ms;

/// The file in the extension's folder that keeps the last browser connected.
const LAST_CONNECTION_FILE: &str = "last-connection.json";
/// The reason Firefox gives a download the person cancelled.
const CANCELLED_BY_USER: &str = "USER_CANCELED";
/// How long an un-decided `PendingTake` keeps its live HTTP `Response` before dropping it.
const PENDING_TAKE_TIMEOUT: Duration = Duration::from_secs(15);
/// How long `cookies_for` waits for the extension to answer `getCookies`.
const COOKIES_WAIT: Duration = Duration::from_secs(5);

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
    /// Whether the extension is paused in this browser ("off") or active ("on" / "look").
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
    /// Whether Tsundoku takes downloads from the browser (Settings → Browser → Take Browser Downloads).
    pub take: bool,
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
        take: bool,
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
            take,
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

/// What the bridge tells the app's UI.
pub trait BridgeListener: Send + Sync {
    /// A download in Seen changed.
    fn seen(&self, download: &SeenDownload);
    /// A browser connected or left, or Take mode changed.
    fn connections_changed(&self);
}

/// How the bridge hands taken or adopted browser downloads and torrents to the core.
pub trait TakeSink: Send + Sync {
    fn take_browser_download(&self, taken: TakenDirect) -> Result<i64, String>;
    fn adopt_browser_download(&self, adopted: AdoptedDirect) -> Result<bool, String>;
    fn is_valid_torrent(&self, bytes: &[u8]) -> bool;
    fn take_browser_torrent(&self, name: &str, bytes: &[u8]) -> Result<bool, String>;
    fn take_browser_magnet(&self, link: &str) -> Result<bool, String>;
    fn browser_connected(&self);
}

trait FrameSender: Send + Sync {
    fn send_json(&self, value: &Value) -> bool;
}

impl<C> FrameSender for C
where
    C: Send + Sync + 'static,
    for<'a> &'a C: Write,
{
    fn send_json(&self, value: &Value) -> bool {
        write_frame(&mut &*self, value.to_string().as_bytes()).is_ok()
    }
}

struct PendingTake {
    offer: Offer,
    browser: Option<String>,
    size: u64,
    body: Option<ProbeBody>,
    conn_id: u64,
}

#[derive(Clone)]
struct AdoptMeta {
    offer: Offer,
    browser: Option<String>,
    conn_id: u64,
}

/// The app's end of every helper's connection.
pub struct Bridge {
    seen: SeenList,
    listener: Arc<dyn BridgeListener>,
    sink: Arc<dyn TakeSink>,
    client: Client,
    app_version: String,
    /// The version of the extension this app ships, for the extension to compare with its own.
    shipped_extension: Option<String>,
    last_file: PathBuf,
    last: Mutex<Option<BrowserConnection>>,
    take: AtomicBool,
    open: AtomicUsize,
    next_conn_id: AtomicU64,
    next_question_id: AtomicU64,
    connections: Mutex<HashMap<u64, Arc<dyn FrameSender>>>,
    pending_questions: Mutex<HashMap<String, mpsc::SyncSender<Value>>>,
    pending_takes: Mutex<HashMap<String, PendingTake>>,
    adoptable: Mutex<VecDeque<(String, AdoptMeta)>>,
    picked_check: fn(&str, Option<&str>) -> bool,
}

impl Bridge {
    /// A bridge keeping its last connection in `folder` (the data folder's `browser-extension`).
    pub fn new(
        folder: PathBuf,
        app_version: String,
        shipped_extension: Option<String>,
        take: bool,
        listener: Arc<dyn BridgeListener>,
        sink: Arc<dyn TakeSink>,
    ) -> reqwest::Result<Arc<Self>> {
        let last_file = folder.join(LAST_CONNECTION_FILE);
        let last = fs::read(&last_file)
            .ok()
            .and_then(|kept| serde_json::from_slice(&kept).ok());
        Ok(Arc::new(Self {
            seen: SeenList::default(),
            listener,
            sink,
            client: look::client()?,
            app_version,
            shipped_extension,
            last_file,
            last: Mutex::new(last),
            take: AtomicBool::new(take),
            open: AtomicUsize::new(0),
            next_conn_id: AtomicU64::new(1),
            next_question_id: AtomicU64::new(1),
            connections: Mutex::new(HashMap::new()),
            pending_questions: Mutex::new(HashMap::new()),
            pending_takes: Mutex::new(HashMap::new()),
            adoptable: Mutex::new(VecDeque::new()),
            picked_check: picked_folder::is_picked_folder,
        }))
    }

    #[cfg(test)]
    fn new_with_picked_check(
        folder: PathBuf,
        app_version: String,
        shipped_extension: Option<String>,
        take: bool,
        listener: Arc<dyn BridgeListener>,
        sink: Arc<dyn TakeSink>,
        picked_check: fn(&str, Option<&str>) -> bool,
    ) -> reqwest::Result<Arc<Self>> {
        let mut bridge = Self::new(folder, app_version, shipped_extension, take, listener, sink)?;
        Arc::get_mut(&mut bridge)
            .expect("unique bridge")
            .picked_check = picked_check;
        Ok(bridge)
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

    /// Whether Take Browser Downloads is enabled.
    pub fn take_enabled(&self) -> bool {
        self.take.load(Ordering::SeqCst)
    }

    /// Updates Take Browser Downloads and pushes `{ "type": "config", "take": ... }` to every connected extension.
    pub fn set_take(&self, take: bool) {
        self.take.store(take, Ordering::SeqCst);
        let msg = json!({ "type": "config", "take": take });
        let senders: Vec<Arc<dyn FrameSender>> = self
            .connections
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .cloned()
            .collect();
        for sender in senders {
            sender.send_json(&msg);
        }
        self.listener.connections_changed();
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
        let conn_id = self.next_conn_id.fetch_add(1, Ordering::SeqCst);
        let cloned = Arc::clone(&connection);
        let sender: Arc<dyn FrameSender> = cloned;
        self.connections
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(conn_id, sender);
        self.open.fetch_add(1, Ordering::SeqCst);
        self.listener.connections_changed();
        let mut browser = None;
        while let Ok(Some(message)) = read_frame(&mut &*connection) {
            let Ok(message) = serde_json::from_slice::<Value>(&message) else {
                continue;
            };
            self.handle(&message, &connection, conn_id, &mut browser);
        }
        self.connections
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&conn_id);
        self.pending_takes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|_, pending| pending.conn_id != conn_id);
        self.open.fetch_sub(1, Ordering::SeqCst);
        self.listener.connections_changed();
    }

    fn handle<C>(
        self: &Arc<Self>,
        message: &Value,
        connection: &Arc<C>,
        conn_id: u64,
        browser: &mut Option<String>,
    ) where
        C: Send + Sync + 'static,
        for<'a> &'a C: Read + Write,
    {
        if let Some(reply_to) = message.get("replyTo").and_then(Value::as_str) {
            let sender = self
                .pending_questions
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(reply_to);
            if let Some(sender) = sender {
                let _ = sender.send(message.clone());
            }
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
                    "take": self.take_enabled(),
                });
                reply(connection, id, answer);
                self.sink.browser_connected();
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
                let take = self.take_enabled();
                let browser_name = browser.clone();
                if offer.via == OfferVia::Downloads
                    && let Some(path) = offer.path.as_deref()
                    && (self.picked_check)(path, browser_name.as_deref())
                {
                    self.changed(Some(self.seen.left_offer(
                        &offer,
                        LeftReason::PickedFolder,
                        now_ms(),
                    )));
                    debug_log::write(
                        Area::Browser,
                        format_args!(
                            "Left a download from {} to the browser: picked folder",
                            offer.file_site()
                        ),
                    );
                    reply(
                        connection,
                        id,
                        json!({
                            "take": false,
                            "match": false,
                            "reason": reason_in_words(&LeftReason::PickedFolder),
                            "status": Value::Null,
                            "ms": 0,
                        }),
                    );
                    return;
                }
                // Noted at once, so what the browser says of it next finds it.
                self.changed(Some(self.seen.offered(&offer, now_ms())));
                if take {
                    // Register adopt metadata synchronously before spawning `looked()` so a fast-finishing
                    // `via: "downloads"` file that reports `browserFinished` before `probe` completes is still adopted.
                    self.remember_adoptable(
                        &offer.id,
                        AdoptMeta {
                            offer: Offer {
                                headers: Vec::new(),
                                ..offer.clone()
                            },
                            browser: browser_name.clone(),
                            conn_id,
                        },
                    );
                }
                let bridge = Arc::clone(self);
                let connection = Arc::clone(connection);
                // A look may take seconds: the next messages don't wait for it.
                thread::spawn(move || {
                    let answer = bridge.looked(offer, take, browser_name, conn_id);
                    reply(&connection, id, answer);
                });
            }
            "decision" => {
                self.decision(message);
            }
            "browserFinished" => {
                if let Some(offer_id) = text("offerId") {
                    let size = message.get("bytes").and_then(Value::as_u64);
                    let path = text("path");
                    let download_id = message.get("downloadId").and_then(Value::as_u64);
                    self.changed(
                        self.seen
                            .browser_ended(&offer_id, BrowserOutcome::Finished { size }),
                    );
                    self.maybe_adopt(&offer_id, path, size, download_id);
                }
            }
            "event" => self.event(message),
            "magnet" => {
                let url = text("url").unwrap_or_default();
                let page = text("page");
                let handled = self.handle_magnet(&url, page.as_deref());
                reply(connection, id, json!({ "handled": handled }));
            }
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
        let mode = text("mode").or_else(|| {
            message
                .get("enabled")
                .and_then(Value::as_bool)
                .map(|enabled| if enabled { "on" } else { "off" }.to_owned())
        });
        let connection = BrowserConnection {
            browser,
            engine,
            extension: text("extension"),
            mode,
            at: now_ms(),
        };
        debug_log::write(
            Area::Browser,
            format_args!(
                "{} connected, with the extension {} ({})",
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

    /// Probes an offer, keeps any live response or verified `.torrent` bytes when in Take mode, and answers the
    /// extension.
    fn looked(
        self: &Arc<Self>,
        offer: Offer,
        take: bool,
        browser: Option<String>,
        conn_id: u64,
    ) -> Value {
        let (look, body) = look::probe_with_torrent_check(&self.client, &offer, take, |bytes| {
            self.sink.is_valid_torrent(bytes)
        });
        if take && let LookAnswer::File { size } = look.answer {
            let id = offer.id.clone();
            self.pending_takes
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(
                    id.clone(),
                    PendingTake {
                        offer: offer.clone(),
                        browser,
                        size,
                        body,
                        conn_id,
                    },
                );
            let bridge = Arc::downgrade(self);
            thread::spawn(move || {
                thread::sleep(PENDING_TAKE_TIMEOUT);
                if let Some(bridge) = bridge.upgrade() {
                    bridge
                        .pending_takes
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .remove(&id);
                }
            });
        }
        self.changed(self.seen.looked(&offer.id, &look.answer));
        let (matched, reason) = match &look.answer {
            LookAnswer::File { .. } => (true, "the file".to_owned()),
            LookAnswer::Left(reason) => (false, reason_in_words(reason)),
        };
        json!({
            "take": take,
            "match": matched,
            "reason": reason,
            "status": look.status,
            "ms": u64::try_from(look.took.as_millis()).unwrap_or(u64::MAX),
        })
    }

    fn decision(self: &Arc<Self>, message: &Value) {
        let Some(offer_id) = message.get("offerId").and_then(Value::as_str) else {
            return;
        };
        let cancelled = message.get("cancelled").and_then(Value::as_bool) == Some(true);
        let answered = message.get("answered").and_then(Value::as_bool) == Some(true);
        let ms = message
            .get("ms")
            .and_then(Value::as_u64)
            .filter(|_| answered);
        let pending = self
            .pending_takes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(offer_id);
        let hold_ms = message
            .get("holdMs")
            .and_then(Value::as_u64)
            .or_else(|| {
                pending
                    .as_ref()
                    .map(|p| u64::try_from(p.offer.hold_duration().as_millis()).unwrap_or(u64::MAX))
            })
            .unwrap_or_else(|| u64::try_from(look::HOLD.as_millis()).unwrap_or(u64::MAX));

        if cancelled && let Some(pending) = pending {
            self.forget_adoptable(offer_id);
            let sink = Arc::clone(&self.sink);
            match pending.body {
                Some(ProbeBody::Torrent(bytes)) => {
                    let name = pending.offer.name.clone();
                    let site = pending.offer.file_site();
                    thread::spawn(move || match sink.take_browser_torrent(&name, &bytes) {
                        Ok(true) => debug_log::write(
                            Area::Browser,
                            format_args!("Took a .torrent from {site} straight to Torrents"),
                        ),
                        Ok(false) => {}
                        Err(error) => debug_log::write(
                            Area::Browser,
                            format_args!("Couldn't add taken .torrent from {site}: {error}"),
                        ),
                    });
                }
                body => {
                    let response = match body {
                        Some(ProbeBody::Stream(resp)) => Some(resp),
                        _ => None,
                    };
                    let taken = TakenDirect {
                        offer: pending.offer,
                        browser: pending.browser,
                        size: pending.size,
                        response,
                    };
                    thread::spawn(move || {
                        if let Err(error) = sink.take_browser_download(taken) {
                            debug_log::write(
                                Area::Browser,
                                format_args!("Couldn't start taken browser download: {error}"),
                            );
                        }
                    });
                }
            }
            self.changed(self.seen.decided(offer_id, ms, hold_ms, true));
            return;
        }

        // Not cancelled: drop any held HTTP response immediately.
        drop(pending);
        self.changed(self.seen.decided(offer_id, ms, hold_ms, false));

        if message.get("browserFinished").and_then(Value::as_bool) == Some(true) {
            let bytes = message.get("bytes").and_then(Value::as_u64);
            let path = message
                .get("path")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let download_id = message.get("downloadId").and_then(Value::as_u64);
            self.changed(
                self.seen
                    .browser_ended(offer_id, BrowserOutcome::Finished { size: bytes }),
            );
            self.maybe_adopt(offer_id, path, bytes, download_id);
        }
    }

    fn handle_magnet(&self, url: &str, page: Option<&str>) -> bool {
        let trimmed = url.trim();
        if !self.take_enabled() || !trimmed.to_ascii_lowercase().starts_with("magnet:") {
            return false;
        }
        let site = page
            .and_then(host_of)
            .unwrap_or_else(|| "browser".to_owned());
        match self.sink.take_browser_magnet(trimmed) {
            Ok(true) => {
                let id = format!(
                    "m{}-{}",
                    now_ms(),
                    self.next_question_id.fetch_add(1, Ordering::SeqCst)
                );
                let name = magnet_display_name(trimmed);
                self.changed(Some(self.seen.taken_magnet(
                    id,
                    page.unwrap_or(""),
                    name,
                    now_ms(),
                )));
                debug_log::write(
                    Area::Browser,
                    format_args!("Added a magnet link from {site} straight to Torrents"),
                );
                true
            }
            Ok(false) => false,
            Err(error) => {
                debug_log::write(
                    Area::Browser,
                    format_args!("Couldn't add magnet link from {site}: {error}"),
                );
                false
            }
        }
    }

    fn maybe_adopt(
        self: &Arc<Self>,
        offer_id: &str,
        path: Option<String>,
        size: Option<u64>,
        download_id: Option<u64>,
    ) {
        if !self.take_enabled() {
            return;
        }
        let Some(path) = path.filter(|path| !path.trim().is_empty()) else {
            return;
        };
        let Some(meta) = self.forget_adoptable(offer_id) else {
            return;
        };
        if (self.picked_check)(&path, meta.browser.as_deref()) {
            debug_log::write(
                Area::Browser,
                format_args!(
                    "Left a finished download from {} in its picked folder",
                    meta.offer.file_site()
                ),
            );
            return;
        }
        let bridge = Arc::clone(self);
        let offer_id = offer_id.to_owned();
        let is_torrent = meta.offer.is_torrent() || path.to_ascii_lowercase().ends_with(".torrent");
        thread::spawn(move || {
            let site = meta.offer.file_site();
            let source_path = PathBuf::from(&path);
            if is_torrent {
                let Ok(bytes) = read_adopted_torrent(&source_path) else {
                    return;
                };
                if !bridge.sink.is_valid_torrent(&bytes) {
                    return;
                }
                let name = source_path
                    .file_name()
                    .map(|part| part.to_string_lossy().into_owned())
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| meta.offer.name.clone());
                match bridge.sink.take_browser_torrent(&name, &bytes) {
                    Ok(true) => {
                        remove_adopted_file(&source_path);
                        bridge.changed(bridge.seen.adopted(&offer_id));
                        if let Some(download_id) = download_id {
                            bridge.send_erase_download(meta.conn_id, download_id);
                        }
                        debug_log::write(
                            Area::Browser,
                            format_args!("Adopted a finished .torrent from {site}"),
                        );
                    }
                    Ok(false) => {}
                    Err(error) => {
                        debug_log::write(
                            Area::Browser,
                            format_args!("Couldn't adopt .torrent from {site}: {error}"),
                        );
                    }
                }
                return;
            }
            let adopted = AdoptedDirect {
                offer: meta.offer,
                browser: meta.browser,
                source_path,
                size,
            };
            match bridge.sink.adopt_browser_download(adopted) {
                Ok(true) => {
                    bridge.changed(bridge.seen.adopted(&offer_id));
                    if let Some(download_id) = download_id {
                        bridge.send_erase_download(meta.conn_id, download_id);
                    }
                    debug_log::write(
                        Area::Browser,
                        format_args!("Adopted a finished browser download from {site}"),
                    );
                }
                Ok(false) => {}
                Err(error) => {
                    debug_log::write(
                        Area::Browser,
                        format_args!("Couldn't adopt browser download from {site}: {error}"),
                    );
                }
            }
        });
    }

    fn remember_adoptable(&self, offer_id: &str, meta: AdoptMeta) {
        let mut adoptable = self
            .adoptable
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        adoptable.retain(|(id, _)| id != offer_id);
        adoptable.push_back((offer_id.to_owned(), meta));
        while adoptable.len() > SEEN_KEPT {
            adoptable.pop_front();
        }
    }

    fn forget_adoptable(&self, offer_id: &str) -> Option<AdoptMeta> {
        let mut adoptable = self
            .adoptable
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let pos = adoptable.iter().position(|(id, _)| id == offer_id)?;
        adoptable.remove(pos).map(|(_, meta)| meta)
    }

    fn send_erase_download(&self, conn_id: u64, download_id: u64) {
        let sender = self
            .connections
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&conn_id)
            .cloned();
        if let Some(sender) = sender {
            sender.send_json(&json!({ "type": "eraseDownload", "downloadId": download_id }));
        }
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
                    self.forget_adoptable(&offer);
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

impl BrowserCookies for Bridge {
    fn cookies_for(&self, url: &str, store_id: Option<&str>) -> Option<String> {
        let senders: Vec<Arc<dyn FrameSender>> = self
            .connections
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .cloned()
            .collect();
        let sender = senders.into_iter().last()?;
        let id = format!("a{}", self.next_question_id.fetch_add(1, Ordering::SeqCst));
        let (tx, rx) = mpsc::sync_channel(1);
        self.pending_questions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id.clone(), tx);
        let request = json!({
            "id": id,
            "type": "getCookies",
            "url": url,
            "storeId": store_id,
        });
        if !sender.send_json(&request) {
            self.pending_questions
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&id);
            return None;
        }
        let reply = match rx.recv_timeout(COOKIES_WAIT) {
            Ok(reply) => reply,
            Err(_) => {
                self.pending_questions
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .remove(&id);
                return None;
            }
        };
        if !reply.get("refused").is_none_or(Value::is_null) {
            return None;
        }
        let pairs: Vec<String> = reply
            .get("cookies")
            .and_then(Value::as_array)?
            .iter()
            .filter_map(|cookie| {
                let name = cookie.get("name")?.as_str()?;
                let value = cookie.get("value")?.as_str()?;
                (!name.is_empty()).then(|| format!("{name}={value}"))
            })
            .collect();
        Some(pairs.join("; "))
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

fn magnet_display_name(magnet: &str) -> String {
    Url::parse(magnet)
        .ok()
        .and_then(|url| {
            url.query_pairs()
                .find(|(key, value)| key == "dn" && !value.trim().is_empty())
                .map(|(_, value)| value.into_owned())
        })
        .unwrap_or_else(|| "Magnet Link".to_owned())
}

fn read_adopted_torrent(path: &Path) -> Result<Vec<u8>, String> {
    for attempt in 0..20 {
        if let Ok(metadata) = fs::metadata(path)
            && metadata.is_file()
            && metadata.len() <= MAX_FILE_BYTES
            && let Ok(bytes) = fs::read(path)
            && bytes.len() as u64 == metadata.len()
        {
            return Ok(bytes);
        }
        if attempt < 19 {
            thread::sleep(Duration::from_millis(100));
        }
    }
    Err("couldn't read finished .torrent file".to_owned())
}

fn remove_adopted_file(path: &Path) {
    for attempt in 0..20 {
        if !path.exists() {
            return;
        }
        match fs::remove_file(path) {
            Ok(()) => return,
            Err(error)
                if attempt < 19
                    && (error.kind() == io::ErrorKind::PermissionDenied
                        || matches!(error.raw_os_error(), Some(32 | 33))) =>
            {
                thread::sleep(Duration::from_millis(100));
            }
            Err(_) => return,
        }
    }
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

    #[derive(Default)]
    struct TestSink {
        taken: Mutex<Vec<TakenDirect>>,
        adopted: Mutex<Vec<AdoptedDirect>>,
        torrents: Mutex<Vec<(String, Vec<u8>)>>,
        magnets: Mutex<Vec<String>>,
        connected: AtomicUsize,
    }

    impl TakeSink for TestSink {
        fn take_browser_download(&self, taken: TakenDirect) -> Result<i64, String> {
            self.taken.lock().unwrap().push(taken);
            Ok(1)
        }
        fn adopt_browser_download(&self, adopted: AdoptedDirect) -> Result<bool, String> {
            self.adopted.lock().unwrap().push(adopted);
            Ok(true)
        }
        fn is_valid_torrent(&self, bytes: &[u8]) -> bool {
            bytes.starts_with(b"d4:info")
        }
        fn take_browser_torrent(&self, name: &str, bytes: &[u8]) -> Result<bool, String> {
            self.torrents
                .lock()
                .unwrap()
                .push((name.to_owned(), bytes.to_vec()));
            Ok(true)
        }
        fn take_browser_magnet(&self, link: &str) -> Result<bool, String> {
            self.magnets.lock().unwrap().push(link.to_owned());
            Ok(true)
        }
        fn browser_connected(&self) {
            self.connected.fetch_add(1, Ordering::SeqCst);
        }
    }

    fn connected_with(
        folder: &std::path::Path,
        take: bool,
        picked_check: fn(&str, Option<&str>) -> bool,
    ) -> (Arc<Bridge>, Arc<Heard>, Arc<TestSink>, TcpStream) {
        let heard = Arc::new(Heard::default());
        let sink = Arc::new(TestSink::default());
        let bridge = Bridge::new_with_picked_check(
            folder.to_path_buf(),
            "0.2.106".to_owned(),
            Some("0.2.0".to_owned()),
            take,
            Arc::clone(&heard) as Arc<dyn BridgeListener>,
            Arc::clone(&sink) as Arc<dyn TakeSink>,
            picked_check,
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
        (bridge, heard, sink, helper)
    }

    /// A bridge serving one connection over the loopback address, as the pipe would, and the helper's end of it.
    fn connected(
        folder: &std::path::Path,
        take: bool,
    ) -> (Arc<Bridge>, Arc<Heard>, Arc<TestSink>, TcpStream) {
        connected_with(folder, take, |_, _| false)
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
        let (bridge, heard, sink, helper) = connected(folder.path(), false);
        wait_for(|| bridge.is_connected());

        send(&helper, json!({ "type": "helper", "browser": "Zen" }));
        send(
            &helper,
            json!({ "id": "e1", "type": "hello", "extension": "0.2.0", "enabled": true,
                    "browser": { "name": "Firefox", "version": "161.0.1" } }),
        );
        let greeting = answer(&helper);
        assert_eq!(greeting["replyTo"], "e1");
        assert_eq!(greeting["version"], "0.2.106");
        assert_eq!(greeting["extension"], "0.2.0");
        assert_eq!(greeting["take"], false);
        assert_eq!(sink.connected.load(Ordering::SeqCst), 1);
        let last = bridge.last_connection().unwrap();
        assert_eq!(last.browser.as_deref(), Some("Zen"));
        assert_eq!(last.engine.as_deref(), Some("Firefox 161.0.1"));
        assert_eq!(last.mode.as_deref(), Some("on"));

        send(
            &helper,
            json!({ "id": "e2", "type": "offer", "offer": offer("o1", &server.url("/file.zip"), 300) }),
        );
        let verdict = answer(&helper);
        assert_eq!(verdict["replyTo"], "e2");
        assert_eq!(verdict["take"], false);
        assert_eq!(verdict["match"], true);
        assert_eq!(verdict["status"], 200);
        send(
            &helper,
            json!({ "id": "e3", "type": "offer", "offer": offer("o2", &server.url("/once"), 300) }),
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
            "0.2.106".to_owned(),
            None,
            false,
            Arc::new(Heard::default()),
            Arc::new(TestSink::default()),
        )
        .unwrap();
        assert_eq!(kept.last_connection(), Some(last));
        assert!(kept.seen().is_empty(), "Seen is never kept");
        let written = fs::read_to_string(folder.path().join(LAST_CONNECTION_FILE)).unwrap();
        assert!(!written.contains("a=1"), "{written}");
        assert!(heard.changes.load(Ordering::SeqCst) >= 3);
    }

    #[test]
    fn takes_adopts_and_asks_cookies_when_take_is_on() {
        let folder = tempfile::tempdir().unwrap();
        let server = TestServer::start(|request| match request.path.as_str() {
            "/take.zip" => {
                Reply::new(200, b"zip-body".to_vec()).with("Content-Type", "application/zip")
            }
            "/once.zip" => Reply::new(410, "Gone"),
            _ => Reply::new(404, "Missing"),
        });
        let (bridge, _, sink, helper) = connected(folder.path(), true);
        wait_for(|| bridge.is_connected());

        // 1. Taken download hands live response to sink and marks SeenVerdict::Taken.
        send(
            &helper,
            json!({ "id": "e1", "type": "offer", "offer": offer("o-take", &server.url("/take.zip"), 8) }),
        );
        let verdict = answer(&helper);
        assert_eq!(verdict["take"], true);
        assert_eq!(verdict["match"], true);
        send(
            &helper,
            json!({ "type": "decision", "offerId": "o-take", "cancelled": true, "answered": true, "ms": 35, "holdMs": 3000 }),
        );
        wait_for(|| sink.taken.lock().unwrap().len() == 1);
        assert!(sink.taken.lock().unwrap()[0].response.is_some());
        wait_for(|| {
            bridge
                .seen()
                .iter()
                .any(|entry| entry.id == "o-take" && entry.verdict == SeenVerdict::Taken)
        });

        // 2. Refusal finished by browser is adopted and extension is told to erase it.
        send(
            &helper,
            json!({ "id": "e2", "type": "offer", "offer": offer("o-refuse", &server.url("/once.zip"), 128) }),
        );
        let refused = answer(&helper);
        assert_eq!(refused["match"], false);
        send(
            &helper,
            json!({ "type": "decision", "offerId": "o-refuse", "cancelled": false, "answered": true, "ms": 20, "holdMs": 3000 }),
        );
        send(
            &helper,
            json!({ "type": "browserFinished", "offerId": "o-refuse", "downloadId": 77, "path": r"C:\Downloads\once.zip", "bytes": 128 }),
        );
        let erase = answer(&helper);
        assert_eq!(erase["type"], "eraseDownload");
        assert_eq!(erase["downloadId"], 77);
        wait_for(|| sink.adopted.lock().unwrap().len() == 1);
        wait_for(|| {
            bridge
                .seen()
                .iter()
                .any(|entry| entry.id == "o-refuse" && entry.verdict == SeenVerdict::Adopted)
        });

        // 3. set_take broadcasts live config update.
        bridge.set_take(false);
        let config = answer(&helper);
        assert_eq!(config["type"], "config");
        assert_eq!(config["take"], false);

        // 4. BrowserCookies asks extension over the connection.
        let cookie_bridge = Arc::clone(&bridge);
        let handle = thread::spawn(move || {
            cookie_bridge.cookies_for("https://example.com/file.zip", Some("firefox-default"))
        });
        let question = answer(&helper);
        assert_eq!(question["type"], "getCookies");
        assert_eq!(question["url"], "https://example.com/file.zip");
        send(
            &helper,
            json!({ "replyTo": question["id"], "cookies": [{ "name": "sid", "value": "xyz" }], "refused": null }),
        );
        assert_eq!(handle.join().unwrap().as_deref(), Some("sid=xyz"));
    }

    #[test]
    fn picked_folder_headers_refusal_is_never_adopted() {
        let folder = tempfile::tempdir().unwrap();
        let server = TestServer::start(|_| Reply::new(410, "Gone"));
        let (bridge, _, sink, helper) =
            connected_with(folder.path(), true, |path, _| path.contains("Picked"));
        wait_for(|| bridge.is_connected());

        send(
            &helper,
            json!({ "id": "e1", "type": "offer", "offer": offer("o-picked", &server.url("/once.zip"), 128) }),
        );
        let refused = answer(&helper);
        assert_eq!(refused["match"], false);
        send(
            &helper,
            json!({ "type": "decision", "offerId": "o-picked", "cancelled": false, "answered": true, "ms": 20, "holdMs": 3000 }),
        );
        send(
            &helper,
            json!({ "type": "browserFinished", "offerId": "o-picked", "downloadId": 88, "path": r"D:\Picked\once.zip", "bytes": 128 }),
        );
        // Still responsive (`whatever` comes back, no `eraseDownload` was sent ahead of it) and never adopted.
        send(&helper, json!({ "id": "ping", "type": "whatever" }));
        assert_eq!(answer(&helper)["replyTo"], "ping");
        assert!(sink.adopted.lock().unwrap().is_empty());
    }

    #[test]
    fn takes_adopts_torrents_and_handles_magnets() {
        let folder = tempfile::tempdir().unwrap();
        let torrent_bytes = b"d4:infod4:name4:testee".to_vec();
        let body = torrent_bytes.clone();
        let server = TestServer::start(move |request| match request.path.as_str() {
            "/download.php?id=5" => {
                Reply::new(200, body.clone()).with("Content-Type", "application/x-bittorrent")
            }
            "/once.torrent" => Reply::new(410, "Gone"),
            _ => Reply::new(404, "Missing"),
        });
        let (bridge, _, sink, helper) = connected(folder.path(), true);
        wait_for(|| bridge.is_connected());

        // 1. Taken .torrent routes to take_browser_torrent (never take_browser_download).
        let mut t_offer = offer("t-take", &server.url("/download.php?id=5"), 22);
        t_offer["name"] = json!("download.php");
        t_offer["kind"] = json!("application/x-bittorrent");
        send(
            &helper,
            json!({ "id": "t1", "type": "offer", "offer": t_offer }),
        );
        let verdict = answer(&helper);
        assert_eq!(verdict["match"], true);
        send(
            &helper,
            json!({ "type": "decision", "offerId": "t-take", "cancelled": true, "answered": true, "ms": 20, "holdMs": 3000 }),
        );
        wait_for(|| sink.torrents.lock().unwrap().len() == 1);
        assert!(sink.taken.lock().unwrap().is_empty());

        // 2. Adopted .torrent (410 refusal) reads finished file, adds to Torrents, deletes disk file, erases browser entry.
        let saved_torrent = folder.path().join("once.torrent");
        fs::write(&saved_torrent, &torrent_bytes).unwrap();
        let mut r_offer = offer("t-refuse", &server.url("/once.torrent"), 22);
        r_offer["name"] = json!("once.torrent");
        r_offer["kind"] = json!("application/x-bittorrent");
        send(
            &helper,
            json!({ "id": "t2", "type": "offer", "offer": r_offer }),
        );
        assert_eq!(answer(&helper)["match"], false);
        send(
            &helper,
            json!({ "type": "decision", "offerId": "t-refuse", "cancelled": false, "answered": true, "ms": 15, "holdMs": 3000 }),
        );
        send(
            &helper,
            json!({ "type": "browserFinished", "offerId": "t-refuse", "downloadId": 99, "path": saved_torrent.display().to_string(), "bytes": 22 }),
        );
        let erase = answer(&helper);
        assert_eq!(erase["type"], "eraseDownload");
        assert_eq!(erase["downloadId"], 99);
        wait_for(|| sink.torrents.lock().unwrap().len() == 2 && !saved_torrent.exists());
        assert!(sink.adopted.lock().unwrap().is_empty());

        // 3. Magnet click message adds magnet directly and records SeenVerdict::Taken.
        let magnet_url = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=Release%20Pack&tr=https://tracker.example/passkey-secret";
        send(
            &helper,
            json!({ "id": "m1", "type": "magnet", "url": magnet_url, "page": "https://site.example/view" }),
        );
        let mag_reply = answer(&helper);
        assert_eq!(mag_reply["handled"], true);
        assert_eq!(sink.magnets.lock().unwrap().as_slice(), [magnet_url]);
        let seen = bridge.seen();
        assert_eq!(seen[0].name, "Release Pack");
        assert_eq!(seen[0].site, "site.example");
        assert_eq!(seen[0].verdict, SeenVerdict::Taken);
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
            mode: Some("on".to_owned()),
            at: 0,
        };
        let status = |installed, ships| {
            BrowserStatus::new(
                HelperRegistration::Registered,
                None,
                false,
                Some(last(installed)),
                false,
                shipped(ships),
            )
            .extension_outdated
        };
        assert!(status(Some("0.1.0"), "0.2.0"));
        assert!(!status(Some("0.2.0"), "0.2.0"));
        assert!(!status(Some("0.3.0"), "0.2.9"));
        assert!(!status(None, "0.2.0"));
    }
}
