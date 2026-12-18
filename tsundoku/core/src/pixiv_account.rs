//! Tsundoku's own sign-in to Pixiv (Settings → Sign-Ins), for what a browser's cookies can't open: gallery-dl reads
//! Pixiv through the login Pixiv's phone app uses, which needs a token (gallery-dl's `refresh-token`) from signing in
//! once. The sign-in window (the app crate's `accounts.rs`) shows Pixiv's own login page at `PixivLogin::url`; Pixiv
//! ends it on a one-time code (`code_in`), which `exchange` turns into the token within its 30 seconds. The token is
//! kept encrypted for this Windows account (`protect`) in the data folder's `accounts\pixiv.json`, never in
//! settings.json or a backup, and handed to gallery-dl in a config file of its own for each run (`gallery_dl_config`),
//! never on its command line or in a log. The window keeps its own browser profile (`DataPaths::accounts_folder`), so
//! the sign-in stays there for Fanbox and Pixiv's messages too.
//!
//! The login's parameters are the phone app's (`CLIENT_ID`, `CLIENT_SECRET`), as gallery-dl's own `oauth:pixiv` and
//! other Pixiv tools use them; gallery-dl's code (GPL) was read for the protocol only.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError, RwLock};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use ts_rs::TS;

use crate::metadata::PreviewError;
use crate::protected::{protect, unprotect};
use crate::{hosts, pixiv_warning, sites};

/// Where Pixiv's login for its phone app starts.
const LOGIN_URL: &str = "https://app-api.pixiv.net/web/v1/login";
/// Where the login ends, with the one-time code in its query, before Pixiv sends the page on to the app's own
/// `pixiv://account/login?code=…`, which a browser can't open.
const CALLBACK_HOST: &str = "app-api.pixiv.net";
const CALLBACK_PATH: &str = "/web/v1/users/auth/pixiv/callback";
const APP_SCHEME: &str = "pixiv";
/// Where the code becomes the token.
const TOKEN_URL: &str = "https://oauth.secure.pixiv.net/auth/token";
/// App-API endpoint reporting a Pixiv artist profile's `total_illusts` / `total_manga`.
const USER_DETAIL_URL: &str = "https://app-api.pixiv.net/v1/user/detail";
const DETAIL_TIMEOUT: Duration = Duration::from_secs(10);
const TOKEN_LEEWAY: Duration = Duration::from_secs(60);
/// Pixiv's phone app's own client, which its login and gallery-dl's reads go by.
const CLIENT_ID: &str = "MOBrBDS8blbauoSck0ZfDbtuzpyT";
const CLIENT_SECRET: &str = "lsACyCD94FhDUtGTXi3QzcFE2uU1hqtDaKeqrdwj";
/// The app the token request says it comes from, as the login expects.
const APP_AGENT: &str = "PixivAndroidApp/5.0.234 (Android 11; Pixel 5)";
/// The file the sign-in is kept in, inside the accounts folder.
const ACCOUNT_FILE: &str = "pixiv.json";

/// The pixiv account Tsundoku is signed in to, as Settings shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PixivAccount {
    /// Its name, as Pixiv shows it.
    pub name: String,
    /// Its handle (pixiv ID), such as "someone".
    pub account: String,
}

/// Why signing in or out didn't work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, thiserror::Error)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum AccountError {
    /// Pixiv couldn't be reached.
    #[error("Pixiv couldn't be reached: {detail}")]
    Network { detail: String },
    /// Pixiv refused the code, which happens when it's more than 30 seconds old: signing in again works.
    #[error("Pixiv refused the sign-in: {detail}")]
    Refused { detail: String },
    /// The sign-in couldn't be saved or read in the data folder.
    #[error("the sign-in couldn't be kept: {detail}")]
    Storage { detail: String },
}

/// One login in progress: the secret its code is checked against (PKCE's verifier), known only to Tsundoku.
pub struct PixivLogin {
    verifier: String,
}

impl PixivLogin {
    /// A new login, with a verifier of 32 random bytes.
    pub fn start() -> Result<Self, AccountError> {
        let bytes = random_bytes::<32>().map_err(|detail| AccountError::Storage { detail })?;
        Ok(Self {
            verifier: URL_SAFE_NO_PAD.encode(bytes),
        })
    }

    /// Pixiv's login page for it, asking for a code only this login's verifier can turn into a token.
    pub fn url(&self) -> String {
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(self.verifier.as_bytes()));
        format!(
            "{LOGIN_URL}?code_challenge={challenge}&code_challenge_method=S256&client=pixiv-android"
        )
    }

    /// Turns the code Pixiv ended the login on into the token and the account it's for.
    pub fn exchange(&self, code: &str) -> Result<SignedIn, AccountError> {
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|error| AccountError::Network {
                detail: error.to_string(),
            })?;
        let response = client
            .post(TOKEN_URL)
            .header(reqwest::header::USER_AGENT, APP_AGENT)
            .header(
                reqwest::header::CONTENT_TYPE,
                "application/x-www-form-urlencoded",
            )
            .body(hosts::form(&[
                ("client_id", CLIENT_ID),
                ("client_secret", CLIENT_SECRET),
                ("code", code),
                ("code_verifier", self.verifier.as_str()),
                ("grant_type", "authorization_code"),
                ("include_policy", "true"),
                (
                    "redirect_uri",
                    "https://app-api.pixiv.net/web/v1/users/auth/pixiv/callback",
                ),
            ]))
            .send()
            .map_err(|error| AccountError::Network {
                detail: error.to_string(),
            })?;
        let status = response.status();
        let answer: Value = response.json().map_err(|error| AccountError::Network {
            detail: format!("{status}: {error}"),
        })?;
        signed_in_from(&answer).ok_or_else(|| AccountError::Refused {
            detail: answer
                .get("error")
                .map_or_else(|| status.to_string(), Value::to_string),
        })
    }
}

/// What a login gives: the token and the account it's for.
pub struct SignedIn {
    token: String,
    account: PixivAccount,
}

/// The token request's answer as a sign-in, when it holds a token.
fn signed_in_from(answer: &Value) -> Option<SignedIn> {
    let token = answer.get("refresh_token")?.as_str()?.to_owned();
    let user = answer.get("user");
    let text = |field: &str| {
        user.and_then(|user| user.get(field))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    (!token.is_empty()).then(|| SignedIn {
        token,
        account: PixivAccount {
            name: text("name"),
            account: text("account"),
        },
    })
}

/// The one-time code in an address the login window goes to at its end: Pixiv's callback page, or the app's own
/// `pixiv://` link it sends that page on to. `None` for any other address.
pub fn code_in(address: &str) -> Option<String> {
    let url = reqwest::Url::parse(address).ok()?;
    let is_callback = (url.scheme() == "https"
        && url.host_str() == Some(CALLBACK_HOST)
        && url.path() == CALLBACK_PATH)
        || url.scheme() == APP_SCHEME;
    if !is_callback {
        return None;
    }
    url.query_pairs()
        .find(|(name, _)| name == "code")
        .map(|(_, code)| code.into_owned())
        .filter(|code| !code.is_empty())
}

/// The sign-in as it's kept in the accounts folder: the account, and the token encrypted for this Windows account.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Kept {
    name: String,
    account: String,
    /// The token as `protect` gives it, in base64.
    token: String,
}

struct CachedAccessToken {
    access_token: String,
    expires_at: Instant,
}

/// The sign-in while the app runs: the accounts folder (where it's kept, and where gallery-dl's config files are
/// written for a moment) and, when signed in, the account and its token.
struct Accounts {
    folder: PathBuf,
    signed_in: RwLock<Option<SignedIn>>,
    access_token: Mutex<Option<CachedAccessToken>>,
}

static ACCOUNTS: OnceLock<Accounts> = OnceLock::new();

/// Reads the sign-in kept in `folder` (the data folder's accounts folder), once, at startup. A sign-in that can't be
/// read (another Windows account's, or a damaged file) counts as none, so signing in again replaces it.
pub fn open(folder: &Path) {
    let signed_in = read_kept(folder);
    let _ = ACCOUNTS.set(Accounts {
        folder: folder.to_path_buf(),
        signed_in: RwLock::new(signed_in),
        access_token: Mutex::new(None),
    });
}

fn read_kept(folder: &Path) -> Option<SignedIn> {
    let text = fs::read_to_string(folder.join(ACCOUNT_FILE)).ok()?;
    let kept: Kept = serde_json::from_str(&text).ok()?;
    let sealed = STANDARD.decode(kept.token).ok()?;
    let token = String::from_utf8(unprotect(&sealed).ok()?).ok()?;
    Some(SignedIn {
        token,
        account: PixivAccount {
            name: kept.name,
            account: kept.account,
        },
    })
}

/// The account Tsundoku is signed in to, if any.
pub fn account() -> Option<PixivAccount> {
    let accounts = ACCOUNTS.get()?;
    let signed_in = accounts
        .signed_in
        .read()
        .unwrap_or_else(PoisonError::into_inner);
    signed_in
        .as_ref()
        .map(|signed_in| signed_in.account.clone())
}

/// Keeps a sign-in, replacing any before it, and gives its account.
pub fn keep(signed_in: SignedIn) -> Result<PixivAccount, AccountError> {
    let accounts = ACCOUNTS.get().ok_or_else(|| AccountError::Storage {
        detail: "the data folder isn't open".to_owned(),
    })?;
    let storage = |error: std::io::Error| AccountError::Storage {
        detail: error.to_string(),
    };
    let sealed =
        protect(signed_in.token.as_bytes()).map_err(|detail| AccountError::Storage { detail })?;
    let kept = Kept {
        name: signed_in.account.name.clone(),
        account: signed_in.account.account.clone(),
        token: STANDARD.encode(sealed),
    };
    fs::create_dir_all(&accounts.folder).map_err(storage)?;
    let path = accounts.folder.join(ACCOUNT_FILE);
    let written = path.with_extension("json.new");
    fs::write(
        &written,
        serde_json::to_vec_pretty(&kept).unwrap_or_default(),
    )
    .map_err(storage)?;
    fs::rename(&written, &path).map_err(storage)?;
    let account = signed_in.account.clone();
    *accounts
        .signed_in
        .write()
        .unwrap_or_else(PoisonError::into_inner) = Some(signed_in);
    *accounts
        .access_token
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = None;
    Ok(account)
}

/// Forgets the sign-in: its file, and the token in memory.
pub fn forget() -> Result<(), AccountError> {
    let Some(accounts) = ACCOUNTS.get() else {
        return Ok(());
    };
    *accounts
        .signed_in
        .write()
        .unwrap_or_else(PoisonError::into_inner) = None;
    *accounts
        .access_token
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = None;
    match fs::remove_file(accounts.folder.join(ACCOUNT_FILE)) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(AccountError::Storage {
            detail: error.to_string(),
        }),
        _ => Ok(()),
    }
}

/// A config file gallery-dl reads the token from for one run (`-c`), deleted once the run ends (when this is
/// dropped).
pub struct GalleryDlConfig {
    path: PathBuf,
}

impl GalleryDlConfig {
    /// gallery-dl's arguments that read it, before the link.
    pub fn args(&self) -> [String; 2] {
        ["-c".to_owned(), self.path.display().to_string()]
    }
}

impl Drop for GalleryDlConfig {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// The file names of gallery-dl config files in use, counted so two runs at once never share one.
static NEXT_CONFIG: Mutex<u64> = Mutex::new(0);

/// gallery-dl's config file for a run on `link`, for a link on Pixiv while signed in: the token, tags with their English
/// names (`tags: original`), and for a download (`ffmpeg`, Tsundoku's ffmpeg) its animations made into videos
/// (`ugoira_postprocessor`). `None` otherwise, or when it can't be written (gallery-dl then says Pixiv needs a sign-in).
pub fn gallery_dl_config(link: &str, ffmpeg: Option<&Path>) -> Option<GalleryDlConfig> {
    let on_pixiv = sites::host(link).is_some_and(|host| sites::on_domain(&host, "pixiv.net"));
    if !on_pixiv {
        return None;
    }
    let accounts = ACCOUNTS.get()?;
    let token = accounts
        .signed_in
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()?
        .token
        .clone();
    let number = {
        let mut next = NEXT_CONFIG.lock().unwrap_or_else(PoisonError::into_inner);
        *next += 1;
        *next
    };
    let path = accounts
        .folder
        .join(format!("gallery-dl-{}-{number}.json", std::process::id()));
    let mut config = serde_json::json!({
        "extractor": {
            "pixiv": {
                "refresh-token": token,
                "tags": "original",
                // Pixiv flags many requests with no pause between them (Fuzen's experience): its reads (a listing's
                // pages, each animation's frames' timings) wait as its files do to start with.
                "sleep-request": [1.0, 2.0],
                // An animation as its zip of frames, one request, rather than each frame on its own.
                "ugoira": true,
            },
            "pixiv-novel": { "refresh-token": token },
        }
    });
    if let Some(ffmpeg) = ffmpeg {
        config["extractor"]["pixiv"]["postprocessors"] =
            serde_json::json!([ugoira_postprocessor(ffmpeg)]);
    }
    fs::create_dir_all(&accounts.folder).ok()?;
    fs::write(&path, config.to_string()).ok()?;
    Some(GalleryDlConfig { path })
}

/// gallery-dl's post processor that makes a Pixiv animation's zip of frames a video: VP9 in WebM, lossless and in full
/// colour (4:4:4, as Pixiv's frames are), each frame shown as long as Pixiv says (Fuzen's choice: quality first, then
/// size). On two of Pixiv's animations it kept every frame exactly at 0.3 to 1.5 times the size of Pixiv's zip; the
/// lossy settings, and gallery-dl's own `--ugoira vp9-lossless`, which is 4:2:0, halved the colour detail. The zip
/// goes once the video is made.
fn ugoira_postprocessor(ffmpeg: &Path) -> Value {
    serde_json::json!({
        "name": "ugoira",
        "extension": "webm",
        "ffmpeg-location": ffmpeg.display().to_string(),
        "ffmpeg-args": ["-c:v", "libvpx-vp9", "-lossless", "1", "-pix_fmt", "yuv444p", "-row-mt", "1", "-an"],
        "keep-files": false,
    })
}

/// Which tab of works a Pixiv artist profile link targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PixivWorksTab {
    Artworks,
    Illustrations,
    Manga,
}

/// Extracts `(user_id, tab)` for Pixiv artist profile URLs (`/users/<id>`, `/users/<id>/artworks`,
/// `/users/<id>/illustrations`, `/users/<id>/manga`, with optional language prefix), returning `None` for bookmarks,
/// tags, following feeds, novels, or individual works.
pub(crate) fn parse_artist_profile(link: &str) -> Option<(String, PixivWorksTab)> {
    let url = reqwest::Url::parse(link).ok()?;
    let host = url.host_str()?;
    if !sites::on_domain(host, "pixiv.net") {
        return None;
    }
    let raw_segments: Vec<&str> = url
        .path_segments()
        .map(|segments| segments.filter(|segment| !segment.is_empty()).collect())
        .unwrap_or_default();
    let segments = match raw_segments.as_slice() {
        [language, rest @ ..]
            if language.len() == 2 && language.chars().all(|c| c.is_ascii_lowercase()) =>
        {
            rest
        }
        all => all,
    };
    let (id, tab) = match segments {
        ["users", id] | ["users", id, "artworks"] => (id, PixivWorksTab::Artworks),
        ["users", id, "illustrations"] => (id, PixivWorksTab::Illustrations),
        ["users", id, "manga"] => (id, PixivWorksTab::Manga),
        _ => return None,
    };
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(((*id).to_owned(), tab))
}

/// Reads the works total for `tab` from Pixiv's `/v1/user/detail` JSON response (`profile.total_illusts` /
/// `profile.total_manga`).
pub(crate) fn parse_profile_total(answer: &Value, tab: PixivWorksTab) -> Option<u32> {
    let profile = answer.get("profile")?;
    let illusts = profile
        .get("total_illusts")
        .and_then(Value::as_u64)
        .and_then(|count| u32::try_from(count).ok());
    let manga = profile
        .get("total_manga")
        .and_then(Value::as_u64)
        .and_then(|count| u32::try_from(count).ok());
    match tab {
        PixivWorksTab::Artworks => match (illusts, manga) {
            (Some(a), Some(b)) => Some(a.saturating_add(b)),
            (Some(a), None) | (None, Some(a)) => Some(a),
            (None, None) => None,
        },
        PixivWorksTab::Illustrations => illusts,
        PixivWorksTab::Manga => manga,
    }
}

enum DetailFetchError {
    Unauthorized,
    Other,
}

fn exchange_refresh_token(token_url: &str, refresh_token: &str) -> Option<(String, Duration)> {
    let client = reqwest::blocking::Client::builder()
        .timeout(DETAIL_TIMEOUT)
        .build()
        .ok()?;
    let response = client
        .post(token_url)
        .header(reqwest::header::USER_AGENT, APP_AGENT)
        .header(
            reqwest::header::CONTENT_TYPE,
            "application/x-www-form-urlencoded",
        )
        .body(hosts::form(&[
            ("client_id", CLIENT_ID),
            ("client_secret", CLIENT_SECRET),
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("include_policy", "true"),
        ]))
        .send()
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let answer: Value = response.json().ok()?;
    let access_token = answer
        .get("access_token")
        .and_then(Value::as_str)
        .filter(|token| !token.is_empty())?
        .to_owned();
    let expires_in = answer
        .get("expires_in")
        .and_then(Value::as_u64)
        .unwrap_or(3600)
        .max(1);
    Some((access_token, Duration::from_secs(expires_in)))
}

fn fetch_user_detail_total(
    detail_url: &str,
    access_token: &str,
    user_id: &str,
    tab: PixivWorksTab,
) -> Result<Option<u32>, DetailFetchError> {
    let mut url = reqwest::Url::parse(detail_url).map_err(|_| DetailFetchError::Other)?;
    url.query_pairs_mut().append_pair("user_id", user_id);
    let client = reqwest::blocking::Client::builder()
        .timeout(DETAIL_TIMEOUT)
        .build()
        .map_err(|_| DetailFetchError::Other)?;
    let response = client
        .get(url)
        .header(reqwest::header::USER_AGENT, APP_AGENT)
        .bearer_auth(access_token)
        .send()
        .map_err(|_| DetailFetchError::Other)?;
    let status = response.status();
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        return Err(DetailFetchError::Unauthorized);
    }
    if !status.is_success() {
        return Err(DetailFetchError::Other);
    }
    let answer: Value = response.json().map_err(|_| DetailFetchError::Other)?;
    Ok(parse_profile_total(&answer, tab))
}

fn artist_total_with_endpoints(
    link: &str,
    refresh_token: &str,
    cache: &Mutex<Option<CachedAccessToken>>,
    token_url: &str,
    detail_url: &str,
) -> Option<u32> {
    let (user_id, tab) = parse_artist_profile(link)?;
    if pixiv_warning::holds(link) {
        return None;
    }
    let now = Instant::now();
    let cached_token = {
        let guard = cache.lock().unwrap_or_else(PoisonError::into_inner);
        guard.as_ref().and_then(|cached| {
            (now + TOKEN_LEEWAY < cached.expires_at).then(|| cached.access_token.clone())
        })
    };
    let (token, used_cached) = match cached_token {
        Some(token) => (token, true),
        None => {
            let (token, ttl) = exchange_refresh_token(token_url, refresh_token)?;
            *cache.lock().unwrap_or_else(PoisonError::into_inner) = Some(CachedAccessToken {
                access_token: token.clone(),
                expires_at: Instant::now() + ttl,
            });
            (token, false)
        }
    };
    pixiv_warning::note_read(link, 0);
    match fetch_user_detail_total(detail_url, &token, &user_id, tab) {
        Ok(total) => total,
        Err(DetailFetchError::Unauthorized) if used_cached => {
            *cache.lock().unwrap_or_else(PoisonError::into_inner) = None;
            let (fresh, ttl) = exchange_refresh_token(token_url, refresh_token)?;
            *cache.lock().unwrap_or_else(PoisonError::into_inner) = Some(CachedAccessToken {
                access_token: fresh.clone(),
                expires_at: Instant::now() + ttl,
            });
            pixiv_warning::note_read(link, 0);
            fetch_user_detail_total(detail_url, &fresh, &user_id, tab)
                .ok()
                .flatten()
        }
        Err(_) => None,
    }
}

/// Fetches the total works count for a Pixiv artist profile URL using Tsundoku's Pixiv OAuth token, degrading cleanly
/// to `None` when signed out, held by a Pixiv warning, rate-limited, or unreachable.
pub(crate) fn artist_total_works(link: &str) -> Option<u32> {
    let accounts = ACCOUNTS.get()?;
    let refresh_token = accounts
        .signed_in
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()?
        .token
        .clone();
    artist_total_with_endpoints(
        link,
        &refresh_token,
        &accounts.access_token,
        TOKEN_URL,
        USER_DETAIL_URL,
    )
}

/// A sign-in error on a Pixiv link as the one Pixiv's own sign-in fixes (`PreviewError::PixivSignInNeeded`), saying
/// whether Tsundoku is signed in already (so Pixiv refused that sign-in). Any other error is left as it is.
pub fn explain(error: PreviewError, link: &str) -> PreviewError {
    let on_pixiv = sites::host(link).is_some_and(|host| sites::on_domain(&host, "pixiv.net"));
    match error {
        PreviewError::SignInRequired { .. } if on_pixiv => PreviewError::PixivSignInNeeded {
            refused: account().is_some(),
        },
        other => other,
    }
}

/// Deletes gallery-dl config files a run left behind when the app stopped mid-run, at startup.
pub fn remove_left_configs(folder: &Path) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with("gallery-dl-") && name.ends_with(".json") {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Random bytes from Windows' own generator.
#[cfg(windows)]
fn random_bytes<const N: usize>() -> Result<[u8; N], String> {
    use windows_sys::Win32::Security::Cryptography::{
        BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom,
    };
    let mut bytes = [0u8; N];
    let length = u32::try_from(N).map_err(|error| error.to_string())?;
    // SAFETY: the buffer holds `length` bytes; no algorithm handle is needed with the system's preferred generator.
    let status = unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            bytes.as_mut_ptr(),
            length,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status < 0 {
        return Err(format!("no random bytes (status {status:#x})"));
    }
    Ok(bytes)
}

/// Tsundoku only runs on Windows; elsewhere, where only its tests build, there's none.
#[cfg(not(windows))]
fn random_bytes<const N: usize>() -> Result<[u8; N], String> {
    Err("only on Windows".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_code_at_the_end_of_the_login() {
        assert_eq!(
            code_in(
                "https://app-api.pixiv.net/web/v1/users/auth/pixiv/callback?state=abc&code=Xy-12_z"
            )
            .as_deref(),
            Some("Xy-12_z")
        );
        assert_eq!(
            code_in("pixiv://account/login?code=Ab9&via=login").as_deref(),
            Some("Ab9")
        );
        assert_eq!(
            code_in("https://accounts.pixiv.net/login?code=nope"),
            None,
            "not the callback"
        );
        assert_eq!(
            code_in(
                "https://app-api.pixiv.net.evil.example/web/v1/users/auth/pixiv/callback?code=x"
            ),
            None
        );
        assert_eq!(
            code_in("https://app-api.pixiv.net/web/v1/users/auth/pixiv/callback?state=abc"),
            None
        );
    }

    #[test]
    fn asks_for_a_code_only_its_verifier_opens() {
        let login = PixivLogin {
            verifier: "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk".to_owned(),
        };
        // RFC 7636's own example of a verifier and its S256 challenge.
        assert_eq!(
            login.url(),
            "https://app-api.pixiv.net/web/v1/login?code_challenge=E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM\
             &code_challenge_method=S256&client=pixiv-android"
        );
    }

    #[test]
    fn reads_the_token_and_the_account() {
        let answer = serde_json::json!({
            "access_token": "a", "refresh_token": "r-token",
            "user": {"id": "11", "name": "Some One", "account": "someone"}
        });
        let signed_in = signed_in_from(&answer).unwrap();
        assert_eq!(signed_in.token, "r-token");
        assert_eq!(
            signed_in.account,
            PixivAccount {
                name: "Some One".to_owned(),
                account: "someone".to_owned(),
            }
        );
        assert!(signed_in_from(&serde_json::json!({"error": "invalid_grant"})).is_none());
    }

    #[cfg(windows)]
    #[test]
    fn makes_random_bytes() {
        assert_ne!(random_bytes::<32>().unwrap(), random_bytes::<32>().unwrap());
    }

    #[test]
    fn parses_pixiv_artist_profiles_and_profile_totals() {
        assert_eq!(
            parse_artist_profile("https://www.pixiv.net/users/11"),
            Some(("11".to_owned(), PixivWorksTab::Artworks))
        );
        assert_eq!(
            parse_artist_profile("https://www.pixiv.net/users/11/artworks"),
            Some(("11".to_owned(), PixivWorksTab::Artworks))
        );
        assert_eq!(
            parse_artist_profile("https://www.pixiv.net/en/users/11/illustrations"),
            Some(("11".to_owned(), PixivWorksTab::Illustrations))
        );
        assert_eq!(
            parse_artist_profile("https://pixiv.net/ja/users/11/manga"),
            Some(("11".to_owned(), PixivWorksTab::Manga))
        );
        assert_eq!(
            parse_artist_profile("https://www.pixiv.net/users/11/bookmarks/artworks"),
            None
        );
        assert_eq!(
            parse_artist_profile("https://www.pixiv.net/tags/genshin/artworks"),
            None
        );
        assert_eq!(
            parse_artist_profile("https://www.pixiv.net/bookmark_new_illust.php"),
            None
        );
        assert_eq!(
            parse_artist_profile("https://www.pixiv.net/users/11/novels"),
            None
        );
        assert_eq!(
            parse_artist_profile("https://www.pixiv.net/users/abc"),
            None
        );
        assert_eq!(
            parse_artist_profile("https://www.pixiv.net/en/artworks/66806629"),
            None
        );

        let payload = serde_json::json!({
            "profile": {
                "total_illusts": 120,
                "total_manga": 15
            }
        });
        assert_eq!(
            parse_profile_total(&payload, PixivWorksTab::Artworks),
            Some(135)
        );
        assert_eq!(
            parse_profile_total(&payload, PixivWorksTab::Illustrations),
            Some(120)
        );
        assert_eq!(
            parse_profile_total(&payload, PixivWorksTab::Manga),
            Some(15)
        );
        assert_eq!(
            parse_profile_total(&serde_json::json!({}), PixivWorksTab::Artworks),
            None
        );
    }

    #[test]
    fn fetches_artist_total_works_from_oauth_detail_and_degrades_gracefully() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::atomic::{AtomicUsize, Ordering};

        fn spawn_mock(
            handler: impl Fn(&str, usize) -> (u16, String) + Send + Sync + 'static,
        ) -> (String, ArcHandle) {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap();
            let hits = std::sync::Arc::new(AtomicUsize::new(0));
            let handler = std::sync::Arc::new(handler);
            let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let stop_thread = std::sync::Arc::clone(&stop);
            let hits_thread = std::sync::Arc::clone(&hits);
            listener.set_nonblocking(true).unwrap();
            let join = std::thread::spawn(move || {
                while !stop_thread.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                            let mut buf = [0u8; 4096];
                            let n = stream.read(&mut buf).unwrap_or(0);
                            let req = String::from_utf8_lossy(&buf[..n]).into_owned();
                            let count = hits_thread.fetch_add(1, Ordering::Relaxed);
                            let (status, body) = handler(&req, count);
                            let reason = match status {
                                200 => "OK",
                                401 => "Unauthorized",
                                429 => "Too Many Requests",
                                _ => "Error",
                            };
                            let reply = format!(
                                "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                body.len(),
                                body
                            );
                            let _ = stream.write_all(reply.as_bytes());
                        }
                        Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(10));
                        }
                        Err(_) => break,
                    }
                }
            });
            (
                format!("http://{addr}"),
                ArcHandle {
                    stop,
                    hits,
                    join: Some(join),
                },
            )
        }

        struct ArcHandle {
            stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
            hits: std::sync::Arc<AtomicUsize>,
            join: Option<std::thread::JoinHandle<()>>,
        }
        impl Drop for ArcHandle {
            fn drop(&mut self) {
                self.stop.store(true, Ordering::Relaxed);
                if let Some(join) = self.join.take() {
                    let _ = join.join();
                }
            }
        }

        let (base, server) = spawn_mock(|req, _| {
            if req.starts_with("POST /auth/token") {
                (
                    200,
                    serde_json::json!({ "access_token": "tok-1", "expires_in": 3600 }).to_string(),
                )
            } else if req.starts_with("GET /v1/user/detail?user_id=11")
                && req.contains("Bearer tok-1")
            {
                (
                    200,
                    serde_json::json!({ "profile": { "total_illusts": 120, "total_manga": 15 } })
                        .to_string(),
                )
            } else {
                (404, "{}".to_owned())
            }
        });

        let cache = Mutex::new(None);
        let token_url = format!("{base}/auth/token");
        let detail_url = format!("{base}/v1/user/detail");

        assert_eq!(
            artist_total_with_endpoints(
                "https://www.pixiv.net/users/11/artworks",
                "ref-1",
                &cache,
                &token_url,
                &detail_url
            ),
            Some(135)
        );
        // Second call reuses the cached access token (detail hit only, no second /auth/token POST).
        assert_eq!(
            artist_total_with_endpoints(
                "https://www.pixiv.net/en/users/11/illustrations",
                "ref-1",
                &cache,
                &token_url,
                &detail_url
            ),
            Some(120)
        );
        assert_eq!(
            artist_total_with_endpoints(
                "https://www.pixiv.net/users/11/manga",
                "ref-1",
                &cache,
                &token_url,
                &detail_url
            ),
            Some(15)
        );
        assert_eq!(server.hits.load(Ordering::Relaxed), 4);

        // Non-artist links never hit the API.
        assert_eq!(
            artist_total_with_endpoints(
                "https://www.pixiv.net/users/11/bookmarks/artworks",
                "ref-1",
                &cache,
                &token_url,
                &detail_url
            ),
            None
        );
        assert_eq!(server.hits.load(Ordering::Relaxed), 4);

        // Rate-limited / failing detail responses return None without blocking listing reads.
        let (err_base, _err_server) = spawn_mock(|req, _| {
            if req.starts_with("POST /auth/token") {
                (
                    200,
                    serde_json::json!({ "access_token": "tok-2", "expires_in": 3600 }).to_string(),
                )
            } else {
                (429, "{}".to_owned())
            }
        });
        let fresh_cache = Mutex::new(None);
        assert_eq!(
            artist_total_with_endpoints(
                "https://www.pixiv.net/users/11/artworks",
                "ref-1",
                &fresh_cache,
                &format!("{err_base}/auth/token"),
                &format!("{err_base}/v1/user/detail")
            ),
            None
        );
        assert_eq!(
            artist_total_with_endpoints(
                "https://www.pixiv.net/users/11/artworks",
                "ref-1",
                &fresh_cache,
                "http://127.0.0.1:1/auth/token",
                "http://127.0.0.1:1/v1/user/detail"
            ),
            None
        );
    }
}
