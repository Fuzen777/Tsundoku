//! Settings → Sign-Ins: Tsundoku's own sign-in to Pixiv (`tsundoku_core::pixiv_account`). Sign In opens Pixiv's own
//! login page in a window of Tsundoku's (label `pixiv-sign-in`), with a lasting browser profile of its own
//! (`DataPaths::accounts_browser_folder`), no capability, and only Pixiv's pages and the sign-in services its login
//! offers. The person types and clicks there; Tsundoku never does. When the login ends, the window's navigation to
//! Pixiv's callback carries a one-time code (`pixiv_account::code_in`), which is taken, never loaded, and turned into
//! the token on a thread of its own; the window then closes and `pixiv-account-changed` tells the UI, or
//! `pixiv-sign-in-failed` says why it didn't work.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread;

use tauri::webview::{NewWindowResponse, PageLoadEvent, PermissionKind, PermissionResponse};
use tauri::{
    AppHandle, Emitter, Manager, State, Url, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};
use tsundoku_core::data_folder::DataPaths;
use tsundoku_core::debug_log::{self, Area};
use tsundoku_core::fanbox_account::{self, FanboxSignIn};
use tsundoku_core::pixiv_account::{self, AccountError, PixivAccount, PixivLogin};
use tsundoku_core::site_accounts::{
    self, SiteCookie, SiteSignIn, SiteSignInError, SiteSignInKind, SiteSignInSessionState,
};
use tsundoku_core::site_limits::now_ms;

use crate::DataFolder;
use crate::web_reader::{self, KeptReader, PageReader};

const LABEL: &str = "pixiv-sign-in";
const WIDTH: f64 = 520.0;
const HEIGHT: f64 = 760.0;
/// Pixiv's own domains, which its login moves between.
const PIXIV_DOMAINS: [&str; 2] = ["pixiv.net", "pixiv.co.jp"];
/// The sign-in services Pixiv's login offers besides its own (Google, Apple, X, Facebook), with the pages their
/// sign-ins go through.
const SIGN_IN_SERVICES: [&str; 9] = [
    "accounts.google.com",
    "accounts.youtube.com",
    "appleid.apple.com",
    "idmsa.apple.com",
    "x.com",
    "twitter.com",
    "api.twitter.com",
    "facebook.com",
    "m.facebook.com",
];
const ACCOUNT_CHANGED_EVENT: &str = "pixiv-account-changed";
const SIGN_IN_FAILED_EVENT: &str = "pixiv-sign-in-failed";

/// The window's title.
const TITLE: &str = "Sign In to Pixiv";

const FANBOX_LABEL: &str = "fanbox-sign-in";
const FANBOX_TITLE: &str = "Sign In to Fanbox";
/// Fanbox's sign-in, which goes through Pixiv's and comes back to Fanbox's home page.
const FANBOX_LOGIN: &str = "https://www.fanbox.cc/login?return_to=https%3A%2F%2Fwww.fanbox.cc%2F";
const FANBOX_DOMAIN: &str = "fanbox.cc";
const FANBOX_HOME: &str = "www.fanbox.cc";
/// A page of Fanbox's own to ask its API from, and the request that tells whether the session is signed in (401
/// signed out, the creators supported otherwise).
const FANBOX_PAGE: &str = "https://www.fanbox.cc/robots.txt";
const FANBOX_SIGNED_IN_CHECK: &str = "https://api.fanbox.cc/post.listSupporting?limit=1";
const FANBOX_CHECK_LABEL: &str = "fanbox-sign-in-check";
const FANBOX_READER_LABEL: &str = "fanbox-reader";
/// Fanbox's file server, whose session cookie its supported posts' files need.
const FANBOX_FILES: &str = "https://downloads.fanbox.cc/";
static FANBOX_READER: OnceLock<Arc<KeptReader>> = OnceLock::new();
/// The pause between two of Fanbox's requests, at random within it: Fanbox, like Pixiv, flags requests made with no
/// pause between them.
const FANBOX_PAUSE_MS: (u64, u64) = (1000, 2000);
const FANBOX_CHANGED_EVENT: &str = "fanbox-sign-in-changed";
const FANBOX_FAILED_EVENT: &str = "fanbox-sign-in-failed";

const SITE_SIGN_IN_LABEL: &str = "site-sign-in";
const SITE_SIGN_IN_WIDTH: f64 = 960.0;
const SITE_SIGN_IN_HEIGHT: f64 = 740.0;
const SITE_SIGN_INS_CHANGED_EVENT: &str = "site-sign-ins-changed";
const SITE_SIGN_IN_SESSION_EVENT: &str = "site-sign-in-session-changed";
static NEXT_SITE_SESSION: AtomicU64 = AtomicU64::new(1);

struct ActiveSiteSignIn {
    session_id: String,
    window_label: String,
    site: String,
    label: String,
    url: String,
    existing_id: Option<String>,
    profile_dir: PathBuf,
    window_open: bool,
    buffered_cookies: Option<Vec<SiteCookie>>,
}

impl ActiveSiteSignIn {
    fn snapshot(&self) -> SiteSignInSessionState {
        SiteSignInSessionState {
            session_id: self.session_id.clone(),
            site: self.site.clone(),
            label: self.label.clone(),
            url: self.url.clone(),
            window_open: self.window_open,
            captured_count: self.buffered_cookies.as_ref().map_or(0, |cookies| {
                u32::try_from(cookies.len()).unwrap_or(u32::MAX)
            }),
            existing_id: self.existing_id.clone(),
        }
    }
}

/// Active general-purpose WebView2 site sign-in session state managed by Tauri.
#[derive(Default)]
pub struct SiteSignInSessions(Mutex<Option<ActiveSiteSignIn>>);

impl SiteSignInSessions {
    fn snapshot(&self) -> Option<SiteSignInSessionState> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(ActiveSiteSignIn::snapshot)
    }
}

/// The pixiv account Tsundoku is signed in to, if any.
#[tauri::command]
pub fn pixiv_account() -> Option<PixivAccount> {
    pixiv_account::account()
}

/// Opens the sign-in window on Pixiv's login page, or brings it forward when it's open. `async`, as making a window
/// from a command that runs on the main thread deadlocks on Windows: the window stays on a blank page.
#[tauri::command]
pub async fn sign_in_to_pixiv(
    app: AppHandle,
    data_folder: State<'_, DataFolder>,
) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.unminimize();
        let _ = window.set_focus();
        return Ok(());
    }
    let login = PixivLogin::start().map_err(|error| error.to_string())?;
    let url = Url::parse(&login.url()).map_err(|error| error.to_string())?;
    let profile = DataPaths::new(data_folder.path.clone()).accounts_browser_folder();
    let login = Arc::new(login);
    // The login's end is taken once, even if Pixiv sends the page on to its app's own link too.
    let taken = Arc::new(AtomicBool::new(false));
    let finisher = app.clone();
    let builder = WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::External(url))
        .title(TITLE)
        .inner_size(WIDTH, HEIGHT)
        .center()
        .data_directory(profile)
        .on_navigation(move |url| {
            if let Some(code) = pixiv_account::code_in(url.as_str()) {
                if !taken.swap(true, Ordering::SeqCst) {
                    finish(finisher.clone(), Arc::clone(&login), code);
                }
                return false;
            }
            is_login_page(url)
        })
        .on_permission_request(|_, kind| permission(kind))
        // Pixiv's login opens nothing in a window of its own; a page that tries is refused.
        .on_new_window(|_, _| NewWindowResponse::Deny);
    builder.build().map_err(|error| error.to_string())?;
    Ok(())
}

/// Forgets the sign-in, and the window's own (its browser profile), so signing in again shows Pixiv's login page.
#[tauri::command]
pub async fn sign_out_of_pixiv(
    app: AppHandle,
    data_folder: State<'_, DataFolder>,
) -> Result<(), AccountError> {
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.destroy();
    }
    if let Some(window) = app.get_webview_window(FANBOX_LABEL) {
        let _ = window.destroy();
    }
    pixiv_account::forget()?;
    // Fanbox's sign-in lives in the same profile.
    fanbox_account::forget();
    // Best effort: a profile still in use (a window just closed) stays, and Pixiv then signs in again at once.
    let _ = fs::remove_dir_all(DataPaths::new(data_folder.path.clone()).accounts_browser_folder());
    let _ = app.emit(ACCOUNT_CHANGED_EVENT, None::<PixivAccount>);
    let _ = app.emit(FANBOX_CHANGED_EVENT, None::<FanboxSignIn>);
    Ok(())
}

/// Whether the person signed in to Fanbox in Tsundoku's window.
#[tauri::command]
pub fn fanbox_sign_in() -> Option<FanboxSignIn> {
    fanbox_account::signed_in()
}

/// Clears Fanbox's cookies in the shared sign-in browser profile without touching Pixiv's session.
fn clear_fanbox_cookies() {
    let Some(reader) = FANBOX_READER.get() else {
        return;
    };
    if let Err(error) = reader.clear_cookies(FANBOX_DOMAIN) {
        debug_log::write(
            Area::Window,
            format_args!("Couldn't clear Fanbox cookies: {error}"),
        );
    }
}

/// Forgets Tsundoku's Fanbox sign-in and clears Fanbox's cookies without touching Pixiv's sign-in.
#[tauri::command]
pub async fn sign_out_of_fanbox(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(FANBOX_LABEL) {
        let _ = window.destroy();
    }
    let _ = tauri::async_runtime::spawn_blocking(clear_fanbox_cookies).await;
    fanbox_account::forget();
    let _ = app.emit(FANBOX_CHANGED_EVENT, None::<FanboxSignIn>);
    Ok(())
}

/// Opens Fanbox's sign-in in Tsundoku's window, on the profile Pixiv's sign-in uses: Fanbox signs in with the pixiv
/// account, and the person continues there once. Stale `.fanbox.cc` cookies are cleared first while keeping Pixiv's
/// session. When Fanbox's home page finishes loading, Fanbox is asked whether the session is signed in, and the window
/// closes. `async` for the reason `sign_in_to_pixiv` is.
#[tauri::command]
pub async fn sign_in_to_fanbox(
    app: AppHandle,
    data_folder: State<'_, DataFolder>,
) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(FANBOX_LABEL) {
        let _ = window.unminimize();
        let _ = window.set_focus();
        return Ok(());
    }
    let _ = tauri::async_runtime::spawn_blocking(clear_fanbox_cookies).await;
    let url = Url::parse(FANBOX_LOGIN).map_err(|error| error.to_string())?;
    let profile = DataPaths::new(data_folder.path.clone()).accounts_browser_folder();
    let taken = Arc::new(AtomicBool::new(false));
    let taken_for_load = Arc::clone(&taken);
    let finisher = app.clone();
    let reader_profile = profile.clone();
    WebviewWindowBuilder::new(&app, FANBOX_LABEL, WebviewUrl::External(url))
        .title(FANBOX_TITLE)
        .inner_size(WIDTH, HEIGHT)
        .center()
        .data_directory(profile)
        .on_navigation(move |url| is_login_page(url) || on_fanbox(url))
        .on_page_load(move |_, payload| {
            if payload.event() == PageLoadEvent::Finished
                && is_fanbox_home(payload.url())
                && !taken_for_load.swap(true, Ordering::SeqCst)
            {
                finish_fanbox(
                    finisher.clone(),
                    reader_profile.clone(),
                    Arc::clone(&taken_for_load),
                );
            }
        })
        .on_permission_request(|_, kind| permission(kind))
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .build()
        .map_err(|error| error.to_string())?;
    Ok(())
}

/// Asks Fanbox, from the window's session, whether it's signed in, keeps the answer, closes the window and tells the
/// UI, on a thread of its own. If Fanbox answers with a non-401 refusal (e.g. a Cloudflare challenge) while the sign-in
/// window is still open, leaves it open so the user can pass it.
fn finish_fanbox(app: AppHandle, profile: std::path::PathBuf, taken: Arc<AtomicBool>) {
    thread::spawn(move || {
        let reader = PageReader {
            app: app.clone(),
            profile,
            label: FANBOX_CHECK_LABEL,
            page: FANBOX_PAGE,
        };
        let answer = reader
            .read(
                &[FANBOX_SIGNED_IN_CHECK.to_owned()],
                std::time::Duration::ZERO,
            )
            .and_then(|mut answers| {
                answers
                    .pop()
                    .ok_or_else(|| "Fanbox didn't answer".to_owned())
            })
            .and_then(|answer| answer);
        match answer.map(|answer| fanbox_account::answer_signed_in(answer.status)) {
            Ok(Some(true)) => {
                if let Some(window) = app.get_webview_window(FANBOX_LABEL) {
                    let _ = window.close();
                }
                let _ = match fanbox_account::keep(now_ms()) {
                    Ok(sign_in) => app.emit(FANBOX_CHANGED_EVENT, Some(sign_in)),
                    Err(error) => app.emit(FANBOX_FAILED_EVENT, error),
                };
            }
            Ok(None) => {
                if app.get_webview_window(FANBOX_LABEL).is_some() {
                    taken.store(false, Ordering::SeqCst);
                } else {
                    let _ = app.emit(
                        FANBOX_FAILED_EVENT,
                        "Fanbox didn't say whether it's signed in".to_owned(),
                    );
                }
            }
            Ok(Some(false)) => {
                if let Some(window) = app.get_webview_window(FANBOX_LABEL) {
                    let _ = window.close();
                }
                let _ = app.emit(
                    FANBOX_FAILED_EVENT,
                    "Fanbox didn't count the window as signed in".to_owned(),
                );
            }
            Err(error) => {
                if let Some(window) = app.get_webview_window(FANBOX_LABEL) {
                    let _ = window.close();
                }
                let _ = app.emit(FANBOX_FAILED_EVENT, error);
            }
        }
    });
}

/// Gives the core the reader Fanbox's API is asked through: the sign-in window's session, in a hidden window kept open
/// between reads, and wires `fanbox_account` forget notices to the UI event.
pub fn start_fanbox(app: &AppHandle, profile: std::path::PathBuf) {
    let kept = KeptReader::start(
        PageReader {
            app: app.clone(),
            profile,
            label: FANBOX_READER_LABEL,
            page: FANBOX_PAGE,
        },
        FANBOX_PAUSE_MS,
    );
    let _ = FANBOX_READER.set(Arc::clone(&kept));
    let app_for_changes = app.clone();
    fanbox_account::on_change(Box::new(move |sign_in| {
        let _ = app_for_changes.emit(FANBOX_CHANGED_EVENT, sign_in);
    }));
    tsundoku_core::hosts::fanbox::start(Box::new(FanboxReader(kept)));
}

/// Fanbox's API, asked one read at a time from a window kept open between reads (`KeptReader`).
struct FanboxReader(Arc<KeptReader>);

impl tsundoku_core::hosts::fanbox::FanboxApi for FanboxReader {
    fn get(
        &self,
        addresses: &[String],
    ) -> Result<Vec<Result<tsundoku_core::hosts::fanbox::ApiAnswer, String>>, String> {
        Ok(self
            .0
            .get(addresses)?
            .into_iter()
            .map(|answer| answer.map(crate::web_reader::api_answer))
            .collect())
    }

    /// The session's cookie for Fanbox's file server.
    fn session(&self) -> Result<Option<String>, String> {
        self.0
            .cookie(FANBOX_FILES, tsundoku_core::hosts::fanbox::SESSION_COOKIE)
    }

    fn get_anonymous(
        &self,
        addresses: &[String],
    ) -> Result<Vec<Result<tsundoku_core::hosts::fanbox::ApiAnswer, String>>, String> {
        Ok(self
            .0
            .get_anonymous(addresses)?
            .into_iter()
            .map(|answer| answer.map(crate::web_reader::api_answer))
            .collect())
    }

    fn clear_cookies(&self) -> Result<(), String> {
        self.0.clear_cookies(FANBOX_DOMAIN)
    }
}

/// Fanbox's home page, where its sign-in ends: www.fanbox.cc, but not its login or the sign-in's own pages.
fn is_fanbox_home(url: &Url) -> bool {
    url.scheme() == "https"
        && url.host_str() == Some(FANBOX_HOME)
        && !url.path().starts_with("/login")
        && !url.path().starts_with("/auth")
}

fn on_fanbox(url: &Url) -> bool {
    url.scheme() == "https"
        && url.host_str().is_some_and(|host| {
            host == FANBOX_DOMAIN || host.ends_with(&format!(".{FANBOX_DOMAIN}"))
        })
}

/// Turns the code into the token on a thread of its own, keeps it, closes the window and tells the UI.
fn finish(app: AppHandle, login: Arc<PixivLogin>, code: String) {
    thread::spawn(move || {
        let signed_in = login.exchange(&code).and_then(pixiv_account::keep);
        if let Some(window) = app.get_webview_window(LABEL) {
            let _ = window.close();
        }
        let _ = match signed_in {
            Ok(account) => app.emit(ACCOUNT_CHANGED_EVENT, Some(account)),
            Err(error) => app.emit(SIGN_IN_FAILED_EVENT, error),
        };
    });
}

/// Whether the window may go to a page: one of Pixiv's, or of a sign-in service its login offers, over https.
fn is_login_page(url: &Url) -> bool {
    if url.as_str() == "about:blank" {
        return true;
    }
    let Some(host) = url.host_str().filter(|_| url.scheme() == "https") else {
        return false;
    };
    let on = |domain: &str| host == domain || host.ends_with(&format!(".{domain}"));
    PIXIV_DOMAINS.into_iter().any(on) || SIGN_IN_SERVICES.into_iter().any(on)
}

/// Nothing beyond showing the page: no camera, microphone, location, notifications or clipboard.
fn permission(_kind: PermissionKind) -> PermissionResponse {
    PermissionResponse::Deny
}

/// Reads the sign-ins kept in the data folder, and deletes stale temp files left by an earlier run.
pub fn open(paths: &DataPaths) {
    let folder = paths.accounts_folder();
    pixiv_account::remove_left_configs(&folder);
    pixiv_account::open(&folder);
    fanbox_account::open(&folder);
    let _ = fs::remove_dir_all(folder.join("site-sessions"));
    site_accounts::open(&folder);
}

#[tauri::command]
pub fn site_sign_ins() -> Vec<SiteSignIn> {
    site_accounts::list()
}

#[tauri::command]
pub fn active_site_sign_in(
    sessions: State<'_, SiteSignInSessions>,
) -> Option<SiteSignInSessionState> {
    sessions.snapshot()
}

fn parse_site_sign_in_url(raw: &str) -> Result<Url, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Enter a site domain or login URL.".to_owned());
    }
    let with_scheme = if trimmed.contains("://") {
        trimmed.to_owned()
    } else {
        format!("https://{trimmed}")
    };
    let parsed = Url::parse(&with_scheme).map_err(|_| "Enter a valid website URL.".to_owned())?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return Err("Only http and https websites are supported.".to_owned());
    }
    Ok(parsed)
}

fn emit_site_sign_ins(app: &AppHandle) {
    let _ = app.emit(SITE_SIGN_INS_CHANGED_EVENT, site_accounts::list());
}

fn emit_site_session(app: &AppHandle, state: Option<SiteSignInSessionState>) {
    let _ = app.emit(SITE_SIGN_IN_SESSION_EVENT, state);
}

fn remove_dir_in_background(path: PathBuf) {
    thread::spawn(move || {
        for _ in 0..8 {
            if fs::remove_dir_all(&path).is_ok() {
                return;
            }
            thread::sleep(std::time::Duration::from_millis(250));
        }
    });
}

/// Opens a clean WebView2 sign-in window for any site (allowing OAuth/SSO popups) so the user can sign in and capture
/// cookies (including `HttpOnly`). Async because building a WebviewWindow synchronously on the main thread deadlocks on Windows.
#[tauri::command]
pub async fn start_site_sign_in(
    app: AppHandle,
    data_folder: State<'_, DataFolder>,
    sessions: State<'_, SiteSignInSessions>,
    url: String,
    site: Option<String>,
    label: Option<String>,
    existing_id: Option<String>,
) -> Result<SiteSignInSessionState, String> {
    let parsed = parse_site_sign_in_url(&url)?;
    let url_site = parsed
        .host_str()
        .and_then(site_accounts::normalize_site_domain);
    let normalized_site = site
        .as_deref()
        .and_then(site_accounts::normalize_site_domain)
        .or(url_site)
        .ok_or_else(|| "Enter a valid site domain or URL.".to_owned())?;
    let chosen_label = label
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| normalized_site.clone());

    let prev = {
        let mut guard = sessions.0.lock().unwrap_or_else(PoisonError::into_inner);
        guard.take()
    };
    if let Some(prev) = prev {
        if let Some(existing_window) = app.get_webview_window(&prev.window_label) {
            let _ = existing_window.destroy();
        }
        remove_dir_in_background(prev.profile_dir);
    }

    let seq = NEXT_SITE_SESSION.fetch_add(1, Ordering::Relaxed);
    let session_id = format!("site-session-{seq}");
    let window_label = format!("{SITE_SIGN_IN_LABEL}-{seq}");
    let profile_dir = DataPaths::new(data_folder.path.clone())
        .accounts_folder()
        .join("site-sessions")
        .join(&session_id);
    fs::create_dir_all(&profile_dir).map_err(|error| error.to_string())?;

    let state = SiteSignInSessionState {
        session_id: session_id.clone(),
        site: normalized_site.clone(),
        label: chosen_label.clone(),
        url: parsed.to_string(),
        window_open: true,
        captured_count: 0,
        existing_id: existing_id.clone(),
    };
    {
        let mut guard = sessions.0.lock().unwrap_or_else(PoisonError::into_inner);
        *guard = Some(ActiveSiteSignIn {
            session_id: session_id.clone(),
            window_label: window_label.clone(),
            site: normalized_site.clone(),
            label: chosen_label,
            url: parsed.to_string(),
            existing_id,
            profile_dir,
            window_open: true,
            buffered_cookies: None,
        });
    }

    let nav_app = app.clone();
    let nav_session_id = session_id.clone();
    let window = WebviewWindowBuilder::new(&app, &window_label, WebviewUrl::External(parsed))
        .title(format!("Sign In to {normalized_site}"))
        .inner_size(SITE_SIGN_IN_WIDTH, SITE_SIGN_IN_HEIGHT)
        .min_inner_size(480.0, 400.0)
        .center()
        .data_directory(
            DataPaths::new(data_folder.path.clone())
                .accounts_folder()
                .join("site-sessions")
                .join(&session_id),
        )
        .on_navigation(|target| {
            matches!(target.scheme(), "http" | "https") || target.as_str() == "about:blank"
        })
        .on_page_load(move |_, payload| {
            if payload.event() == PageLoadEvent::Finished {
                let sessions = nav_app.state::<SiteSignInSessions>();
                let mut guard = sessions.0.lock().unwrap_or_else(PoisonError::into_inner);
                if let Some(active) = guard.as_mut()
                    && active.session_id == nav_session_id
                {
                    active.url = payload.url().to_string();
                    let snapshot = active.snapshot();
                    drop(guard);
                    emit_site_session(&nav_app, Some(snapshot));
                }
            }
        })
        .on_new_window(|target, _| {
            if matches!(target.scheme(), "http" | "https") {
                NewWindowResponse::Allow
            } else {
                NewWindowResponse::Deny
            }
        })
        .on_permission_request(|_, kind| permission(kind))
        .on_download(|_, _| false)
        .build()
        .map_err(|error| {
            let mut guard = sessions.0.lock().unwrap_or_else(PoisonError::into_inner);
            *guard = None;
            error.to_string()
        })?;

    let close_app = app.clone();
    let close_window = window.clone();
    let close_session_id = session_id;
    let closing = Arc::new(AtomicBool::new(false));
    window.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            if closing.swap(true, Ordering::SeqCst) {
                return;
            }
            let app_bg = close_app.clone();
            let win_bg = close_window.clone();
            let expected_id = close_session_id.clone();
            thread::spawn(move || {
                let captured = web_reader::all_cookies(&win_bg).unwrap_or_default();
                let _ = win_bg.destroy();
                let sessions = app_bg.state::<SiteSignInSessions>();
                let mut guard = sessions.0.lock().unwrap_or_else(PoisonError::into_inner);
                let mut cleanup_dir = None;
                let snapshot = if let Some(active) = guard.as_mut()
                    && active.session_id == expected_id
                {
                    if captured.is_empty() {
                        cleanup_dir = guard.take().map(|prev| prev.profile_dir);
                        None
                    } else {
                        active.window_open = false;
                        active.buffered_cookies = Some(captured);
                        Some(active.snapshot())
                    }
                } else {
                    None
                };
                drop(guard);
                if let Some(dir) = cleanup_dir {
                    remove_dir_in_background(dir);
                    emit_site_session(&app_bg, None);
                } else if let Some(snapshot) = snapshot {
                    emit_site_session(&app_bg, Some(snapshot));
                }
            });
        }
    });

    emit_site_session(&app, Some(state.clone()));
    Ok(state)
}

#[tauri::command]
pub async fn navigate_site_sign_in(
    app: AppHandle,
    sessions: State<'_, SiteSignInSessions>,
    url: String,
) -> Result<SiteSignInSessionState, String> {
    let parsed = parse_site_sign_in_url(&url)?;
    let window_label = {
        let guard = sessions.0.lock().unwrap_or_else(PoisonError::into_inner);
        guard
            .as_ref()
            .filter(|active| active.window_open)
            .map(|active| active.window_label.clone())
            .ok_or_else(|| "The sign-in window is no longer open.".to_owned())?
    };
    let window = app
        .get_webview_window(&window_label)
        .ok_or_else(|| "The sign-in window is no longer open.".to_owned())?;
    window
        .navigate(parsed.clone())
        .map_err(|error| error.to_string())?;
    let _ = window.unminimize();
    let _ = window.set_focus();
    let snapshot = {
        let mut guard = sessions.0.lock().unwrap_or_else(PoisonError::into_inner);
        let active = guard
            .as_mut()
            .ok_or_else(|| "There is no active sign-in session.".to_owned())?;
        active.url = parsed.to_string();
        active.snapshot()
    };
    emit_site_session(&app, Some(snapshot.clone()));
    Ok(snapshot)
}

#[tauri::command]
pub async fn focus_site_sign_in(
    app: AppHandle,
    sessions: State<'_, SiteSignInSessions>,
) -> Result<(), String> {
    let window_label = {
        let guard = sessions.0.lock().unwrap_or_else(PoisonError::into_inner);
        guard
            .as_ref()
            .filter(|active| active.window_open)
            .map(|active| active.window_label.clone())
            .ok_or_else(|| "The sign-in window is no longer open.".to_owned())?
    };
    let window = app
        .get_webview_window(&window_label)
        .ok_or_else(|| "The sign-in window is no longer open.".to_owned())?;
    let _ = window.unminimize();
    let _ = window.set_focus();
    Ok(())
}

/// Extracts cookies from the active WebView2 sign-in session (or buffered close capture), encrypts them via DPAPI,
/// closes the window, and notifies the UI.
#[tauri::command]
pub async fn finish_site_sign_in(
    app: AppHandle,
    sessions: State<'_, SiteSignInSessions>,
    label: Option<String>,
) -> Result<SiteSignIn, SiteSignInError> {
    let (window_label, existing_id, site, default_label, window_open, buffered_cookies) = {
        let guard = sessions.0.lock().unwrap_or_else(PoisonError::into_inner);
        let active = guard.as_ref().ok_or(SiteSignInError::NotFound)?;
        (
            active.window_label.clone(),
            active.existing_id.clone(),
            active.site.clone(),
            active.label.clone(),
            active.window_open,
            active.buffered_cookies.clone(),
        )
    };

    let open_window = app.get_webview_window(&window_label);
    let cookies = if let Some(window) = open_window.clone().filter(|_| window_open) {
        tauri::async_runtime::spawn_blocking(move || web_reader::all_cookies(&window))
            .await
            .map_err(|error| SiteSignInError::Storage {
                detail: error.to_string(),
            })?
            .map_err(|detail| SiteSignInError::Storage { detail })?
    } else {
        buffered_cookies.unwrap_or_default()
    };

    let final_label = label
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .unwrap_or(&default_label);

    let saved = site_accounts::save(
        existing_id.as_deref(),
        &site,
        final_label,
        SiteSignInKind::BuiltIn,
        cookies,
        now_ms(),
    )?;

    if let Some(window) = open_window {
        let _ = window.destroy();
    }
    let profile_dir = {
        let mut guard = sessions.0.lock().unwrap_or_else(PoisonError::into_inner);
        guard.take().map(|active| active.profile_dir)
    };
    if let Some(dir) = profile_dir {
        remove_dir_in_background(dir);
    }
    debug_log::write(
        Area::Window,
        format_args!(
            "Saved built-in site sign-in for {} ({} cookies)",
            saved.site, saved.cookie_count
        ),
    );
    emit_site_session(&app, None);
    emit_site_sign_ins(&app);
    Ok(saved)
}

#[tauri::command]
pub async fn cancel_site_sign_in(
    app: AppHandle,
    sessions: State<'_, SiteSignInSessions>,
) -> Result<(), String> {
    let prev = {
        let mut guard = sessions.0.lock().unwrap_or_else(PoisonError::into_inner);
        guard.take()
    };
    if let Some(prev) = prev {
        if let Some(window) = app.get_webview_window(&prev.window_label) {
            let _ = window.destroy();
        }
        remove_dir_in_background(prev.profile_dir);
    }
    emit_site_session(&app, None);
    Ok(())
}

#[tauri::command]
pub async fn import_site_cookies(
    app: AppHandle,
    path: String,
    site: Option<String>,
    label: Option<String>,
    existing_id: Option<String>,
) -> Result<SiteSignIn, SiteSignInError> {
    let raw_site = site.unwrap_or_default();
    let raw_label = label.unwrap_or_default();
    let saved = tauri::async_runtime::spawn_blocking(move || {
        site_accounts::import_file(
            std::path::Path::new(&path),
            existing_id.as_deref(),
            &raw_site,
            &raw_label,
            now_ms(),
        )
    })
    .await
    .map_err(|error| SiteSignInError::Storage {
        detail: error.to_string(),
    })??;
    debug_log::write(
        Area::Window,
        format_args!(
            "Imported site sign-in for {} ({} cookies)",
            saved.site, saved.cookie_count
        ),
    );
    emit_site_sign_ins(&app);
    Ok(saved)
}

#[tauri::command]
pub fn rename_site_sign_in(
    app: AppHandle,
    id: String,
    label: String,
) -> Result<SiteSignIn, SiteSignInError> {
    let updated = site_accounts::rename(&id, &label)?;
    emit_site_sign_ins(&app);
    Ok(updated)
}

#[tauri::command]
pub fn remove_site_sign_in(app: AppHandle, id: String) -> Result<(), SiteSignInError> {
    let removed = site_accounts::remove(&id)?;
    if !removed {
        return Err(SiteSignInError::NotFound);
    }
    emit_site_sign_ins(&app);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_on_pixiv_and_the_sign_in_services() {
        let page = |address: &str| is_login_page(&Url::parse(address).unwrap());
        assert!(page("https://accounts.pixiv.net/login?return_to=x"));
        assert!(page(
            "https://app-api.pixiv.net/web/v1/login?code_challenge=x"
        ));
        assert!(page("https://accounts.google.com/o/oauth2/auth"));
        assert!(!page("http://accounts.pixiv.net/login"), "only https");
        assert!(!page("https://pixiv.net.example.com/"));
        assert!(!page("https://example.com/"));
    }

    #[test]
    fn ends_fanboxs_sign_in_on_its_home_page() {
        let home = |address: &str| is_fanbox_home(&Url::parse(address).unwrap());
        assert!(home("https://www.fanbox.cc/"));
        assert!(home("https://www.fanbox.cc/home"));
        assert!(!home("https://www.fanbox.cc/login?return_to=x"));
        assert!(!home("https://www.fanbox.cc/auth/start?code=x"));
        assert!(!home("https://accounts.pixiv.net/login"));
        let fanbox = |address: &str| on_fanbox(&Url::parse(address).unwrap());
        assert!(fanbox("https://api.fanbox.cc/x") && fanbox("https://someone.fanbox.cc/"));
        assert!(!fanbox("https://fanbox.cc.example.com/"));
    }
}
