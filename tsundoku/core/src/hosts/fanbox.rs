//! Fanbox (fanbox.cc): a creator's post, its images and files. Fanbox answers its API only to a browser, so a post is
//! read through `FanboxApi`, which the app crate gives: a hidden window on the sign-in window's profile, signed in to
//! Fanbox there once (`fanbox_account`), asking `post.info` as Fanbox's own pages do (`web_reader.rs`). Its files are on
//! `downloads.fanbox.cc`, which answers Tsundoku's own client as it answers a browser, so they download as any host's.
//!
//! A post (`https://<creator>.fanbox.cc/posts/<id>`, `https://www.fanbox.cc/@<creator>/posts/<id>`, or Pixiv's old
//! `https://www.pixiv.net/fanbox/creator/<user>/post/<id>`) is a share of its images, in the post's order and named by
//! their place in it, then its files under their own names. A post for a plan the account doesn't support has nothing
//! to download (`PreviewError::FanboxLocked`, with the plan's fee). gallery-dl's Fanbox code (GPL) was read for the
//! protocol only.

use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;

use reqwest::Url;
use reqwest::blocking::Client;
use serde_json::Value;

use super::{
    Address, Answer, FileCheck, FileSource, Host, HostFacts, RemoteFile, SendChecked, Share,
    check_cancel, probe, safe_name,
};
use crate::cancel::CancelToken;
use crate::creator_pictures::Creator;
use crate::fanbox_account;
use crate::metadata::{
    FanboxDetails, FileContents, PostPreviewImage, PreviewError, VideoInfo, VideoTag, tags_from,
};
use crate::sites;

pub(super) const FACTS: HostFacts = HostFacts {
    name: "Fanbox",
    site: "fanbox",
    domains: &["fanbox.cc"],
    sends_attachments: false,
    browser_agent: false,
    read,
    page_error: None,
    window_link: None,
    download_file_id: None,
    unlock: None,
};

/// The page of Fanbox's own its API is asked from.
pub const API_PAGE: &str = "https://www.fanbox.cc/robots.txt";
const POST_INFO: &str = "https://api.fanbox.cc/post.info?postId=";
/// A request that tells whether the session is signed in: 401 when it isn't.
const SIGNED_IN_CHECK: &str = "https://api.fanbox.cc/post.listSupporting?limit=1";
/// Images whose sizes are asked at once while a post is read.
const PROBES_AT_ONCE: usize = 4;

/// Fanbox's answer to one of its API's addresses.
pub use super::ApiAnswer;

/// Asks Fanbox's API as its own pages do, from the sign-in window's session.
pub trait FanboxApi: Send + Sync {
    /// Each address's answer in turn, or why Fanbox couldn't be asked.
    fn get(&self, addresses: &[String]) -> Result<Vec<Result<ApiAnswer, String>>, String>;

    /// The session's `SESSION_COOKIE`, which Fanbox's file server asks for a supported post's files, or `None` when
    /// the window isn't signed in.
    fn session(&self) -> Result<Option<String>, String> {
        Ok(None)
    }

    /// Each address's answer in turn without sending cookies (`credentials: 'omit'`), or why Fanbox couldn't be
    /// asked.
    fn get_anonymous(
        &self,
        _addresses: &[String],
    ) -> Result<Vec<Result<ApiAnswer, String>>, String> {
        Err("anonymous fetch unavailable".to_owned())
    }

    /// Removes Fanbox's cookies from the sign-in window's session without touching other sites'.
    fn clear_cookies(&self) -> Result<(), String> {
        Ok(())
    }
}

/// The cookie Fanbox keeps its session in, which its file server (`downloads.fanbox.cc`) asks for the files of a post
/// for supporters: without it, they answer 403.
pub const SESSION_COOKIE: &str = "FANBOXSESSID";
/// The `Cookie` header that gives Fanbox's file server the signed-in session, for the Fanbox host's client
/// (`hosts::client_for`), which only ever asks Fanbox's own servers. `None` when the window has none. Asked of the
/// window each time a client is made (a read, a download's run), never kept: a cookie read before the person signed in
/// (a visitor's) would be refused for every supporter's file until it was dropped, as Fuzen met (0.2.32). The value is
/// only ever sent there, and never written anywhere.
pub(crate) fn session_header() -> Option<String> {
    let value = API.get()?.session().ok().flatten()?;
    Some(format!("{SESSION_COOKIE}={value}"))
}

static API: OnceLock<Box<dyn FanboxApi>> = OnceLock::new();

/// Gives the reader Fanbox's API is asked through, once, at startup.
pub fn start(api: Box<dyn FanboxApi>) {
    let _ = API.set(api);
}

/// A file of a post: where it downloads from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FanboxFile {
    pub url: String,
    pub thumbnail_url: Option<String>,
}

/// What a post is, besides its files, for the preview card and the rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostDetails {
    pub creator: String,
    /// The creator's name, as Fanbox shows it.
    pub name: Option<String>,
    pub cover: Option<String>,
    pub tags: Vec<VideoTag>,
    /// The least plan that opens it, a month, in yen.
    pub fee: u32,
}

/// A post read: its files as a share, and the rest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Post {
    pub share: Share,
    pub details: PostDetails,
    /// The links inside it (`post_links`), which go to Pending when it's downloaded (Fuzen's choice): see
    /// `crate::post_links`.
    pub links: Vec<String>,
}

impl Post {
    /// The post as the preview card and the queue know it: its files, with its creator, cover and tags.
    pub fn video_info(&self) -> VideoInfo {
        let mut video = self.share.video_info();
        video.uploader = self.details.name.clone();
        video.account = Some(self.details.creator.clone()).filter(|creator| !creator.is_empty());
        video.thumbnail_url = self.details.cover.clone();
        video.tags = self.details.tags.clone();
        video.fanbox = Some(FanboxDetails {
            fee: self.details.fee,
            locked: false,
        });
        video
    }
}

/// A post's own page, as Fanbox writes it.
pub fn post_page(creator: &str, id: &str) -> String {
    format!("https://www.fanbox.cc/@{creator}/posts/{id}")
}

/// A post as a list of Fanbox's gives it (a creator's posts, the home and supporting feeds): what a download of it
/// starts with. Its files are read when its download starts, so how many there are is unknown until then (0). A post
/// the account can't open is `locked`, with its plan's fee.
pub(crate) fn listed_video(item: &Value) -> Option<VideoInfo> {
    let id = text(item, "id")?;
    let creator = text(item, "creatorId").unwrap_or_default();
    let tags: Vec<String> = item
        .get("tags")
        .and_then(Value::as_array)
        .map(|tags| {
            tags.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let fee = item
        .get("feeRequired")
        .and_then(Value::as_u64)
        .and_then(|fee| u32::try_from(fee).ok())
        .unwrap_or(0);
    let title = text(item, "title").unwrap_or_else(|| format!("Fanbox post {id}"));
    Some(VideoInfo {
        site: FACTS.site.to_owned(),
        site_name: FACTS.domains[0].to_owned(),
        url: post_page(&creator, &id),
        title,
        uploader: item.get("user").and_then(|user| text(user, "name")),
        account: Some(creator).filter(|creator| !creator.is_empty()),
        duration_seconds: None,
        upload_date: text(item, "publishedDatetime").and_then(|date| day_of(&date)),
        thumbnail_url: item
            .get("cover")
            .and_then(|cover| text(cover, "url"))
            .or_else(|| text(item, "coverImageUrl")),
        best_height: None,
        post: None,
        files: Some(FileContents { count: 0, bytes: 0 }),
        post_files: Vec::new(),
        shared_files: Vec::new(),
        playlist: None,
        tags: tags_from(tags.iter().map(|tag| VideoTag::named(tag))),
        pixiv: None,
        fanbox: Some(FanboxDetails {
            fee,
            locked: item.get("isRestricted").and_then(Value::as_bool) == Some(true),
        }),
        links: Vec::new(),
        trackers: Vec::new(),
        direct: None,
        checksum: None,
        video_id: id,
    })
}

/// A date Fanbox gives ("2026-11-20T17:30:00+09:00") as YYYY-MM-DD, as `VideoInfo.upload_date` takes it: the day
/// where it was posted.
fn day_of(date: &str) -> Option<String> {
    crate::metadata::day_of_timestamp(date)
}

/// Asks Fanbox's API for each address in turn, 1 to 2 seconds apart, and gives each answer's `body`, or the first
/// failure.
pub(crate) fn ask_all(addresses: &[String]) -> Result<Vec<Value>, PreviewError> {
    let api = API.get().ok_or_else(no_window)?;
    ask_all_with(
        api.as_ref(),
        addresses,
        || fanbox_account::signed_in().is_some(),
        fanbox_account::forget,
    )
}

fn ask_all_with(
    api: &dyn FanboxApi,
    addresses: &[String],
    is_signed_in: impl Fn() -> bool,
    forget_sign_in: impl Fn(),
) -> Result<Vec<Value>, PreviewError> {
    let answers = api
        .get(addresses)
        .map_err(|detail| PreviewError::Network { detail })?;
    let mut bodies = Vec::with_capacity(answers.len());
    for (address, answer) in addresses.iter().zip(answers) {
        let answer = answer.map_err(|detail| PreviewError::Network { detail })?;
        if answer.status == 403 {
            return Err(handle_listing_forbidden(
                api,
                address,
                &answer.body,
                &is_signed_in,
                &forget_sign_in,
            ));
        }
        bodies.push(answer_body_with(&answer, &is_signed_in, &forget_sign_in)?);
    }
    Ok(bodies)
}

fn no_window() -> PreviewError {
    PreviewError::Failed {
        detail: "Fanbox can't be read without Tsundoku's window".to_owned(),
    }
}

/// The post a link names, by its ID.
pub fn post_id(link: &str) -> Option<String> {
    let url = Url::parse(link).ok()?;
    let host = url.host_str()?;
    let segments: Vec<&str> = url
        .path_segments()?
        .filter(|part| !part.is_empty())
        .collect();
    let id = match (host, segments.as_slice()) {
        ("www.fanbox.cc", [creator, "posts", id]) if creator.starts_with('@') => *id,
        ("www.pixiv.net", ["fanbox", "creator", _, "post", id]) => *id,
        (host, ["posts", id])
            if host.ends_with(".fanbox.cc")
                && host != "www.fanbox.cc"
                && host != "api.fanbox.cc" =>
        {
            *id
        }
        _ => return None,
    };
    (!id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit())).then(|| id.to_owned())
}

/// Reads a Fanbox post's files, for its download, which sends the links inside it to Pending.
pub(super) fn read(
    client: &Client,
    link: &str,
    cancel: &CancelToken,
) -> Result<Share, PreviewError> {
    let post = read_post(client, link, cancel)?;
    crate::post_links::send(&post.links);
    with_files(post).map(|post| post.share)
}

/// Reads a Fanbox post for the preview card. A post with nothing of its own to download but links sends them to
/// Pending at once, since there's nothing to download it with.
pub fn read_for_preview(
    client: &Client,
    link: &str,
    cancel: &CancelToken,
) -> Result<Post, PreviewError> {
    let post = read_post(client, link, cancel)?;
    if post.share.files.is_empty() {
        crate::post_links::send(&post.links);
    }
    with_files(post)
}

/// The post, or `NoVideo` when it has no images or files, saying where its links went.
fn with_files(post: Post) -> Result<Post, PreviewError> {
    if !post.share.files.is_empty() {
        return Ok(post);
    }
    let detail = match post.links.len() {
        0 => "this Fanbox post has no images or files".to_owned(),
        1 => "this Fanbox post has no images or files of its own; its link went to Pending"
            .to_owned(),
        count => format!(
            "this Fanbox post has no images or files of its own; its {count} links went to Pending"
        ),
    };
    Err(PreviewError::NoVideo { detail })
}

/// Reads a Fanbox post: its files, with each image's size asked of Fanbox's file server, and what it is.
pub fn read_post(client: &Client, link: &str, cancel: &CancelToken) -> Result<Post, PreviewError> {
    let api = API.get().ok_or_else(no_window)?;
    read_post_with(
        client,
        link,
        cancel,
        api.as_ref(),
        || fanbox_account::signed_in().is_some(),
        fanbox_account::forget,
        crate::creator_pictures::note,
    )
}

/// Fetches post images for the multi-image preview gallery without probing per-file download sizes.
pub fn preview_images(link: &str) -> Result<Vec<PostPreviewImage>, PreviewError> {
    let api = API.get().ok_or_else(no_window)?;
    preview_images_with(
        link,
        api.as_ref(),
        || fanbox_account::signed_in().is_some(),
        fanbox_account::forget,
        crate::creator_pictures::note,
    )
}

fn preview_images_with(
    link: &str,
    api: &dyn FanboxApi,
    is_signed_in: impl Fn() -> bool,
    forget_sign_in: impl Fn(),
    note_creator: impl Fn(Creator),
) -> Result<Vec<PostPreviewImage>, PreviewError> {
    let listed = fetch_listed_post_with(link, api, is_signed_in, forget_sign_in, note_creator)?;
    Ok(listed
        .files
        .into_iter()
        .filter_map(|file| {
            let remote_url = file.thumbnail_url?;
            Some(PostPreviewImage {
                name: Some(file.name),
                remote_url: Some(remote_url),
                local_token: None,
                video: false,
                position: None,
            })
        })
        .collect())
}

fn fetch_listed_post_with(
    link: &str,
    api: &dyn FanboxApi,
    is_signed_in: impl Fn() -> bool,
    forget_sign_in: impl Fn(),
    note_creator: impl Fn(Creator),
) -> Result<Listed, PreviewError> {
    let id = post_id(link).ok_or_else(|| Host::Fanbox.link_not_recognized())?;
    let address = format!("{POST_INFO}{id}");
    let answer = ask_raw(api, &address)?;
    let body = if answer.status == 403 {
        return Err(handle_post_forbidden(
            api,
            &id,
            &answer.body,
            &is_signed_in,
            &forget_sign_in,
            &note_creator,
        ));
    } else {
        answer_body_with(&answer, &is_signed_in, &forget_sign_in)?
    };
    // Its creator, with their picture and its cover, also for a post the account can't open.
    if let Some(creator) = creator_of(&body) {
        note_creator(creator);
    }
    listed_post(&body).map_err(|error| match error {
        // Locked: for a plan the account doesn't support, or for anyone signed out, as Fanbox shows a post for
        // supporters to everyone signed out. Fanbox is asked which, since its session can end without Tsundoku knowing.
        PreviewError::FanboxLocked { .. } => {
            locked_post_error(error, api, &is_signed_in, &forget_sign_in)
        }
        other => other,
    })
}

fn read_post_with(
    client: &Client,
    link: &str,
    cancel: &CancelToken,
    api: &dyn FanboxApi,
    is_signed_in: impl Fn() -> bool,
    forget_sign_in: impl Fn(),
    note_creator: impl Fn(Creator),
) -> Result<Post, PreviewError> {
    let listed = fetch_listed_post_with(link, api, is_signed_in, forget_sign_in, note_creator)?;
    let sizes = sizes(client, &listed.files, cancel)?;
    let files = listed
        .files
        .into_iter()
        .zip(sizes)
        .map(|(file, size)| RemoteFile {
            path: PathBuf::from(file.name),
            size,
            source: FileSource::Fanbox(FanboxFile {
                url: file.url,
                thumbnail_url: file.thumbnail_url,
            }),
        })
        .collect();
    Ok(Post {
        share: Share {
            host: Host::Fanbox,
            id: listed.id.clone(),
            url: post_page(&listed.details.creator, &listed.id),
            title: listed.title,
            upload_date: listed.date,
            files,
        },
        details: listed.details,
        links: listed.links,
    })
}

/// Where a file downloads from: the address the post gave, which doesn't expire.
pub(super) fn address(file: &FanboxFile) -> Address {
    Address {
        url: file.url.clone(),
        check: FileCheck::None,
    }
}

/// What an HTTP 403 answer from Fanbox's API turned out to be.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ForbiddenKind {
    CloudflareWaf,
    CloudflareChallenge,
    ApiJson(String),
    Other,
}

/// Classifies a 403 body from `api.fanbox.cc`: API JSON error, Cloudflare challenge, Pixiv's custom Cloudflare
/// WAF block, or anything else. JSON and challenge attributes are checked before `block_waf` because Pixiv's custom
/// WAF page embeds a translation dictionary containing `"challenge_basic_security"` inside `<head>`.
fn classify_forbidden(body: &str) -> ForbiddenKind {
    if let Ok(json) = serde_json::from_str::<Value>(body)
        && let Some(reason) = text(&json, "error").or_else(|| text(&json, "message"))
    {
        return ForbiddenKind::ApiJson(reason);
    }
    if body.contains("_cf_chl_opt")
        || body.contains("<title>Just a moment...</title>")
        || body.contains(r#"data-trans-key="challenge_basic_security:"#)
    {
        return ForbiddenKind::CloudflareChallenge;
    }
    if body.contains("block_waf_FANBOX") || body.contains(r#"data-trans-key="block_waf:"#) {
        return ForbiddenKind::CloudflareWaf;
    }
    ForbiddenKind::Other
}

fn format_forbidden_detail(kind: &ForbiddenKind) -> String {
    match kind {
        ForbiddenKind::CloudflareWaf => "Fanbox answered 403 (Cloudflare WAF)".to_owned(),
        ForbiddenKind::CloudflareChallenge => {
            "Fanbox answered 403 (Cloudflare challenge)".to_owned()
        }
        ForbiddenKind::ApiJson(reason) => format!("Fanbox answered 403: {reason}"),
        ForbiddenKind::Other => "Fanbox answered 403".to_owned(),
    }
}

fn log_forbidden(kind: &ForbiddenKind) {
    match kind {
        ForbiddenKind::CloudflareWaf => crate::debug_log::write(
            crate::debug_log::Area::Window,
            format_args!("Fanbox 403 classified as Cloudflare WAF"),
        ),
        ForbiddenKind::CloudflareChallenge => crate::debug_log::write(
            crate::debug_log::Area::Window,
            format_args!("Fanbox 403 classified as Cloudflare challenge"),
        ),
        ForbiddenKind::ApiJson(reason) => crate::debug_log::write(
            crate::debug_log::Area::Window,
            format_args!("Fanbox 403 classified as API error: {reason}"),
        ),
        ForbiddenKind::Other => crate::debug_log::write(
            crate::debug_log::Area::Window,
            format_args!("Fanbox 403 classified as other"),
        ),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SessionCheck {
    SignedIn,
    Refused,
    Failed,
}

fn check_session(
    api: &dyn FanboxApi,
    is_signed_in: &impl Fn() -> bool,
    forget_sign_in: &impl Fn(),
) -> SessionCheck {
    if !is_signed_in() {
        return SessionCheck::Refused;
    }
    match ask_raw(api, SIGNED_IN_CHECK) {
        Ok(answer) => match answer.status {
            200..=299 => SessionCheck::SignedIn,
            401 => {
                forget_sign_in();
                SessionCheck::Refused
            }
            403 => {
                let kind = classify_forbidden(&answer.body);
                log_forbidden(&kind);
                if kind == ForbiddenKind::CloudflareWaf {
                    let _ = api.clear_cookies();
                }
                forget_sign_in();
                SessionCheck::Refused
            }
            _ => SessionCheck::Failed,
        },
        Err(_) => SessionCheck::Failed,
    }
}

fn handle_listing_forbidden(
    api: &dyn FanboxApi,
    address: &str,
    body: &str,
    is_signed_in: &impl Fn() -> bool,
    forget_sign_in: &impl Fn(),
) -> PreviewError {
    let kind = classify_forbidden(body);
    log_forbidden(&kind);
    if kind == ForbiddenKind::CloudflareWaf {
        let _ = api.clear_cookies();
    }
    if is_signed_in() {
        let refused = matches!(
            kind,
            ForbiddenKind::CloudflareWaf | ForbiddenKind::CloudflareChallenge
        ) || address == SIGNED_IN_CHECK
            || check_session(api, is_signed_in, forget_sign_in) == SessionCheck::Refused;
        if refused {
            forget_sign_in();
            return PreviewError::FanboxSignInNeeded { refused: true };
        }
    }
    PreviewError::Failed {
        detail: format_forbidden_detail(&kind),
    }
}

fn handle_post_forbidden(
    api: &dyn FanboxApi,
    id: &str,
    body: &str,
    is_signed_in: &impl Fn() -> bool,
    forget_sign_in: &impl Fn(),
    note_creator: &impl Fn(Creator),
) -> PreviewError {
    let kind = classify_forbidden(body);
    log_forbidden(&kind);
    match &kind {
        ForbiddenKind::CloudflareWaf => {
            let _ = api.clear_cookies();
            if is_signed_in() {
                forget_sign_in();
                return PreviewError::FanboxSignInNeeded { refused: true };
            }
        }
        ForbiddenKind::CloudflareChallenge => {
            if is_signed_in() {
                forget_sign_in();
                return PreviewError::FanboxSignInNeeded { refused: true };
            }
        }
        ForbiddenKind::ApiJson(_) | ForbiddenKind::Other => {
            if is_signed_in() {
                match check_session(api, is_signed_in, forget_sign_in) {
                    SessionCheck::Refused => {
                        forget_sign_in();
                        return PreviewError::FanboxSignInNeeded { refused: true };
                    }
                    SessionCheck::SignedIn => {
                        let address = format!("{POST_INFO}{id}");
                        if let Ok(mut answers) = api.get_anonymous(&[address])
                            && let Some(Ok(answer)) = answers.pop()
                            && (200..=299).contains(&answer.status)
                            && let Ok(body) =
                                answer_body_with(&answer, is_signed_in, forget_sign_in)
                        {
                            if let Some(creator) = creator_of(&body) {
                                note_creator(creator);
                            }
                            if let Err(locked @ PreviewError::FanboxLocked { .. }) =
                                listed_post(&body)
                            {
                                return locked;
                            }
                        }
                    }
                    SessionCheck::Failed => {}
                }
            }
        }
    }
    PreviewError::Failed {
        detail: format_forbidden_detail(&kind),
    }
}

fn locked_post_error(
    error: PreviewError,
    api: &dyn FanboxApi,
    is_signed_in: &impl Fn() -> bool,
    forget_sign_in: &impl Fn(),
) -> PreviewError {
    if !is_signed_in() {
        return locked_for(error, false);
    }
    match check_session(api, is_signed_in, forget_sign_in) {
        SessionCheck::Refused => {
            forget_sign_in();
            PreviewError::FanboxSignInNeeded { refused: true }
        }
        SessionCheck::SignedIn | SessionCheck::Failed => error,
    }
}

/// Asks Fanbox's API for one address without parsing its body.
fn ask_raw(api: &dyn FanboxApi, address: &str) -> Result<ApiAnswer, PreviewError> {
    api.get(&[address.to_owned()])
        .map_err(|detail| PreviewError::Network { detail })?
        .pop()
        .ok_or_else(|| PreviewError::Network {
            detail: "Fanbox didn't answer".to_owned(),
        })?
        .map_err(|detail| PreviewError::Network { detail })
}

/// The `body` of an answer of Fanbox's API, or what its status says went wrong.
#[cfg(test)]
fn answer_body(answer: &ApiAnswer) -> Result<Value, PreviewError> {
    answer_body_with(
        answer,
        &|| fanbox_account::signed_in().is_some(),
        &fanbox_account::forget,
    )
}

fn answer_body_with(
    answer: &ApiAnswer,
    is_signed_in: &impl Fn() -> bool,
    forget_sign_in: &impl Fn(),
) -> Result<Value, PreviewError> {
    match answer.status {
        200..=299 => {}
        401 => {
            // The window's session is signed out.
            let refused = is_signed_in();
            forget_sign_in();
            return Err(PreviewError::FanboxSignInNeeded { refused });
        }
        404 => {
            return Err(PreviewError::Unavailable {
                detail: "Fanbox has no such post".to_owned(),
            });
        }
        429 => {
            return Err(PreviewError::too_many_requests(format!(
                "Fanbox answered {}",
                answer.status
            )));
        }
        status => {
            return Err(PreviewError::Failed {
                detail: format!("Fanbox answered {status}"),
            });
        }
    }
    let json: Value = serde_json::from_str(&answer.body).map_err(|error| PreviewError::Failed {
        detail: format!("Fanbox's answer isn't JSON: {error}"),
    })?;
    json.get("body")
        .cloned()
        .ok_or_else(|| PreviewError::Failed {
            detail: "Fanbox's answer has no body".to_owned(),
        })
}

/// A post as `post.info` gives it, before its images' sizes are known.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Listed {
    id: String,
    title: String,
    /// As YYYY-MM-DD.
    date: Option<String>,
    files: Vec<ListedFile>,
    details: PostDetails,
    links: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ListedFile {
    name: String,
    url: String,
    /// Fanbox gives a file's size, not an image's.
    size: Option<u64>,
    thumbnail_url: Option<String>,
}

fn text(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

/// What a locked post means: signed out, Fanbox shows every post for supporters as locked, so it's a sign-in that's
/// needed (Fuzen's report: a creator he supports said only supporters could see a post); signed in, the account
/// doesn't support a plan that opens it.
fn locked_for(error: PreviewError, signed_in: bool) -> PreviewError {
    match error {
        PreviewError::FanboxLocked { .. } if !signed_in => {
            PreviewError::FanboxSignInNeeded { refused: false }
        }
        other => other,
    }
}

/// The creator of a post from `post.info`'s body, known by their creator ID, with their picture and the post's cover,
/// which Fanbox gives also for a post the account can't open. `None` without a creator ID.
fn creator_of(body: &Value) -> Option<Creator> {
    let post = body.get("post").unwrap_or(body);
    let user = post.get("user");
    let id = text(post, "creatorId")?;
    Some(Creator {
        site: FACTS.site.to_owned(),
        handle: Some(id.clone()),
        id,
        name: user.and_then(|user| text(user, "name")),
        picture_url: user.and_then(|user| text(user, "iconUrl")),
        cover_url: text(post, "coverImageUrl"),
        post_id: text(post, "id"),
    })
}

/// A post from `post.info`'s body: a locked one is `FanboxLocked`, with its plan's fee.
fn listed_post(body: &Value) -> Result<Listed, PreviewError> {
    let post = body.get("post").unwrap_or(body);
    let id = text(post, "id").ok_or_else(|| PreviewError::Failed {
        detail: "Fanbox's post has no ID".to_owned(),
    })?;
    let creator = text(post, "creatorId").unwrap_or_default();
    let content = post.get("body").filter(|content| content.is_object());
    if post.get("isRestricted").and_then(Value::as_bool) == Some(true) || content.is_none() {
        return Err(PreviewError::FanboxLocked {
            fee: post
                .get("feeRequired")
                .and_then(Value::as_u64)
                .and_then(|fee| u32::try_from(fee).ok())
                .unwrap_or(0),
        });
    }
    let content = content.unwrap_or(&Value::Null);
    let date = text(post, "publishedDatetime").and_then(|date| day_of(&date));
    let fee = post
        .get("feeRequired")
        .and_then(Value::as_u64)
        .and_then(|fee| u32::try_from(fee).ok())
        .unwrap_or(0);
    let tags: Vec<String> = post
        .get("tags")
        .and_then(Value::as_array)
        .map(|tags| {
            tags.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    Ok(Listed {
        title: text(post, "title").unwrap_or_else(|| format!("Fanbox post {id}")),
        files: post_files(&id, content),
        links: post_links(&id, content),
        details: PostDetails {
            name: post.get("user").and_then(|user| text(user, "name")),
            cover: text(post, "coverImageUrl"),
            tags: tags_from(tags.iter().map(|tag| VideoTag::named(tag))),
            creator,
            fee,
        },
        id,
        date,
    })
}

/// The links inside a post, in its order and each once, that something may download: an article's links, the pages it
/// embeds (a YouTube video, a tweet, another Fanbox post) and the links written in its text. Links to a channel's,
/// an account's or a creator's page are left out (a creator's own profiles, which every post may repeat), and so is
/// the post itself.
fn post_links(id: &str, content: &Value) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut written = String::new();
    for block in content
        .get("blocks")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if let Some(line) = block.get("text").and_then(Value::as_str) {
            written.push_str(line);
            written.push('\n');
        }
        for link in block
            .get("links")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            found.extend(link.get("url").and_then(Value::as_str).map(str::to_owned));
        }
    }
    if let Some(body_text) = content.get("text").and_then(Value::as_str) {
        written.push_str(body_text);
    }
    // A link ending a sentence leaves its full stop or colon out.
    found.extend(
        crate::pending::links_in_copy(&written)
            .into_iter()
            .map(|link| link.trim_end_matches(['.', ':']).to_owned()),
    );
    let embeds = content
        .get("embedMap")
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|map| map.values())
        .chain(content.get("video"));
    found.extend(embeds.filter_map(embed_link));
    for embed in content
        .get("urlEmbedMap")
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|map| map.values())
    {
        let link = match text(embed, "type").as_deref() {
            Some("fanbox.post") => embed
                .get("postInfo")
                .and_then(|post| Some(post_page(&text(post, "creatorId")?, &text(post, "id")?))),
            _ => text(embed, "url"),
        };
        found.extend(link);
    }
    let mut links: Vec<String> = Vec::new();
    for link in found {
        let Some(link) = crate::metadata::normalize_link(&link) else {
            continue;
        };
        let is_this_post = post_id(&link).as_deref() == Some(id);
        if !is_this_post && crate::listing::listing_link(&link).is_none() && !links.contains(&link)
        {
            links.push(link);
        }
    }
    links
}

/// The page an embed shows (`serviceProvider` and its ID), when Tsundoku can read it.
fn embed_link(embed: &Value) -> Option<String> {
    let id = text(embed, "videoId").or_else(|| text(embed, "contentId"))?;
    match text(embed, "serviceProvider")?.as_str() {
        "youtube" => Some(format!("https://www.youtube.com/watch?v={id}")),
        "vimeo" => Some(format!("https://vimeo.com/{id}")),
        "soundcloud" => Some(format!("https://soundcloud.com/{id}")),
        "twitter" => Some(format!("https://x.com/i/status/{id}")),
        _ => None,
    }
}

/// A post's images, in the post's order, named by their place in it, then its files under their own names.
fn post_files(id: &str, content: &Value) -> Vec<ListedFile> {
    let in_order = |list: &str, map: &str, block_key: &str| -> Vec<Value> {
        if let Some(items) = content
            .get(list)
            .and_then(Value::as_array)
            .filter(|items| !items.is_empty())
        {
            return items.clone();
        }
        let Some(map) = content.get(map).and_then(Value::as_object) else {
            return Vec::new();
        };
        // An article's images and files follow its blocks.
        let mut ordered: Vec<Value> = content
            .get("blocks")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|block| block.get(block_key).and_then(Value::as_str))
            .filter_map(|key| map.get(key).cloned())
            .collect();
        for item in map.values() {
            if !ordered.contains(item) {
                ordered.push(item.clone());
            }
        }
        ordered
    };
    let images = in_order("images", "imageMap", "imageId");
    let count = images.len();
    let digits = count.to_string().len().max(2);
    let mut files: Vec<ListedFile> = images
        .iter()
        .enumerate()
        .filter_map(|(index, image)| {
            let url = text(image, "originalUrl").or_else(|| text(image, "url"))?;
            let thumbnail_url = text(image, "thumbnailUrl").or_else(|| Some(url.clone()));
            let extension = text(image, "extension").unwrap_or_else(|| "jpeg".to_owned());
            Some(ListedFile {
                name: safe_name(&format!("{id} {:0digits$}.{extension}", index + 1)),
                url,
                size: None,
                thumbnail_url,
            })
        })
        .collect();
    files.extend(
        in_order("files", "fileMap", "fileId")
            .iter()
            .filter_map(|file| {
                let url = text(file, "url")?;
                let name = text(file, "name").unwrap_or_else(|| "file".to_owned());
                let name = match text(file, "extension") {
                    Some(extension)
                        if !name
                            .to_lowercase()
                            .ends_with(&format!(".{}", extension.to_lowercase())) =>
                    {
                        format!("{name}.{extension}")
                    }
                    _ => name,
                };
                Some(ListedFile {
                    name: safe_name(&name),
                    url,
                    size: file.get("size").and_then(Value::as_u64),
                    thumbnail_url: None,
                })
            }),
    );
    files
}

/// An image's size, as its file server answers a HEAD request for it, else as `probe` asks it. Some of a supported
/// post's images say no size at all, answering with the whole image, sent in pieces: their size is 0, unknown until
/// they download (`FileSource::size_may_be_unknown`).
fn size_of(client: &Client, url: &str, cancel: &CancelToken) -> Result<Answer, PreviewError> {
    check_cancel(cancel)?;
    let head = client.head(url).send_checked(FACTS.name)?;
    let length = head
        .headers()
        .get(reqwest::header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<u64>().ok());
    let unknown = || {
        Answer::File(super::Found {
            name: None,
            size: 0,
            modified: None,
        })
    };
    match length {
        Some(size) if head.status().is_success() && size > 0 => Ok(Answer::File(super::Found {
            name: None,
            size,
            modified: None,
        })),
        _ => match probe(client, Host::Fanbox, url, cancel)? {
            Answer::Page(page) if page.status.is_success() => Ok(unknown()),
            answer => Ok(answer),
        },
    }
}

fn file_page_error(file_name: &str, page: &super::Page) -> PreviewError {
    match Host::Fanbox.page_error(page) {
        check @ PreviewError::BrowserCheck { .. } => check,
        // Refused: the session's sign-in is missing or out of date.
        _ if matches!(page.status.as_u16(), 401 | 403) => {
            PreviewError::FanboxSignInNeeded { refused: true }
        }
        PreviewError::Failed { .. } => PreviewError::Failed {
            detail: format!(
                "{file_name}: Fanbox's file server answered {} ({})",
                page.status,
                sites::host(&page.url).unwrap_or_default()
            ),
        },
        other => other,
    }
}

/// Each file's size: Fanbox's own for a file, asked of its file server for an image, several at once.
fn sizes(
    client: &Client,
    files: &[ListedFile],
    cancel: &CancelToken,
) -> Result<Vec<u64>, PreviewError> {
    let unknown: Vec<usize> = (0..files.len())
        .filter(|index| files[*index].size.is_none())
        .collect();
    let next = AtomicUsize::new(0);
    let failed = AtomicBool::new(false);
    let found: Vec<(usize, Result<u64, PreviewError>)> = thread::scope(|scope| {
        let workers: Vec<_> = (0..PROBES_AT_ONCE.min(unknown.len()))
            .map(|_| {
                scope.spawn(|| {
                    let mut answers = Vec::new();
                    while !failed.load(Ordering::Relaxed) {
                        let Some(&index) = unknown.get(next.fetch_add(1, Ordering::Relaxed)) else {
                            break;
                        };
                        let answer = match size_of(client, &files[index].url, cancel) {
                            Ok(Answer::File(found)) => Ok(found.size),
                            Ok(Answer::Page(page)) => {
                                Err(file_page_error(&files[index].name, &page))
                            }
                            Err(error) => Err(error),
                        };
                        if answer.is_err() {
                            failed.store(true, Ordering::Relaxed);
                        }
                        answers.push((index, answer));
                    }
                    answers
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().unwrap_or_default())
            .collect()
    });
    let mut sizes: Vec<Option<u64>> = files.iter().map(|file| file.size).collect();
    let mut first_error: Option<(usize, PreviewError)> = None;
    for (index, answer) in found {
        match answer {
            Ok(size) => sizes[index] = Some(size),
            Err(error) => {
                if first_error.as_ref().is_none_or(|(first, _)| index < *first) {
                    first_error = Some((index, error));
                }
            }
        }
    }
    if let Some((_, error)) = first_error {
        return Err(error);
    }
    sizes
        .into_iter()
        .map(|size| size.ok_or(PreviewError::Cancelled))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_posts_id_from_each_kind_of_link() {
        for link in [
            "https://someone.fanbox.cc/posts/12961757",
            "https://www.fanbox.cc/@someone/posts/12961757",
            "https://www.pixiv.net/fanbox/creator/20390859/post/12961757",
            "https://someone.fanbox.cc/posts/12961757?utm_source=x",
        ] {
            assert_eq!(post_id(link).as_deref(), Some("12961757"), "{link}");
        }
        for link in [
            "https://someone.fanbox.cc/",
            "https://www.fanbox.cc/@someone",
            "https://www.fanbox.cc/home/supporting",
            "https://api.fanbox.cc/posts/1",
            "https://someone.fanbox.cc/posts/abc",
        ] {
            assert_eq!(post_id(link), None, "{link}");
        }
    }

    fn article() -> Value {
        serde_json::json!({"post": {
            "id": "12961757",
            "title": "A Post",
            "creatorId": "someone",
            "type": "article",
            "feeRequired": 0,
            "isRestricted": false,
            "publishedDatetime": "2026-11-20T17:30:00+09:00",
            "coverImageUrl": "https://pixiv.pximg.net/c/1200x630_90_a2_g5/fanbox/public/images/post/12961757/cover/x.jpeg",
            "tags": ["#tag", "Other"],
            "user": {"userId": "1", "name": "Some One", "iconUrl": "https://pixiv.pximg.net/x.jpeg"},
            "body": {
                "blocks": [
                    {"type": "p", "text": "Hello"},
                    {"type": "image", "imageId": "second"},
                    {"type": "file", "fileId": "zip"},
                    {"type": "image", "imageId": "first"}
                ],
                "imageMap": {
                    "first": {"id": "first", "extension": "png", "originalUrl": "https://downloads.fanbox.cc/images/post/12961757/first.png"},
                    "second": {"id": "second", "extension": "jpeg", "originalUrl": "https://downloads.fanbox.cc/images/post/12961757/second.jpeg"}
                },
                "fileMap": {
                    "zip": {"id": "zip", "name": "Extras", "extension": "zip", "size": 1234, "url": "https://downloads.fanbox.cc/files/post/12961757/zip.zip"}
                },
                "embedMap": {}, "urlEmbedMap": {}
            }
        }})
    }

    #[test]
    fn lists_an_articles_images_in_its_order_then_its_files() {
        let listed = listed_post(&article()).unwrap();
        assert_eq!(listed.title, "A Post");
        assert_eq!(listed.date.as_deref(), Some("2026-11-20"));
        let files: Vec<(&str, Option<u64>)> = listed
            .files
            .iter()
            .map(|file| (file.name.as_str(), file.size))
            .collect();
        assert_eq!(
            files,
            [
                ("12961757 01.jpeg", None),
                ("12961757 02.png", None),
                ("Extras.zip", Some(1234))
            ]
        );
        assert_eq!(listed.details.creator, "someone");
        assert_eq!(listed.details.name.as_deref(), Some("Some One"));
        assert_eq!(
            listed
                .details
                .tags
                .iter()
                .map(|tag| tag.name.as_str())
                .collect::<Vec<_>>(),
            ["tag", "Other"]
        );
    }

    #[test]
    fn lists_an_image_posts_images() {
        let body = serde_json::json!({"post": {
            "id": "5", "title": "Pictures", "creatorId": "someone", "type": "image", "isRestricted": false,
            "feeRequired": 0,
            "body": {"text": "", "images": [
                {"id": "a", "extension": "jpeg", "originalUrl": "https://downloads.fanbox.cc/images/post/5/a.jpeg"},
                {"id": "b", "extension": "gif", "originalUrl": "https://downloads.fanbox.cc/images/post/5/b.gif"}
            ]}
        }});
        let names: Vec<String> = listed_post(&body)
            .unwrap()
            .files
            .into_iter()
            .map(|file| file.name)
            .collect();
        assert_eq!(names, ["5 01.jpeg", "5 02.gif"]);
    }

    #[test]
    fn finds_the_links_inside_a_post() {
        let content = serde_json::json!({
            "blocks": [
                {"type": "p", "text": "Files: https://mega.nz/file/abc#key and https://example.com/page."},
                {"type": "p", "text": "My pixiv", "links": [
                    {"offset": 0, "length": 8, "url": "https://www.pixiv.net/users/123"},
                    {"offset": 0, "length": 8, "url": "https://drive.google.com/file/d/xyz/view"}
                ]},
                {"type": "p", "text": "Again: https://mega.nz/file/abc#key"}
            ],
            "embedMap": {"e1": {"id": "e1", "serviceProvider": "youtube", "contentId": "jNQXAC9IVRw"}},
            "urlEmbedMap": {
                "u1": {"id": "u1", "type": "default", "url": "https://someone.fanbox.cc/"},
                "u2": {"id": "u2", "type": "fanbox.post", "postInfo": {"id": "99", "creatorId": "someone"}},
                "u3": {"id": "u3", "type": "fanbox.post", "postInfo": {"id": "7", "creatorId": "someone"}}
            }
        });
        assert_eq!(
            post_links("7", &content),
            [
                "https://drive.google.com/file/d/xyz/view",
                "https://mega.nz/file/abc#key",
                "https://example.com/page",
                "https://www.youtube.com/watch?v=jNQXAC9IVRw",
                "https://www.fanbox.cc/@someone/posts/99",
            ],
            "a profile and the post itself are left out, and the MEGA link is there once"
        );
    }

    #[test]
    fn asks_to_sign_in_for_a_locked_post_while_signed_out() {
        let locked = PreviewError::FanboxLocked { fee: 500 };
        assert_eq!(
            locked_for(locked.clone(), false),
            PreviewError::FanboxSignInNeeded { refused: false }
        );
        assert_eq!(locked_for(locked.clone(), true), locked);
    }

    #[test]
    fn knows_a_posts_creator_open_or_locked() {
        let open = creator_of(&article()).unwrap();
        assert_eq!(
            open,
            Creator {
                site: "fanbox".to_owned(),
                id: "someone".to_owned(),
                name: Some("Some One".to_owned()),
                handle: Some("someone".to_owned()),
                picture_url: Some("https://pixiv.pximg.net/x.jpeg".to_owned()),
                cover_url: Some(
                    "https://pixiv.pximg.net/c/1200x630_90_a2_g5/fanbox/public/images/post/12961757/cover/x.jpeg"
                        .to_owned()
                ),
                post_id: Some("12961757".to_owned()),
            }
        );
        // Locked, Fanbox still gives its creator and cover, though not its body.
        let locked = serde_json::json!({"post": {
            "id": "7", "title": "For Supporters", "creatorId": "someone", "type": "image",
            "isRestricted": true, "feeRequired": 500, "body": null,
            "coverImageUrl": "https://pixiv.pximg.net/c/1200x630_90_a2_g5/fanbox/public/images/post/7/cover/y.jpeg",
            "user": {"userId": "1", "name": "Some One", "iconUrl": "https://pixiv.pximg.net/x.jpeg"}
        }});
        assert!(listed_post(&locked).is_err());
        let found = creator_of(&locked).unwrap();
        assert_eq!(found.id, "someone");
        assert_eq!(
            found.picture_url.as_deref(),
            Some("https://pixiv.pximg.net/x.jpeg")
        );
        assert!(found.cover_url.unwrap().ends_with("/7/cover/y.jpeg"));
        assert_eq!(creator_of(&serde_json::json!({"post": {"id": "7"}})), None);
    }

    #[test]
    fn says_a_locked_posts_plan() {
        let body = serde_json::json!({"post": {
            "id": "7", "title": "For Supporters", "creatorId": "someone", "type": "image",
            "isRestricted": true, "feeRequired": 500, "body": null
        }});
        assert_eq!(
            listed_post(&body),
            Err(PreviewError::FanboxLocked { fee: 500 })
        );
    }

    #[test]
    fn tells_what_fanboxs_status_means() {
        let answer = |status: u16| ApiAnswer {
            status,
            body: r#"{"body": {"post": {}}}"#.to_owned(),
        };
        assert!(answer_body(&answer(200)).is_ok());
        assert!(matches!(
            answer_body(&answer(401)),
            Err(PreviewError::FanboxSignInNeeded { .. })
        ));
        assert!(matches!(
            answer_body(&answer(404)),
            Err(PreviewError::Unavailable { .. })
        ));
        assert!(matches!(
            answer_body(&answer(429)),
            Err(PreviewError::TooManyRequests { .. })
        ));
    }

    struct FakeFanboxApi {
        signed_in: AtomicBool,
        cleared: AtomicBool,
        responses: Mutex<std::collections::HashMap<String, Result<ApiAnswer, String>>>,
        anonymous_responses: Mutex<std::collections::HashMap<String, Result<ApiAnswer, String>>>,
        noted_creators: Mutex<Vec<Creator>>,
    }

    impl FakeFanboxApi {
        fn new(signed_in: bool) -> Self {
            Self {
                signed_in: AtomicBool::new(signed_in),
                cleared: AtomicBool::new(false),
                responses: Mutex::new(std::collections::HashMap::new()),
                anonymous_responses: Mutex::new(std::collections::HashMap::new()),
                noted_creators: Mutex::new(Vec::new()),
            }
        }

        fn with_reply(self, url: &str, status: u16, body: &str) -> Self {
            self.responses.lock().unwrap().insert(
                url.to_owned(),
                Ok(ApiAnswer {
                    status,
                    body: body.to_owned(),
                }),
            );
            self
        }

        fn with_anonymous_reply(self, url: &str, status: u16, body: &str) -> Self {
            self.anonymous_responses.lock().unwrap().insert(
                url.to_owned(),
                Ok(ApiAnswer {
                    status,
                    body: body.to_owned(),
                }),
            );
            self
        }
    }

    use std::sync::Mutex;

    impl FanboxApi for FakeFanboxApi {
        fn get(&self, addresses: &[String]) -> Result<Vec<Result<ApiAnswer, String>>, String> {
            let map = self.responses.lock().unwrap();
            Ok(addresses
                .iter()
                .map(|address| {
                    map.get(address)
                        .cloned()
                        .unwrap_or_else(|| Err(format!("unexpected URL: {address}")))
                })
                .collect())
        }

        fn get_anonymous(
            &self,
            addresses: &[String],
        ) -> Result<Vec<Result<ApiAnswer, String>>, String> {
            let map = self.anonymous_responses.lock().unwrap();
            Ok(addresses
                .iter()
                .map(|address| {
                    map.get(address)
                        .cloned()
                        .unwrap_or_else(|| Err(format!("unexpected anonymous URL: {address}")))
                })
                .collect())
        }

        fn clear_cookies(&self) -> Result<(), String> {
            self.cleared.store(true, Ordering::SeqCst);
            Ok(())
        }
    }

    #[test]
    fn classifies_403_responses() {
        // Pixiv's custom WAF page contains `challenge_basic_security` in its <head> i18n JSON.
        let waf_html = r#"<html><head><title>FANBOX</title><script>var r={challenge_basic_security:{title:"Verify"},block_waf:{title:"Blocked"}};</script></head><body><h1 data-trans-key="block_waf:title">Blocked</h1><script>gtag("event","block_waf_FANBOX");</script></body></html>"#;
        assert_eq!(classify_forbidden(waf_html), ForbiddenKind::CloudflareWaf);

        let chl_html = r#"<html><head><title>Just a moment...</title><script>window._cf_chl_opt={};</script></head></html>"#;
        assert_eq!(
            classify_forbidden(chl_html),
            ForbiddenKind::CloudflareChallenge
        );

        let pixiv_chl = r#"<html><body><h1 data-trans-key="challenge_basic_security:title">Verify</h1></body></html>"#;
        assert_eq!(
            classify_forbidden(pixiv_chl),
            ForbiddenKind::CloudflareChallenge
        );

        assert_eq!(
            classify_forbidden(r#"{"error":"general_error"}"#),
            ForbiddenKind::ApiJson("general_error".to_owned())
        );

        assert_eq!(classify_forbidden("Forbidden"), ForbiddenKind::Other);
    }

    #[test]
    fn handles_403_variants_on_post_and_listing() {
        let client = Client::new();
        let cancel = CancelToken::new();
        let link = "https://icecake.fanbox.cc/posts/13007064";
        let post_url = format!("{POST_INFO}13007064");
        let waf_html = r#"<h1 data-trans-key="block_waf:title">Blocked</h1>"#;
        let chl_html = r#"<title>Just a moment...</title>"#;

        // 1. Signed-in + 403 Cloudflare WAF -> clears cookies, forgets sign-in, FanboxSignInNeeded { refused: true }
        let api = FakeFanboxApi::new(true).with_reply(&post_url, 403, waf_html);
        let result = read_post_with(
            &client,
            link,
            &cancel,
            &api,
            || api.signed_in.load(Ordering::SeqCst),
            || api.signed_in.store(false, Ordering::SeqCst),
            |c| api.noted_creators.lock().unwrap().push(c),
        );
        assert_eq!(
            result,
            Err(PreviewError::FanboxSignInNeeded { refused: true })
        );
        assert!(api.cleared.load(Ordering::SeqCst));
        assert!(!api.signed_in.load(Ordering::SeqCst));

        // 2. Signed-out + 403 Cloudflare WAF -> clears cookies, Failed with WAF detail
        let api = FakeFanboxApi::new(false).with_reply(&post_url, 403, waf_html);
        let result = read_post_with(
            &client,
            link,
            &cancel,
            &api,
            || api.signed_in.load(Ordering::SeqCst),
            || api.signed_in.store(false, Ordering::SeqCst),
            |c| api.noted_creators.lock().unwrap().push(c),
        );
        assert_eq!(
            result,
            Err(PreviewError::Failed {
                detail: "Fanbox answered 403 (Cloudflare WAF)".to_owned()
            })
        );
        assert!(api.cleared.load(Ordering::SeqCst));

        // 3. Signed-in + 403 Cloudflare challenge -> forgets sign-in, FanboxSignInNeeded { refused: true }
        let api = FakeFanboxApi::new(true).with_reply(&post_url, 403, chl_html);
        let result = read_post_with(
            &client,
            link,
            &cancel,
            &api,
            || api.signed_in.load(Ordering::SeqCst),
            || api.signed_in.store(false, Ordering::SeqCst),
            |c| api.noted_creators.lock().unwrap().push(c),
        );
        assert_eq!(
            result,
            Err(PreviewError::FanboxSignInNeeded { refused: true })
        );
        assert!(!api.cleared.load(Ordering::SeqCst));
        assert!(!api.signed_in.load(Ordering::SeqCst));

        // 4. Signed-in + 403 JSON + listSupporting 401 -> forgets sign-in, FanboxSignInNeeded { refused: true }
        let api = FakeFanboxApi::new(true)
            .with_reply(&post_url, 403, r#"{"error":"general_error"}"#)
            .with_reply(SIGNED_IN_CHECK, 401, r#"{"error":"general_error"}"#);
        let result = read_post_with(
            &client,
            link,
            &cancel,
            &api,
            || api.signed_in.load(Ordering::SeqCst),
            || api.signed_in.store(false, Ordering::SeqCst),
            |c| api.noted_creators.lock().unwrap().push(c),
        );
        assert_eq!(
            result,
            Err(PreviewError::FanboxSignInNeeded { refused: true })
        );
        assert!(!api.signed_in.load(Ordering::SeqCst));

        // 5. Signed-in + 403 JSON + listSupporting 200 + anonymous restricted post -> notes creator, FanboxLocked { fee: 1199 }
        let restricted = r#"{"body":{"post":{"id":"13007064","title":"Locked","creatorId":"icecake","feeRequired":1199,"isRestricted":true,"coverImageUrl":"https://pixiv.pximg.net/cover.jpeg","user":{"name":"Icecake","iconUrl":"https://pixiv.pximg.net/icon.jpeg"},"body":null}}}"#;
        let api = FakeFanboxApi::new(true)
            .with_reply(&post_url, 403, r#"{"error":"forbidden"}"#)
            .with_reply(SIGNED_IN_CHECK, 200, r#"{"body":{"items":[]}}"#)
            .with_anonymous_reply(&post_url, 200, restricted);
        let result = read_post_with(
            &client,
            link,
            &cancel,
            &api,
            || api.signed_in.load(Ordering::SeqCst),
            || api.signed_in.store(false, Ordering::SeqCst),
            |c| api.noted_creators.lock().unwrap().push(c),
        );
        assert_eq!(result, Err(PreviewError::FanboxLocked { fee: 1199 }));
        assert!(api.signed_in.load(Ordering::SeqCst));
        let noted = api.noted_creators.lock().unwrap();
        assert_eq!(noted.len(), 1);
        assert_eq!(noted[0].id, "icecake");
        assert_eq!(
            noted[0].cover_url.as_deref(),
            Some("https://pixiv.pximg.net/cover.jpeg")
        );

        // 6. Signed-in + 403 JSON + listSupporting 200 + anonymous post is open -> Failed with JSON reason
        let open = article().to_string();
        let api = FakeFanboxApi::new(true)
            .with_reply(&post_url, 403, r#"{"error":"forbidden"}"#)
            .with_reply(SIGNED_IN_CHECK, 200, r#"{"body":{"items":[]}}"#)
            .with_anonymous_reply(&post_url, 200, &open);
        let result = read_post_with(
            &client,
            link,
            &cancel,
            &api,
            || api.signed_in.load(Ordering::SeqCst),
            || api.signed_in.store(false, Ordering::SeqCst),
            |c| api.noted_creators.lock().unwrap().push(c),
        );
        assert_eq!(
            result,
            Err(PreviewError::Failed {
                detail: "Fanbox answered 403: forbidden".to_owned()
            })
        );

        // 7. Listing path signed-in + 403 Cloudflare WAF -> clears cookies, forgets sign-in, FanboxSignInNeeded { refused: true }
        let list_url = "https://api.fanbox.cc/creator.get?creatorId=icecake".to_owned();
        let api = FakeFanboxApi::new(true).with_reply(&list_url, 403, waf_html);
        let result = ask_all_with(
            &api,
            &[list_url],
            || api.signed_in.load(Ordering::SeqCst),
            || api.signed_in.store(false, Ordering::SeqCst),
        );
        assert_eq!(
            result,
            Err(PreviewError::FanboxSignInNeeded { refused: true })
        );
        assert!(api.cleared.load(Ordering::SeqCst));
        assert!(!api.signed_in.load(Ordering::SeqCst));
    }

    #[test]
    fn falls_through_to_maps_when_images_or_files_arrays_are_empty() {
        let body = serde_json::json!({"post": {
            "id": "13007064",
            "title": "Two Downloads",
            "creatorId": "icecake",
            "type": "article",
            "isRestricted": false,
            "feeRequired": 0,
            "body": {
                "blocks": [
                    {"type": "image", "imageId": "img1"},
                    {"type": "file", "fileId": "f1"}
                ],
                "images": [],
                "files": [],
                "imageMap": {
                    "img1": {"id": "img1", "extension": "png", "url": "https://downloads.fanbox.cc/images/post/13007064/img1.png"}
                },
                "fileMap": {
                    "f1": {"id": "f1", "name": "Pack A", "extension": "zip", "size": 100, "url": "https://downloads.fanbox.cc/files/post/13007064/a.zip"},
                    "f2": {"id": "f2", "name": "Pack B.7z", "extension": "7z", "size": 250, "url": "https://downloads.fanbox.cc/files/post/13007064/b.7z"}
                }
            }
        }});
        let listed = listed_post(&body).unwrap();
        let files: Vec<(&str, &str, Option<u64>)> = listed
            .files
            .iter()
            .map(|file| (file.name.as_str(), file.url.as_str(), file.size))
            .collect();
        assert_eq!(
            files,
            [
                (
                    "13007064 01.png",
                    "https://downloads.fanbox.cc/images/post/13007064/img1.png",
                    None,
                ),
                (
                    "Pack A.zip",
                    "https://downloads.fanbox.cc/files/post/13007064/a.zip",
                    Some(100),
                ),
                (
                    "Pack B.7z",
                    "https://downloads.fanbox.cc/files/post/13007064/b.7z",
                    Some(250),
                ),
            ]
        );
    }

    #[test]
    fn preserves_browser_check_on_403_file_server_page() {
        let challenge = super::super::Page {
            url: "https://downloads.fanbox.cc/images/post/13007064/a.png".to_owned(),
            status: reqwest::StatusCode::FORBIDDEN,
            html: "<title>Just a moment...</title><script>window._cf_chl_opt = {};</script>"
                .to_owned(),
            challenged: true,
        };
        assert_eq!(
            file_page_error("13007064 01.png", &challenge),
            PreviewError::BrowserCheck {
                site: "Fanbox".to_owned()
            }
        );

        let plain_403 = super::super::Page {
            url: "https://downloads.fanbox.cc/images/post/13007064/a.png".to_owned(),
            status: reqwest::StatusCode::FORBIDDEN,
            html: "Forbidden".to_owned(),
            challenged: false,
        };
        assert_eq!(
            file_page_error("13007064 01.png", &plain_403),
            PreviewError::FanboxSignInNeeded { refused: true }
        );
    }

    #[test]
    fn preview_images_maps_thumbnails_without_size_probes_and_maps_shared_files() {
        struct MockApi(ApiAnswer);
        impl FanboxApi for MockApi {
            fn get(&self, _addresses: &[String]) -> Result<Vec<Result<ApiAnswer, String>>, String> {
                Ok(vec![Ok(self.0.clone())])
            }
        }
        let body = serde_json::json!({
            "body": {
                "id": "13007064",
                "title": "Art pack",
                "creatorId": "creator1",
                "user": {"name": "Creator", "iconUrl": "https://pixiv.pximg.net/icon.png"},
                "coverImageUrl": "https://downloads.fanbox.cc/cover.png",
                "isRestricted": false,
                "feeRequired": 0,
                "publishedDatetime": "2026-12-01T12:00:00+09:00",
                "tags": [],
                "body": {
                    "images": [
                        {"id": "1", "extension": "png", "originalUrl": "https://downloads.fanbox.cc/images/1.png", "thumbnailUrl": "https://downloads.fanbox.cc/images/1_thumb.png"},
                        {"id": "2", "extension": "jpg", "originalUrl": "https://downloads.fanbox.cc/images/2.jpg"}
                    ],
                    "files": [
                        {"id": "f1", "name": "Bonus", "extension": "zip", "size": 500, "url": "https://downloads.fanbox.cc/files/1.zip"}
                    ]
                }
            }
        });
        let api = MockApi(ApiAnswer {
            status: 200,
            body: body.to_string(),
        });
        let images = preview_images_with(
            "https://www.fanbox.cc/@creator1/posts/13007064",
            &api,
            || true,
            || {},
            |_| {},
        )
        .unwrap();
        assert_eq!(
            images,
            [
                PostPreviewImage {
                    name: Some("13007064 01.png".to_owned()),
                    remote_url: Some("https://downloads.fanbox.cc/images/1_thumb.png".to_owned()),
                    local_token: None,
                    video: false,
                    position: None,
                },
                PostPreviewImage {
                    name: Some("13007064 02.jpg".to_owned()),
                    remote_url: Some("https://downloads.fanbox.cc/images/2.jpg".to_owned()),
                    local_token: None,
                    video: false,
                    position: None,
                },
            ]
        );

        let listed = listed_post(&body["body"]).unwrap();
        let share = Share {
            host: Host::Fanbox,
            id: listed.id.clone(),
            url: post_page(&listed.details.creator, &listed.id),
            title: listed.title.clone(),
            upload_date: listed.date.clone(),
            files: listed
                .files
                .iter()
                .map(|file| RemoteFile {
                    path: PathBuf::from(&file.name),
                    size: file.size.unwrap_or(0),
                    source: FileSource::Fanbox(FanboxFile {
                        url: file.url.clone(),
                        thumbnail_url: file.thumbnail_url.clone(),
                    }),
                })
                .collect(),
        };
        let post = Post {
            share,
            details: listed.details,
            links: listed.links,
        };
        let info = post.video_info();
        assert_eq!(
            info.shared_files[0].thumbnail_url.as_deref(),
            Some("https://downloads.fanbox.cc/images/1_thumb.png")
        );
        assert_eq!(
            info.shared_files[1].thumbnail_url.as_deref(),
            Some("https://downloads.fanbox.cc/images/2.jpg")
        );
        assert_eq!(info.shared_files[2].thumbnail_url, None);
    }
}
