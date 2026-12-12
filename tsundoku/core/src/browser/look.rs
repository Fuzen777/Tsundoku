//! The look: Tsundoku asks for a download the browser offers with its own client, as the browser did, and judges the
//! answer by its headers alone with the rule the check window's offers use (`downloads::file_answer`). Nothing of
//! the file is read: the answer is dropped once judged.
//!
//! The browser's cookies and sign-in go only to the site they came for: a redirect to another host, or from https to
//! http, goes without them. The log names the site, the status and the verdict, never an address's path or query, a
//! file's name or a header's value.

use std::time::{Duration, Instant};

use reqwest::blocking::{Client, Response};
use reqwest::header::{
    ACCEPT, ACCEPT_ENCODING, ACCEPT_LANGUAGE, AUTHORIZATION, COOKIE, HeaderMap, HeaderName,
    HeaderValue, LOCATION, REFERER, USER_AGENT,
};
use reqwest::{StatusCode, Url};
use serde::Serialize;
use ts_rs::TS;

use super::offer::{Offer, SentHeader};
use crate::debug_log::{self, Area};
use crate::downloads::file_answer::{self, NotTheFile};

/// How long the extension holds a download's answer for Tsundoku's at most: an answer after it would have come too
/// late to take the download.
pub const HOLD: Duration = Duration::from_secs(3);
/// How long the extension holds a redirected download's answer (GitHub releases took up to 2.2 s in Step 1).
pub const REDIRECT_HOLD: Duration = Duration::from_secs(6);
/// How long the site has to answer, each request.
pub(crate) const ANSWER_WAIT: Duration = Duration::from_secs(15);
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
/// it sends no header of its own beyond the connection's. It sets `connect_timeout` only on the client (Look mode sets
/// `ANSWER_WAIT` per request) so streaming responses handed over in Take mode never abort mid-body on large files.
pub fn client() -> reqwest::Result<Client> {
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(ANSWER_WAIT)
        .build()
}

/// Asks for the offer's address as the browser did and judges the answer, returning the open `Response` when
/// `keep_response` is true and the answer is strictly the file (for Take mode to stream directly without a second
/// GET). Writes one line to the debug log.
pub fn probe(client: &Client, offer: &Offer, keep_response: bool) -> (Look, Option<Response>) {
    let started = Instant::now();
    let (answer, status, redirects, response) = ask(client, offer, keep_response);
    let look = Look {
        answer,
        status,
        took: started.elapsed(),
        redirects,
    };
    debug_log::write(Area::Browser, format_args!("{}", log_line(offer, &look)));
    (look, response)
}

/// Asks for the offer's address as the browser did and judges the answer. Writes one line to the debug log.
pub fn look(client: &Client, offer: &Offer) -> Look {
    probe(client, offer, false).0
}

fn ask(
    client: &Client,
    offer: &Offer,
    keep_response: bool,
) -> (LookAnswer, Option<u16>, usize, Option<Response>) {
    let left = |reason, status, redirects| (LookAnswer::Left(reason), status, redirects, None);
    let Some(mut url) = web_address(&offer.url) else {
        return left(LeftReason::NotWeb, None, 0);
    };
    let mut headers = replayed(&offer.headers);
    for hop in 0..=REDIRECTS_AT_MOST {
        let mut request = client.get(url.clone()).headers(headers.clone());
        if !keep_response {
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
        let answer = match file_answer::strictly_the_file(status, response.headers(), 0, offer.size)
        {
            Ok(size) => LookAnswer::File { size },
            Err(not) => LookAnswer::Left(reason(not)),
        };
        let kept = (keep_response && matches!(answer, LookAnswer::File { .. })).then_some(response);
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
}
