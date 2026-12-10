//! Web links to .torrent files: an http or https link whose path ends in ".torrent", pasted, typed, dropped, copied or
//! sent, is fetched by Tsundoku itself (`fetch`), and when what comes back is a torrent, it's added as a dropped
//! .torrent file is (`Torrents::add_web_links`). One that isn't goes on as the web link it is, with no error.
//!
//! Only the path tells: a link that serves a torrent without saying so (`download.php?id=…`) stays a web link, and one
//! that needs the browser's sign-in (a private tracker's) answers its sign-in page, which isn't a torrent. The fetch
//! goes as Tsundoku's other web requests do (Windows' own proxy, if one is set), never through the torrents' SOCKS5
//! proxy.

use std::fmt;
use std::io::Read;
use std::time::Duration;

use reqwest::header::ACCEPT;

use crate::debug_log;
use crate::hosts;
use crate::pending::files::MAX_FILE_BYTES;

/// The largest .torrent file fetched: as large as a dropped one may be. A torrent of thousands of files, or a v2
/// torrent's piece layers, takes a few megabytes at most.
pub const MOST_BYTES: u64 = MAX_FILE_BYTES;

/// How long a fetch may take in all, from asking to the last byte: the window waits for it.
pub const FETCH_TIMEOUT: Duration = Duration::from_secs(20);

/// How many redirects a fetch follows.
pub const MOST_REDIRECTS: usize = 5;

/// Whether a link is an http or https link whose path ends in ".torrent" (in any case), whatever its query: one
/// Tsundoku fetches to see whether it's a torrent.
pub fn is_torrent_link(link: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(link) else {
        return false;
    };
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return false;
    }
    const ENDING: &[u8] = b".torrent";
    let name = url
        .path_segments()
        .and_then(|mut segments| segments.next_back())
        .unwrap_or_default()
        .as_bytes();
    name.len() > ENDING.len() && name[name.len() - ENDING.len()..].eq_ignore_ascii_case(ENDING)
}

/// What a fetch may take.
#[derive(Debug, Clone, Copy)]
pub(super) struct FetchLimits {
    pub timeout: Duration,
    pub most_bytes: u64,
}

impl Default for FetchLimits {
    fn default() -> Self {
        Self {
            timeout: FETCH_TIMEOUT,
            most_bytes: MOST_BYTES,
        }
    }
}

/// A file fetched, which may or may not be a torrent.
pub(super) struct FetchedFile {
    /// The file's name, from the link: for the debug log.
    pub name: String,
    pub bytes: Vec<u8>,
}

/// Why a fetch brought back nothing that could be a torrent; the link then goes on as a web link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum NotFetched {
    /// Couldn't be asked, or didn't answer whole in time: the network's words.
    Unreached(String),
    /// Answered with a status other than 200 to 299.
    Refused(u16),
    /// Larger than `FetchLimits::most_bytes`.
    TooLarge,
}

impl fmt::Display for NotFetched {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreached(detail) => write!(formatter, "couldn't fetch it: {detail}"),
            Self::Refused(status) => write!(formatter, "it answered {status}"),
            Self::TooLarge => write!(formatter, "it's larger than a .torrent file can be"),
        }
    }
}

/// Fetches what a link to a .torrent file answers, within `limits`.
pub(super) fn fetch(link: &str, limits: FetchLimits) -> Result<FetchedFile, NotFetched> {
    let client = hosts::torrent_file_client(limits.timeout, MOST_REDIRECTS)
        .map_err(|error| NotFetched::Unreached(error.to_string()))?;
    let request = client
        .get(link)
        .header(ACCEPT, "application/x-bittorrent, */*;q=0.8");
    let response =
        debug_log::send(request).map_err(|error| NotFetched::Unreached(error.to_string()))?;
    let status = response.status();
    if !status.is_success() {
        return Err(NotFetched::Refused(status.as_u16()));
    }
    if response
        .content_length()
        .is_some_and(|length| length > limits.most_bytes)
    {
        return Err(NotFetched::TooLarge);
    }
    let mut bytes = Vec::new();
    response
        .take(limits.most_bytes + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| NotFetched::Unreached(error.to_string()))?;
    if bytes.len() as u64 > limits.most_bytes {
        return Err(NotFetched::TooLarge);
    }
    Ok(FetchedFile {
        name: file_name(link),
        bytes,
    })
}

/// The file a link names: its path's last part, decoded ("ubuntu-26.04.1-live-server-amd64.iso.torrent").
fn file_name(link: &str) -> String {
    let name = reqwest::Url::parse(link)
        .ok()
        .and_then(|url| {
            url.path_segments()
                .and_then(|mut segments| segments.next_back().map(str::to_owned))
        })
        .unwrap_or_default();
    hosts::percent_decode(&name)
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::thread;

    use super::*;
    use crate::hosts::test_server::{Reply, TestServer};

    #[test]
    fn fetches_only_web_links_whose_path_ends_in_torrent() {
        for link in [
            "https://releases.ubuntu.com/26.04.1/ubuntu-26.04.1-live-server-amd64.iso.torrent",
            "http://example.com/files/Holiday.TORRENT",
            "https://example.com/a%20b.torrent?passkey=abc#top",
            "https://127.0.0.1:8080/x.torrent",
        ] {
            assert!(is_torrent_link(link), "{link}");
        }
        for link in [
            "https://example.com/download.php?file=ubuntu.torrent",
            "https://example.com/ubuntu.torrent/",
            "https://example.com/.torrent",
            "https://example.com/torrent",
            "https://example.com/ubuntu.torrents",
            "ftp://example.com/ubuntu.torrent",
            "magnet:?xt=urn:btih:e4f19cf636409b72571766c2ae89c98fc21a109d",
            "file:///C:/Downloads/ubuntu.torrent",
            "C:\\Downloads\\ubuntu.torrent",
            "ubuntu.torrent",
            "",
        ] {
            assert!(!is_torrent_link(link), "{link}");
        }
    }

    #[test]
    fn names_the_file_by_the_links_path() {
        assert_eq!(
            file_name("https://example.com/files/Big%20Buck%20Bunny.torrent?x=1"),
            "Big Buck Bunny.torrent"
        );
    }

    fn limits() -> FetchLimits {
        FetchLimits {
            timeout: Duration::from_secs(5),
            most_bytes: 1024,
        }
    }

    #[test]
    fn fetches_a_file_following_redirects() {
        let server = TestServer::start(|request| match request.path.as_str() {
            "/moved.torrent" => Reply::new(302, "").with("Location", "/files/real.torrent"),
            "/files/real.torrent" => {
                assert_eq!(
                    request.header("accept"),
                    Some("application/x-bittorrent, */*;q=0.8")
                );
                Reply::new(200, "d4:infod4:name4:teste")
                    .with("Content-Type", "application/x-bittorrent")
            }
            _ => Reply::new(404, "Not here"),
        });
        let fetched = fetch(&server.url("/moved.torrent"), limits()).unwrap();
        assert_eq!(fetched.bytes, b"d4:infod4:name4:teste");
        assert_eq!(fetched.name, "moved.torrent");
        assert_eq!(
            fetch(&server.url("/gone.torrent"), limits()).err(),
            Some(NotFetched::Refused(404))
        );
    }

    #[test]
    fn stops_at_too_many_redirects() {
        let server = TestServer::start(|request| {
            let step: u32 = request
                .path
                .trim_start_matches("/step")
                .trim_end_matches(".torrent")
                .parse()
                .unwrap_or(0);
            Reply::new(302, "").with("Location", format!("/step{}.torrent", step + 1))
        });
        assert!(matches!(
            fetch(&server.url("/step0.torrent"), limits()),
            Err(NotFetched::Unreached(_))
        ));
    }

    #[test]
    fn leaves_an_answer_larger_than_a_torrent_file() {
        let server = TestServer::start(|_| Reply::new(200, vec![b'd'; 2048]));
        assert_eq!(
            fetch(&server.url("/huge.torrent"), limits()).err(),
            Some(NotFetched::TooLarge)
        );
        let exact = TestServer::start(|_| Reply::new(200, vec![b'd'; 1024]));
        assert_eq!(
            fetch(&exact.url("/whole.torrent"), limits())
                .unwrap()
                .bytes
                .len(),
            1024
        );
    }

    #[test]
    fn gives_up_on_a_server_that_doesnt_answer_in_time() {
        let server = TestServer::start(|_| {
            thread::sleep(Duration::from_secs(3));
            Reply::new(200, "d4:infoe")
        });
        let started = std::time::Instant::now();
        let fetched = fetch(
            &server.url("/slow.torrent"),
            FetchLimits {
                timeout: Duration::from_millis(300),
                most_bytes: 1024,
            },
        );
        assert!(matches!(fetched, Err(NotFetched::Unreached(_))));
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn says_when_nothing_listens() {
        // A port that was free a moment ago, and that nothing listens on now.
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        assert!(matches!(
            fetch(&format!("http://127.0.0.1:{port}/dead.torrent"), limits()),
            Err(NotFetched::Unreached(_))
        ));
    }
}
