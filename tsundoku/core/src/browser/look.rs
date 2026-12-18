//! The look: Tsundoku asks for a download the browser offers with its own client, as the browser did, and judges the
//! answer by its headers alone with the rule the check window's offers use (`downloads::file_answer`). Nothing of
//! the file is read: the answer is dropped once judged.
//!
//! The browser's cookies and sign-in go only to the site they came for: a redirect to another host, or from https to
//! http, goes without them. The log names the site, the status and the verdict, never an address's path or query, a
//! file's name or a header's value.

use std::io::Read;
use std::time::{Duration, Instant};

use reqwest::blocking::{Client, Response};
use reqwest::header::{
    ACCEPT, ACCEPT_ENCODING, ACCEPT_LANGUAGE, AUTHORIZATION, CONTENT_LENGTH, COOKIE, HeaderMap,
    HeaderName, HeaderValue, LOCATION, REFERER, USER_AGENT,
};
use reqwest::{StatusCode, Url};
use serde::Serialize;
use ts_rs::TS;

use super::offer::{Offer, SentHeader};
use crate::debug_log::{self, Area};
use crate::downloads::file_answer::{self, NotTheFile};
use crate::pending::files::MAX_FILE_BYTES;

/// How long the extension holds a download's answer for Tsundoku's at most: an answer after it would have come too
/// late to take the download.
pub const HOLD: Duration = Duration::from_secs(3);
/// How long the extension holds a redirected download's answer (GitHub releases took up to 2.2 s in Step 1).
pub const REDIRECT_HOLD: Duration = Duration::from_secs(6);
/// How long the site has to answer, each request. Kept strictly inside the extension's `LATE_TAKE_MS` (30 s)
/// window so server stalls report `LeftReason::NoAnswer` rather than a silent `NoReply`.
pub(crate) const ANSWER_WAIT: Duration = Duration::from_secs(25);
/// How many redirects are followed at most.
pub(crate) const REDIRECTS_AT_MOST: usize = 5;
/// The browser's request headers sent again. The rest belongs to the connection (hop-by-hop ones, `Host`) or to the
/// browser alone (`sec-fetch-*`), as the prototype found on real sites.
const REPLAYED: [HeaderName; 6] = [
    USER_AGENT,
    ACCEPT,
    ACCEPT_LANGUAGE,
    REFERER,
    COOKIE,
    AUTHORIZATION,
];
/// The headers that belong to the site they were sent to.
pub(crate) const CREDENTIALS: [HeaderName; 2] = [COOKIE, AUTHORIZATION];

/// Why a download stays with the browser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum LeftReason {
    /// The site answered Tsundoku with something else than the file: its status (410 for a link that works once).
    Refused { status: u16 },
    /// A web page came instead of the file.
    Page,
    /// The site didn't say the file's size.
    NoSize,
    /// The site gave another size than the browser was told.
    OtherSize {
        #[ts(type = "number")]
        browser: u64,
        #[ts(type = "number")]
        site: u64,
    },
    /// The site didn't answer in time.
    NoAnswer,
    /// The site couldn't be reached.
    Unreachable,
    /// Too many redirects, or one off the web.
    Redirects,
    /// Not a web address.
    NotWeb,
    /// Tsundoku answered after the hold would have ended, so the browser would have gone on: how long it took.
    Late {
        #[ts(type = "number")]
        ms: u64,
    },
    /// Tsundoku's answer never reached the extension in time.
    NoReply,
    /// The extension never offers it: a form's answer, which can't be asked for again without sending the form.
    Form { method: String },
    /// The person picked a folder for this download by hand (Save Link As… / Save Image As…), so the browser kept it.
    PickedFolder,
    /// The bytes answered for a `.torrent` link did not parse as a valid torrent.
    NotTorrent,
    /// Left to the browser by a folder rule (`rule` is 1-based).
    Rule { rule: u32, name: Option<String> },
    /// User held Alt+click to leave the download to the browser.
    Bypassed,
}

/// The body held briefly in Take mode after probing a matching offer.
pub enum ProbeBody {
    /// Open HTTP response for a regular file, streamed from byte 0 without a second GET.
    Stream(Response),
    /// Buffered `.torrent` metadata bytes already read and verified during the probe.
    Torrent(Vec<u8>),
}

/// What the look found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LookAnswer {
    /// Strictly the file: Tsundoku would take it.
    File {
        size: u64,
    },
    Left(LeftReason),
}

/// A look's answer, the last status the site gave and how long it took.
#[derive(Debug, Clone)]
pub struct Look {
    pub answer: LookAnswer,
    pub status: Option<u16>,
    pub took: Duration,
    pub redirects: usize,
}

/// The client looks go through: it follows no redirect itself, so cookies never follow one to another site, and
/// it sends no header of its own beyond the connection's. It sets `connect_timeout` and `timeout` (in `reqwest::blocking`,
/// `ClientBuilder::timeout` governs header arrival and per-`read()` idle waits without imposing a total-transfer
/// deadline, guarding post-connect header stalls during Take mode while letting slow-speed streaming bodies in
/// `direct_runner` continue indefinitely as long as bytes arrive within each idle window).
pub fn client() -> reqwest::Result<Client> {
    client_with_timeouts(ANSWER_WAIT, ANSWER_WAIT)
}

pub(crate) fn client_with_timeouts(connect: Duration, read: Duration) -> reqwest::Result<Client> {
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(connect)
        .timeout(read)
        .build()
}

/// Asks for the offer's address as the browser did and judges the answer, returning either a live response stream or
/// verified `.torrent` bytes when `keep_response` is true and the answer matches. Writes one line to the debug log.
pub(crate) fn probe_with_torrent_check(
    client: &Client,
    offer: &Offer,
    keep_response: bool,
    is_valid_torrent: impl Fn(&[u8]) -> bool,
) -> (Look, Option<ProbeBody>) {
    let started = Instant::now();
    let (answer, status, redirects, body) = ask(client, offer, keep_response, is_valid_torrent);
    let look = Look {
        answer,
        status,
        took: started.elapsed(),
        redirects,
    };
    debug_log::write(Area::Browser, format_args!("{}", log_line(offer, &look)));
    (look, body)
}

/// Asks for the offer's address as the browser did and judges the answer, returning the open `Response` when
/// `keep_response` is true and the answer is strictly the file (for Take mode to stream directly without a second
/// GET). Writes one line to the debug log.
pub fn probe(client: &Client, offer: &Offer, keep_response: bool) -> (Look, Option<Response>) {
    let (look, body) = probe_with_torrent_check(client, offer, keep_response, |_| false);
    let stream = match body {
        Some(ProbeBody::Stream(response)) => Some(response),
        _ => None,
    };
    (look, stream)
}

/// Asks for the offer's address as the browser did and judges the answer. Writes one line to the debug log.
pub fn look(client: &Client, offer: &Offer) -> Look {
    probe(client, offer, false).0
}

fn ask(
    client: &Client,
    offer: &Offer,
    keep_response: bool,
    is_valid_torrent: impl Fn(&[u8]) -> bool,
) -> (LookAnswer, Option<u16>, usize, Option<ProbeBody>) {
    let torrent = offer.is_torrent();
    let left = |reason, status, redirects| (LookAnswer::Left(reason), status, redirects, None);
    let Some(mut url) = web_address(&offer.url) else {
        return left(LeftReason::NotWeb, None, 0);
    };
    let mut headers = replayed(&offer.headers);
    for hop in 0..=REDIRECTS_AT_MOST {
        let mut request = client.get(url.clone()).headers(headers.clone());
        if !keep_response || torrent {
            request = request.timeout(ANSWER_WAIT);
        }
        let response = match request.send() {
            Ok(response) => response,
            Err(error) if error.is_timeout() => return left(LeftReason::NoAnswer, None, hop),
            Err(_) => return left(LeftReason::Unreachable, None, hop),
        };
        let status = response.status();
        if is_redirect(status) {
            let next = response
                .headers()
                .get(LOCATION)
                .and_then(|location| location.to_str().ok())
                .and_then(|location| url.join(location).ok())
                .filter(is_web);
            // Nothing of the redirect's body is read.
            drop(response);
            let Some(next) = next.filter(|_| hop < REDIRECTS_AT_MOST) else {
                return left(LeftReason::Redirects, Some(status.as_u16()), hop);
            };
            if !keeps_credentials(&url, &next) {
                for name in &CREDENTIALS {
                    headers.remove(name);
                }
            }
            url = next;
            continue;
        }
        if torrent {
            if status != StatusCode::OK {
                return left(
                    LeftReason::Refused {
                        status: status.as_u16(),
                    },
                    Some(status.as_u16()),
                    hop,
                );
            }
            if file_answer::is_page(response.headers()) {
                return left(LeftReason::Page, Some(status.as_u16()), hop);
            }
            if let Some(declared) = response
                .headers()
                .get(CONTENT_LENGTH)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.trim().parse::<u64>().ok())
                && declared > MAX_FILE_BYTES
            {
                return left(LeftReason::NotTorrent, Some(status.as_u16()), hop);
            }
            let mut bytes = Vec::new();
            if let Err(error) = response.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes) {
                let reason = if error.kind() == std::io::ErrorKind::TimedOut {
                    LeftReason::NoAnswer
                } else {
                    LeftReason::Unreachable
                };
                return left(reason, Some(status.as_u16()), hop);
            }
            if bytes.len() as u64 > MAX_FILE_BYTES || !is_valid_torrent(&bytes) {
                return left(LeftReason::NotTorrent, Some(status.as_u16()), hop);
            }
            let size = bytes.len() as u64;
            return (
                LookAnswer::File { size },
                Some(status.as_u16()),
                hop,
                keep_response.then_some(ProbeBody::Torrent(bytes)),
            );
        }
        let answer = match file_answer::strictly_the_file(status, response.headers(), 0, offer.size)
        {
            Ok(size) => LookAnswer::File { size },
            Err(not) => LookAnswer::Left(reason(not)),
        };
        let kept = (keep_response && matches!(answer, LookAnswer::File { .. }))
            .then_some(ProbeBody::Stream(response));
        return (answer, Some(status.as_u16()), hop, kept);
    }
    left(LeftReason::Redirects, None, REDIRECTS_AT_MOST)
}

pub(crate) fn reason(not: NotTheFile) -> LeftReason {
    match not {
        NotTheFile::Status(status) => LeftReason::Refused { status },
        NotTheFile::NoSize => LeftReason::NoSize,
        NotTheFile::Page => LeftReason::Page,
        NotTheFile::OtherSize { expected, total } => LeftReason::OtherSize {
            browser: expected,
            site: total,
        },
    }
}

pub(crate) fn is_redirect(status: StatusCode) -> bool {
    matches!(status.as_u16(), 301 | 302 | 303 | 307 | 308)
}

pub(crate) fn web_address(address: &str) -> Option<Url> {
    Url::parse(address).ok().filter(is_web)
}

pub(crate) fn is_web(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https") && url.host_str().is_some()
}

/// Whether the browser's cookies and sign-in go along a redirect: only to the same host and port, and never from https
/// to http.
pub(crate) fn keeps_credentials(from: &Url, to: &Url) -> bool {
    from.host_str() == to.host_str()
        && from.port_or_known_default() == to.port_or_known_default()
        && !(from.scheme() == "https" && to.scheme() == "http")
}

/// The headers of the browser's request that Tsundoku's carries, the cookies and sign-in marked sensitive, and the
/// file asked for as it is, so its size is the one to compare.
pub(crate) fn replayed(sent: &[SentHeader]) -> HeaderMap {
    let mut headers = HeaderMap::new();
    for header in sent {
        let Some(name) = REPLAYED
            .iter()
            .find(|name| name.as_str().eq_ignore_ascii_case(header.name.trim()))
        else {
            continue;
        };
        let Ok(mut value) = HeaderValue::from_str(&header.value) else {
            continue;
        };
        if CREDENTIALS.contains(name) {
            value.set_sensitive(true);
        }
        headers.insert(name.clone(), value);
    }
    headers.insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));
    headers
}

/// The look as the debug log says it: the site asked, the status, the verdict and the time; never a path, a query, a
/// file's name or a header's value.
pub(crate) fn log_line(offer: &Offer, look: &Look) -> String {
    let verdict = match &look.answer {
        LookAnswer::File { size } => format!("the file, {size} bytes: Tsundoku would take it"),
        LookAnswer::Left(reason) => format!("left to the browser: {}", reason_in_words(reason)),
    };
    let status = look
        .status
        .map_or_else(|| "no status".to_owned(), |status| status.to_string());
    let redirects = match look.redirects {
        0 => String::new(),
        1 => ", after a redirect".to_owned(),
        count => format!(", after {count} redirects"),
    };
    format!(
        "Looked at a download from {} ({}): {status}, {verdict}, in {} ms{redirects}",
        offer.file_site(),
        match offer.via {
            super::OfferVia::Headers => "at its headers",
            super::OfferVia::Downloads => "started by the browser",
        },
        look.took.as_millis(),
    )
}

/// A reason in the log's words (the UI has its own, in strings.ts).
pub(crate) fn reason_in_words(reason: &LeftReason) -> String {
    match reason {
        LeftReason::Refused { status } => format!("refused ({status})"),
        LeftReason::Page => "a web page instead of the file".to_owned(),
        LeftReason::NoSize => "no size given".to_owned(),
        LeftReason::OtherSize { browser, site } => {
            format!("another size ({site} bytes, the browser was told {browser})")
        }
        LeftReason::NoAnswer => "no answer in time".to_owned(),
        LeftReason::Unreachable => "couldn't reach the site".to_owned(),
        LeftReason::Redirects => "too many redirects".to_owned(),
        LeftReason::NotWeb => "not a web address".to_owned(),
        LeftReason::Late { ms } => format!("answered after {ms} ms, too late"),
        LeftReason::NoReply => "Tsundoku's answer didn't reach the browser in time".to_owned(),
        LeftReason::Form { method } => format!("a {method} request"),
        LeftReason::PickedFolder => "you picked a folder for this download".to_owned(),
        LeftReason::NotTorrent => "not a valid torrent".to_owned(),
        LeftReason::Rule { rule, name } => {
            if *rule == 0 {
                return name
                    .as_deref()
                    .filter(|n| !n.trim().is_empty())
                    .unwrap_or("Leave to Browser")
                    .to_owned();
            }
            match name.as_deref().filter(|n| !n.trim().is_empty()) {
                Some(name) => format!("rule #{rule} ({name})"),
                None => format!("rule #{rule}"),
            }
        }
        LeftReason::Bypassed => "you held Alt+click to leave it to the browser".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::browser::OfferVia;
    use crate::hosts::test_server::{Reply, TestServer};

    const COOKIE_VALUE: &str = "session=s3cr3t-cookie";

    fn offer(url: &str, size: Option<u64>) -> Offer {
        Offer {
            id: "o1".to_owned(),
            via: OfferVia::Headers,
            url: url.to_owned(),
            first_url: Some(url.to_owned()),
            page: Some("https://example.com/page".to_owned()),
            name: "secret-name.zip".to_owned(),
            size,
            kind: "application/zip".to_owned(),
            why: "attachment".to_owned(),
            frame: Some("main_frame".to_owned()),
            store_id: None,
            path: None,
            download_id: None,
            skip_duplicate: false,
            headers: [
                ("User-Agent", "Mozilla/5.0 Firefox/161.0"),
                ("Accept", "text/html"),
                ("Accept-Language", "fr,en"),
                ("Referer", "https://example.com/page"),
                ("Cookie", COOKIE_VALUE),
                ("Sec-Fetch-Mode", "navigate"),
                ("Connection", "keep-alive"),
            ]
            .into_iter()
            .map(|(name, value)| SentHeader {
                name: name.to_owned(),
                value: value.to_owned(),
            })
            .collect(),
        }
    }

    fn file(size: usize) -> Reply {
        Reply::new(200, vec![7u8; size])
            .with("Content-Type", "application/zip")
            .with("Content-Disposition", "attachment; filename=\"a.zip\"")
    }

    fn looked(url: &str, size: Option<u64>) -> Look {
        look(&client().unwrap(), &offer(url, size))
    }

    #[test]
    fn takes_the_file_asked_as_the_browser_did() {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&asked);
        let server = TestServer::start(move |request| {
            seen.lock().unwrap().push(request.headers.clone());
            file(2048)
        });
        let look = looked(&server.url("/a.zip?token=1"), Some(2048));
        assert_eq!(look.answer, LookAnswer::File { size: 2048 });
        assert_eq!(look.status, Some(200));
        let headers = asked.lock().unwrap()[0].clone();
        let header = |name: &str| {
            headers
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.clone())
        };
        assert_eq!(header("cookie").as_deref(), Some(COOKIE_VALUE));
        assert_eq!(
            header("user-agent").as_deref(),
            Some("Mozilla/5.0 Firefox/161.0")
        );
        assert_eq!(header("accept-language").as_deref(), Some("fr,en"));
        assert_eq!(
            header("referer").as_deref(),
            Some("https://example.com/page")
        );
        assert_eq!(header("accept-encoding").as_deref(), Some("identity"));
        assert_eq!(header("sec-fetch-mode"), None, "the browser's own");
        assert_ne!(header("connection").as_deref(), Some("keep-alive"));
    }

    #[test]
    fn takes_a_file_behind_a_cookie() {
        let server = TestServer::start(|request| {
            if request.header("cookie") == Some(COOKIE_VALUE) {
                file(100)
            } else {
                Reply::new(403, "Sign in first").with("Content-Type", "text/html")
            }
        });
        assert_eq!(
            looked(&server.url("/private.zip"), Some(100)).answer,
            LookAnswer::File { size: 100 }
        );
        assert_eq!(
            look(
                &client().unwrap(),
                &Offer {
                    headers: Vec::new(),
                    ..offer(&server.url("/private.zip"), Some(100))
                }
            )
            .answer,
            LookAnswer::Left(LeftReason::Refused { status: 403 })
        );
    }

    #[test]
    fn leaves_what_isnt_strictly_the_file() {
        let server = TestServer::start(|request| match request.path.as_str() {
            "/once" => Reply::new(410, "Gone"),
            "/page" => {
                Reply::new(200, "<html></html>").with("Content-Type", "text/html; charset=utf-8")
            }
            _ => file(500),
        });
        assert_eq!(
            looked(&server.url("/once"), Some(500)).answer,
            LookAnswer::Left(LeftReason::Refused { status: 410 })
        );
        assert_eq!(
            looked(&server.url("/page"), None).answer,
            LookAnswer::Left(LeftReason::Page)
        );
        assert_eq!(
            looked(&server.url("/file"), Some(999)).answer,
            LookAnswer::Left(LeftReason::OtherSize {
                browser: 999,
                site: 500
            })
        );
        // Without a size from the browser, the site's is taken.
        assert_eq!(
            looked(&server.url("/file"), None).answer,
            LookAnswer::File { size: 500 }
        );
        assert_eq!(
            looked("ftp://example.com/a.zip", None).answer,
            LookAnswer::Left(LeftReason::NotWeb)
        );
        // Nothing listens on port 9 of this PC.
        assert_eq!(
            looked("http://127.0.0.1:9/a.zip", None).answer,
            LookAnswer::Left(LeftReason::Unreachable)
        );
    }

    #[test]
    fn keeps_cookies_on_their_own_site_along_redirects() {
        let elsewhere_asked = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&elsewhere_asked);
        let elsewhere = TestServer::start(move |request| {
            seen.lock()
                .unwrap()
                .push(request.header("cookie").map(str::to_owned));
            file(64)
        });
        let target = elsewhere.url("/file.zip");
        let here_asked = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&here_asked);
        let here = TestServer::start(move |request| {
            seen.lock().unwrap().push((
                request.path.clone(),
                request.header("cookie").map(str::to_owned),
            ));
            match request.path.as_str() {
                "/start" => Reply::new(302, "").with("Location", "/moved"),
                "/moved" => Reply::new(307, "").with("Location", target.clone()),
                "/loop" => Reply::new(302, "").with("Location", "/loop"),
                _ => Reply::new(404, ""),
            }
        });
        let look = looked(&here.url("/start"), Some(64));
        assert_eq!(look.answer, LookAnswer::File { size: 64 });
        assert_eq!(look.redirects, 2);
        let here_asked = here_asked.lock().unwrap().clone();
        assert_eq!(
            here_asked,
            [
                ("/start".to_owned(), Some(COOKIE_VALUE.to_owned())),
                ("/moved".to_owned(), Some(COOKIE_VALUE.to_owned())),
            ],
            "the same site keeps them"
        );
        assert_eq!(
            *elsewhere_asked.lock().unwrap(),
            [None],
            "another site (another port) never gets them"
        );

        let looped = looked(&here.url("/loop"), None);
        assert_eq!(looped.answer, LookAnswer::Left(LeftReason::Redirects));

        let at = |address: &str| Url::parse(address).unwrap();
        assert!(keeps_credentials(
            &at("https://a.example.com/1"),
            &at("https://a.example.com:443/2")
        ));
        assert!(!keeps_credentials(
            &at("https://a.example.com/1"),
            &at("https://b.example.com/2")
        ));
        assert!(!keeps_credentials(
            &at("https://a.example.com/1"),
            &at("http://a.example.com/2")
        ));
    }

    #[test]
    fn logs_the_site_status_and_verdict_only() {
        let server = TestServer::start(|_| file(10));
        let sent = offer(
            &server.url("/folder/secret-name.zip?token=s3cr3t-query"),
            None,
        );
        let look = look(&client().unwrap(), &sent);
        let line = log_line(&sent, &look);
        assert!(line.contains("127.0.0.1"), "{line}");
        assert!(line.contains("200"), "{line}");
        assert!(line.contains("would take it"), "{line}");
        for secret in ["s3cr3t", "secret-name", "folder", "token", "Firefox"] {
            assert!(!line.contains(secret), "{secret} in {line}");
        }
    }

    #[test]
    fn validates_chunked_and_invalid_torrent_probes() {
        let torrent_bytes = b"d4:infod4:name4:testee".to_vec();
        let valid_copy = torrent_bytes.clone();
        let server = TestServer::start(move |request| match request.path.as_str() {
            "/download.php?id=9" => Reply::new(200, torrent_bytes.clone())
                .with("Content-Type", "application/x-bittorrent"),
            "/broken.torrent" => Reply::new(200, b"not bencoded".to_vec())
                .with("Content-Type", "application/x-bittorrent"),
            "/login.torrent" => Reply::new(200, b"<html>Sign in</html>".to_vec())
                .with("Content-Type", "text/html; charset=utf-8"),
            _ => Reply::new(404, "Missing"),
        });

        let mut ok_offer = offer(&server.url("/download.php?id=9"), None);
        ok_offer.name = "download.php".to_owned();
        ok_offer.kind = "application/x-bittorrent".to_owned();
        let (ok_look, ok_body) =
            probe_with_torrent_check(&client().unwrap(), &ok_offer, true, |bytes| {
                bytes == valid_copy.as_slice()
            });
        assert_eq!(ok_look.answer, LookAnswer::File { size: 22 });
        assert!(matches!(ok_body, Some(ProbeBody::Torrent(ref b)) if b == &valid_copy));

        let mut bad_offer = offer(&server.url("/broken.torrent"), None);
        bad_offer.name = "broken.torrent".to_owned();
        bad_offer.kind = "application/x-bittorrent".to_owned();
        let (bad_look, bad_body) =
            probe_with_torrent_check(&client().unwrap(), &bad_offer, true, |_| false);
        assert_eq!(bad_look.answer, LookAnswer::Left(LeftReason::NotTorrent));
        assert!(bad_body.is_none());

        let mut page_offer = offer(&server.url("/login.torrent"), None);
        page_offer.name = "login.torrent".to_owned();
        page_offer.kind = "application/x-bittorrent".to_owned();
        let (page_look, _) =
            probe_with_torrent_check(&client().unwrap(), &page_offer, true, |_| true);
        assert_eq!(page_look.answer, LookAnswer::Left(LeftReason::Page));
    }

    #[test]
    fn answer_wait_sits_inside_extension_late_take_window() {
        assert_eq!(ANSWER_WAIT, Duration::from_secs(25));
    }

    #[test]
    fn read_timeout_catches_post_connect_header_stall_in_take_mode() {
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 512];
                let _ = stream.read(&mut buf);
                std::thread::sleep(Duration::from_millis(400));
                let _ = stream.shutdown(std::net::Shutdown::Both);
            }
        });

        let client =
            client_with_timeouts(Duration::from_secs(2), Duration::from_millis(150)).unwrap();
        let sent = offer(&format!("http://{addr}/stalled.zip"), Some(100));
        let (look, stream) = probe(&client, &sent, true);
        assert_eq!(look.answer, LookAnswer::Left(LeftReason::NoAnswer));
        assert!(stream.is_none());
        let _ = handle.join();
    }

    #[test]
    fn slow_chunked_stream_keeps_flowing_under_read_timeout() {
        use std::io::Write;
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 512];
                let _ = stream.read(&mut buf);
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: application/zip\r\nContent-Length: 16\r\nConnection: close\r\n\r\n",
                );
                let _ = stream.flush();
                for chunk in [b"aaaa", b"bbbb", b"cccc", b"dddd"] {
                    std::thread::sleep(Duration::from_millis(100));
                    let _ = stream.write_all(chunk);
                    let _ = stream.flush();
                }
            }
        });

        let client =
            client_with_timeouts(Duration::from_secs(2), Duration::from_millis(250)).unwrap();
        let sent = offer(&format!("http://{addr}/slow.zip"), Some(16));
        let (look, stream) = probe(&client, &sent, true);
        assert_eq!(look.answer, LookAnswer::File { size: 16 });
        let mut response = stream.expect("open stream");
        let mut body = Vec::new();
        response.read_to_end(&mut body).unwrap();
        assert_eq!(body, b"aaaabbbbccccdddd");
        let _ = handle.join();
    }
}
