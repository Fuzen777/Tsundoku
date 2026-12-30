//! The releases where the tools publish their official builds: on GitHub, and on Codeberg for gallery-dl.

use std::fmt::Write as _;
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use reqwest::StatusCode;
use reqwest::blocking::{Client, Response};
use reqwest::header::ACCEPT;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};

use super::ToolError;
use super::catalog::ReleaseSource;
use crate::cancel::CancelToken;
use crate::debug_log;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// The longest wait for an answer or for the next part of a download.
const READ_TIMEOUT: Duration = Duration::from_secs(30);
/// The longest one try at a release's details or its checksum file may take. Both are small, and Codeberg answers its own
/// 504 only after 30 s on a bad day, so a new try is worth more than the rest of the wait.
const SMALL_FILE_TIMEOUT: Duration = Duration::from_secs(20);
/// The pause before each new try at a request the server didn't answer, so a request gets one try more than this has.
const RETRY_PAUSES: [Duration; 2] = [Duration::from_secs(2), Duration::from_secs(5)];
/// How often a pause looks whether it was cancelled.
const CANCEL_RECHECK: Duration = Duration::from_millis(100);
/// The shortest time between two progress reports during a download.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Release {
    pub tag_name: String,
    #[serde(default)]
    pub published_at: Option<String>,
    pub assets: Vec<ReleaseAsset>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ReleaseAsset {
    pub name: String,
    pub size: u64,
    pub browser_download_url: String,
}

impl Release {
    pub fn asset(&self, name: &str) -> Result<&ReleaseAsset, ToolError> {
        self.assets
            .iter()
            .find(|asset| asset.name == name)
            .ok_or_else(|| ToolError::MissingFromRelease {
                file: name.to_owned(),
            })
    }

    /// What the UI calls the release: its tag without a leading "v", or its date for FFmpeg-Builds, whose tag is
    /// always "latest".
    pub fn label(&self) -> String {
        if self.tag_name == "latest"
            && let Some(date) = self
                .published_at
                .as_deref()
                .and_then(|published| published.get(..10))
        {
            return date.to_owned();
        }
        self.tag_name
            .strip_prefix('v')
            .unwrap_or(&self.tag_name)
            .to_owned()
    }
}

pub(crate) struct GitHub {
    client: Client,
    small_file_timeout: Duration,
    retry_pauses: [Duration; 2],
}

/// How many times a request is tried.
#[derive(Clone, Copy)]
pub(crate) enum Tries<'a> {
    /// Once, for what's only nice to have, such as a download's size.
    Once,
    /// Again after each of `RETRY_PAUSES` while the server doesn't answer, unless cancelled.
    Several(&'a CancelToken),
}

/// Why one try at a request failed, and whether another may do better.
struct FailedTry {
    error: ToolError,
    may_retry: bool,
}

impl FailedTry {
    fn for_good(error: impl Into<ToolError>) -> Self {
        Self {
            error: error.into(),
            may_retry: false,
        }
    }

    /// The server couldn't be reached, went quiet or cut its answer short.
    fn from_network(error: &(dyn std::error::Error + 'static), timed_out: bool) -> Self {
        let detail = with_causes(error);
        Self {
            error: if timed_out {
                ToolError::NotAnswering { detail }
            } else {
                ToolError::Network { detail }
            },
            may_retry: true,
        }
    }
}

impl From<reqwest::Error> for FailedTry {
    fn from(error: reqwest::Error) -> Self {
        Self::from_network(&error, error.is_timeout())
    }
}

impl GitHub {
    pub fn new(app_version: &str) -> Result<Self, ToolError> {
        let client = Client::builder()
            .user_agent(format!(
                "Tsundoku/{app_version} (+https://github.com/Fuzen777/Tsundoku)"
            ))
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(READ_TIMEOUT)
            .build()
            .map_err(|error| FailedTry::from(error).error)?;
        Ok(Self {
            client,
            small_file_timeout: SMALL_FILE_TIMEOUT,
            retry_pauses: RETRY_PAUSES,
        })
    }

    pub fn latest_release(
        &self,
        source: &ReleaseSource,
        tries: Tries<'_>,
    ) -> Result<Release, ToolError> {
        self.json(&source.host.latest_release_url(source.repository), tries)
    }

    /// The answer at `url`, an address of GitHub's or Codeberg's API, read as JSON.
    pub fn json<T: DeserializeOwned>(&self, url: &str, tries: Tries<'_>) -> Result<T, ToolError> {
        self.attempt(tries, || {
            let request = self
                .client
                .get(url)
                .header(ACCEPT, "application/vnd.github+json")
                .timeout(self.small_file_timeout);
            Ok(checked(debug_log::send(request)?)?.json()?)
        })
    }

    pub fn text(&self, url: &str, cancel: &CancelToken) -> Result<String, ToolError> {
        self.attempt(Tries::Several(cancel), || {
            let request = self.client.get(url).timeout(self.small_file_timeout);
            Ok(checked(debug_log::send(request)?)?.text()?)
        })
    }

    /// Runs `request` until it succeeds, fails for good or has had its tries, and gives the last failure.
    fn attempt<T>(
        &self,
        tries: Tries<'_>,
        mut request: impl FnMut() -> Result<T, FailedTry>,
    ) -> Result<T, ToolError> {
        let Tries::Several(cancel) = tries else {
            return request().map_err(|failed| failed.error);
        };
        let mut pauses = self.retry_pauses.into_iter();
        loop {
            if cancel.is_cancelled() {
                return Err(ToolError::Cancelled);
            }
            let failed = match request() {
                Ok(answer) => return Ok(answer),
                Err(failed) => failed,
            };
            // Cancelled while it waited for an answer, so its failure is no news.
            if cancel.is_cancelled() {
                return Err(ToolError::Cancelled);
            }
            match pauses.next() {
                Some(pause) if failed.may_retry => wait(pause, cancel),
                _ => return Err(failed.error),
            }
        }
    }

    /// Downloads `url` to `destination`, reporting the bytes received and the total when known, and returns the
    /// SHA-256 of what was received, in lowercase hex. A download cut short starts over.
    pub fn download(
        &self,
        url: &str,
        destination: &Path,
        cancel: &CancelToken,
        mut on_progress: impl FnMut(u64, Option<u64>),
    ) -> Result<String, ToolError> {
        self.attempt(Tries::Several(cancel), || {
            self.download_once(url, destination, cancel, &mut on_progress)
        })
    }

    fn download_once(
        &self,
        url: &str,
        destination: &Path,
        cancel: &CancelToken,
        on_progress: &mut impl FnMut(u64, Option<u64>),
    ) -> Result<String, FailedTry> {
        let mut response = checked(debug_log::send(self.client.get(url))?)?;
        let total = response.content_length();
        let mut file = File::create(destination).map_err(FailedTry::for_good)?;
        let mut hasher = Sha256::new();
        let mut buffer = vec![0; 64 * 1024];
        let mut received = 0;
        on_progress(received, total);
        let mut last_report = Instant::now();

        loop {
            if cancel.is_cancelled() {
                return Err(FailedTry::for_good(ToolError::Cancelled));
            }
            let count = response
                .read(&mut buffer)
                .map_err(|error| FailedTry::from_network(&error, timed_out(&error)))?;
            if count == 0 {
                break;
            }
            hasher.update(&buffer[..count]);
            file.write_all(&buffer[..count])
                .map_err(FailedTry::for_good)?;
            received += count as u64;
            if last_report.elapsed() >= PROGRESS_INTERVAL {
                on_progress(received, total);
                last_report = Instant::now();
            }
        }

        file.sync_all().map_err(FailedTry::for_good)?;
        on_progress(received, total);
        Ok(to_hex(&hasher.finalize()))
    }
}

/// Waits for `pause`, or until cancelled.
fn wait(pause: Duration, cancel: &CancelToken) {
    let started = Instant::now();
    while !cancel.is_cancelled() {
        let left = pause.saturating_sub(started.elapsed());
        if left.is_zero() {
            return;
        }
        thread::sleep(left.min(CANCEL_RECHECK));
    }
}

/// Whether reading an answer failed because the server went quiet.
fn timed_out(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::TimedOut
        || error
            .get_ref()
            .and_then(|inner| inner.downcast_ref::<reqwest::Error>())
            .is_some_and(reqwest::Error::is_timeout)
}

/// Passes a successful answer through and turns any other into an error. GitHub allows 60 requests an hour from a
/// network without signing in, and answers 403 or 429 past that. A server error (5xx) is the server's trouble, often
/// gone at the next try; any other refusal would only be repeated.
fn checked(response: Response) -> Result<Response, FailedTry> {
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    let out_of_requests = response
        .headers()
        .get("x-ratelimit-remaining")
        .is_some_and(|remaining| remaining == "0");
    if status == StatusCode::TOO_MANY_REQUESTS
        || (status == StatusCode::FORBIDDEN && out_of_requests)
    {
        return Err(FailedTry::for_good(ToolError::RateLimited));
    }
    let detail = format!("the server answered {status} for {}", response.url());
    if status.is_server_error() {
        return Err(FailedTry {
            error: ToolError::NotAnswering { detail },
            may_retry: true,
        });
    }
    Err(FailedTry::for_good(ToolError::Network { detail }))
}

/// The error with its causes, which carry the useful part ("error sending request" alone says little).
fn with_causes(error: &(dyn std::error::Error + 'static)) -> String {
    let mut detail = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        let _ = write!(detail, ": {cause}");
        source = cause.source();
    }
    detail
}

fn to_hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

#[cfg(test)]
pub(crate) mod tests {
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    fn release(tag_name: &str) -> Release {
        Release {
            tag_name: tag_name.to_owned(),
            published_at: Some("2026-11-04T20:58:27Z".to_owned()),
            assets: Vec::new(),
        }
    }

    #[test]
    fn labels_releases_by_tag_or_date() {
        assert_eq!(release("v2.9.8").label(), "2.9.8");
        assert_eq!(release("2026.10.26").label(), "2026.10.26");
        assert_eq!(release("latest").label(), "2026-11-04");
    }

    #[test]
    fn hashes_in_lowercase_hex() {
        assert_eq!(to_hex(&[0x00, 0xab, 0x0f]), "00ab0f");
    }

    /// What the stand-in server does with one connection.
    #[derive(Clone, Copy)]
    pub(crate) enum Answer {
        Status(&'static str),
        Body(&'static str),
        /// Promises more than it sends, then closes.
        CutShort,
        /// Never answers.
        Silence,
    }

    /// A server that gives each connection the next of `answers`, then refuses. Returns its address and how many
    /// connections it took.
    pub(crate) fn serve(answers: &[Answer]) -> (String, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/file", listener.local_addr().unwrap());
        let asked = Arc::new(AtomicUsize::new(0));
        let (answers, count) = (answers.to_vec(), Arc::clone(&asked));
        thread::spawn(move || {
            let mut silent = Vec::new();
            for answer in answers {
                let (mut stream, _) = listener.accept().unwrap();
                count.fetch_add(1, Ordering::SeqCst);
                let mut request = [0; 2048];
                let _ = stream.read(&mut request);
                let reply = match answer {
                    Answer::Status(status) => {
                        format!(
                            "HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        )
                    }
                    Answer::Body(body) => format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    ),
                    Answer::CutShort => {
                        "HTTP/1.1 200 OK\r\nContent-Length: 100\r\nConnection: close\r\n\r\nhalf"
                            .into()
                    }
                    Answer::Silence => {
                        silent.push(stream);
                        continue;
                    }
                };
                let _ = stream.write_all(reply.as_bytes());
            }
        });
        (address, asked)
    }

    /// A client whose tries and pauses are short.
    pub(crate) fn quick_client() -> GitHub {
        GitHub {
            small_file_timeout: Duration::from_millis(400),
            retry_pauses: [Duration::from_millis(5); 2],
            ..GitHub::new("0.0.0").unwrap()
        }
    }

    const BAD_GATEWAY: Answer = Answer::Status("504 Gateway Timeout");

    #[test]
    fn tries_again_until_the_server_answers() {
        let (address, asked) = serve(&[Answer::Silence, BAD_GATEWAY, Answer::Body("sums")]);
        let text = quick_client().text(&address, &CancelToken::new());
        assert_eq!(text.as_deref(), Ok("sums"));
        assert_eq!(asked.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn gives_up_after_three_tries() {
        for answer in [BAD_GATEWAY, Answer::Silence] {
            let (address, asked) = serve(&[answer; 4]);
            let error = quick_client()
                .text(&address, &CancelToken::new())
                .unwrap_err();
            assert!(
                matches!(error, ToolError::NotAnswering { .. }),
                "got {error:?}"
            );
            assert_eq!(asked.load(Ordering::SeqCst), 3);
        }
    }

    #[test]
    fn asks_only_once_when_another_try_would_not_help() {
        let (address, asked) = serve(&[Answer::Status("404 Not Found"); 2]);
        let error = quick_client()
            .text(&address, &CancelToken::new())
            .unwrap_err();
        assert!(matches!(error, ToolError::Network { .. }), "got {error:?}");
        assert_eq!(asked.load(Ordering::SeqCst), 1);

        let (address, asked) = serve(&[Answer::Status("429 Too Many Requests"); 2]);
        assert_eq!(
            quick_client().text(&address, &CancelToken::new()),
            Err(ToolError::RateLimited)
        );
        assert_eq!(asked.load(Ordering::SeqCst), 1);

        let (address, asked) = serve(&[BAD_GATEWAY; 2]);
        let size = quick_client().json::<Release>(&address, Tries::Once);
        assert!(size.is_err());
        assert_eq!(asked.load(Ordering::SeqCst), 1, "a size isn't worth a wait");
    }

    #[test]
    fn starts_a_download_cut_short_over() {
        let folder = tempfile::tempdir().unwrap();
        let destination = folder.path().join("tool.exe");
        let (address, asked) = serve(&[Answer::CutShort, BAD_GATEWAY, Answer::Body("whole")]);
        let hash = quick_client()
            .download(&address, &destination, &CancelToken::new(), |_, _| {})
            .unwrap();
        assert_eq!(std::fs::read(&destination).unwrap(), b"whole");
        assert_eq!(hash, to_hex(&Sha256::digest(b"whole")));
        assert_eq!(asked.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn cancelling_ends_the_pause_before_a_new_try() {
        let (address, asked) = serve(&[BAD_GATEWAY; 3]);
        let client = GitHub {
            retry_pauses: [Duration::from_secs(60); 2],
            ..quick_client()
        };
        let cancel = CancelToken::new();
        let canceller = cancel.clone();
        let count = Arc::clone(&asked);
        thread::spawn(move || {
            while count.load(Ordering::SeqCst) == 0 {
                thread::sleep(Duration::from_millis(5));
            }
            canceller.cancel();
        });
        let started = Instant::now();
        assert_eq!(client.text(&address, &cancel), Err(ToolError::Cancelled));
        assert!(started.elapsed() < Duration::from_secs(30));
        assert_eq!(asked.load(Ordering::SeqCst), 1);
    }
}
