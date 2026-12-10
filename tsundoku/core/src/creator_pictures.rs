//! Creators' pictures (Patreon's and Fanbox's), kept in the data folder's `creator-pictures\` so a post that can't be
//! read (for paying members, or for anyone signed out) still shows something in Pending, and a post read without a
//! picture of its own shows its creator's (Fuzen's ask, 0.2.99). One file per creator, shared by every link and
//! History item of theirs: a creator is known by their site and the site's own ID for them (Patreon's campaign,
//! Fanbox's creator ID), never by their name, which can change and which two creators can share.
//!
//! Reading a post notes its creator (`note`): `hosts::patreon` and `hosts::fanbox` do, whatever came of the read, so a
//! locked post's creator is known too. A noted creator is remembered in the background (`CreatorPictures::remember`):
//! their picture is downloaded once, made a small square JPEG with Tsundoku's ffmpeg (kept as it came when ffmpeg isn't
//! there), and downloaded again only when a read brings another address for it, the new file replacing the old. The
//! post's own (`creator_posts`) is kept too, so a History item finds its creator's picture by its site and ID.
//! Pending keeps the creator a read noted on the link itself (`noting`). A picture no pending link, download or
//! History item refers to any more is deleted (`prune`): at startup, and soon after Pending or the History changes.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use reqwest::header::{CONTENT_TYPE, REFERER};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ts_rs::TS;

use crate::database::Database;
use crate::debug_log::{self, Area};
use crate::process::{ProgramCommand, run_collecting};
use crate::rules::{self, FolderRule, RuleField};
use crate::site_icons::SiteIcons;
use crate::sync::lock;
use crate::tools::{ToolId, ToolManager};

/// The pictures' size: a square, twice the largest round picture the UI shows them in (96 px) at 150 % and a bit.
pub const SIZE: u32 = 192;
/// The largest picture read from a site.
const DOWNLOAD_LIMIT: u64 = 15 << 20;
/// How long ffmpeg may take over one.
const FFMPEG_TIMEOUT: Duration = Duration::from_secs(60);
/// How long a prune asked for waits, so a burst of changes (several links started at once) prunes once.
const PRUNE_DELAY: Duration = Duration::from_secs(2);
/// How long the worker waits after the app starts before its first prune.
const STARTUP_DELAY: Duration = Duration::from_secs(10);
/// The Referer Pixiv's picture servers want for Fanbox's pictures (`pixiv.pximg.net`), which answer 403 without one.
const FANBOX_REFERER: &str = "https://www.fanbox.cc/";

/// A post's creator, as reading the post found them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Creator {
    /// The site's key (`patreon`, `fanbox`), as `VideoInfo.site` has it.
    pub site: String,
    /// The site's own ID for them: Patreon's campaign, Fanbox's creator ID.
    pub id: String,
    /// Their name, as the site shows it.
    pub name: Option<String>,
    /// Their handle, as in their page's address (Patreon's `patreon.com/<handle>`, Fanbox's creator ID): what a
    /// rule's Uploader condition may name them by, besides their name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub handle: Option<String>,
    /// Their picture's address on the site.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub picture_url: Option<String>,
    /// The post's own cover, when the site shows it even for a post that can't be read (Fanbox does): closer to what
    /// the post holds than the creator's picture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cover_url: Option<String>,
    /// The post's own ID on the site, as `VideoInfo.video_id` has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(skip)]
    pub post_id: Option<String>,
}

thread_local! {
    /// The creator the read running on this thread noted, while `noting` listens.
    static NOTED: RefCell<Option<Option<Creator>>> = const { RefCell::new(None) };
}

static PICTURES: OnceLock<Arc<CreatorPictures>> = OnceLock::new();

/// Gives where noted creators are remembered, once, at startup.
pub fn start(pictures: Arc<CreatorPictures>) {
    let _ = PICTURES.set(pictures);
}

/// The pictures kept, once started.
pub fn pictures() -> Option<&'static Arc<CreatorPictures>> {
    PICTURES.get()
}

/// Notes the creator of a post just read: remembered with their picture, and given to `noting` when it listens on this
/// thread.
pub fn note(creator: Creator) {
    if let Some(pictures) = PICTURES.get() {
        pictures.remember(&creator);
    }
    NOTED.with(|noted| {
        if let Some(noted) = noted.borrow_mut().as_mut() {
            *noted = Some(creator);
        }
    });
}

/// Runs `read`, and gives what it gave with the last creator it noted (`note`) on this thread.
pub fn noting<T>(read: impl FnOnce() -> T) -> (T, Option<Creator>) {
    let outer = NOTED.with(|noted| noted.borrow_mut().replace(None));
    let result = read();
    let creator = NOTED.with(|noted| {
        let mut noted = noted.borrow_mut();
        let creator = noted.take().flatten();
        *noted = outer;
        creator
    });
    (result, creator)
}

/// A picture's file name for a creator's picture at an address: the site, then a hash of the site, the creator and the
/// address, so a new address gives a new name (the window never shows the old picture from its cache).
pub fn file_name(site: &str, creator: &str, url: &str, extension: &str) -> String {
    let site: String = site
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(24)
        .collect::<String>()
        .to_ascii_lowercase();
    let hash = Sha256::digest(format!("{site}\n{creator}\n{url}"));
    let hex: String = hash[..8].iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{site}-{hex}.{extension}")
}

/// The extensions a picture is kept with: a JPEG made by ffmpeg, or the site's own file when ffmpeg isn't there.
const EXTENSIONS: [&str; 4] = ["jpg", "png", "webp", "gif"];

/// Whether `name` is one `file_name` gives: the only names the window may ask the folder for.
pub fn is_file_name(name: &str) -> bool {
    let Some((site, rest)) = name.split_once('-') else {
        return false;
    };
    let Some((hash, extension)) = rest.split_once('.') else {
        return false;
    };
    !site.is_empty()
        && site.len() <= 24
        && site
            .chars()
            .all(|character| character.is_ascii_lowercase() || character.is_ascii_digit())
        && hash.len() == 16
        && hash
            .chars()
            .all(|character| character.is_ascii_digit() || ('a'..='f').contains(&character))
        && EXTENSIONS.contains(&extension)
}

/// The type the window is told a kept picture is, by its extension.
pub fn content_type(name: &str) -> &'static str {
    match name.rsplit('.').next() {
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        _ => "image/jpeg",
    }
}

/// A picture as a site gave it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fetched {
    pub bytes: Vec<u8>,
    /// Its extension, from the type the site said it is (`jpg` when it said none Tsundoku keeps).
    pub extension: &'static str,
}

/// Downloads a creator's picture and makes it the file kept.
pub trait PictureMaker: Send + Sync {
    /// The picture at `url`, or why not.
    fn fetch(&self, url: &str) -> Result<Fetched, String>;
    /// Makes the small square JPEG at `output` from the picture at `input`, or says ffmpeg isn't there (`Ok(false)`),
    /// so the picture is kept as it came.
    fn shrink(&self, input: &Path, output: &Path) -> Result<bool, String>;
}

/// Downloads with Tsundoku's client and shrinks with its ffmpeg.
pub struct FfmpegPictureMaker {
    pub tools: Arc<ToolManager>,
}

impl PictureMaker for FfmpegPictureMaker {
    fn fetch(&self, url: &str) -> Result<Fetched, String> {
        let parsed = reqwest::Url::parse(url).map_err(|error| error.to_string())?;
        if parsed.scheme() != "https" {
            return Err(format!("{url} isn't an https address"));
        }
        let client = crate::hosts::client().map_err(|error| format!("{error:?}"))?;
        let mut request = client.get(parsed.clone());
        if parsed.host_str() == Some("pixiv.pximg.net") {
            request = request.header(REFERER, FANBOX_REFERER);
        }
        let response = request.send().map_err(|error| error.to_string())?;
        let status = response.status();
        if !status.is_success() {
            return Err(format!("the site answered {status}"));
        }
        let content_type = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if !content_type.starts_with("image/") {
            return Err(format!(
                "the site's answer is {content_type}, not a picture"
            ));
        }
        let extension = match content_type.as_str() {
            "image/png" => "png",
            "image/webp" => "webp",
            "image/gif" => "gif",
            _ => "jpg",
        };
        let mut bytes = Vec::new();
        response
            .take(DOWNLOAD_LIMIT + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| error.to_string())?;
        if bytes.len() as u64 > DOWNLOAD_LIMIT {
            return Err("larger than 15 MB".to_owned());
        }
        Ok(Fetched { bytes, extension })
    }

    fn shrink(&self, input: &Path, output: &Path) -> Result<bool, String> {
        let Some(ffmpeg) = self.tools.executable(ToolId::Ffmpeg) else {
            return Ok(false);
        };
        let command = ProgramCommand::new(ffmpeg).args(ffmpeg_args(input, output));
        let ran = run_collecting(&command, FFMPEG_TIMEOUT).map_err(|error| format!("{error:?}"))?;
        if ran.status.success() && output.exists() {
            Ok(true)
        } else {
            let _ = fs::remove_file(output);
            Err("ffmpeg couldn't read the picture".to_owned())
        }
    }
}

/// ffmpeg's arguments to make a creator's picture of `input` at `output`: its first frame, scaled to cover a `SIZE`
/// square and cropped to it.
pub fn ffmpeg_args(input: &Path, output: &Path) -> Vec<String> {
    [
        "-hide_banner",
        "-loglevel",
        "error",
        "-nostdin",
        "-y",
        "-i",
        &input.display().to_string(),
        "-frames:v",
        "1",
        "-vf",
        &format!("scale={SIZE}:{SIZE}:force_original_aspect_ratio=increase,crop={SIZE}:{SIZE}"),
        "-q:v",
        "4",
        "-update",
        "1",
        &output.display().to_string(),
    ]
    .iter()
    .map(|arg| (*arg).to_owned())
    .collect()
}

/// A picture nothing in Pending, the queue or the History refers to, which a rule may still keep.
struct Unreferenced {
    site: String,
    creator: String,
    file: String,
    name: Option<String>,
    handle: Option<String>,
}

/// What the worker is asked.
enum Work {
    Remember(Creator),
    Prune,
}

/// The creators' pictures kept in the data folder, with the worker that downloads and prunes them.
pub struct CreatorPictures {
    database: Arc<Database>,
    folder: PathBuf,
    maker: Arc<dyn PictureMaker>,
    /// Each creator's file, by site and ID, as the database has them: what Pending shows, read without the database.
    files: Mutex<HashMap<(String, String), String>>,
    work: Mutex<Option<Sender<Work>>>,
    /// Told when a picture is kept or deleted, so Pending shows it.
    listeners: Mutex<Vec<Box<dyn Fn() + Send + Sync>>>,
    /// The rules, which keep a creator's picture and a site's icon they name (`rules::names`).
    rules: Mutex<Option<RulesSource>>,
    /// Sites' icons, pruned with the pictures (`prune_site_icons`).
    site_icons: Mutex<Option<Arc<SiteIcons>>>,
}

/// Where the rules are read when pruning.
type RulesSource = Box<dyn Fn() -> Vec<FolderRule> + Send + Sync>;

impl CreatorPictures {
    pub fn new(
        database: Arc<Database>,
        folder: PathBuf,
        maker: Arc<dyn PictureMaker>,
    ) -> Arc<Self> {
        let files = database
            .lock()
            .prepare("SELECT site, creator, file FROM creator_pictures")
            .and_then(|mut statement| {
                statement
                    .query_map([], |row| Ok(((row.get(0)?, row.get(1)?), row.get(2)?)))?
                    .collect::<Result<HashMap<_, _>, _>>()
            })
            .unwrap_or_default();
        Arc::new(Self {
            database,
            folder,
            maker,
            files: Mutex::new(files),
            work: Mutex::new(None),
            listeners: Mutex::new(Vec::new()),
            rules: Mutex::new(None),
            site_icons: Mutex::new(None),
        })
    }

    /// Starts the worker on a thread of its own: after the app settles, it makes the folder and the database agree
    /// and prunes, then remembers creators and prunes as it's asked.
    pub fn start(self: &Arc<Self>) {
        let (sender, receiver) = mpsc::channel();
        *lock(&self.work) = Some(sender);
        let pictures = Arc::downgrade(self);
        thread::spawn(move || {
            thread::sleep(STARTUP_DELAY);
            if let Some(pictures) = pictures.upgrade() {
                pictures.settle();
                pictures.prune();
            }
            work(&pictures, &receiver);
        });
    }

    /// Keeps the pictures and icons of the creators and sites a rule names (`rules::names`), read from `rules` at each
    /// prune.
    pub fn keep_for_rules(&self, rules: RulesSource) {
        *lock(&self.rules) = Some(rules);
    }

    /// Prunes sites' icons with the pictures: an icon stays while a pending link, a download, a History item, a
    /// watched source or a torrent's tracker is on its site, or a rule names it.
    pub fn prune_site_icons(&self, icons: Arc<SiteIcons>) {
        *lock(&self.site_icons) = Some(icons);
    }

    /// Calls `listener` whenever a picture is kept or deleted.
    pub fn on_change(&self, listener: Box<dyn Fn() + Send + Sync>) {
        lock(&self.listeners).push(listener);
    }

    /// A creator's kept picture, by its file name.
    pub fn file_of(&self, site: &str, creator: &str) -> Option<String> {
        lock(&self.files)
            .get(&(site.to_owned(), creator.to_owned()))
            .cloned()
    }

    /// Remembers a creator in the background (`remember_now`). Without the worker (tests), nothing happens.
    pub fn remember(&self, creator: &Creator) {
        if let Some(sender) = lock(&self.work).as_ref() {
            let _ = sender.send(Work::Remember(creator.clone()));
        }
    }

    /// Prunes in the background, soon (`prune`).
    pub fn prune_soon(&self) {
        if let Some(sender) = lock(&self.work).as_ref() {
            let _ = sender.send(Work::Prune);
        }
    }

    /// Keeps which creator a post is by, then the creator's picture: nothing when the one kept came from the same
    /// address and is still there; otherwise it's downloaded and shrunk, written beside the old one under a name of its
    /// own, and the old one deleted. A picture that can't be downloaded leaves the one kept as it is.
    pub fn remember_now(&self, creator: &Creator) {
        if let Some(post) = &creator.post_id {
            let _ = self.database.lock().execute(
                "INSERT INTO creator_posts (site, video_id, creator) VALUES (?1, ?2, ?3)
                ON CONFLICT (site, video_id) DO UPDATE SET creator = excluded.creator",
                params![creator.site, post, creator.id],
            );
        }
        // Their name and handle as last read, for the rules that name them.
        let _ = self.database.lock().execute(
            "UPDATE creator_pictures SET name = ?3, handle = ?4 WHERE site = ?1 AND creator = ?2",
            params![creator.site, creator.id, creator.name, creator.handle],
        );
        let Some(url) = creator.picture_url.as_deref().filter(|url| !url.is_empty()) else {
            return;
        };
        let kept: Option<(String, String)> = self
            .database
            .lock()
            .query_row(
                "SELECT source_url, file FROM creator_pictures WHERE site = ?1 AND creator = ?2",
                params![creator.site, creator.id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .ok()
            .flatten();
        if let Some((source, file)) = &kept
            && source == url
            && self.folder.join(file).is_file()
        {
            return;
        }
        let file = match self.make(creator, url) {
            Ok(file) => file,
            Err(reason) => {
                debug_log::write(
                    Area::Web,
                    format_args!(
                        "{} creator {}'s picture couldn't be kept: {reason}",
                        creator.site, creator.id
                    ),
                );
                return;
            }
        };
        let saved = self.database.lock().execute(
            "INSERT INTO creator_pictures (site, creator, source_url, file, name, handle)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6)
            ON CONFLICT (site, creator) DO UPDATE SET source_url = excluded.source_url, file = excluded.file,
                name = excluded.name, handle = excluded.handle",
            params![creator.site, creator.id, url, file, creator.name, creator.handle],
        );
        if saved.is_err() {
            let _ = fs::remove_file(self.folder.join(&file));
            return;
        }
        if let Some((_, old)) = kept
            && old != file
        {
            let _ = fs::remove_file(self.folder.join(old));
        }
        lock(&self.files).insert((creator.site.clone(), creator.id.clone()), file);
        self.changed();
    }

    /// Downloads the picture at `url` and writes the file kept, giving its name.
    fn make(&self, creator: &Creator, url: &str) -> Result<String, String> {
        let fetched = self.maker.fetch(url)?;
        fs::create_dir_all(&self.folder).map_err(|error| error.to_string())?;
        let shrunk = file_name(&creator.site, &creator.id, url, "jpg");
        let download = self.folder.join(format!(".download-{shrunk}"));
        crate::atomic_file::write_atomically(&download, &fetched.bytes)
            .map_err(|error| error.to_string())?;
        let partial = self.folder.join(format!(".part-{shrunk}"));
        let made = self.maker.shrink(&download, &partial);
        let file = match made {
            Ok(true) => {
                fs::rename(&partial, self.folder.join(&shrunk))
                    .map_err(|error| error.to_string())?;
                Ok(shrunk)
            }
            // Without ffmpeg, the picture is kept as it came.
            Ok(false) => {
                let raw = file_name(&creator.site, &creator.id, url, fetched.extension);
                fs::rename(&download, self.folder.join(&raw)).map_err(|error| error.to_string())?;
                Ok(raw)
            }
            Err(reason) => Err(reason),
        };
        let _ = fs::remove_file(&download);
        let _ = fs::remove_file(&partial);
        file
    }

    /// Deletes the pictures nothing refers to any more: a creator stays while a pending link noted them, a post of
    /// theirs is pending, downloading or in the History, or a rule names them (an Uploader condition asking for their
    /// name or handle). A post's creator is forgotten once the post is none of those. Then sites' icons, when given
    /// (`prune_site_icons`).
    pub fn prune(&self) {
        let rules = lock(&self.rules)
            .as_ref()
            .map(|rules| rules())
            .unwrap_or_default();
        let candidates: Vec<Unreferenced> = {
            let connection = self.database.lock();
            let forgotten = connection.execute(
                "DELETE FROM creator_posts WHERE
                    NOT EXISTS (SELECT 1 FROM videos v
                        WHERE v.site = creator_posts.site AND v.video_id = creator_posts.video_id)
                    AND NOT EXISTS (SELECT 1 FROM queue_items q
                        WHERE json_extract(q.video, '$.site') = creator_posts.site
                        AND json_extract(q.video, '$.videoId') = creator_posts.video_id)
                    AND NOT EXISTS (SELECT 1 FROM pending_links p
                        WHERE json_extract(p.video, '$.site') = creator_posts.site
                        AND json_extract(p.video, '$.videoId') = creator_posts.video_id)",
                [],
            );
            if forgotten.is_err() {
                return;
            }
            connection
                .prepare(
                    "SELECT site, creator, file, name, handle FROM creator_pictures WHERE
                        NOT EXISTS (SELECT 1 FROM creator_posts c
                            WHERE c.site = creator_pictures.site AND c.creator = creator_pictures.creator)
                        AND NOT EXISTS (SELECT 1 FROM pending_links p
                            WHERE json_extract(p.creator, '$.site') = creator_pictures.site
                            AND json_extract(p.creator, '$.id') = creator_pictures.creator)",
                )
                .and_then(|mut statement| {
                    statement
                        .query_map([], |row| {
                            Ok(Unreferenced {
                                site: row.get(0)?,
                                creator: row.get(1)?,
                                file: row.get(2)?,
                                name: row.get(3)?,
                                handle: row.get(4)?,
                            })
                        })?
                        .collect::<Result<Vec<_>, _>>()
                })
                .unwrap_or_default()
        };
        let removed: Vec<Unreferenced> = candidates
            .into_iter()
            .filter(|picture| {
                let stand_in =
                    rules::stand_in("", picture.name.as_deref(), picture.handle.as_deref());
                !rules::names(&rules, RuleField::Uploader, &stand_in)
            })
            .filter(|picture| {
                self.database
                    .lock()
                    .execute(
                        "DELETE FROM creator_pictures WHERE site = ?1 AND creator = ?2",
                        params![picture.site, picture.creator],
                    )
                    .is_ok()
            })
            .collect();
        if !removed.is_empty() {
            {
                let mut files = lock(&self.files);
                for picture in &removed {
                    files.remove(&(picture.site.clone(), picture.creator.clone()));
                    let _ = fs::remove_file(self.folder.join(&picture.file));
                }
            }
            debug_log::write(
                Area::App,
                format_args!(
                    "Deleted {} creator picture(s) nothing refers to any more",
                    removed.len()
                ),
            );
            self.changed();
        }
        let icons = lock(&self.site_icons).clone();
        if let Some(icons) = icons {
            let hosts = self.referenced_hosts();
            let deleted = icons.prune(&|host| {
                hosts.contains(host) || {
                    let stand_in = rules::stand_in(&format!("https://{host}/"), None, None);
                    rules::names(&rules, RuleField::Site, &stand_in)
                        || rules::names(&rules, RuleField::Link, &stand_in)
                }
            });
            if deleted > 0 {
                debug_log::write(
                    Area::App,
                    format_args!("Deleted {deleted} site icon(s) nothing refers to any more"),
                );
            }
        }
    }

    /// The hosts of every pending link, download, History item and watched source, and of every torrent's trackers:
    /// the sites whose icons stay.
    fn referenced_hosts(&self) -> HashSet<String> {
        let connection = self.database.lock();
        let texts = |query: &str| -> Vec<String> {
            connection
                .prepare(query)
                .and_then(|mut statement| {
                    statement
                        .query_map([], |row| row.get::<_, Option<String>>(0))?
                        .collect::<Result<Vec<_>, _>>()
                })
                .map(|texts| texts.into_iter().flatten().collect())
                .unwrap_or_default()
        };
        let pages = [
            "SELECT link FROM pending_links",
            "SELECT json_extract(video, '$.url') FROM pending_links WHERE video IS NOT NULL",
            "SELECT json_extract(video, '$.url') FROM queue_items",
            "SELECT url FROM videos",
            "SELECT url FROM watched_sources",
        ]
        .iter()
        .flat_map(|query| texts(query));
        let mut hosts: HashSet<String> = pages
            .filter_map(|page| {
                reqwest::Url::parse(&page)
                    .ok()?
                    .host_str()
                    .map(str::to_ascii_lowercase)
            })
            .collect();
        hosts.extend(
            texts("SELECT value FROM torrents, json_each(torrents.trackers) WHERE trackers IS NOT NULL")
                .iter()
                .filter_map(|tracker| rules::tracker_site(tracker).map(str::to_ascii_lowercase)),
        );
        hosts
    }

    /// Makes the folder and the database agree: a row whose file is gone is forgotten (the next read downloads it
    /// again), and files no row names, or left halfway, are deleted.
    pub fn settle(&self) {
        let rows: Vec<(String, String, String)> = {
            let connection = self.database.lock();
            connection
                .prepare("SELECT site, creator, file FROM creator_pictures")
                .and_then(|mut statement| {
                    statement
                        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
                        .collect::<Result<Vec<_>, _>>()
                })
                .unwrap_or_default()
        };
        let mut kept = Vec::new();
        for (site, creator, file) in rows {
            if self.folder.join(&file).is_file() {
                kept.push(file);
            } else {
                let _ = self.database.lock().execute(
                    "DELETE FROM creator_pictures WHERE site = ?1 AND creator = ?2",
                    params![site, creator],
                );
                lock(&self.files).remove(&(site, creator));
            }
        }
        if let Ok(entries) = fs::read_dir(&self.folder) {
            for entry in entries.filter_map(Result::ok) {
                let name = entry.file_name().to_string_lossy().into_owned();
                if !kept.contains(&name) {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
    }

    fn changed(&self) {
        for listener in lock(&self.listeners).iter() {
            listener();
        }
    }
}

/// The worker's loop: each creator remembered in turn, and a prune asked for done once the requests stop for a moment.
fn work(pictures: &std::sync::Weak<CreatorPictures>, receiver: &Receiver<Work>) {
    let mut prune_due = false;
    loop {
        let next = if prune_due {
            receiver.recv_timeout(PRUNE_DELAY)
        } else {
            receiver.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        let Some(pictures) = pictures.upgrade() else {
            return;
        };
        match next {
            Ok(Work::Remember(creator)) => pictures.remember_now(&creator),
            Ok(Work::Prune) => prune_due = true,
            Err(RecvTimeoutError::Timeout) => {
                prune_due = false;
                pictures.prune();
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    /// Gives a few bytes for any address, counting the fetches; shrinks by copying, or not at all (`ffmpeg: false`).
    struct FakeMaker {
        fetches: AtomicUsize,
        ffmpeg: bool,
    }

    impl PictureMaker for FakeMaker {
        fn fetch(&self, url: &str) -> Result<Fetched, String> {
            self.fetches.fetch_add(1, Ordering::SeqCst);
            if url.contains("broken") {
                return Err("the site answered 404".to_owned());
            }
            Ok(Fetched {
                bytes: url.as_bytes().to_vec(),
                extension: "png",
            })
        }

        fn shrink(&self, input: &Path, output: &Path) -> Result<bool, String> {
            if !self.ffmpeg {
                return Ok(false);
            }
            fs::copy(input, output).map_err(|error| error.to_string())?;
            Ok(true)
        }
    }

    struct Setup {
        _folder: tempfile::TempDir,
        folder: PathBuf,
        database: Arc<Database>,
        maker: Arc<FakeMaker>,
        pictures: Arc<CreatorPictures>,
    }

    fn setup(ffmpeg: bool) -> Setup {
        let temporary = tempfile::tempdir().unwrap();
        let folder = temporary.path().join("creator-pictures");
        let database = Arc::new(Database::open_in_memory().unwrap());
        let maker = Arc::new(FakeMaker {
            fetches: AtomicUsize::new(0),
            ffmpeg,
        });
        let pictures = CreatorPictures::new(
            Arc::clone(&database),
            folder.clone(),
            Arc::clone(&maker) as Arc<dyn PictureMaker>,
        );
        Setup {
            _folder: temporary,
            folder,
            database,
            maker,
            pictures,
        }
    }

    fn creator(id: &str, url: &str, post: Option<&str>) -> Creator {
        Creator {
            site: "patreon".to_owned(),
            id: id.to_owned(),
            name: Some("Sam's Art".to_owned()),
            handle: Some(format!("handle{id}")),
            picture_url: Some(url.to_owned()),
            cover_url: None,
            post_id: post.map(str::to_owned),
        }
    }

    fn files_in(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder)
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    #[test]
    fn names_are_safe_and_recognized() {
        let name = file_name(
            "patreon",
            "70261",
            "https://c10.patreonusercontent.com/a.png",
            "jpg",
        );
        assert!(name.starts_with("patreon-") && name.ends_with(".jpg"));
        assert!(is_file_name(&name));
        assert_ne!(
            name,
            file_name(
                "patreon",
                "70261",
                "https://c10.patreonusercontent.com/b.png",
                "jpg"
            )
        );
        for name in [
            "../tsundoku.db",
            "patreon-0123456789abcdef.exe",
            "Patreon-0123456789abcdef.jpg",
            "patreon.jpg",
        ] {
            assert!(!is_file_name(name), "{name}");
        }
        assert_eq!(content_type("fanbox-0123456789abcdef.png"), "image/png");
    }

    #[test]
    fn a_creator_is_downloaded_once_for_the_same_address() {
        let setup = setup(true);
        let sam = creator("70261", "https://example.com/sam.png", Some("1"));
        setup.pictures.remember_now(&sam);
        setup.pictures.remember_now(&sam);
        assert_eq!(setup.maker.fetches.load(Ordering::SeqCst), 1);
        let file = setup.pictures.file_of("patreon", "70261").unwrap();
        assert!(file.ends_with(".jpg"));
        assert_eq!(files_in(&setup.folder), vec![file]);
    }

    #[test]
    fn a_new_address_replaces_the_picture_and_deletes_the_old_one() {
        let setup = setup(true);
        setup
            .pictures
            .remember_now(&creator("70261", "https://example.com/old.png", Some("1")));
        let old = setup.pictures.file_of("patreon", "70261").unwrap();
        setup
            .pictures
            .remember_now(&creator("70261", "https://example.com/new.png", Some("2")));
        let new = setup.pictures.file_of("patreon", "70261").unwrap();
        assert_ne!(old, new);
        assert_eq!(files_in(&setup.folder), vec![new.clone()]);
        assert_eq!(
            fs::read(setup.folder.join(new)).unwrap(),
            b"https://example.com/new.png"
        );
    }

    #[test]
    fn a_picture_that_cant_be_downloaded_keeps_the_old_one() {
        let setup = setup(true);
        setup
            .pictures
            .remember_now(&creator("70261", "https://example.com/old.png", None));
        let old = setup.pictures.file_of("patreon", "70261").unwrap();
        setup
            .pictures
            .remember_now(&creator("70261", "https://example.com/broken.png", None));
        assert_eq!(
            setup.pictures.file_of("patreon", "70261"),
            Some(old.clone())
        );
        assert_eq!(files_in(&setup.folder), vec![old]);
    }

    #[test]
    fn a_picture_is_downloaded_again_when_its_file_is_gone() {
        let setup = setup(true);
        let sam = creator("70261", "https://example.com/sam.png", None);
        setup.pictures.remember_now(&sam);
        let file = setup.pictures.file_of("patreon", "70261").unwrap();
        fs::remove_file(setup.folder.join(&file)).unwrap();
        setup.pictures.remember_now(&sam);
        assert_eq!(setup.maker.fetches.load(Ordering::SeqCst), 2);
        assert!(setup.folder.join(file).is_file());
    }

    #[test]
    fn without_ffmpeg_the_picture_is_kept_as_it_came() {
        let setup = setup(false);
        setup
            .pictures
            .remember_now(&creator("70261", "https://example.com/sam.png", None));
        let file = setup.pictures.file_of("patreon", "70261").unwrap();
        assert!(file.ends_with(".png"), "{file}");
        assert_eq!(files_in(&setup.folder), vec![file]);
    }

    #[test]
    fn noting_gives_the_creator_a_read_noted() {
        let (answer, noted) = noting(|| {
            note(creator("70261", "https://example.com/sam.png", None));
            7
        });
        assert_eq!(answer, 7);
        assert_eq!(noted.map(|creator| creator.id).as_deref(), Some("70261"));
        let ((), nothing) = noting(|| ());
        assert_eq!(nothing, None);
    }

    #[test]
    fn prune_keeps_what_pending_downloads_or_the_history_refer_to() {
        let setup = setup(true);
        // One creator per kind of reference, and one with none.
        let locked = creator("1", "https://example.com/1.png", None);
        let pending = creator("2", "https://example.com/2.png", Some("20"));
        let queued = creator("3", "https://example.com/3.png", Some("30"));
        let history = creator("4", "https://example.com/4.png", Some("40"));
        let gone = creator("5", "https://example.com/5.png", Some("50"));
        for creator in [&locked, &pending, &queued, &history, &gone] {
            setup.pictures.remember_now(creator);
        }
        {
            let connection = setup.database.lock();
            connection
                .execute(
                    "INSERT INTO pending_links (link, state, added_at, creator) VALUES ('https://a', 'failed', 0, ?1)",
                    [serde_json::to_string(&locked).unwrap()],
                )
                .unwrap();
            connection
                .execute(
                    "INSERT INTO pending_links (link, state, added_at, video)
                    VALUES ('https://b', 'ready', 0, '{\"site\": \"patreon\", \"videoId\": \"20\"}')",
                    [],
                )
                .unwrap();
            connection
                .execute(
                    "INSERT INTO queue_items (video, preset, folder, state, overwrite, added_at)
                    VALUES ('{\"site\": \"patreon\", \"videoId\": \"30\"}', '\"best\"', 'D:\\', 'queued', 0, 0)",
                    [],
                )
                .unwrap();
            connection
                .execute(
                    "INSERT INTO videos (site, site_name, video_id, url, title, first_downloaded_at)
                    VALUES ('patreon', 'Patreon', '40', 'https://c', 'Post', 0)",
                    [],
                )
                .unwrap();
        }
        let gone_file = setup.pictures.file_of("patreon", "5").unwrap();
        setup.pictures.prune();
        for id in ["1", "2", "3", "4"] {
            assert!(setup.pictures.file_of("patreon", id).is_some(), "{id}");
        }
        assert_eq!(setup.pictures.file_of("patreon", "5"), None);
        assert!(!setup.folder.join(gone_file).exists());
        assert_eq!(files_in(&setup.folder).len(), 4);

        // Once nothing refers to them, they all go.
        {
            let connection = setup.database.lock();
            for table in ["pending_links", "queue_items", "videos"] {
                connection
                    .execute(&format!("DELETE FROM {table}"), [])
                    .unwrap();
            }
        }
        setup.pictures.prune();
        assert!(files_in(&setup.folder).is_empty());
        let posts: i64 = setup
            .database
            .lock()
            .query_row("SELECT COUNT(*) FROM creator_posts", [], |row| row.get(0))
            .unwrap();
        assert_eq!(posts, 0);
    }

    fn rule(field: RuleField, value: &str) -> FolderRule {
        FolderRule {
            conditions: vec![crate::rules::RuleCondition {
                field,
                operator: crate::rules::RuleOperator::Is,
                value: value.to_owned(),
                case_sensitive: false,
                join: crate::rules::ConditionJoin::All,
            }],
            ..crate::rules::catch_all_rule()
        }
    }

    #[test]
    fn a_rule_naming_a_creator_keeps_their_picture() {
        let setup = setup(true);
        setup
            .pictures
            .remember_now(&creator("1", "https://example.com/1.png", None));
        setup
            .pictures
            .remember_now(&creator("2", "https://example.com/2.png", None));
        // A rule by the handle keeps creator 1; creator 2 has nothing left.
        setup
            .pictures
            .keep_for_rules(Box::new(|| vec![rule(RuleField::Uploader, "handle1")]));
        setup.pictures.prune();
        assert!(setup.pictures.file_of("patreon", "1").is_some());
        assert_eq!(setup.pictures.file_of("patreon", "2"), None);
        // Once the rule goes, so does the picture.
        setup.pictures.keep_for_rules(Box::new(Vec::new));
        setup.pictures.prune();
        assert!(files_in(&setup.folder).is_empty());
    }

    #[test]
    fn site_icons_stay_while_something_or_a_rule_is_on_their_site() {
        let setup = setup(true);
        let icons_folder = setup.folder.with_file_name("site-icons");
        fs::create_dir_all(&icons_folder).unwrap();
        for name in [
            "www.mediafire.com.ico",
            "mega.nz.png",
            "www.youtube.com.png",
            "tracker.example.org.png",
            "gone.example.com.png",
        ] {
            fs::write(icons_folder.join(name), b"icon").unwrap();
        }
        {
            let connection = setup.database.lock();
            connection
                .execute(
                    "INSERT INTO pending_links (link, state, added_at) VALUES ('https://www.mediafire.com/file/x', 'ready', 0)",
                    [],
                )
                .unwrap();
            connection
                .execute(
                    "INSERT INTO torrents (name, state, added_at, trackers)
                    VALUES ('t', 'ready', 0, '[\"udp://tracker.example.org:1337/announce\"]')",
                    [],
                )
                .unwrap();
        }
        setup
            .pictures
            .prune_site_icons(Arc::new(SiteIcons::new(icons_folder.clone())));
        setup
            .pictures
            .keep_for_rules(Box::new(|| vec![rule(RuleField::Site, "MEGA")]));
        setup.pictures.prune();
        assert_eq!(
            files_in(&icons_folder),
            vec![
                "mega.nz.png",
                "tracker.example.org.png",
                "www.mediafire.com.ico"
            ]
        );
        // The link removed and the rule gone, MediaFire's and MEGA's go too.
        setup
            .database
            .lock()
            .execute("DELETE FROM pending_links", [])
            .unwrap();
        setup.pictures.keep_for_rules(Box::new(Vec::new));
        setup.pictures.prune();
        assert_eq!(files_in(&icons_folder), vec!["tracker.example.org.png"]);
    }

    #[test]
    fn settle_forgets_missing_files_and_deletes_strays() {
        let setup = setup(true);
        setup
            .pictures
            .remember_now(&creator("1", "https://example.com/1.png", None));
        setup
            .pictures
            .remember_now(&creator("2", "https://example.com/2.png", None));
        let missing = setup.pictures.file_of("patreon", "1").unwrap();
        fs::remove_file(setup.folder.join(missing)).unwrap();
        fs::write(setup.folder.join(".part-stray.jpg"), b"x").unwrap();
        setup.pictures.settle();
        assert_eq!(setup.pictures.file_of("patreon", "1"), None);
        assert_eq!(
            files_in(&setup.folder),
            vec![setup.pictures.file_of("patreon", "2").unwrap()]
        );
    }
}
