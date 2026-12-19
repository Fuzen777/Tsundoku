//! Reading a site's own API as its website does, in a hidden window on the sign-in window's profile
//! (`DataPaths::accounts_browser_folder`), whose sessions the person signed in there: Pixiv's messages
//! (`pixiv_messages.rs`), Fanbox's posts and Patreon's (`KeptReader`, which keeps its window open between reads). The window (never shown, no capability, only the site's own host, nothing
//! opened or downloaded) loads a small page of the site's own, then asks for each address with a `fetch` from that
//! page, sending its cookies as the site's own script does (WebView2's DevTools call `Runtime.evaluate`, awaiting the
//! answer), and is destroyed once they're answered. Tsundoku never presses anything there and never reads a page's
//! layout: only the answers to the addresses it asks. While the debug log is on, each page opened and each address
//! asked is written there, with the site's status or why it failed; never an answer's body.

use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use tauri::webview::{NewWindowResponse, PageLoadEvent, PermissionResponse};
use tauri::{AppHandle, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tsundoku_core::debug_log::{self, Area};

/// Each reader window's number, after its kind's label.
static NEXT_WINDOW: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// How long the page may take to load, and each answer to come.
const LOAD_WAIT: Duration = Duration::from_secs(30);
const ANSWER_WAIT: Duration = Duration::from_secs(30);
/// How long the page's `fetch` waits for the site, under `ANSWER_WAIT`.
const FETCH_TIMEOUT_MS: u32 = 20_000;

/// A site's answer to one address: its HTTP status and body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageAnswer {
    pub status: u16,
    pub body: String,
}

/// A hidden window that reads a site's API from one of its pages.
pub struct PageReader {
    pub app: AppHandle,
    /// The sign-in window's profile.
    pub profile: PathBuf,
    /// The start of the window's label, which a number follows.
    pub label: &'static str,
    /// The site's page the addresses are asked from.
    pub page: &'static str,
}

impl PageReader {
    /// Asks for each address in turn from the reader's page, waiting `pause` between them, and gives each answer, or
    /// why the page couldn't be opened. One that can't be asked gives its reason in its place. The window is closed
    /// once they're answered.
    pub fn read(
        &self,
        addresses: &[String],
        pause: Duration,
    ) -> Result<Vec<Result<PageAnswer, String>>, String> {
        let window = self.open()?;
        let answers = addresses
            .iter()
            .enumerate()
            .map(|(index, address)| {
                if index > 0 {
                    std::thread::sleep(pause);
                }
                ask(&window, address)
            })
            .collect();
        let _ = window.destroy();
        Ok(answers)
    }

    /// Opens the reader's window on its page, replacing one left open, and waits for the page to load.
    pub fn open(&self) -> Result<WebviewWindow, String> {
        let started = Instant::now();
        let opened = self.open_page();
        let seconds = started.elapsed().as_secs_f64();
        match &opened {
            Ok(_) => debug_log::write(
                Area::Window,
                format_args!("Opened {} after {seconds:.1} s", self.page),
            ),
            Err(error) => debug_log::write(
                Area::Window,
                format_args!("Couldn't open {} after {seconds:.1} s: {error}", self.page),
            ),
        }
        opened
    }

    /// Opens a temporary hidden window on `about:blank` using the reader's profile, for cookie operations that
    /// shouldn't hit the site over the network. WebView2's `CookieManager` is ready as soon as `.build()` returns, and
    /// `about:blank` can finish loading before Tauri registers the webview for `on_page_load`, so no load wait is
    /// needed.
    fn open_blank(&self) -> Result<WebviewWindow, String> {
        let label = format!(
            "{}-blank-{}",
            self.label,
            NEXT_WINDOW.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        );
        let page = Url::parse("about:blank").map_err(|error| error.to_string())?;
        WebviewWindowBuilder::new(&self.app, label, WebviewUrl::External(page))
            .title("Tsundoku")
            .visible(false)
            .focused(false)
            .skip_taskbar(true)
            .data_directory(self.profile.clone())
            .on_navigation(|url| url.as_str() == "about:blank")
            .on_new_window(|_, _| NewWindowResponse::Deny)
            .on_permission_request(|_, _| PermissionResponse::Deny)
            .on_download(|_, _| false)
            .build()
            .map_err(|error| error.to_string())
    }

    fn open_page(&self) -> Result<WebviewWindow, String> {
        // A label of its own each time: a window destroyed a moment before keeps its label until Tauri lets it go, so
        // building another under it fails ("already exists").
        let label = format!(
            "{}-{}",
            self.label,
            NEXT_WINDOW.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        );
        let page = Url::parse(self.page).map_err(|error| error.to_string())?;
        let host = page.host_str().unwrap_or_default().to_owned();
        let (loaded, on_load) = mpsc::channel::<Url>();
        let loaded = Mutex::new(loaded);
        let window = WebviewWindowBuilder::new(&self.app, label, WebviewUrl::External(page))
            .title("Tsundoku")
            .visible(false)
            .focused(false)
            .skip_taskbar(true)
            .data_directory(self.profile.clone())
            .on_navigation(move |url| {
                url.scheme() == "https" && url.host_str() == Some(host.as_str())
            })
            .on_new_window(|_, _| NewWindowResponse::Deny)
            .on_permission_request(|_, _| PermissionResponse::Deny)
            .on_download(|_, _| false)
            .on_page_load(move |_, payload| {
                if payload.event() == PageLoadEvent::Finished {
                    let _ = loaded
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .send(payload.url().clone());
                }
            })
            .build()
            .map_err(|error| error.to_string())?;
        let loaded = on_load
            .recv_timeout(LOAD_WAIT)
            .map_err(|_| "the site's page didn't load".to_owned())
            .and_then(|url| {
                let expected = Url::parse(self.page).map_err(|error| error.to_string())?;
                if url.host_str() == expected.host_str() {
                    Ok(())
                } else {
                    Err(format!("the site's page went to {url}"))
                }
            });
        match loaded {
            Ok(()) => Ok(window),
            Err(error) => {
                let _ = window.destroy();
                Err(error)
            }
        }
    }
}

/// A site's API read one address at a time from a window kept open between reads (a listing's pages and a check's
/// reads share it), with a pause since the last request, at random within `pause_ms`. The window closes once it's
/// been idle a while (`start`).
pub struct KeptReader {
    pub reader: PageReader,
    pub pause_ms: (u64, u64),
    /// Held while a read runs, so reads take turns.
    state: Mutex<KeptState>,
}

#[derive(Default)]
struct KeptState {
    window: Option<WebviewWindow>,
    /// When the last read ended.
    last: Option<Instant>,
}

/// How long a kept window stays open after its last read, and how often that's looked at.
const KEPT_IDLE: Duration = Duration::from_secs(60);
const KEPT_IDLE_CHECK: Duration = Duration::from_secs(10);

impl KeptReader {
    /// The reader, with a thread that closes its window once it's been idle `KEPT_IDLE`.
    pub fn start(reader: PageReader, pause_ms: (u64, u64)) -> Arc<Self> {
        let kept = Arc::new(Self {
            reader,
            pause_ms,
            state: Mutex::new(KeptState::default()),
        });
        let closer = Arc::downgrade(&kept);
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(KEPT_IDLE_CHECK);
                let Some(kept) = closer.upgrade() else {
                    return;
                };
                kept.close_if_idle();
            }
        });
        kept
    }

    fn close_if_idle(&self) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if state.last.is_some_and(|last| last.elapsed() >= KEPT_IDLE)
            && let Some(window) = state.window.take()
        {
            let _ = window.destroy();
        }
    }

    /// The reading window, open on the site's page: the one kept from the last read, or a new one.
    fn window(&self, state: &mut KeptState) -> Result<WebviewWindow, String> {
        // One closed meanwhile (the app's windows all closing) is opened again.
        let open = state.window.take().filter(|window| window.title().is_ok());
        match open {
            Some(window) => Ok(window),
            None => self.reader.open(),
        }
    }

    /// Each address's answer in turn, or why the site's page couldn't be opened.
    pub fn get(&self, addresses: &[String]) -> Result<Vec<Result<PageAnswer, String>>, String> {
        self.get_with_credentials(addresses, true)
    }

    /// Each address's answer in turn without sending cookies (`credentials: 'omit'`).
    pub fn get_anonymous(
        &self,
        addresses: &[String],
    ) -> Result<Vec<Result<PageAnswer, String>>, String> {
        self.get_with_credentials(addresses, false)
    }

    fn get_with_credentials(
        &self,
        addresses: &[String],
        include_credentials: bool,
    ) -> Result<Vec<Result<PageAnswer, String>>, String> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let window = self.window(&mut state)?;
        let mut answers = Vec::with_capacity(addresses.len());
        for address in addresses {
            let pause = pause_within(self.pause_ms);
            if let Some(waited) = state
                .last
                .map(|at| at.elapsed())
                .filter(|waited| *waited < pause)
            {
                std::thread::sleep(pause - waited);
            }
            answers.push(ask_with_credentials(&window, address, include_credentials));
            state.last = Some(Instant::now());
        }
        state.window = Some(window);
        Ok(answers)
    }

    /// Removes all cookies belonging to `domain` from the reader's profile without touching other sites' cookies,
    /// and closes any kept window so the next request opens fresh.
    pub fn clear_cookies(&self, domain: &str) -> Result<(), String> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let open = state.window.take().filter(|window| window.title().is_ok());
        let window = match open {
            Some(window) => window,
            None => self.reader.open_blank()?,
        };
        // WebView2 returns every cookie in the profile for `""`, and `delete_cookies_of` filters by `domain`.
        let result = delete_cookies(&window, "", domain);
        let _ = window.destroy();
        state.last = None;
        let cleared = result?;
        debug_log::write(
            Area::Window,
            format_args!("Cleared {cleared} {domain} cookie(s)"),
        );
        Ok(())
    }

    /// The value of the cookie `name` the window's session sends to `address` (`cookie`).
    pub fn cookie(&self, address: &str, name: &str) -> Result<Option<String>, String> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let window = self.window(&mut state)?;
        let value = cookie(&window, address, name);
        state.window = Some(window);
        state.last = Some(Instant::now());
        value
    }
}

/// A pause within `(least, most)` milliseconds, picked from the clock.
fn pause_within((least, most): (u64, u64)) -> Duration {
    let spread = most.saturating_sub(least).max(1);
    let noise = u64::from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.subsec_nanos()),
    );
    Duration::from_millis(least + noise % spread)
}

/// The page Patreon's API is asked from, and the pause between two of its requests.
const PATREON_READER_LABEL: &str = "patreon-reader";
const PATREON_PAUSE_MS: (u64, u64) = (500, 1000);

/// Gives the core the reader Patreon's API is asked through (`tsundoku_core::hosts::patreon`): a hidden window on the
/// sign-in window's profile, on one of Patreon's pages. Patreon answers its API only to a browser.
pub fn start_patreon(app: &AppHandle, profile: PathBuf) {
    let kept = KeptReader::start(
        PageReader {
            app: app.clone(),
            profile,
            label: PATREON_READER_LABEL,
            page: tsundoku_core::hosts::patreon::API_PAGE,
        },
        PATREON_PAUSE_MS,
    );
    tsundoku_core::hosts::patreon::start(Box::new(PatreonReader(kept)));
}

struct PatreonReader(Arc<KeptReader>);

impl tsundoku_core::hosts::patreon::PatreonApi for PatreonReader {
    fn get(
        &self,
        addresses: &[String],
    ) -> Result<Vec<Result<tsundoku_core::hosts::ApiAnswer, String>>, String> {
        Ok(self
            .0
            .get(addresses)?
            .into_iter()
            .map(|answer| answer.map(api_answer))
            .collect())
    }
}

/// A page's answer as the core takes it.
pub fn api_answer(answer: PageAnswer) -> tsundoku_core::hosts::ApiAnswer {
    tsundoku_core::hosts::ApiAnswer {
        status: answer.status,
        body: answer.body,
    }
}

/// Asks the page of a reader's window (`PageReader::open`) for one address and gives the site's answer.
pub fn ask(window: &WebviewWindow, address: &str) -> Result<PageAnswer, String> {
    ask_with_credentials(window, address, true)
}

fn ask_with_credentials(
    window: &WebviewWindow,
    address: &str,
    include_credentials: bool,
) -> Result<PageAnswer, String> {
    let started = Instant::now();
    let answer = ask_page(window, address, include_credentials);
    let seconds = started.elapsed().as_secs_f64();
    let mode = if include_credentials {
        ""
    } else {
        " (anonymous)"
    };
    match &answer {
        Ok(answer) => debug_log::write(
            Area::Window,
            format_args!(
                "GET {address}{mode}: {} after {seconds:.1} s",
                answer.status
            ),
        ),
        Err(error) => debug_log::write(
            Area::Window,
            format_args!("GET {address}{mode}: failed after {seconds:.1} s: {error}"),
        ),
    }
    answer
}

fn ask_page(
    window: &WebviewWindow,
    address: &str,
    include_credentials: bool,
) -> Result<PageAnswer, String> {
    let (answered, answer) = mpsc::channel::<Result<String, String>>();
    let expression = fetch_script(address, include_credentials);
    window
        .with_webview(move |webview| {
            // SAFETY: WebView2's calls, made on the window's thread as `with_webview` runs it.
            if let Err(error) =
                unsafe { evaluate(&webview.controller(), &expression, answered.clone()) }
            {
                let _ = answered.send(Err(error.to_string()));
            }
        })
        .map_err(|error| error.to_string())?;
    let result = answer
        .recv_timeout(ANSWER_WAIT)
        .map_err(|_| "the site didn't answer".to_owned())??;
    answer_in(&result)
}

/// The value of the cookie `name` the window's session sends to `address`, if it has one. Read for the site's own
/// servers only (Fanbox's file server, which asks for the session's cookie).
pub fn cookie(window: &WebviewWindow, address: &str, name: &str) -> Result<Option<String>, String> {
    let (answered, answer) = mpsc::channel::<Result<Option<String>, String>>();
    let (address, name) = (address.to_owned(), name.to_owned());
    window
        .with_webview(move |webview| {
            // SAFETY: WebView2's calls, made on the window's thread as `with_webview` runs it.
            if let Err(error) =
                unsafe { cookie_of(&webview.controller(), &address, name, answered.clone()) }
            {
                let _ = answered.send(Err(error.to_string()));
            }
        })
        .map_err(|error| error.to_string())?;
    answer
        .recv_timeout(ANSWER_WAIT)
        .map_err(|_| "the window didn't answer".to_owned())?
}

unsafe fn cookie_of(
    controller: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller,
    address: &str,
    name: String,
    answered: Sender<Result<Option<String>, String>>,
) -> windows::core::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2_2, ICoreWebView2CookieList};
    use webview2_com::{GetCookiesCompletedHandler, take_pwstr};
    use windows::core::{HSTRING, Interface, PWSTR};
    let find =
        move |list: Option<ICoreWebView2CookieList>| -> windows::core::Result<Option<String>> {
            let Some(list) = list else {
                return Ok(None);
            };
            // SAFETY: WebView2's calls, on the window's thread, where the completed handler runs.
            unsafe {
                let mut count = 0;
                list.Count(&mut count)?;
                for index in 0..count {
                    let cookie = list.GetValueAtIndex(index)?;
                    let mut cookie_name = PWSTR::null();
                    cookie.Name(&mut cookie_name)?;
                    if take_pwstr(cookie_name) == name {
                        let mut value = PWSTR::null();
                        cookie.Value(&mut value)?;
                        return Ok(Some(take_pwstr(value)));
                    }
                }
            }
            Ok(None)
        };
    // SAFETY: the caller is on the window's thread.
    unsafe {
        let webview: ICoreWebView2_2 = controller.CoreWebView2()?.cast()?;
        webview.CookieManager()?.GetCookies(
            &HSTRING::from(address),
            &GetCookiesCompletedHandler::create(Box::new(move |result, list| {
                let _ = answered.send(
                    result
                        .and_then(|()| find(list))
                        .map_err(|error| error.to_string()),
                );
                Ok(())
            })),
        )
    }
}

/// Deletes every cookie returned for `address` whose domain matches `domain`.
fn delete_cookies(window: &WebviewWindow, address: &str, domain: &str) -> Result<usize, String> {
    let (answered, answer) = mpsc::channel::<Result<usize, String>>();
    let (address, domain) = (address.to_owned(), domain.to_owned());
    window
        .with_webview(move |webview| {
            // SAFETY: WebView2's calls, made on the window's thread as `with_webview` runs it.
            if let Err(error) = unsafe {
                delete_cookies_of(&webview.controller(), &address, domain, answered.clone())
            } {
                let _ = answered.send(Err(error.to_string()));
            }
        })
        .map_err(|error| error.to_string())?;
    answer
        .recv_timeout(ANSWER_WAIT)
        .map_err(|_| "the window didn't answer".to_owned())?
}

/// Extracts every cookie stored in `window`'s WebView2 profile (including `HttpOnly` cookies). Never logs values.
#[cfg(windows)]
pub fn all_cookies(
    window: &WebviewWindow,
) -> Result<Vec<tsundoku_core::site_accounts::SiteCookie>, String> {
    let (answered, answer) =
        mpsc::channel::<Result<Vec<tsundoku_core::site_accounts::SiteCookie>, String>>();
    window
        .with_webview(move |webview| {
            // SAFETY: WebView2 calls run on the window's thread inside `with_webview`.
            if let Err(error) = unsafe { read_all_cookies(&webview.controller(), answered.clone()) }
            {
                let _ = answered.send(Err(error.to_string()));
            }
        })
        .map_err(|error| error.to_string())?;
    answer
        .recv_timeout(ANSWER_WAIT)
        .map_err(|_| "the sign-in window didn't answer".to_owned())?
}

#[cfg(not(windows))]
pub fn all_cookies(
    _window: &WebviewWindow,
) -> Result<Vec<tsundoku_core::site_accounts::SiteCookie>, String> {
    Err("WebView2 cookie extraction is only available on Windows".to_owned())
}

#[cfg(windows)]
unsafe fn read_all_cookies(
    controller: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller,
    answered: Sender<Result<Vec<tsundoku_core::site_accounts::SiteCookie>, String>>,
) -> windows::core::Result<()> {
    use tsundoku_core::site_accounts::SiteCookie;
    use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2_2, ICoreWebView2CookieList};
    use webview2_com::{GetCookiesCompletedHandler, take_pwstr};
    use windows::core::{BOOL, HSTRING, Interface, PWSTR};

    let collect =
        move |list: Option<ICoreWebView2CookieList>| -> windows::core::Result<Vec<SiteCookie>> {
            let Some(list) = list else {
                return Ok(Vec::new());
            };
            let mut out = Vec::new();
            // SAFETY: WebView2 calls run on the window's thread inside the completed handler.
            unsafe {
                let mut count = 0;
                list.Count(&mut count)?;
                for index in 0..count {
                    let cookie = list.GetValueAtIndex(index)?;
                    let mut raw_domain = PWSTR::null();
                    cookie.Domain(&mut raw_domain)?;
                    let domain = take_pwstr(raw_domain);

                    let mut raw_path = PWSTR::null();
                    cookie.Path(&mut raw_path)?;
                    let path = take_pwstr(raw_path);

                    let mut raw_name = PWSTR::null();
                    cookie.Name(&mut raw_name)?;
                    let name = take_pwstr(raw_name);

                    let mut raw_value = PWSTR::null();
                    cookie.Value(&mut raw_value)?;
                    let value = take_pwstr(raw_value);

                    let mut raw_expires = 0.0f64;
                    cookie.Expires(&mut raw_expires)?;
                    let mut raw_http_only = BOOL::default();
                    cookie.IsHttpOnly(&mut raw_http_only)?;
                    let mut raw_secure = BOOL::default();
                    cookie.IsSecure(&mut raw_secure)?;
                    let mut raw_session = BOOL::default();
                    cookie.IsSession(&mut raw_session)?;

                    if domain.trim().is_empty() || name.trim().is_empty() {
                        continue;
                    }
                    let is_session = raw_session.as_bool();
                    let expires = if is_session || !raw_expires.is_finite() || raw_expires <= 0.0 {
                        0
                    } else {
                        raw_expires.floor() as i64
                    };
                    out.push(SiteCookie {
                        include_subdomains: domain.starts_with('.'),
                        domain,
                        path: if path.is_empty() {
                            "/".to_owned()
                        } else {
                            path
                        },
                        secure: raw_secure.as_bool(),
                        expires,
                        name,
                        value,
                        http_only: raw_http_only.as_bool(),
                    });
                }
            }
            Ok(out)
        };

    // SAFETY: the caller is on the window's thread.
    unsafe {
        let webview: ICoreWebView2_2 = controller.CoreWebView2()?.cast()?;
        webview.CookieManager()?.GetCookies(
            &HSTRING::from(""),
            &GetCookiesCompletedHandler::create(Box::new(move |result, list| {
                let _ = answered.send(
                    result
                        .and_then(|()| collect(list))
                        .map_err(|error| error.to_string()),
                );
                Ok(())
            })),
        )
    }
}

unsafe fn delete_cookies_of(
    controller: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller,
    address: &str,
    domain: String,
    answered: Sender<Result<usize, String>>,
) -> windows::core::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_2, ICoreWebView2CookieList, ICoreWebView2CookieManager,
    };
    use webview2_com::{GetCookiesCompletedHandler, take_pwstr};
    use windows::core::{HSTRING, Interface, PWSTR};
    let delete = move |manager: &ICoreWebView2CookieManager,
                       list: Option<ICoreWebView2CookieList>|
          -> windows::core::Result<usize> {
        let Some(list) = list else {
            return Ok(0);
        };
        let mut deleted = 0usize;
        // SAFETY: WebView2's calls, on the window's thread, where the completed handler runs.
        unsafe {
            let mut count = 0;
            list.Count(&mut count)?;
            for index in 0..count {
                let cookie = list.GetValueAtIndex(index)?;
                let mut cookie_domain = PWSTR::null();
                cookie.Domain(&mut cookie_domain)?;
                if tsundoku_core::sites::on_domain(&take_pwstr(cookie_domain), &domain) {
                    manager.DeleteCookie(&cookie)?;
                    deleted += 1;
                }
            }
        }
        Ok(deleted)
    };
    // SAFETY: the caller is on the window's thread.
    unsafe {
        let webview: ICoreWebView2_2 = controller.CoreWebView2()?.cast()?;
        let manager = webview.CookieManager()?;
        let manager_for_handler = manager.clone();
        manager.GetCookies(
            &HSTRING::from(address),
            &GetCookiesCompletedHandler::create(Box::new(move |result, list| {
                let _ = answered.send(
                    result
                        .and_then(|()| delete(&manager_for_handler, list))
                        .map_err(|error| error.to_string()),
                );
                Ok(())
            })),
        )
    }
}

/// The script that asks for `address` with or without the page's cookies: the site's status and body, as JSON.
fn fetch_script(address: &str, include_credentials: bool) -> String {
    let address = serde_json::to_string(address).unwrap_or_default();
    let credentials = if include_credentials {
        "include"
    } else {
        "omit"
    };
    format!(
        "(async () => {{ const answer = await fetch({address}, {{ credentials: '{credentials}', headers: {{ Accept: \
         'application/json, text/plain, */*' }}, signal: AbortSignal.timeout({FETCH_TIMEOUT_MS}) }}); return \
         JSON.stringify({{ status: answer.status, body: await answer.text() }}); }})()"
    )
}

unsafe fn evaluate(
    controller: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller,
    expression: &str,
    answered: Sender<Result<String, String>>,
) -> windows::core::Result<()> {
    use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
    use windows::core::HSTRING;
    let parameters = serde_json::json!({
        "expression": expression,
        "awaitPromise": true,
        "returnByValue": true,
    })
    .to_string();
    // SAFETY: the caller is on the window's thread.
    unsafe {
        let webview = controller.CoreWebView2()?;
        webview.CallDevToolsProtocolMethod(
            &HSTRING::from("Runtime.evaluate"),
            &HSTRING::from(parameters),
            &CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, json| {
                let _ = answered.send(result.map(|()| json).map_err(|error| error.to_string()));
                Ok(())
            })),
        )
    }
}

/// The site's answer in DevTools' answer to `Runtime.evaluate`: the script's JSON string as its value, or the error
/// it threw.
fn answer_in(evaluated: &str) -> Result<PageAnswer, String> {
    let evaluated: serde_json::Value =
        serde_json::from_str(evaluated).map_err(|error| error.to_string())?;
    if let Some(exception) = evaluated.get("exceptionDetails") {
        let description = exception
            .pointer("/exception/description")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("the request failed");
        return Err(description.lines().next().unwrap_or_default().to_owned());
    }
    let text = evaluated
        .pointer("/result/value")
        .and_then(serde_json::Value::as_str)
        .ok_or("the site's answer is missing")?;
    let fetched: serde_json::Value =
        serde_json::from_str(text).map_err(|error| error.to_string())?;
    Ok(PageAnswer {
        status: fetched
            .get("status")
            .and_then(serde_json::Value::as_u64)
            .and_then(|status| u16::try_from(status).ok())
            .unwrap_or_default(),
        body: fetched
            .get("body")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_sites_answer_from_devtools() {
        let evaluated = serde_json::json!({
            "result": {"type": "string", "value": r#"{"status":403,"body":"{\"error\":true}"}"#}
        })
        .to_string();
        assert_eq!(
            answer_in(&evaluated),
            Ok(PageAnswer {
                status: 403,
                body: r#"{"error":true}"#.to_owned()
            })
        );
        let thrown = serde_json::json!({
            "result": {"type": "object"},
            "exceptionDetails": {"exception": {"description": "TypeError: Failed to fetch\n    at <anonymous>:1:20"}}
        })
        .to_string();
        assert_eq!(
            answer_in(&thrown),
            Err("TypeError: Failed to fetch".to_owned())
        );
    }

    #[test]
    fn quotes_the_address_it_asks() {
        let asked = fetch_script("/rpc/index.php?mode=latest_message_threads2&num=5", true);
        assert!(asked.contains(r#"fetch("/rpc/index.php?mode=latest_message_threads2&num=5", "#));
        assert!(asked.contains("credentials: 'include'"));
        assert!(asked.contains("Accept: 'application/json, text/plain, */*'"));
        let anon = fetch_script("https://api.fanbox.cc/post.info?postId=1", false);
        assert!(anon.contains("credentials: 'omit'"));
        assert!(fetch_script("x'); alert(1); ('", true).contains(r#"fetch("x'); alert(1); ('", "#));
    }
}
