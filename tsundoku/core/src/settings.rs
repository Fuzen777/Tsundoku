//! `settings.json` in the data folder: what the user chose, kept across launches.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::atomic_file::write_atomically;
use crate::browsers::{self, CookieSource};
use crate::data_folder;
use crate::debug_log::DebugLogSettings;
use crate::file_types::FileTypeList;
use crate::history::{HistoryGroup, HistorySort};
use crate::pause::Paused;
use crate::post_names;
use crate::presets::PresetsSettings;
use crate::rules::{
    FolderRule, RulesSettings, SMALL_BROWSER_RULE_ID, TakeBrowserAction, catch_all_rule,
    posts_folder_rule, small_browser_downloads_rule, with_catch_all_first,
};
use crate::sites::{self, PacedSite};
use crate::sync::lock;
use crate::tools::ToolId;
use crate::watched::NewItemsStart;

/// Everything stored in `settings.json`. Missing fields take their defaults and unknown ones are ignored, so a file
/// from an older or newer version still opens.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub tools: ToolsSettings,
    pub presets: PresetsSettings,
    pub downloads: DownloadSettings,
    pub rules: RulesSettings,
    /// Settings → File Types. A list from a newer version, which this one can't read, puts the defaults back.
    #[serde(deserialize_with = "default_if_unreadable")]
    pub file_types: FileTypeList,
    /// A choice from a newer version, which this one can't read, only resets the lists' arrangements.
    #[serde(deserialize_with = "default_if_unreadable")]
    pub lists: ListArrangements,
    /// A view from a newer version, which this one can't read, only resets the pickers' layouts.
    #[serde(deserialize_with = "default_if_unreadable")]
    pub pickers: PickerLayouts,
    /// Which group, subgroup, and bundle headings are folded away in each view, kept across launches.
    #[serde(deserialize_with = "default_if_unreadable")]
    pub folded_headers: FoldedHeaders,
    /// The view the window opens on, and the last one visited. A choice from a newer version, which this one can't
    /// read, only resets it.
    #[serde(deserialize_with = "default_if_unreadable")]
    pub navigation: NavigationSettings,
    pub adding: AddingSettings,
    pub background: BackgroundSettings,
    pub appearance: AppearanceSettings,
    /// A choice from a newer version, which this one can't read, only resets Settings → Watched.
    #[serde(deserialize_with = "default_if_unreadable")]
    pub watched: WatchedSettings,
    /// A choice from a newer version, which this one can't read, turns the debug log off.
    #[serde(deserialize_with = "default_if_unreadable")]
    pub debug_log: DebugLogSettings,
    /// A value from a newer version, which this one can't read, only lets the torrent engine pick its port again.
    #[serde(deserialize_with = "default_if_unreadable")]
    pub torrents: TorrentSettings,
    /// Settings → Browser: whether Tsundoku takes downloads from the browser. A value from a newer version turns
    /// taking off.
    #[serde(deserialize_with = "default_if_unreadable")]
    pub browser: BrowserSettings,
    /// What Pause Everything paused (the title bar's Pause button), kept until it's resumed. A value from a newer
    /// version, which this one can't read, resumes everything.
    #[serde(deserialize_with = "default_if_unreadable")]
    pub paused: Paused,
    /// Whether the user clicked "Don't Ask Again" on Windows Long Paths offers (`TSUN-107`).
    pub dismissed_long_paths_offer: bool,
    /// Whether the banner offering Exact Bandwidth was dismissed, or the service turned off: Settings → Interface &
    /// Behavior has it from then on (`TSUN-198`).
    pub dismissed_exact_bandwidth_offer: bool,
    /// The version that ran last, so the first start on a newer one can say what changed (`changelog::whats_new`).
    pub last_run_version: Option<String>,
    /// Settings → Info → About: whether What's New opens automatically after an update.
    #[serde(deserialize_with = "default_if_unreadable")]
    pub whats_new: WhatsNewSettings,
    /// Settings → Info → About: how Tsundoku checks, downloads, and installs app updates.
    #[serde(deserialize_with = "default_if_unreadable")]
    pub update_mode: UpdateMode,
}

/// Settings → Info → About: automatic update mode managed by `tauri-plugin-fuzen-updater`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum UpdateMode {
    Manual,
    #[default]
    Notify,
    Download,
    Auto,
}

/// Settings → Info → About: whether What's New opens automatically after an update. On to start with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct WhatsNewSettings {
    /// Open the What's New modal automatically on the first launch after an update.
    pub auto_open: bool,
}

impl Default for WhatsNewSettings {
    fn default() -> Self {
        Self { auto_open: true }
    }
}

/// Settings → Browser & Capture → Browser Extension: what happens to the browser's downloads when no rule decides.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct BrowserSettings {
    /// `Take` to start with; `Leave` only looks at them. A `true`/`false` from before 0.3.15 reads as `Take`/`Leave`.
    pub take: TakeBrowserAction,
}

/// The torrents' own settings (Settings → Torrents): when seeding stops, the speed limits, and the engine's network.
/// Each applies at once, to the engine's session while it runs (`torrents::EngineSettings::of`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TorrentSettings {
    /// The port peers reach the engine on: picked the first time the engine is used and kept, so a port forwarded to
    /// it by hand stays right. Settings → Torrents changes it.
    pub port: Option<u16>,
    /// How long a torrent whose files are complete goes on sharing them.
    pub seeding: SeedingSettings,
    /// In bytes a second, for every torrent together; `None` for no limit.
    pub upload_limit: Option<u64>,
    pub download_limit: Option<u64>,
    /// How many torrents download at once, from 1 to `MOST_TORRENTS_AT_ONCE`, or `NO_LIMIT` (unlimited); the others
    /// wait in line. Seeds don't count.
    pub downloads_at_once: u32,
    /// The most peers each torrent connects to, from `FEWEST_PEERS_PER_TORRENT` to `MOST_PEERS_PER_TORRENT`; `None`
    /// for the engine's own.
    pub peers_per_torrent: Option<u32>,
    /// Asks the router to forward the port (UPnP and NAT-PMP).
    pub port_forwarding: bool,
    /// Finds peers through the DHT; a private torrent never does.
    pub dht: bool,
    /// Finds peers on the home network.
    pub local_discovery: bool,
    /// Takes only encrypted connections, both ways: fewer peers.
    pub require_encryption: bool,
    /// A SOCKS5 proxy everything goes through; its password is kept apart, encrypted (`torrents::proxy`).
    pub proxy: Option<TorrentProxy>,
    /// .torrent files saved in a folder, added by themselves (`torrents::folder`).
    pub folder: TorrentFolderSettings,
    /// Magnet links and .torrent files opened with Tsundoku (`torrents::handlers`).
    pub handlers: TorrentHandlers,
    /// Where a torrent downloads until its files are complete, before they move into its folder (`torrents::moving`).
    pub unfinished: TorrentUnfinishedSettings,
    /// When a downloading torrent turns amber or red (`torrents::TorrentHealth`).
    pub health: TorrentHealthSettings,
    /// What happens to a pure-archive torrent's archive files once seeding reaches its limit (or right after
    /// unpacking when seeding is off). Defaults to `AfterUnpacking::Keep`.
    #[serde(default = "default_after_seeding_archives")]
    pub after_seeding_archives: AfterUnpacking,
    /// The torrents' own root folder (Settings → Torrents → Torrent Folder, TSUN-083): where a torrent no rule or
    /// pick places goes, what a relative folder is inside, where Unfinished Torrents is by default and where split
    /// archives seed from. `NotChosen` until the user picks, which the Torrents view asks for.
    pub root: TorrentRoot,
}

fn default_after_seeding_archives() -> AfterUnpacking {
    AfterUnpacking::Keep
}

/// Settings → Torrents → Torrent Folder (TSUN-083 / TSUN-095): the root folder torrents use instead of the download
/// folder. `NotChosen` blocks starting any torrent (auto-start ones wait until a choice is saved); `DownloadFolder`
/// uses the download folder as it is at the time (so it follows a change of it).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", tag = "kind")]
#[ts(export)]
pub enum TorrentRoot {
    #[default]
    NotChosen,
    DownloadFolder,
    /// A full path.
    Folder {
        path: String,
    },
}

impl TorrentRoot {
    /// The folder this root stands for, with the download folder as it is now.
    pub fn resolved(&self, download_folder: &Path) -> PathBuf {
        match self {
            Self::Folder { path } => PathBuf::from(path),
            Self::NotChosen | Self::DownloadFolder => download_folder.to_path_buf(),
        }
    }
}

/// Settings → Torrents → Unfinished Torrents: a torrent downloads into a folder apart and its files move into its own
/// folder once complete, so an app watching that folder (Hydrus's import folder, a media server) never takes half a
/// file. On to start with: by default the folder apart is on the same drive as the torrent's folder, so the move is a
/// rename, instant whatever the size.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct TorrentUnfinishedSettings {
    pub on: bool,
    /// One folder for every torrent, as a full path; `None` for one on each torrent's own drive: Unfinished Torrents in
    /// the download folder, or at the top of another drive (`torrents::moving::unfinished_folder`).
    pub folder: Option<String>,
}

impl Default for TorrentUnfinishedSettings {
    fn default() -> Self {
        Self {
            on: true,
            folder: None,
        }
    }
}

/// Settings → Torrents → Health Colors: a downloading torrent is Slow (amber) once it has downloaded slower than
/// `slow_below` for `slow_for_seconds`, and has No Peers (red) once none has been connected for as long
/// (`torrents::TorrentHealth`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct TorrentHealthSettings {
    /// In bytes a second, above 0.
    #[ts(type = "number")]
    pub slow_below: u64,
    /// From `FEWEST_SLOW_SECONDS` to `MOST_SLOW_SECONDS`.
    pub slow_for_seconds: u32,
}

impl Default for TorrentHealthSettings {
    /// 50 KB/s for a minute.
    fn default() -> Self {
        Self {
            slow_below: 50 * 1024,
            slow_for_seconds: 60,
        }
    }
}

/// How long Health Colors lets a torrent be slow or without peers before it says so, at least and at most, in seconds.
pub const FEWEST_SLOW_SECONDS: u32 = 10;
pub const MOST_SLOW_SECONDS: u32 = 3600;

/// Settings → Torrents' switches that have Windows open magnet links and .torrent files with Tsundoku. Off to start
/// with, since turning one on takes them away from another client.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct TorrentHandlers {
    pub magnet: bool,
    pub torrent_files: bool,
}

/// Settings → Torrents → Add from a Folder: .torrent files saved in a folder (a browser's downloads, say) are added by
/// themselves. Off to start with.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct TorrentFolderSettings {
    pub on: bool,
    /// The folder, as a full path; `None` for the user's Downloads folder.
    pub folder: Option<String>,
    /// Each file goes to the Recycle Bin once its torrent is added; otherwise it stays where it is.
    pub recycle: bool,
}

/// A SOCKS5 proxy for the torrents, as settings.json keeps it: without its password.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TorrentProxy {
    pub host: String,
    pub port: u16,
    /// Empty for none: the proxy is then asked for no sign-in, and no password is kept.
    pub user: String,
}

impl Default for TorrentProxy {
    fn default() -> Self {
        Self {
            host: String::new(),
            port: 1080,
            user: String::new(),
        }
    }
}

impl Default for TorrentSettings {
    /// The plan's starting values, so nobody's torrents behave differently after an update: no speed limits, 3
    /// torrents downloading at once, the engine's own peer limits, the port forwarded, the DHT and local discovery on,
    /// encryption allowed but not required. Since 0.2.74 unfinished torrents download apart, on their folder's drive.
    fn default() -> Self {
        Self {
            port: None,
            seeding: SeedingSettings::default(),
            upload_limit: None,
            download_limit: None,
            downloads_at_once: 3,
            peers_per_torrent: None,
            port_forwarding: true,
            dht: true,
            local_discovery: true,
            require_encryption: false,
            proxy: None,
            folder: TorrentFolderSettings::default(),
            handlers: TorrentHandlers::default(),
            unfinished: TorrentUnfinishedSettings::default(),
            health: TorrentHealthSettings::default(),
            after_seeding_archives: default_after_seeding_archives(),
            root: TorrentRoot::NotChosen,
        }
    }
}

/// The lowest port Settings → Torrents takes: those below are the system's.
pub const LOWEST_TORRENT_PORT: u16 = 1024;

/// The most torrents Settings → Torrents lets download at once.
pub const MOST_TORRENTS_AT_ONCE: u32 = 10;

/// The fewest and the most peers per torrent Settings → Torrents takes: libtorrent needs 2 at least.
pub const FEWEST_PEERS_PER_TORRENT: u32 = 2;
pub const MOST_PEERS_PER_TORRENT: u32 = 1000;

/// A value Settings → Torrents refuses, by the setting's name in `TorrentOptions`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidTorrentSetting(pub &'static str);

impl TorrentSettings {
    /// How many torrents may download at once, with `NO_LIMIT` meaning no cap.
    pub fn most_downloads_at_once(&self) -> usize {
        if self.downloads_at_once == NO_LIMIT {
            usize::MAX
        } else {
            self.downloads_at_once as usize
        }
    }

    /// What Settings → Torrents shows, with the port kept (picked before, `port`), and whether the proxy has a password
    /// kept (never the password). `default_unfinished_folder` is left for the caller, which knows the download folder.
    pub fn options(&self, port: u16, proxy_password: bool) -> TorrentOptions {
        TorrentOptions {
            seeding: self.seeding.clone(),
            upload_limit: self.upload_limit,
            download_limit: self.download_limit,
            downloads_at_once: self.downloads_at_once,
            peers_per_torrent: self.peers_per_torrent,
            port,
            port_forwarding: self.port_forwarding,
            dht: self.dht,
            local_discovery: self.local_discovery,
            require_encryption: self.require_encryption,
            proxy: self.proxy.as_ref().map(|proxy| ProxyOptions {
                host: proxy.host.clone(),
                port: proxy.port,
                user: proxy.user.clone(),
                has_password: proxy_password && !proxy.user.is_empty(),
                password: None,
            }),
            folder: self.folder.clone(),
            handlers: self.handlers,
            unfinished: self.unfinished.clone(),
            health: self.health,
            after_seeding_archives: self.after_seeding_archives,
            root: self.root.clone(),
            default_unfinished_folder: String::new(),
            download_folder: String::new(),
        }
    }

    /// Takes what Settings → Torrents saves: a ratio and a time of at least one hundredth and one minute, a limit of 0
    /// as none. A port below `LOWEST_TORRENT_PORT`, torrents at once, peers per torrent or Health Colors' time out of
    /// their range, or a slow speed of 0, are refused, changing nothing.
    pub fn apply(&mut self, options: TorrentOptions) -> Result<(), InvalidTorrentSetting> {
        if options.port < LOWEST_TORRENT_PORT {
            return Err(InvalidTorrentSetting("port"));
        }
        if options.downloads_at_once != NO_LIMIT
            && !(1..=MOST_TORRENTS_AT_ONCE).contains(&options.downloads_at_once)
        {
            return Err(InvalidTorrentSetting("downloadsAtOnce"));
        }
        if options.peers_per_torrent.is_some_and(|peers| {
            !(FEWEST_PEERS_PER_TORRENT..=MOST_PEERS_PER_TORRENT).contains(&peers)
        }) {
            return Err(InvalidTorrentSetting("peersPerTorrent"));
        }
        if let Some(proxy) = &options.proxy {
            let host = proxy.host.trim();
            if host.is_empty() || host.contains(char::is_whitespace) {
                return Err(InvalidTorrentSetting("proxyHost"));
            }
            if proxy.port == 0 {
                return Err(InvalidTorrentSetting("proxyPort"));
            }
        }
        let folder = options
            .folder
            .folder
            .as_deref()
            .map(str::trim)
            .filter(|folder| !folder.is_empty());
        if folder.is_some_and(|folder| !std::path::Path::new(folder).is_absolute()) {
            return Err(InvalidTorrentSetting("folder"));
        }
        let unfinished = options
            .unfinished
            .folder
            .as_deref()
            .map(str::trim)
            .filter(|folder| !folder.is_empty());
        if unfinished.is_some_and(|folder| !std::path::Path::new(folder).is_absolute()) {
            return Err(InvalidTorrentSetting("unfinished"));
        }
        let root = match options.root {
            TorrentRoot::Folder { path } => {
                let path = path.trim();
                if path.is_empty() || !Path::new(path).is_absolute() {
                    return Err(InvalidTorrentSetting("root"));
                }
                TorrentRoot::Folder {
                    path: path.to_owned(),
                }
            }
            other => other,
        };
        if options.health.slow_below == 0 {
            return Err(InvalidTorrentSetting("slowBelow"));
        }
        if !(FEWEST_SLOW_SECONDS..=MOST_SLOW_SECONDS).contains(&options.health.slow_for_seconds) {
            return Err(InvalidTorrentSetting("slowForSeconds"));
        }
        self.seeding = SeedingSettings {
            until: options.seeding.until,
            ratio_hundredths: options.seeding.ratio_hundredths.max(1),
            minutes: options.seeding.minutes.max(1),
        };
        self.upload_limit = options.upload_limit.filter(|limit| *limit > 0);
        self.download_limit = options.download_limit.filter(|limit| *limit > 0);
        self.downloads_at_once = options.downloads_at_once;
        self.peers_per_torrent = options.peers_per_torrent;
        self.port = Some(options.port);
        self.port_forwarding = options.port_forwarding;
        self.dht = options.dht;
        self.local_discovery = options.local_discovery;
        self.require_encryption = options.require_encryption;
        self.proxy = options.proxy.map(|proxy| TorrentProxy {
            host: proxy.host.trim().to_owned(),
            port: proxy.port,
            user: proxy.user.trim().to_owned(),
        });
        self.folder = TorrentFolderSettings {
            on: options.folder.on,
            folder: folder.map(str::to_owned),
            recycle: options.folder.recycle,
        };
        self.handlers = options.handlers;
        self.unfinished = TorrentUnfinishedSettings {
            on: options.unfinished.on,
            folder: unfinished.map(str::to_owned),
        };
        self.health = options.health;
        self.after_seeding_archives = options.after_seeding_archives;
        self.root = root;
        Ok(())
    }
}

/// Settings → Torrents, as the UI reads and saves it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TorrentOptions {
    pub seeding: SeedingSettings,
    /// In bytes a second, for every torrent together; `None` for no limit.
    #[ts(type = "number | null")]
    pub upload_limit: Option<u64>,
    #[ts(type = "number | null")]
    pub download_limit: Option<u64>,
    /// From 1 to `MOST_TORRENTS_AT_ONCE`, or `NO_LIMIT` for unlimited.
    pub downloads_at_once: u32,
    /// From `FEWEST_PEERS_PER_TORRENT` to `MOST_PEERS_PER_TORRENT`; `None` for the engine's own.
    pub peers_per_torrent: Option<u32>,
    /// The port peers reach the engine on, from `LOWEST_TORRENT_PORT` to 65535.
    pub port: u16,
    pub port_forwarding: bool,
    pub dht: bool,
    pub local_discovery: bool,
    pub require_encryption: bool,
    /// A SOCKS5 proxy everything goes through; `None` for none.
    pub proxy: Option<ProxyOptions>,
    /// .torrent files saved in a folder, added by themselves; a folder that isn't a full path is refused.
    pub folder: TorrentFolderSettings,
    /// Magnet links and .torrent files opened with Tsundoku.
    pub handlers: TorrentHandlers,
    /// Where torrents download until finished; a folder that isn't a full path is refused.
    pub unfinished: TorrentUnfinishedSettings,
    /// When a downloading torrent turns amber or red.
    pub health: TorrentHealthSettings,
    /// What happens to a pure-archive torrent's archive files once seeding reaches its limit (or right after
    /// unpacking when seeding is off).
    #[serde(default = "default_after_seeding_archives")]
    pub after_seeding_archives: AfterUnpacking,
    /// Read: the folder apart a torrent bound for the download folder's drive downloads into while no folder is
    /// picked. Ignored when saved.
    #[serde(default)]
    pub default_unfinished_folder: String,
    /// The torrents' root folder; a `Folder` that isn't a full path is refused. Missing (`NotChosen`) from a UI before
    /// 0.2.169.
    #[serde(default)]
    pub root: TorrentRoot,
    /// Read: the download folder as it is now, which `NotChosen` and `DownloadFolder` stand for. Ignored when saved.
    #[serde(default)]
    pub download_folder: String,
}

/// Settings → Torrents' proxy, as the UI reads and saves it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProxyOptions {
    pub host: String,
    /// From 1 to 65535.
    pub port: u16,
    /// Empty for none.
    pub user: String,
    /// Read: whether a password is kept. The UI never gets the password itself.
    #[serde(default)]
    pub has_password: bool,
    /// Saved: a new password, empty for none; `None` keeps the one kept. Always `None` when read.
    #[serde(default)]
    pub password: Option<String>,
}

/// When a torrent whose files are complete stops sharing them. A change applies to the torrents seeding now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct SeedingSettings {
    pub until: SeedUntil,
    /// The ratio it stops at, what it uploaded over the size of its files, in hundredths: 100 for 1.00.
    pub ratio_hundredths: u32,
    /// How long it seeds at most, in minutes, counted only while it seeds.
    pub minutes: u32,
}

impl Default for SeedingSettings {
    /// The plan's starting values, which Fuzen agreed to: a ratio of 1.0 or 24 hours, whichever comes first.
    fn default() -> Self {
        Self {
            until: SeedUntil::RatioOrTime,
            ratio_hundredths: 100,
            minutes: 24 * 60,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SeedUntil {
    /// Until it reaches the ratio, or has seeded for the time, whichever comes first.
    #[default]
    RatioOrTime,
    /// Until it's stopped by hand.
    Stopped,
    /// Not at all: it stops as soon as its files are complete. While downloading, it still shares what it has, as
    /// every torrent does.
    NotAtAll,
}

impl Settings {
    /// Reads `settings.json`. A file from before folder rules (0.1.10 and older) gets a rule for posts in the posts
    /// folder it chose, if it chose one, below the catch-all. Rules from before 0.1.86, where the first matching rule
    /// decided and the catch-all was last, are reversed, so the last one decides what the first did. The catch-all is
    /// put first, and the posts rule before 0.1.30 becomes it. Pacing from before 0.1.147 is carried over
    /// (`SitePacing::carried_over`). A backup's settings are read the same way.
    pub(crate) fn from_json(contents: &[u8]) -> Option<Self> {
        let mut settings: Self = serde_json::from_slice(contents).ok()?;
        if let Ok(before) = serde_json::from_slice::<BeforePacing>(contents)
            && before.downloads.pacing.is_none()
        {
            settings.downloads.pacing = SitePacing::carried_over(&before.downloads);
        }
        let earlier: BeforeRules = serde_json::from_slice(contents).unwrap_or_default();
        if earlier.rules.is_none()
            && let Some(posts_folder) = earlier
                .downloads
                .posts_folder
                .as_deref()
                .map(str::trim)
                .filter(|folder| !folder.is_empty())
        {
            settings.rules.list = vec![catch_all_rule(), posts_folder_rule(posts_folder)];
            settings.rules.last_wins = true;
            settings.rules.browser_starter_added = false;
        }
        if !settings.rules.last_wins {
            settings.rules.list.reverse();
            settings.rules.last_wins = true;
        }
        settings.rules.list = with_catch_all_first(std::mem::take(&mut settings.rules.list))
            .into_iter()
            .map(FolderRule::with_kinds_split)
            .collect();
        crate::rules::migrate_small_browser_starter(&mut settings.rules.list);
        settings.rules.skip_clipboard =
            std::mem::take(&mut settings.rules.skip_clipboard).with_kinds_split();
        settings.rules.leave_browser =
            std::mem::take(&mut settings.rules.leave_browser).with_kinds_split();
        settings.file_types = FileTypeList::read(std::mem::take(&mut settings.file_types.0));
        settings.downloads.pixiv_banned_tags =
            crate::pixiv_tags::normalize(std::mem::take(&mut settings.downloads.pixiv_banned_tags));
        // Pixiv's pace as every paced site started before Pixiv could be read takes Pixiv's own, once: a copy that
        // ran this version or a later one keeps what's saved.
        if settings.downloads.pacing.pixiv == SitePace::default()
            && !ran_since(settings.last_run_version.as_deref(), PIXIV_PACE_SINCE)
        {
            settings.downloads.pacing.pixiv = SitePace::PIXIV;
        }
        // Disabled starter rule for small browser downloads: added once on first upgrade from before 0.2.112, never
        // re-added if deleted afterwards.
        if !settings.rules.browser_starter_added {
            settings.rules.browser_starter_added = true;
            if !ran_since(
                settings.last_run_version.as_deref(),
                BROWSER_STARTER_RULE_SINCE,
            ) && !settings
                .rules
                .list
                .iter()
                .any(|rule| rule.id == SMALL_BROWSER_RULE_ID)
            {
                let insert_at = settings
                    .rules
                    .list
                    .iter()
                    .position(|rule| rule.manual)
                    .unwrap_or(settings.rules.list.len());
                settings
                    .rules
                    .list
                    .insert(insert_at, small_browser_downloads_rule());
            }
        }
        settings.downloads.double_click = settings.downloads.double_click.normalized();
        if !ran_since(
            settings.last_run_version.as_deref(),
            REMOVED_BEFORE_FOLDED_SINCE,
        ) && settings.last_run_version.is_some()
            && !settings
                .folded_headers
                .pending
                .iter()
                .any(|key| key == REMOVED_BEFORE_HEADER_KEY)
        {
            settings
                .folded_headers
                .pending
                .push(REMOVED_BEFORE_HEADER_KEY.to_owned());
            settings.folded_headers = std::mem::take(&mut settings.folded_headers).normalized();
        }
        if settings.last_run_version.is_some()
            && !ran_since(settings.last_run_version.as_deref(), DORMANT_FOLDED_SINCE)
        {
            settings
                .folded_headers
                .watched
                .push(DORMANT_HEADER_KEY.to_owned());
            settings.folded_headers = std::mem::take(&mut settings.folded_headers).normalized();
        }
        if let Ok(before) = serde_json::from_slice::<BeforeSiteCookieSources>(contents) {
            for (site, container) in before.downloads.site_containers {
                if let Some(key) = browsers::normalize_site_key(&site)
                    && let Some(source) = CookieSource::from_container(Some(&container))
                {
                    settings
                        .downloads
                        .site_cookie_sources
                        .entry(key)
                        .or_insert(source);
                }
            }
        }
        settings.downloads.site_cookie_sources = browsers::normalize_site_cookie_sources(
            std::mem::take(&mut settings.downloads.site_cookie_sources),
        );
        if let Ok(BeforeBackdrops {
            appearance:
                AppearanceBeforeBackdrops {
                    backdrops: None,
                    backdrop: Some(backdrop),
                },
        }) = serde_json::from_slice(contents)
        {
            settings.appearance.backdrops = BackdropChoices::both(match backdrop.as_str() {
                "mica" => WindowBackdrop::Mica,
                "translucent" => WindowBackdrop::Acrylic,
                _ => WindowBackdrop::Solid,
            });
        }
        if !settings
            .presets
            .list
            .iter()
            .any(|preset| preset.id == crate::presets::ASK_PRESET_ID)
        {
            settings
                .presets
                .list
                .push(crate::presets::ask_every_time_preset());
        }
        Some(settings)
    }
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct BeforeSiteCookieSources {
    downloads: DownloadsBeforeSiteCookieSources,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct DownloadsBeforeSiteCookieSources {
    site_containers: HashMap<String, String>,
}

/// The version Pixiv's pace started with `SitePace::PIXIV`.
const PIXIV_PACE_SINCE: (u32, u32, u32) = (0, 2, 18);
/// The version that introduced the disabled starter rule for small browser downloads.
const BROWSER_STARTER_RULE_SINCE: (u32, u32, u32) = (0, 2, 112);
/// The version that introduced the `Removed Before` status group collapsed by default in Pending (`TSUN-114`).
const REMOVED_BEFORE_FOLDED_SINCE: (u32, u32, u32) = (0, 2, 196);

/// The version that introduced the Dormant group, collapsed to start with, in Feeds (`TSUN-206`).
const DORMANT_FOLDED_SINCE: (u32, u32, u32) = (0, 3, 48);

/// Whether the version that ran last (`Settings::last_run_version`) is `version` or a later one.
fn ran_since(last_run: Option<&str>, version: (u32, u32, u32)) -> bool {
    let Some(last_run) = last_run else {
        return false;
    };
    let mut parts = last_run
        .split('.')
        .map(|part| part.trim().parse::<u32>().ok());
    match (
        parts.next().flatten(),
        parts.next().flatten(),
        parts.next().flatten(),
    ) {
        (Some(major), Some(minor), Some(patch)) => (major, minor, patch) >= version,
        _ => false,
    }
}

/// What `settings.json` held before folder rules, to carry the posts folder over into a rule.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct BeforeRules {
    rules: Option<serde::de::IgnoredAny>,
    downloads: DownloadsBeforeRules,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct DownloadsBeforeRules {
    posts_folder: Option<String>,
}

/// What `settings.json` held before each theme had its own backdrop (0.3.46): one for both, which both start with.
#[derive(Default, Deserialize)]
#[serde(default)]
struct BeforeBackdrops {
    appearance: AppearanceBeforeBackdrops,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct AppearanceBeforeBackdrops {
    backdrops: Option<serde::de::IgnoredAny>,
    backdrop: Option<String>,
}

/// What `settings.json` held before per-site pacing (0.1.147), to carry the pauses over.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct BeforePacing {
    downloads: DownloadsBeforePacing,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct DownloadsBeforePacing {
    pacing: Option<serde::de::IgnoredAny>,
    /// Instagram's pause.
    post_pause: Option<PauseRange>,
    site_pauses: SitePausesBeforePacing,
}

/// The other paced sites' pauses, each `None` for none.
#[derive(Default, Deserialize)]
#[serde(default)]
struct SitePausesBeforePacing {
    x: Option<PauseRange>,
    pixiv: Option<PauseRange>,
    tumblr: Option<PauseRange>,
}

/// How links get added besides pasting them. Settings → Adding Links edits it; the watcher and the shortcut start
/// Desktop notification delivery style (`Settings → Notifications`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum DesktopNotificationMode {
    #[default]
    Custom,
    Native,
    Off,
}

/// Screen corner anchoring the custom stacking notification overlay.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum NotificationCorner {
    #[default]
    Br,
    Tr,
    Bl,
    Tl,
}

fn default_true() -> bool {
    true
}

/// off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct AddingSettings {
    /// Links copied in any app go to the pending links (`pending::watcher`) while Tsundoku runs.
    pub watch_clipboard: bool,
    /// Copied links start downloading once read, with the default preset, instead of waiting to be started. Links
    /// added with the clipboard shortcut too.
    pub download_right_away: bool,
    /// A shortcut that adds the links on the clipboard from any app, if one is picked.
    pub clipboard_shortcut: Option<ClipboardShortcut>,
    /// Windows notifications while the window isn't in front: for each copied link added or started, for what the
    /// shortcut adds, and for the tray's Start All Pending.
    pub notify: bool,
    /// A Windows notification while the window isn't in front when a download fails; several failing together are one.
    pub notify_failures: bool,
    /// A Windows notification while the window isn't in front when every download started has ended
    /// (`downloads::run`).
    pub notify_finished: bool,
    /// Pages of the sites `click_n_load::SENDERS` lists can send a folder's links to Pending with their Click'n'Load
    /// button, through a receiver on this PC only. Off unless turned on, and in settings saved before it existed.
    pub click_n_load: bool,
    /// A channel's, playlist's or account's picker opens over the whole window (View in Full Page) when it's opened in
    /// Pending, since picking is what comes next. On unless turned off, and in settings saved before it existed.
    pub pick_in_full_page: bool,
    /// Legacy alias synced to `desktop_notification_mode == DesktopNotificationMode::Custom` for browser extensions.
    pub custom_notifications: bool,
    /// Desktop notification delivery style (`custom`, `native`, or `off`).
    pub desktop_notification_mode: DesktopNotificationMode,
    /// Corner where the custom stacking desktop overlay anchors.
    pub notification_corner: NotificationCorner,
    /// Show the 2 px countdown rail on timed toast cards.
    #[serde(default = "default_true")]
    pub notification_show_countdown: bool,
    /// Play a subtle Web Audio chime when a toast appears.
    pub notification_sound: bool,
    /// Show the title-bar Notifications bell and keep missed/in-app alert history.
    #[serde(default = "default_true")]
    pub notification_keep_history: bool,
    /// Automatically pre-fetch the initial page of newly added Needs Attention profiles (`TSUN-011`). Off by default.
    pub prefetch_profiles: bool,
}

impl Default for AddingSettings {
    fn default() -> Self {
        Self {
            watch_clipboard: false,
            download_right_away: false,
            clipboard_shortcut: None,
            notify: true,
            notify_failures: true,
            notify_finished: true,
            click_n_load: false,
            pick_in_full_page: true,
            custom_notifications: true,
            desktop_notification_mode: DesktopNotificationMode::Custom,
            notification_corner: NotificationCorner::Br,
            notification_show_countdown: true,
            notification_sound: false,
            notification_keep_history: true,
            prefetch_profiles: false,
        }
    }
}

/// The keys of the clipboard shortcut, from a few that Windows and common apps leave free.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ClipboardShortcut {
    CtrlAltD,
    CtrlShiftD,
    CtrlAltV,
    AltShiftD,
}

impl ClipboardShortcut {
    /// The keys as Tauri's global shortcuts read them, and as the UI shows them.
    pub fn keys(self) -> &'static str {
        match self {
            Self::CtrlAltD => "Ctrl+Alt+D",
            Self::CtrlShiftD => "Ctrl+Shift+D",
            Self::CtrlAltV => "Ctrl+Alt+V",
            Self::AltShiftD => "Alt+Shift+D",
        }
    }
}

/// What Tsundoku does when its window closes and when Windows starts. Settings → Running in the Background edits it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct BackgroundSettings {
    /// Closing the window hides it and keeps Tsundoku running in the tray, so downloads and the clipboard watcher go
    /// on. Quit in the tray's menu ends it.
    pub keep_in_tray: bool,
    /// Tsundoku starts when the user signs in to Windows: in the tray when `keep_in_tray` is on, else with its window.
    pub start_with_windows: bool,
}

/// Default minimum check interval (hours) for Adaptive (`Auto`) Feed scheduling.
pub const DEFAULT_AUTO_MIN_HOURS: u32 = 1;
/// Default maximum check interval cap (hours) for Adaptive (`Auto`) Feed scheduling (7 days).
pub const DEFAULT_AUTO_MAX_HOURS: u32 = 168;
/// Upper bound (hours) for manual intervals and adaptive caps (30 days).
pub const MAX_SCHEDULE_HOURS: u32 = 720;

/// Fixed interval or daily local-clock schedule used by `Manual` Feed check timers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum ManualCheckSchedule {
    /// Check overdue sources every `hours` hours (`1..=MAX_SCHEDULE_HOURS`).
    Every { hours: u32 },
    /// Check once a day at local clock time (`hour`: 0..=23, `minute`: 0..=59).
    Daily { hour: u8, minute: u8 },
}

impl ManualCheckSchedule {
    /// Normalizes interval and clock bounds.
    pub fn checked(self) -> Self {
        match self {
            Self::Every { hours } => Self::Every {
                hours: hours.clamp(1, MAX_SCHEDULE_HOURS),
            },
            Self::Daily { hour, minute } => Self::Daily {
                hour: hour.min(23),
                minute: minute.min(59),
            },
        }
    }
}

/// Optional maximum-interval cap override for a single Feed source running in `Auto` mode.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum AutoCapOverride {
    /// Inherit the global `Auto` cap (or `DEFAULT_AUTO_MAX_HOURS` when global is not `Auto`).
    #[default]
    Global,
    /// Cap adaptive intervals at `hours` hours (`1..=MAX_SCHEDULE_HOURS`).
    Hours { hours: u32 },
    /// Remove the upper cap (still snaps up to `MAX_SCHEDULE_HOURS`).
    NoCap,
}

impl AutoCapOverride {
    pub fn checked(self) -> Self {
        match self {
            Self::Global => Self::Global,
            Self::Hours { hours } => Self::Hours {
                hours: hours.clamp(1, MAX_SCHEDULE_HOURS),
            },
            Self::NoCap => Self::NoCap,
        }
    }
}

/// Per-source automatic check schedule override (`watched_sources.schedule`, `None` = Follow Global).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum SourceScheduleOverride {
    Auto {
        #[serde(default)]
        cap: AutoCapOverride,
    },
    Manual {
        schedule: ManualCheckSchedule,
    },
    Off,
}

impl SourceScheduleOverride {
    pub fn is_enabled(self) -> bool {
        !matches!(self, Self::Off)
    }

    pub fn checked(self) -> Self {
        match self {
            Self::Auto { cap } => Self::Auto { cap: cap.checked() },
            Self::Manual { schedule } => Self::Manual {
                schedule: schedule.checked(),
            },
            Self::Off => Self::Off,
        }
    }
}

/// How often Tsundoku checks watched sources automatically at the global level.
/// Deserializes both the unified `off` / `auto` / `manual` shape and legacy `every` / `daily` entries cleanly.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum WatchedSchedule {
    #[default]
    Off,
    /// Adaptive cadence derived from recent post gaps, clamped within `[min_hours, max_hours]`.
    #[serde(rename_all = "camelCase")]
    #[ts(rename_all = "camelCase")]
    Auto {
        min_hours: u32,
        max_hours: Option<u32>,
    },
    /// Fixed interval or daily local-clock time.
    Manual { schedule: ManualCheckSchedule },
}

impl<'de> Deserialize<'de> for WatchedSchedule {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(tag = "kind", rename_all = "camelCase")]
        enum Wire {
            Off,
            Auto {
                #[serde(
                    default = "default_auto_min_hours",
                    rename = "minHours",
                    alias = "min_hours"
                )]
                min_hours: u32,
                #[serde(
                    default = "default_auto_max_hours",
                    rename = "maxHours",
                    alias = "max_hours"
                )]
                max_hours: Option<u32>,
            },
            Manual {
                schedule: ManualCheckSchedule,
            },
            // Legacy pre-0.2.230 formats migrated transparently into `Manual`.
            Every {
                hours: u32,
            },
            Daily {
                hour: u8,
                minute: u8,
            },
        }

        fn default_auto_min_hours() -> u32 {
            DEFAULT_AUTO_MIN_HOURS
        }
        fn default_auto_max_hours() -> Option<u32> {
            Some(DEFAULT_AUTO_MAX_HOURS)
        }

        let wire = Wire::deserialize(deserializer)?;
        Ok(match wire {
            Wire::Off => Self::Off,
            Wire::Auto {
                min_hours,
                max_hours,
            } => Self::Auto {
                min_hours,
                max_hours,
            },
            Wire::Manual { schedule } => Self::Manual { schedule },
            Wire::Every { hours } => Self::Manual {
                schedule: ManualCheckSchedule::Every { hours },
            },
            Wire::Daily { hour, minute } => Self::Manual {
                schedule: ManualCheckSchedule::Daily { hour, minute },
            },
        }
        .checked())
    }
}

impl WatchedSchedule {
    /// Whether global automatic scheduled checks are enabled.
    pub fn is_enabled(self) -> bool {
        !matches!(self, Self::Off)
    }

    /// Normalizes interval, floor/cap, and clock bounds.
    pub fn checked(self) -> Self {
        match self {
            Self::Off => Self::Off,
            Self::Auto {
                min_hours,
                max_hours,
            } => {
                let min = min_hours.clamp(1, MAX_SCHEDULE_HOURS);
                Self::Auto {
                    min_hours: min,
                    max_hours: max_hours.map(|hours| hours.clamp(min, MAX_SCHEDULE_HOURS)),
                }
            }
            Self::Manual { schedule } => Self::Manual {
                schedule: schedule.checked(),
            },
        }
    }
}

/// What every watched source does unless it was given its own choice (Edit). Settings → Watched edits it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct WatchedSettings {
    /// Whether what a check finds starts ticked, to untick what isn't wanted, or unticked, to tick what is.
    pub new_items_start: NewItemsStart,
    /// Global schedule for automatic Watched checks.
    pub schedule: WatchedSchedule,
    /// Whether scheduled runs show one summary notification when they find new items while the window isn't in front.
    pub notify_new: bool,
    /// Whether what a check finds shows only once the whole check ends, rather than source by source.
    pub show_new_once_checked: bool,
    /// How many days without anything new make a source dormant, or `None` for never.
    pub dormant_after_days: Option<u32>,
    /// Sites whose watched sources are bulk-disabled (`site_name` normalized lowercase), independent of each
    /// source's own `disabled` flag.
    pub disabled_sites: Vec<String>,
}

/// Half a year without anything new makes a source dormant to start with.
pub const DEFAULT_DORMANT_AFTER_DAYS: u32 = 180;

impl Default for WatchedSettings {
    fn default() -> Self {
        Self {
            new_items_start: NewItemsStart::default(),
            schedule: WatchedSchedule::Off,
            notify_new: true,
            show_new_once_checked: true,
            dormant_after_days: Some(DEFAULT_DORMANT_AFTER_DAYS),
            disabled_sites: Vec::new(),
        }
    }
}

impl WatchedSettings {
    /// Returns the settings with bounded schedule parameters and normalized `disabled_sites`.
    pub fn checked(mut self) -> Self {
        self.schedule = self.schedule.checked();
        self.dormant_after_days = self.dormant_after_days.map(|days| days.max(1));
        let mut normalized: Vec<String> = self
            .disabled_sites
            .into_iter()
            .map(|site| site.trim().to_ascii_lowercase())
            .filter(|site| !site.is_empty())
            .collect();
        normalized.sort();
        normalized.dedup();
        self.disabled_sites = normalized;
        self
    }

    /// Whether `site_name` is disabled at the site level (case-insensitive).
    pub fn is_site_disabled(&self, site_name: &str) -> bool {
        let key = site_name.trim().to_ascii_lowercase();
        !key.is_empty() && self.disabled_sites.iter().any(|each| each == &key)
    }
}

/// Height of border-hugging progress bars across cards, rows, and tiles (`--progress-bar-height`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ProgressBarHeight {
    #[default]
    Normal,
    Medium,
    Tall,
}

/// How Tsundoku looks. Settings → Appearance edits it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct AppearanceSettings {
    /// Light or dark, or whichever Windows uses. The window (its title bar and backdrop) and the UI's colors both
    /// follow it.
    pub theme: Theme,
    /// What shows behind the window, and how clearly: one choice for the dark theme and one for the light.
    pub backdrops: BackdropChoices,
    /// The color of primary buttons, selections, progress bars and links.
    pub accent: Accent,
    /// The color picked for `Accent::Custom`, as `#rrggbb`, kept when another accent is picked. The UI works out its
    /// shades for light and dark.
    pub custom_accent: String,
    /// Height of border-hugging progress bars across cards, rows, and tiles.
    pub progress_bar_height: ProgressBarHeight,
    /// Whether the sidebar is folded to a narrow strip, its chapters hidden and the add bar's buttons as icons alone.
    /// Its Collapse Sidebar and Expand Sidebar buttons change it.
    pub sidebar_collapsed: bool,
    /// Above this many items, animated grouped views (Pending, Downloads, Torrents) switch from animated sections to
    /// virtual scrolling. `0` always virtualizes.
    pub virtualize_above: u32,
    /// Show the size of the items together after the counts of Downloads, Pending, Torrents and All New Items, and of
    /// their headings (Settings → Interface & Behavior).
    pub show_size_totals: bool,
}

/// Ai-iro's fill, what the custom accent starts as.
pub const DEFAULT_CUSTOM_ACCENT: &str = "#165e83";

/// How many items Pending, Downloads and Torrents render with animated groups before switching to virtual scrolling.
pub const DEFAULT_VIRTUALIZE_ABOVE: u32 = 300;

/// Maximum threshold accepted for `AppearanceSettings::virtualize_above`.
pub const MAX_VIRTUALIZE_ABOVE: u32 = 5_000;

impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            theme: Theme::default(),
            backdrops: BackdropChoices::default(),
            accent: Accent::default(),
            custom_accent: DEFAULT_CUSTOM_ACCENT.to_owned(),
            progress_bar_height: ProgressBarHeight::default(),
            sidebar_collapsed: false,
            virtualize_above: DEFAULT_VIRTUALIZE_ABOVE,
            show_size_totals: true,
        }
    }
}

impl AppearanceSettings {
    /// The settings with a custom accent that's a `#rrggbb` color, in lowercase, else the one it starts as, and the
    /// virtualization threshold clamped to `0..=MAX_VIRTUALIZE_ABOVE`.
    pub fn checked(mut self) -> Self {
        let color = self.custom_accent.trim().to_ascii_lowercase();
        let valid = color.len() == 7
            && color.starts_with('#')
            && color[1..].chars().all(|digit| digit.is_ascii_hexdigit());
        self.custom_accent = if valid {
            color
        } else {
            DEFAULT_CUSTOM_ACCENT.to_owned()
        };
        self.virtualize_above = self.virtualize_above.min(MAX_VIRTUALIZE_ABOVE);
        for choice in [&mut self.backdrops.dark, &mut self.backdrops.light] {
            choice.strength = choice.strength.min(100);
        }
        self
    }
}

/// Settings → Appearance's accent colors, each with a shade for light and one for dark (`index.css`, `data-accent`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Accent {
    /// Ai-iro, Japanese indigo: the one Tsundoku ships with.
    #[default]
    Indigo,
    Teal,
    Green,
    Amber,
    Rose,
    Purple,
    /// The color in `AppearanceSettings::custom_accent`.
    Custom,
}

/// Whether Tsundoku is light or dark.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Theme {
    /// Whichever Windows uses for apps, following it when it changes.
    #[default]
    Auto,
    Light,
    Dark,
}

/// What shows behind the main window, by the names Fuzen-Kit's backdrop plugin and picker use.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum WindowBackdrop {
    /// The theme's flat background.
    #[default]
    Solid,
    /// The wallpaper, heavily blurred (Windows 11).
    Mica,
    /// The wallpaper with a stronger tint (Windows 11 22H2).
    MicaAlt,
    /// What's behind the window, blurred.
    Acrylic,
}

/// Transparency Strength to start with, as Fuzen-Kit's `DEFAULT_BACKDROP_STRENGTH`.
pub const DEFAULT_BACKDROP_STRENGTH: u8 = 80;

/// What one theme shows behind the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct BackdropChoice {
    pub backdrop: WindowBackdrop,
    /// Transparency Strength, in percent: 0 is nearly solid.
    pub strength: u8,
}

impl Default for BackdropChoice {
    fn default() -> Self {
        Self {
            backdrop: WindowBackdrop::default(),
            strength: DEFAULT_BACKDROP_STRENGTH,
        }
    }
}

/// What each theme shows behind the window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct BackdropChoices {
    pub dark: BackdropChoice,
    pub light: BackdropChoice,
}

impl BackdropChoices {
    /// The same backdrop for both themes, at the strength they start with.
    pub fn both(backdrop: WindowBackdrop) -> Self {
        let choice = BackdropChoice {
            backdrop,
            ..BackdropChoice::default()
        };
        Self {
            dark: choice,
            light: choice,
        }
    }
}

/// What happens when double-clicking a completed download, torrent, or individual file.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum DoubleClickAction {
    #[default]
    InApp,
    System,
    Folder,
}

/// Global and per-family double-click routing plus executable launch confirmation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct DoubleClickSettings {
    pub global: DoubleClickAction,
    pub images: Option<DoubleClickAction>,
    pub videos: Option<DoubleClickAction>,
    pub audio: Option<DoubleClickAction>,
    pub documents: Option<DoubleClickAction>,
    pub text_and_code: Option<DoubleClickAction>,
    pub archives: Option<DoubleClickAction>,
    pub executables: Option<DoubleClickAction>,
    pub confirm_launch_executables: bool,
}

impl Default for DoubleClickSettings {
    fn default() -> Self {
        Self {
            global: DoubleClickAction::InApp,
            images: None,
            videos: None,
            audio: None,
            documents: None,
            text_and_code: None,
            archives: None,
            executables: Some(DoubleClickAction::System),
            confirm_launch_executables: false,
        }
    }
}

impl DoubleClickSettings {
    /// Executables are either launched (`System`, the default) or shown in their folder (`Folder`); they never inherit
    /// the global action, which can't preview them. Settings saved before 0.3.6 left them inheriting (`None`), which
    /// opened their folder under In-App and made Confirm Before Launching Executables unreachable, so that untouched
    /// default also drops the confirmation; one who had chosen System keeps theirs.
    pub fn normalized(mut self) -> Self {
        match self.executables {
            None => {
                if self.global == DoubleClickAction::InApp {
                    self.confirm_launch_executables = false;
                }
                self.executables = Some(DoubleClickAction::System);
            }
            Some(DoubleClickAction::InApp) => self.executables = Some(DoubleClickAction::System),
            Some(_) => {}
        }
        self
    }
}

/// How downloads run. Settings → Downloads edits it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct DownloadSettings {
    /// Where downloads go when no rule matches and their preset has no folder of its own, or `None` for a Tsundoku
    /// folder in Downloads (`default_download_folder`). A rule's folder that isn't a full path is inside it.
    pub folder: Option<String>,
    /// How many downloads run at the same time: 1 to `downloads::MAX_AT_ONCE`, or `NO_LIMIT` for as many as are
    /// waiting (Unlimited), which a version before 0.2.23 runs one at a time.
    pub at_once: u32,
    /// How many downloads from one site (`sites::site_of`) run at the same time: 1 to `downloads::MAX_AT_ONCE`, or
    /// `NO_LIMIT`, as in settings saved before 0.2.23. A site Settings → Pacing paces keeps its own (`SitePace::at_once`).
    pub site_at_once: u32,
    /// yt-dlp's `--limit-rate`, such as "2M", or `None` for no limit.
    pub rate_limit: Option<String>,
    /// Where yt-dlp and gallery-dl read cookies from, for links that need a signed-in account: `Automatic` finds
    /// the browser profile signed in to the link's site (`browsers::cookies_for`), a browser its profile, `None`
    /// none at all.
    pub cookies_browser: Option<CookiesBrowser>,
    /// Optional per-site cookie source overrides (`site_key -> CookieSource`), overriding automatic selection
    /// unless a matching Folder Rule or explicit link/Feed choice sets its own Cookie Source.
    #[serde(default)]
    pub site_cookie_sources: HashMap<String, CookieSource>,
    /// How the files of a post are named, with placeholders such as `{account}` and `{number}` (`post_names`).
    /// The extension is added to it.
    pub post_file_name: String,
    /// For each site that limits how fast it's read (`PacedSite`), how many of its downloads run at once and the pause
    /// before each file of its posts, so the account isn't blocked (Settings → Pacing). Missing in settings saved
    /// before 0.1.147, which `Settings::from_json` carries `postPause` and `sitePauses` over from.
    pub pacing: SitePacing,
    /// The most files from that site (Instagram) downloaded in an hour, or `None` for no limit: once the past hour
    /// holds this many, its next download waits (`site_limits::hourly_limit_end`).
    pub hourly_file_limit: Option<u32>,
    /// Unpacking the archives downloads bring (Settings → Archives).
    pub unpack: UnpackSettings,
    /// Save Past Passwords (Settings → Passwords): a password that opens a link or an archive is kept, apart from the
    /// list (`UnpackSettings::passwords`), and tried by itself after it (`passwords::known`). Off unless turned on, and
    /// in settings saved before 0.2.6.
    pub save_past_passwords: bool,
    /// Double-click routing (Settings → General → Interface & Behavior): defaults to `InApp` with per-family
    /// overrides and confirmation before launching executables in Windows.
    #[serde(default)]
    pub double_click: DoubleClickSettings,
    /// Automatically remove strictly empty subfolders inside Tsundoku's chosen download folder (`folder_cleanup`).
    /// Opt-in (`false` by default).
    #[serde(default)]
    pub clean_up_empty_folders: bool,
    /// Preferred Hosts: the domains (`mirrors::MirrorHost`) a file on several hosts is taken from first, in order.
    /// Empty by default, for the usual order (`mirrors::host_rank`).
    #[serde(default)]
    pub preferred_mirror_hosts: Vec<String>,
    /// Pixiv banned tags (Settings → Downloads → Posts of Images): Pixiv artworks and novels carrying any matching
    /// tag (case-insensitive exact match on Japanese or English name, with optional `*` wildcards) are dropped from
    /// Feeds, Watch Clipboard, dropped files, and Click'n'Load/post links, and auto-discarded in the Picker.
    #[serde(default)]
    pub pixiv_banned_tags: Vec<String>,
}

/// Unpacking the zip, 7z and rar archives downloads bring, beside them (`unpack`). Settings → Archives edits it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct UnpackSettings {
    pub enabled: bool,
    /// Where what an archive holds goes. Missing in settings saved before 0.1.136, which unpacked as `Smart` does.
    pub place: UnpackPlace,
    /// What happens to an archive once unpacked.
    pub after: AfterUnpacking,
    /// Settings → Passwords' list, tried in order on an archive or a link that needs a password, before the ones used
    /// before (`passwords::known`): no blank one, none twice. Kept here, where it was while it was only for archives.
    pub passwords: Vec<String>,
    /// Automatically inspect direct HTTP `.zip` archives supporting byte ranges via HTTP `Range` (`TSUN-130`). Off by
    /// default so existing `.zip` downloads behave unchanged unless opted in globally or via a rule.
    #[serde(default)]
    pub inspect_remote_zip: bool,
}

impl Default for UnpackSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            place: UnpackPlace::Smart,
            after: AfterUnpacking::RecycleBin,
            passwords: Vec::new(),
            inspect_remote_zip: false,
        }
    }
}

impl UnpackSettings {
    /// The passwords as they're tried: trimmed of the line breaks around them (not of spaces, which a password may
    /// hold), without blank ones or one twice.
    pub fn normalized_passwords(passwords: Vec<String>) -> Vec<String> {
        let mut kept: Vec<String> = Vec::new();
        for password in passwords {
            let password = password.trim_matches(['\r', '\n']).to_owned();
            if !password.trim().is_empty() && !kept.contains(&password) {
                kept.push(password);
            }
        }
        kept
    }
}

/// Where what an archive holds goes, in the archive's folder (`unpack::files::put_beside`). A name already taken
/// gets " (2)", " (3)"…
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum UnpackPlace {
    /// Its one file or folder as it is, several in a folder named after the archive: never a folder in a folder, never
    /// a pile of loose files.
    #[default]
    Smart,
    /// Always in a folder named after the archive, even its one file.
    ArchiveFolder,
    /// Always as it is, beside the archive: several files stay loose.
    InPlace,
}

/// What happens to an archive's parts once what it holds is beside them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum AfterUnpacking {
    Keep,
    /// Where they can be put back from.
    RecycleBin,
    Delete,
}

impl Default for DownloadSettings {
    fn default() -> Self {
        Self {
            folder: None,
            at_once: 2,
            site_at_once: NO_LIMIT,
            rate_limit: None,
            cookies_browser: Some(CookiesBrowser::Automatic),
            site_cookie_sources: HashMap::new(),
            post_file_name: post_names::DEFAULT_POST_FILE_NAME.to_owned(),
            pacing: SitePacing::default(),
            hourly_file_limit: None,
            unpack: UnpackSettings::default(),
            save_past_passwords: false,
            double_click: DoubleClickSettings::default(),
            clean_up_empty_folders: false,
            preferred_mirror_hosts: Vec::new(),
            pixiv_banned_tags: Vec::new(),
        }
    }
}

impl DownloadSettings {
    /// The highest hourly limit on a paced site's files that can be set.
    pub const HIGHEST_HOURLY_LIMIT: u32 = 10_000;

    /// An hourly limit within 1 to `HIGHEST_HOURLY_LIMIT`, or none for 0.
    pub fn normalized_hourly_limit(limit: Option<u32>) -> Option<u32> {
        limit
            .filter(|limit| *limit > 0)
            .map(|limit| limit.min(Self::HIGHEST_HOURLY_LIMIT))
    }

    /// The most downloads that run at once: `at_once`, or as many as there are for `NO_LIMIT`.
    pub fn most_at_once(&self) -> usize {
        match self.at_once {
            NO_LIMIT => usize::MAX,
            at_once => at_once as usize,
        }
    }

    /// The site of a download from `link` (`sites::site_of`'s key) and the most of that site's downloads that run at
    /// once: a paced site's own (`pacing`), else `site_at_once`. `None` when its site has no limit.
    pub fn site_limit(&self, link: &str) -> Option<(String, usize)> {
        let most = match sites::paced_site(link) {
            Some(paced) => self.pacing.of(paced).at_once.max(1),
            None if self.site_at_once == NO_LIMIT => return None,
            None => self.site_at_once,
        };
        Some((sites::site_of(link)?.key, most as usize))
    }

    /// The pause before each file of a post at `link`, and between its site's links in Pending: its site's
    /// (`pacing`), none elsewhere or when the site's is 0 seconds.
    pub fn pause_for(&self, link: &str) -> Option<PauseRange> {
        let site = sites::paced_site(link)?;
        Some(self.pacing.of(site).pause).filter(|pause| pause.max > 0)
    }

    /// The download folder: the chosen one, or a Tsundoku folder in Downloads. A portable copy's folder that isn't a
    /// full path (`BESIDE_APP_DOWNLOADS`) is inside the copy's own folder.
    pub fn resolved_folder(&self) -> PathBuf {
        resolve_download_folder(self.folder.as_deref(), data_folder::portable_folder())
    }
}

/// Downloads at once without a limit: Unlimited, for `DownloadSettings::at_once` and `site_at_once`.
pub const NO_LIMIT: u32 = 0;

/// The download folder a portable copy keeps beside itself, chosen at the first-run setup. Saved without the copy's
/// own folder, so it follows the copy to another drive.
pub const BESIDE_APP_DOWNLOADS: &str = "Downloads";

fn resolve_download_folder(folder: Option<&str>, portable_folder: Option<&Path>) -> PathBuf {
    let Some(folder) = folder.map(str::trim).filter(|folder| !folder.is_empty()) else {
        return default_download_folder();
    };
    match portable_folder {
        Some(portable_folder) if Path::new(folder).is_relative() => portable_folder.join(folder),
        _ => PathBuf::from(folder),
    }
}

/// Where downloads go when no folder is chosen: a Tsundoku folder in Downloads, or in the user's folder if Windows
/// has no Downloads folder. Tsundoku Dev has a folder of its own there.
pub fn default_download_folder() -> PathBuf {
    dirs::download_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_default()
        .join(if crate::data_folder::IS_DEV_BUILD {
            "Tsundoku Dev"
        } else {
            "Tsundoku"
        })
}

/// How fast each site that limits how fast it's read (`PacedSite`) is read: one download at a time each to start
/// with, Instagram's files 3 to 5 seconds apart, the others' 0 to 2, but Pixiv's three at a time with its files 1 to 2
/// seconds apart (`SitePace::PIXIV`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct SitePacing {
    pub instagram: SitePace,
    pub x: SitePace,
    pub pixiv: SitePace,
    pub tumblr: SitePace,
    pub fanbox: SitePace,
}

impl Default for SitePacing {
    fn default() -> Self {
        Self {
            instagram: SitePace {
                at_once: 1,
                pause: PauseRange::INSTAGRAM,
            },
            x: SitePace::default(),
            pixiv: SitePace::PIXIV,
            tumblr: SitePace::default(),
            fanbox: SitePace::FANBOX,
        }
    }
}

impl SitePacing {
    /// The site's pace.
    pub fn of(&self, site: PacedSite) -> SitePace {
        match site {
            PacedSite::Instagram => self.instagram,
            PacedSite::X => self.x,
            PacedSite::Pixiv => self.pixiv,
            PacedSite::Tumblr => self.tumblr,
            PacedSite::Fanbox => self.fanbox,
        }
    }

    /// Each site's downloads at once within 1 to `most_at_once`, and its pause within `PauseRange`'s bounds.
    pub fn normalized(self, most_at_once: u32) -> Self {
        let normalized = |pace: SitePace| SitePace {
            at_once: pace.at_once.clamp(1, most_at_once),
            pause: pace.pause.normalized(),
        };
        Self {
            instagram: normalized(self.instagram),
            x: normalized(self.x),
            pixiv: normalized(self.pixiv),
            tumblr: normalized(self.tumblr),
            fanbox: normalized(self.fanbox),
        }
    }

    /// The pacing in settings saved before 0.1.147: Instagram's pause (`postPause`), unless it was still the 5 to 10
    /// seconds it started with, then takes the new one to start with, as does a site that had no pause
    /// (`sitePauses`). Each site starts with one download at a time.
    fn carried_over(earlier: &DownloadsBeforePacing) -> Self {
        let defaults = Self::default();
        let with_pause = |pause: Option<PauseRange>, pace: SitePace| SitePace {
            pause: pause.unwrap_or(pace.pause),
            ..pace
        };
        Self {
            instagram: with_pause(
                earlier
                    .post_pause
                    .filter(|pause| *pause != PauseRange::INSTAGRAM_BEFORE),
                defaults.instagram,
            ),
            x: with_pause(earlier.site_pauses.x, defaults.x),
            pixiv: with_pause(earlier.site_pauses.pixiv, defaults.pixiv),
            tumblr: with_pause(earlier.site_pauses.tumblr, defaults.tumblr),
            fanbox: defaults.fanbox,
        }
    }
}

/// How fast one site is read: how many of its downloads run at once, each of them pausing before each of its files
/// on its own, so two at once read twice as fast.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct SitePace {
    /// 1 to `downloads::MAX_AT_ONCE`; Downloads at Once (`DownloadSettings::at_once`) still bounds every download.
    pub at_once: u32,
    /// Before each file of each of its posts, and between its links read in Pending; 0 to 0 for none.
    pub pause: PauseRange,
}

impl Default for SitePace {
    fn default() -> Self {
        Self {
            at_once: 1,
            pause: PauseRange::SHORT,
        }
    }
}

impl SitePace {
    /// Pixiv's to start with (Fuzen's experience, 22 November: Pixiv flags many requests with no pause between them,
    /// while six works at once with 1 to 2 seconds between files went fine), from 0.2.18. Before, it had the others'.
    pub const PIXIV: Self = Self {
        at_once: 3,
        pause: PauseRange { min: 1, max: 2 },
    };

    /// Fanbox's to start with (Fuzen's choice): one download at a time, its files 1 to 2 seconds apart, as its API's
    /// requests are (the app crate's `FanboxReader`).
    pub const FANBOX: Self = Self {
        at_once: 1,
        pause: PauseRange { min: 1, max: 2 },
    };
}

/// A random wait between `min` and `max` seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct PauseRange {
    pub min: u32,
    pub max: u32,
}

impl PauseRange {
    /// A random time within the range, in whole seconds, as gallery-dl's `--sleep` picks one before each file.
    pub fn random(self) -> std::time::Duration {
        use std::hash::{BuildHasher, Hasher};
        let range = self.normalized();
        let spread = u64::from(range.max - range.min) + 1;
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        hasher.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos()),
        );
        std::time::Duration::from_secs(u64::from(range.min) + hasher.finish() % spread)
    }

    /// The longest pause that can be set, in seconds.
    pub const LONGEST: u32 = 600;

    /// Instagram's to start with: one file every 3 to 5 seconds.
    pub const INSTAGRAM: Self = Self { min: 3, max: 5 };

    /// The other paced sites' to start with.
    pub const SHORT: Self = Self { min: 0, max: 2 };

    /// Instagram's to start with before 0.1.147.
    const INSTAGRAM_BEFORE: Self = Self { min: 5, max: 10 };

    /// Within 0 to `LONGEST`, with `min` no more than `max`.
    pub fn normalized(self) -> Self {
        let max = self.max.min(Self::LONGEST);
        Self {
            min: self.min.min(max),
            max,
        }
    }

    /// As gallery-dl's `--sleep` takes it: "10-20", or "10" when both ends are the same.
    pub fn to_arg(self) -> String {
        if self.min == self.max {
            self.min.to_string()
        } else {
            format!("{}-{}", self.min, self.max)
        }
    }
}

impl Default for PauseRange {
    fn default() -> Self {
        Self::SHORT
    }
}

/// The browsers cookies can be read from on Windows, or `Automatic` for whichever is signed in to the link's site.
/// Chrome, Edge and other Chromium browsers encrypt their cookies with a key only they can use (app-bound
/// encryption) and lock them while running, so they often can't be read; Firefox and its forks work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum CookiesBrowser {
    Automatic,
    Firefox,
    Zen,
    LibreWolf,
    Floorp,
    Waterfox,
    Chrome,
    Edge,
    Brave,
    Opera,
    Vivaldi,
    Chromium,
    /// Its sign-ins only come through Tsundoku's extension in it (`extension_sign_ins`).
    Dia,
    /// Built-in site sign-ins stored encrypted by Tsundoku itself (WebView2 / cookies.txt import).
    Tsundoku,
}

impl CookiesBrowser {
    /// The browser family's name for `--cookies-from-browser`: Firefox's forks read as Firefox, given their profile
    /// folder. `Automatic` never reaches a tool; it resolves to a profile first.
    pub fn yt_dlp_name(self) -> &'static str {
        match self {
            Self::Automatic
            | Self::Firefox
            | Self::Zen
            | Self::LibreWolf
            | Self::Floorp
            | Self::Waterfox => "firefox",
            Self::Chrome => "chrome",
            Self::Edge => "edge",
            Self::Brave => "brave",
            Self::Opera => "opera",
            Self::Vivaldi => "vivaldi",
            Self::Chromium => "chromium",
            Self::Dia => "dia",
            Self::Tsundoku => "tsundoku",
        }
    }

    /// Whether the browser keeps Firefox's cookie database (`cookies.sqlite`).
    pub fn is_firefox_family(self) -> bool {
        matches!(
            self,
            Self::Firefox | Self::Zen | Self::LibreWolf | Self::Floorp | Self::Waterfox
        )
    }

    /// Whether the browser keeps Chromium's cookie database, encrypted.
    pub fn is_chromium_family(self) -> bool {
        !self.is_firefox_family() && !matches!(self, Self::Automatic | Self::Tsundoku)
    }

    /// Whether yt-dlp finds the browser's profile by name alone. Firefox's forks need their profile folder, and it
    /// doesn't know Dia.
    pub fn known_to_yt_dlp(self) -> bool {
        !matches!(
            self,
            Self::Automatic
                | Self::Zen
                | Self::LibreWolf
                | Self::Floorp
                | Self::Waterfox
                | Self::Dia
                | Self::Tsundoku
        )
    }

    /// Canonical camelCase string stored in SQLite (`cookie_browser`) and JSON.
    pub fn as_storage_str(self) -> &'static str {
        match self {
            Self::Automatic => "automatic",
            Self::Firefox => "firefox",
            Self::Zen => "zen",
            Self::LibreWolf => "libreWolf",
            Self::Floorp => "floorp",
            Self::Waterfox => "waterfox",
            Self::Chrome => "chrome",
            Self::Edge => "edge",
            Self::Brave => "brave",
            Self::Opera => "opera",
            Self::Vivaldi => "vivaldi",
            Self::Chromium => "chromium",
            Self::Dia => "dia",
            Self::Tsundoku => "tsundoku",
        }
    }

    /// Parses a stored browser identifier (case-insensitive camelCase or kebab-case).
    pub fn from_storage_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "automatic" => Some(Self::Automatic),
            "firefox" => Some(Self::Firefox),
            "zen" => Some(Self::Zen),
            "librewolf" => Some(Self::LibreWolf),
            "floorp" => Some(Self::Floorp),
            "waterfox" => Some(Self::Waterfox),
            "chrome" => Some(Self::Chrome),
            "edge" => Some(Self::Edge),
            "brave" => Some(Self::Brave),
            "opera" => Some(Self::Opera),
            "vivaldi" => Some(Self::Vivaldi),
            "chromium" => Some(Self::Chromium),
            "dia" => Some(Self::Dia),
            "tsundoku" => Some(Self::Tsundoku),
            _ => None,
        }
    }

    /// Human-readable browser name shown in UI labels and attribution pills.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Automatic => "Automatic",
            Self::Firefox => "Firefox",
            Self::Zen => "Zen",
            Self::LibreWolf => "LibreWolf",
            Self::Floorp => "Floorp",
            Self::Waterfox => "Waterfox",
            Self::Chrome => "Chrome",
            Self::Edge => "Edge",
            Self::Brave => "Brave",
            Self::Opera => "Opera",
            Self::Vivaldi => "Vivaldi",
            Self::Chromium => "Chromium",
            Self::Dia => "Dia",
            Self::Tsundoku => "Tsundoku Sign-In",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ToolsSettings {
    pub yt_dlp: Option<ToolSetup>,
    pub ffmpeg: Option<ToolSetup>,
    pub deno: Option<ToolSetup>,
    pub gallery_dl: Option<ToolSetup>,
    pub yt_dlp_channel: UpdateChannel,
    /// When yt-dlp was last checked for updates, in seconds since 1970, so its update runs at most once a day.
    pub yt_dlp_last_update_check: Option<u64>,
    /// The same for gallery-dl.
    pub gallery_dl_last_update_check: Option<u64>,
    /// Where the app's own copies go, picked at the first-run setup, or `None` for the data folder's `tools\`.
    pub folder: Option<PathBuf>,
    /// Where yt-dlp, gallery-dl and Deno keep their caches. `None` until the first-run setup asks; an install set up
    /// before it asked (0.1.19 and older) leaves them in their usual folders, as before.
    pub caches: Option<ToolCaches>,
}

/// Where yt-dlp, gallery-dl and Deno keep their caches (sign-ins, sites' player code, downloaded scripts).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ToolCaches {
    /// In the data folder's `cache\`, so they stay with Tsundoku and go when it's removed.
    DataFolder,
    /// Where each tool keeps them on its own, in the user's folder.
    UsualFolders,
}

impl ToolsSettings {
    pub fn get(&self, id: ToolId) -> Option<&ToolSetup> {
        match id {
            ToolId::YtDlp => self.yt_dlp.as_ref(),
            ToolId::Ffmpeg => self.ffmpeg.as_ref(),
            ToolId::Deno => self.deno.as_ref(),
            ToolId::GalleryDl => self.gallery_dl.as_ref(),
        }
    }

    pub fn set(&mut self, id: ToolId, setup: Option<ToolSetup>) {
        match id {
            ToolId::YtDlp => self.yt_dlp = setup,
            ToolId::Ffmpeg => self.ffmpeg = setup,
            ToolId::Deno => self.deno = setup,
            ToolId::GalleryDl => self.gallery_dl = setup,
        }
    }

    /// When a tool that updates itself once a day (`ToolId::UPDATED_DAILY`) was last checked, or `None` for the others.
    pub fn last_update_check(&self, id: ToolId) -> Option<u64> {
        match id {
            ToolId::YtDlp => self.yt_dlp_last_update_check,
            ToolId::GalleryDl => self.gallery_dl_last_update_check,
            ToolId::Ffmpeg | ToolId::Deno => None,
        }
    }

    /// Records when a tool that updates itself once a day was checked, in seconds since 1970. The others keep no record.
    pub fn set_last_update_check(&mut self, id: ToolId, seconds: u64) {
        match id {
            ToolId::YtDlp => self.yt_dlp_last_update_check = Some(seconds),
            ToolId::GalleryDl => self.gallery_dl_last_update_check = Some(seconds),
            ToolId::Ffmpeg | ToolId::Deno => {}
        }
    }
}

/// Which copy of a tool the app runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "source", rename_all = "camelCase")]
pub enum ToolSetup {
    /// The app's own copy, in the data folder's `tools\`, which the app keeps up to date.
    Managed {
        /// The SHA-256 of the release file it came from, to tell whether a newer build exists. Unknown for a copy
        /// that was already in `tools\` when it was set up.
        #[serde(default)]
        checksum: Option<String>,
    },
    /// A copy the user picked, such as one installed by winget. The app never updates it.
    External { path: PathBuf },
}

/// Which yt-dlp releases the app's copy follows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum UpdateChannel {
    #[default]
    Stable,
    /// Built every day, so site fixes arrive sooner.
    Nightly,
}

impl UpdateChannel {
    /// The target for `yt-dlp --update-to`: the channel's latest release. Naming the release (`@latest`) rather than
    /// just the channel lets yt-dlp go back from a nightly build to an older stable one, which it otherwise refuses
    /// as a downgrade.
    pub fn yt_dlp_update_target(self) -> &'static str {
        match self {
            Self::Stable => "stable@latest",
            Self::Nightly => "nightly@latest",
        }
    }
}

/// Reads a part of the settings, or takes its defaults when it can't be read, rather than setting the whole file aside.
fn default_if_unreadable<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned + Default,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(T::deserialize(value).unwrap_or_default())
}

/// How the Pending, Queue, Watched, History and Torrents views group and sort their lists, each chosen in its own
/// toolbar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct ListArrangements {
    pub pending: ListArrangement,
    pub queue: ListArrangement,
    pub watched: WatchedArrangement,
    pub history: HistoryArrangement,
    pub torrents: TorrentArrangement,
}

/// How the Torrents view groups and sorts the torrents its filter shows. By default, ungrouped and oldest first, as
/// they're stored.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct TorrentArrangement {
    pub group: TorrentGroup,
    /// Grouped by where each torrent stands first (downloading, seeding, finished…), then by `group` within each.
    pub by_status: bool,
    pub sort: TorrentSort,
    /// Newest, largest, fastest or Z first.
    pub descending: bool,
    /// How each torrent's row shows it: the switch at the view's top right.
    pub layout: TorrentLayout,
}

/// How the Torrents view shows each torrent (Fuzen's ask: both mock-ups he liked, and the compact one, to try them in
/// use). By default, Slots.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum TorrentLayout {
    /// A tile tinted by its health, and its stats in slots under its name that line up as columns down the list.
    #[default]
    Slots,
    /// A progress ring in its health's color, its type, files and tracker after its name, and its stats as chips.
    Rings,
    /// One line each, under a header naming the columns.
    Compact,
}

/// What the torrents are grouped by, besides where they stand (`TorrentArrangement::by_status`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum TorrentGroup {
    #[default]
    None,
    /// Its first tracker's site, as `{tracker}` gives it.
    Tracker,
    /// The folder it downloads into.
    Destination,
    /// The folder rule that picks its folder, or the download folder.
    Rule,
}

/// What the torrents are sorted by, within their groups. Those of a running torrent (its speeds, peers and time left)
/// follow its progress as it comes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum TorrentSort {
    /// When it was added.
    #[default]
    Added,
    Name,
    /// The size of its files picked.
    Size,
    /// How much of its files picked is downloaded.
    Progress,
    DownloadSpeed,
    UploadSpeed,
    /// What it uploaded over the size of its files picked.
    Ratio,
    /// The peers connected that have the whole torrent.
    Seeds,
    /// The peers connected.
    Peers,
    TimeLeft,
    /// When it finished.
    Finished,
}

/// How the History view groups and sorts the videos, which the core does as it reads them a page at a time. By
/// default, ungrouped and the latest downloaded first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct HistoryArrangement {
    pub group: HistoryGroup,
    pub sort: HistorySort,
    /// Newest, largest or Z first.
    pub descending: bool,
}

impl Default for HistoryArrangement {
    fn default() -> Self {
        Self {
            group: HistoryGroup::None,
            sort: HistorySort::Downloaded,
            descending: true,
        }
    }
}

/// How one list is grouped and sorted. By default, ungrouped and oldest first, as the list is stored.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ListArrangement {
    pub group: ListGroup,
    /// Grouped by where each item stands first (waiting, running, done… in the queue; read, downloaded before,
    /// failed… in Pending), then by `group` within each.
    pub by_status: bool,
    pub sort: ListSort,
    /// Newest or Z first.
    pub descending: bool,
}

/// What a list's items are grouped by, besides where they stand (`ListArrangement::by_status`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ListGroup {
    #[default]
    None,
    /// The folder the download goes to.
    Destination,
    Site,
    /// The folder rule that picks the folder, or the preset's folder, or the download folder.
    Rule,
}

/// A `ListArrangement` as `settings.json` may hold it: before 0.1.69, grouping by status was one of the groups.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct StoredListArrangement {
    group: StoredListGroup,
    by_status: bool,
    sort: ListSort,
    descending: bool,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
enum StoredListGroup {
    #[default]
    None,
    Destination,
    Site,
    Rule,
    Status,
}

impl<'de> Deserialize<'de> for ListArrangement {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        StoredListArrangement::deserialize(deserializer).map(Self::from)
    }
}

impl From<StoredListArrangement> for ListArrangement {
    fn from(stored: StoredListArrangement) -> Self {
        let group = match stored.group {
            StoredListGroup::None | StoredListGroup::Status => ListGroup::None,
            StoredListGroup::Destination => ListGroup::Destination,
            StoredListGroup::Site => ListGroup::Site,
            StoredListGroup::Rule => ListGroup::Rule,
        };
        Self {
            group,
            by_status: stored.by_status || matches!(stored.group, StoredListGroup::Status),
            sort: stored.sort,
            descending: stored.descending,
        }
    }
}

/// How the Watched view shows its sources. By default, a card each, grouped by site, the ones with the most new items
/// first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct WatchedArrangement {
    pub show: WatchedShow,
    pub group: WatchedGroup,
    pub sort: WatchedSort,
    /// The most, the latest or Z first.
    pub descending: bool,
    pub layout: WatchedLayout,
    pub show_latest_downloads: bool,
    pub show_details: bool,
    pub show_extra_actions: bool,
    pub only_with_new: bool,
}

impl Default for WatchedArrangement {
    fn default() -> Self {
        Self {
            show: WatchedShow::Sources,
            group: WatchedGroup::Site,
            sort: WatchedSort::MostNew,
            descending: true,
            layout: WatchedLayout::Cards,
            show_latest_downloads: true,
            show_details: true,
            show_extra_actions: true,
            only_with_new: false,
        }
    }
}

/// How each followed source is drawn in Feeds → Sources.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum WatchedLayout {
    #[default]
    Cards,
    Compact,
}

/// What the Watched view lists.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum WatchedShow {
    /// A card per source, with its new items.
    #[default]
    Sources,
    /// What's new on every source, in one picker.
    AllNew,
}

/// What the watched sources are grouped by, under the failed checks' group, which always comes first.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum WatchedGroup {
    None,
    #[default]
    Site,
}

/// What the watched sources are sorted by, within their groups.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum WatchedSort {
    /// How many new items it has.
    #[default]
    MostNew,
    Name,
    LastChecked,
    /// When its newest item was posted.
    LatestPost,
    /// When it was watched.
    Added,
}

/// How the pickers show what they offer, each chosen with the picker's own toggle and size buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct PickerLayouts {
    /// A channel's, playlist's or account's items, on the preview card.
    pub items: PickerLayout,
    /// Watched sources' cards and All New Items.
    pub watched: PickerLayout,
    /// A post's pictures and videos, on the preview card and in Pending.
    pub post_files: PickerLayout,
    /// Every download in the Downloads view: one choice for the whole view. Named for the downloads under a channel's,
    /// playlist's or account's heading, the only ones it was for at first.
    pub queue_sources: PickerLayout,
    /// Every link in the Pending view.
    pub pending: PickerLayout,
    /// Every video in the History view.
    pub history: PickerLayout,
    /// A torrent's files in the files picker: List, or a card per file in Gallery (Masonry isn't offered, a file having
    /// no picture of its own).
    pub torrent_files: PickerLayout,
}

impl Default for PickerLayouts {
    fn default() -> Self {
        Self {
            items: PickerLayout::default(),
            watched: PickerLayout::default(),
            post_files: PickerLayout {
                view: PickerView::Gallery,
                size: 1,
                hide_downloaded: false,
                group_by_type: false,
            },
            queue_sources: PickerLayout::default(),
            pending: PickerLayout::rows(),
            history: PickerLayout::rows(),
            torrent_files: PickerLayout {
                view: PickerView::Gallery,
                size: 3,
                hide_downloaded: false,
                group_by_type: false,
            },
        }
    }
}

/// Default collapsed heading key for the `Removed Before` group in Pending (`TSUN-114`).
pub const REMOVED_BEFORE_HEADER_KEY: &str = "/removedBefore";

/// Default collapsed heading key for the Dormant group in Feeds (`TSUN-206`).
pub const DORMANT_HEADER_KEY: &str = "/dormant";

/// Heading keys folded away in each grouped list view (`foldedGroups.ts`), kept across launches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct FoldedHeaders {
    pub pending: Vec<String>,
    pub queue: Vec<String>,
    pub watched: Vec<String>,
    pub history: Vec<String>,
    pub torrents: Vec<String>,
}

impl Default for FoldedHeaders {
    fn default() -> Self {
        Self {
            pending: vec![REMOVED_BEFORE_HEADER_KEY.to_owned()],
            queue: Vec::new(),
            watched: vec![DORMANT_HEADER_KEY.to_owned()],
            history: Vec::new(),
            torrents: Vec::new(),
        }
    }
}

impl FoldedHeaders {
    /// Returns a copy with each view's header keys trimmed, blank entries removed, sorted, and deduplicated.
    pub fn normalized(mut self) -> Self {
        for keys in [
            &mut self.pending,
            &mut self.queue,
            &mut self.watched,
            &mut self.history,
            &mut self.torrents,
        ] {
            keys.retain(|key| !key.trim().is_empty());
            keys.sort();
            keys.dedup();
        }
        self
    }
}

/// Which view the window opens on (Settings → General → Interface & Behavior → Start Page).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum StartPage {
    /// The working view visited last (`NavigationSettings::last_visited`), or Downloads before any.
    #[default]
    LastVisited,
    /// The one picked (`NavigationSettings::fixed_view`).
    Fixed,
    /// The first with work waiting: unfinished downloads, then torrents that aren't done, links waiting in Pending,
    /// new items in Feeds, else Downloads.
    Smart,
}

/// A view the window can open on: any but Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum StartView {
    #[default]
    Queue,
    Pending,
    Torrents,
    Watched,
    History,
    Presets,
    Rules,
}

impl StartView {
    /// The views Last Visited remembers: opening Presets or Rules (or Settings) doesn't replace the one before.
    pub fn is_working(self) -> bool {
        matches!(
            self,
            Self::Queue | Self::Pending | Self::Torrents | Self::Watched | Self::History
        )
    }
}

/// The view the window opens on, and the views it turns to by itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct NavigationSettings {
    pub start_page: StartPage,
    /// What Fixed opens on.
    pub fixed_view: StartView,
    /// The working view visited last (`StartView::is_working`), kept across launches for Last Visited.
    pub last_visited: Option<StartView>,
    /// While the window isn't focused, turn to Downloads, Pending or Torrents when something new arrives there.
    pub switch_when_items_arrive: bool,
    /// With it, also turn to Feeds once a check finishes having found new items.
    pub switch_to_feeds_when_found: bool,
}

impl Default for NavigationSettings {
    fn default() -> Self {
        Self {
            start_page: StartPage::default(),
            fixed_view: StartView::default(),
            last_visited: None,
            switch_when_items_arrive: true,
            switch_to_feeds_when_found: true,
        }
    }
}

impl NavigationSettings {
    /// Remembers `view` as the last visited when it's a working view; any other leaves the one before.
    pub fn visited(&mut self, view: StartView) {
        if view.is_working() {
            self.last_visited = Some(view);
        }
    }
}

/// One picker's view, and how big its pictures are in Masonry and Gallery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct PickerLayout {
    pub view: PickerView,
    /// A step of the UI's sizes, from 0, the smallest. The UI keeps it within its steps.
    pub size: u8,
    /// What the history or the queue has is hidden: the listing picker's Hide Downloaded.
    pub hide_downloaded: bool,
    /// Files sit under their types instead of their folders: the torrent files picker\'s Group by Type.
    pub group_by_type: bool,
}

impl Default for PickerLayout {
    fn default() -> Self {
        Self {
            view: PickerView::Gallery,
            size: 2,
            hide_downloaded: false,
            group_by_type: false,
        }
    }
}

impl PickerLayout {
    /// A row each, as the Pending and History views showed everything before they had views.
    fn rows() -> Self {
        Self {
            view: PickerView::List,
            ..Self::default()
        }
    }
}

/// How a picker lays out what it offers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum PickerView {
    /// A row each: the picture, the title and its details.
    List,
    /// Pictures as they are, in columns.
    Masonry,
    /// Pictures cut to the same shape, in a grid.
    #[default]
    Gallery,
}

/// What a list's items are sorted by, within their groups.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ListSort {
    /// When it was added.
    #[default]
    Added,
    Title,
    Uploader,
    Site,
}

#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    #[error("couldn't read {path}: {source}")]
    Read { path: PathBuf, source: io::Error },
    #[error("couldn't save {path}: {source}")]
    Write { path: PathBuf, source: io::Error },
}

/// The settings in memory, saved to `settings.json` after every change.
#[derive(Debug)]
pub struct SettingsStore {
    path: PathBuf,
    current: Mutex<Settings>,
}

impl SettingsStore {
    /// Opens the settings file, or starts from the defaults when there is none yet. A file that can't be read as
    /// settings is renamed to `settings.invalid.json`, kept for a look, and the app starts from the defaults.
    pub fn open(path: PathBuf) -> Result<Self, SettingsError> {
        let settings = match fs::read(&path) {
            Ok(contents) => Settings::from_json(&contents).unwrap_or_else(|| {
                let _ = fs::rename(&path, path.with_extension("invalid.json"));
                Settings::default()
            }),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Settings::default(),
            Err(source) => return Err(SettingsError::Read { path, source }),
        };
        Ok(Self {
            path,
            current: Mutex::new(settings),
        })
    }

    pub fn get(&self) -> Settings {
        lock(&self.current).clone()
    }

    /// Changes the settings and saves them. If saving fails, the settings in memory stay as they were.
    pub fn update<R>(&self, change: impl FnOnce(&mut Settings) -> R) -> Result<R, SettingsError> {
        // The settings stay whole even after a panic here: `change` works on a copy.
        let mut current = lock(&self.current);
        let mut changed = current.clone();
        let result = change(&mut changed);
        let contents =
            serde_json::to_vec_pretty(&changed).expect("settings always serialize to JSON");
        write_atomically(&self.path, &contents).map_err(|source| SettingsError::Write {
            path: self.path.clone(),
            source,
        })?;
        *current = changed;
        Ok(result)
    }

    pub fn dismissed_long_paths_offer(&self) -> bool {
        self.get().dismissed_long_paths_offer
    }

    pub fn set_dismissed_long_paths_offer(&self, dismissed: bool) -> Result<(), SettingsError> {
        self.update(|settings| {
            settings.dismissed_long_paths_offer = dismissed;
        })
    }

    pub fn update_mode(&self) -> UpdateMode {
        self.get().update_mode
    }

    pub fn set_update_mode(&self, mode: UpdateMode) -> Result<(), SettingsError> {
        self.update(|settings| {
            settings.update_mode = mode;
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store_in(folder: &tempfile::TempDir) -> SettingsStore {
        SettingsStore::open(folder.path().join("settings.json")).unwrap()
    }

    #[test]
    fn starts_from_the_defaults_without_a_file() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(store_in(&folder).get(), Settings::default());
    }

    #[test]
    fn older_settings_get_the_file_types_and_their_kind_conditions_split() {
        let read = Settings::from_json(
            br#"{ "rules": { "lastWins": true, "list": [
                { "id": "catch-all", "enabled": true, "conditions": [], "folder": "{site}" },
                { "id": "rule-1", "enabled": true, "folder": "D:\\Posts",
                  "conditions": [{ "field": "kind", "operator": "is", "value": "post" }] }
            ] } }"#,
        )
        .unwrap();
        assert_eq!(read.file_types.0, crate::file_types::default_file_types());
        let condition = &read.rules.list[1].conditions[0];
        assert_eq!(
            (condition.field, condition.value.as_str()),
            (crate::rules::RuleField::Source, "post")
        );

        let unreadable = Settings::from_json(br#"{ "fileTypes": [{ "id": 3 }] }"#).unwrap();
        assert_eq!(unreadable.file_types, FileTypeList::default());
        let without_other = Settings::from_json(
            br#"{ "fileTypes": [{ "id": "videos", "name": "Clips", "extensions": ["MP4"] }] }"#,
        )
        .unwrap();
        let ids: Vec<&str> = without_other
            .file_types
            .iter()
            .map(|file_type| file_type.id.as_str())
            .collect();
        assert_eq!(ids, ["videos", "mixed", "other"]);
        assert_eq!(without_other.file_types[0].extensions, ["mp4"]);
    }

    #[test]
    fn saved_settings_come_back() {
        let folder = tempfile::tempdir().unwrap();
        let store = store_in(&folder);
        store
            .update(|settings| {
                settings.tools.set(
                    ToolId::YtDlp,
                    Some(ToolSetup::Managed {
                        checksum: Some("abc".into()),
                    }),
                );
                settings.tools.set(
                    ToolId::Ffmpeg,
                    Some(ToolSetup::External {
                        path: r"D:\ffmpeg.exe".into(),
                    }),
                );
                settings.tools.yt_dlp_channel = UpdateChannel::Nightly;
            })
            .unwrap();

        let reopened = store_in(&folder).get();
        assert_eq!(reopened, store.get());
        assert_eq!(reopened.tools.yt_dlp_channel, UpdateChannel::Nightly);
        assert_eq!(reopened.tools.get(ToolId::Deno), None);
    }

    #[test]
    fn ignores_unknown_fields_and_fills_missing_ones() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(
            folder.path().join("settings.json"),
            r#"{ "fromTheFuture": 1, "tools": { "deno": { "source": "managed" } } }"#,
        )
        .unwrap();

        let settings = store_in(&folder).get();
        assert_eq!(
            settings.tools.get(ToolId::Deno),
            Some(&ToolSetup::Managed { checksum: None })
        );
        assert_eq!(settings.tools.yt_dlp_channel, UpdateChannel::Stable);
    }

    #[test]
    fn keeps_a_custom_accent_only_when_it_is_a_color() {
        let with = |color: &str| {
            AppearanceSettings {
                custom_accent: color.to_owned(),
                ..AppearanceSettings::default()
            }
            .checked()
            .custom_accent
        };
        assert_eq!(with(" #A1B2C3 "), "#a1b2c3");
        assert_eq!(with("#12345"), DEFAULT_CUSTOM_ACCENT);
        assert_eq!(with("red"), DEFAULT_CUSTOM_ACCENT);
        assert_eq!(with("#12345g"), DEFAULT_CUSTOM_ACCENT);
    }

    #[test]
    fn the_dormant_group_starts_folded_once() {
        let watched = |json: &str| {
            Settings::from_json(json.as_bytes())
                .unwrap()
                .folded_headers
                .watched
        };
        assert_eq!(watched("{}"), vec![DORMANT_HEADER_KEY]);
        assert_eq!(
            watched(
                r#"{ "lastRunVersion": "0.3.47", "foldedHeaders": { "watched": ["/pinned"] } }"#
            ),
            vec![DORMANT_HEADER_KEY, "/pinned"]
        );
        assert!(
            watched(r#"{ "lastRunVersion": "0.3.48", "foldedHeaders": { "watched": [] } }"#)
                .is_empty()
        );
    }

    #[test]
    fn never_going_dormant_is_kept() {
        let days = |json: &str| {
            Settings::from_json(json.as_bytes())
                .unwrap()
                .watched
                .dormant_after_days
        };
        assert_eq!(days("{}"), Some(DEFAULT_DORMANT_AFTER_DAYS));
        assert_eq!(days(r#"{ "watched": { "dormantAfterDays": null } }"#), None);
        assert_eq!(
            days(r#"{ "watched": { "dormantAfterDays": 30 } }"#),
            Some(30)
        );
    }

    #[test]
    fn a_backdrop_saved_for_both_themes_goes_to_each() {
        let read = |json: &str| {
            Settings::from_json(json.as_bytes())
                .unwrap()
                .appearance
                .backdrops
        };
        assert_eq!(read("{}"), BackdropChoices::default());
        for (saved, expected) in [
            ("off", WindowBackdrop::Solid),
            ("mica", WindowBackdrop::Mica),
            ("translucent", WindowBackdrop::Acrylic),
        ] {
            let json = format!(r#"{{ "appearance": {{ "backdrop": "{saved}" }} }}"#);
            let choices = read(&json);
            assert_eq!(choices, BackdropChoices::both(expected));
            assert_eq!(choices.light.strength, DEFAULT_BACKDROP_STRENGTH);
        }
    }

    #[test]
    fn each_theme_keeps_its_own_backdrop() {
        let mut settings = Settings::default();
        settings.appearance.backdrops = BackdropChoices {
            dark: BackdropChoice {
                backdrop: WindowBackdrop::MicaAlt,
                strength: 35,
            },
            light: BackdropChoice {
                backdrop: WindowBackdrop::Acrylic,
                strength: 100,
            },
        };
        let saved = serde_json::to_vec(&settings).unwrap();
        let read = Settings::from_json(&saved).unwrap();
        assert_eq!(read.appearance, settings.appearance);

        settings.appearance.backdrops.dark.strength = 250;
        assert_eq!(settings.appearance.checked().backdrops.dark.strength, 100);
    }

    #[test]
    fn appearance_virtualize_above_defaults_round_trips_and_clamps() {
        assert_eq!(
            AppearanceSettings::default().virtualize_above,
            DEFAULT_VIRTUALIZE_ABOVE
        );

        let legacy = Settings::from_json(br#"{ "appearance": { "theme": "dark" } }"#).unwrap();
        assert_eq!(legacy.appearance.virtualize_above, DEFAULT_VIRTUALIZE_ABOVE);

        let zero = AppearanceSettings {
            virtualize_above: 0,
            ..AppearanceSettings::default()
        }
        .checked();
        assert_eq!(zero.virtualize_above, 0);

        let clamped = AppearanceSettings {
            virtualize_above: 9_999,
            ..AppearanceSettings::default()
        }
        .checked();
        assert_eq!(clamped.virtualize_above, MAX_VIRTUALIZE_ABOVE);
    }

    #[test]
    fn appearance_progress_bar_height_defaults_and_round_trips() {
        assert_eq!(
            AppearanceSettings::default().progress_bar_height,
            ProgressBarHeight::Normal
        );
        let legacy = Settings::from_json(br#"{ "appearance": { "theme": "dark" } }"#).unwrap();
        assert_eq!(
            legacy.appearance.progress_bar_height,
            ProgressBarHeight::Normal
        );
        for (height, expected) in [
            (ProgressBarHeight::Normal, r#""normal""#),
            (ProgressBarHeight::Medium, r#""medium""#),
            (ProgressBarHeight::Tall, r#""tall""#),
        ] {
            let encoded = serde_json::to_string(&height).unwrap();
            assert_eq!(encoded, expected);
            let decoded: ProgressBarHeight = serde_json::from_str(&encoded).unwrap();
            assert_eq!(decoded, height);
        }
    }

    #[test]
    fn reads_list_arrangements() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(
            folder.path().join("settings.json"),
            r#"{ "lists": {
                "pending": { "group": "destination", "sort": "title", "descending": true },
                "queue": { "group": "rule", "byStatus": true }
            } }"#,
        )
        .unwrap();

        let lists = store_in(&folder).get().lists;
        assert_eq!(
            lists.pending,
            ListArrangement {
                group: ListGroup::Destination,
                by_status: false,
                sort: ListSort::Title,
                descending: true,
            }
        );
        assert_eq!(
            lists.queue,
            ListArrangement {
                group: ListGroup::Rule,
                by_status: true,
                ..ListArrangement::default()
            }
        );
        assert_eq!(
            lists.watched,
            WatchedArrangement::default(),
            "a file from before Watched had its arrangement"
        );
        assert_eq!(
            lists.history,
            HistoryArrangement {
                group: HistoryGroup::None,
                sort: HistorySort::Downloaded,
                descending: true,
            },
            "a file from before History kept its arrangement: the latest downloaded first"
        );
        assert_eq!(
            lists.torrents,
            TorrentArrangement::default(),
            "a file from before Torrents had its arrangement: ungrouped, the oldest first"
        );
    }

    #[test]
    fn reads_the_torrent_arrangement() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(
            folder.path().join("settings.json"),
            r#"{ "lists": { "torrents": { "group": "tracker", "byStatus": true, "sort": "uploadSpeed", "descending": true } } }"#,
        )
        .unwrap();
        assert_eq!(
            store_in(&folder).get().lists.torrents,
            TorrentArrangement {
                group: TorrentGroup::Tracker,
                by_status: true,
                sort: TorrentSort::UploadSpeed,
                descending: true,
                layout: TorrentLayout::Slots,
            },
            "a file from before the layouts: Slots"
        );

        fs::write(
            folder.path().join("settings.json"),
            r#"{ "lists": { "torrents": { "sort": "name", "layout": "compact" } } }"#,
        )
        .unwrap();
        assert_eq!(
            store_in(&folder).get().lists.torrents,
            TorrentArrangement {
                sort: TorrentSort::Name,
                layout: TorrentLayout::Compact,
                ..TorrentArrangement::default()
            }
        );

        fs::write(
            folder.path().join("settings.json"),
            r#"{ "lists": { "queue": { "group": "rule" }, "torrents": { "sort": "fromANewerVersion" } } }"#,
        )
        .unwrap();
        assert_eq!(
            store_in(&folder).get().lists,
            ListArrangements::default(),
            "a sort from a newer version resets the arrangements"
        );
    }

    #[test]
    fn reads_the_history_arrangement() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(
            folder.path().join("settings.json"),
            r#"{ "lists": { "history": { "group": "month", "sort": "title" } } }"#,
        )
        .unwrap();
        assert_eq!(
            store_in(&folder).get().lists.history,
            HistoryArrangement {
                group: HistoryGroup::Month,
                sort: HistorySort::Title,
                descending: true,
            }
        );
    }

    #[test]
    fn reads_settings_watched() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(
            store_in(&folder).get().watched.new_items_start,
            NewItemsStart::Unticked,
            "new items start unticked unless Settings says otherwise"
        );
        fs::write(
            folder.path().join("settings.json"),
            r#"{ "watched": { "newItemsStart": "ticked" }, "background": { "keepInTray": true } }"#,
        )
        .unwrap();
        let settings = store_in(&folder).get();
        assert_eq!(settings.watched.new_items_start, NewItemsStart::Ticked);
        assert_eq!(settings.watched.schedule, WatchedSchedule::Off);
        assert!(settings.watched.notify_new);

        fs::write(
            folder.path().join("settings.json"),
            r#"{ "watched": { "newItemsStart": "ticked", "schedule": { "kind": "daily", "hour": 29, "minute": 90 }, "notifyNew": false } }"#,
        )
        .unwrap();
        let parsed = store_in(&folder).get().watched.checked();
        assert_eq!(
            parsed.schedule,
            WatchedSchedule::Manual {
                schedule: ManualCheckSchedule::Daily {
                    hour: 23,
                    minute: 59
                }
            }
        );
        assert!(!parsed.notify_new);
        // Legacy `every` JSON migrates transparently into `Manual`.
        fs::write(
            folder.path().join("settings.json"),
            r#"{ "watched": { "schedule": { "kind": "every", "hours": 6 } } }"#,
        )
        .unwrap();
        assert_eq!(
            store_in(&folder).get().watched.schedule,
            WatchedSchedule::Manual {
                schedule: ManualCheckSchedule::Every { hours: 6 }
            }
        );
        // New `auto` JSON clamps min/max cleanly.
        fs::write(
            folder.path().join("settings.json"),
            r#"{ "watched": { "schedule": { "kind": "auto", "minHours": 6, "maxHours": 3 } } }"#,
        )
        .unwrap();
        assert_eq!(
            store_in(&folder).get().watched.schedule,
            WatchedSchedule::Auto {
                min_hours: 6,
                max_hours: Some(6)
            }
        );
        assert_eq!(
            WatchedSchedule::Manual {
                schedule: ManualCheckSchedule::Every { hours: 0 }
            }
            .checked(),
            WatchedSchedule::Manual {
                schedule: ManualCheckSchedule::Every { hours: 1 }
            }
        );
        assert_eq!(
            WatchedSchedule::Manual {
                schedule: ManualCheckSchedule::Every { hours: 1000 }
            }
            .checked(),
            WatchedSchedule::Manual {
                schedule: ManualCheckSchedule::Every {
                    hours: MAX_SCHEDULE_HOURS
                }
            }
        );

        fs::write(
            folder.path().join("settings.json"),
            r#"{ "watched": { "newItemsStart": "askEachTime" }, "background": { "keepInTray": true } }"#,
        )
        .unwrap();
        let settings = store_in(&folder).get();
        assert_eq!(
            settings.watched,
            WatchedSettings::default(),
            "a choice from a newer version resets only Settings → Watched"
        );
        assert!(settings.background.keep_in_tray);

        let normalized = WatchedSettings {
            disabled_sites: vec![
                "  Pixiv.net ".to_owned(),
                "".to_owned(),
                "pixiv.net".to_owned(),
                "X.COM".to_owned(),
            ],
            ..WatchedSettings::default()
        }
        .checked();
        assert_eq!(normalized.disabled_sites, vec!["pixiv.net", "x.com"]);
        assert!(normalized.is_site_disabled("PIXIV.NET"));
        assert!(!normalized.is_site_disabled("youtube.com"));
    }

    #[test]
    fn reads_the_watched_arrangement() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(
            folder.path().join("settings.json"),
            r#"{ "lists": { "watched": { "show": "allNew", "group": "none", "sort": "latestPost" } } }"#,
        )
        .unwrap();
        assert_eq!(
            store_in(&folder).get().lists.watched,
            WatchedArrangement {
                show: WatchedShow::AllNew,
                group: WatchedGroup::None,
                sort: WatchedSort::LatestPost,
                descending: true,
                layout: WatchedLayout::Cards,
                show_latest_downloads: true,
                show_details: true,
                show_extra_actions: true,
                only_with_new: false,
            }
        );

        fs::write(
            folder.path().join("settings.json"),
            r#"{ "lists": { "watched": { "layout": "compact", "showLatestDownloads": false, "showDetails": false, "showExtraActions": false, "onlyWithNew": true } } }"#,
        )
        .unwrap();
        assert_eq!(
            store_in(&folder).get().lists.watched,
            WatchedArrangement {
                layout: WatchedLayout::Compact,
                show_latest_downloads: false,
                show_details: false,
                show_extra_actions: false,
                only_with_new: true,
                ..WatchedArrangement::default()
            }
        );

        fs::write(
            folder.path().join("settings.json"),
            r#"{ "lists": { "queue": { "group": "rule" }, "watched": { "sort": "fromANewerVersion" } } }"#,
        )
        .unwrap();
        let lists = store_in(&folder).get().lists;
        assert_eq!(
            lists,
            ListArrangements::default(),
            "a sort from a newer version resets the arrangements"
        );

        fs::write(
            folder.path().join("settings.json"),
            r#"{ "lists": { "watched": { "layout": "fromANewerVersion" } } }"#,
        )
        .unwrap();
        assert_eq!(
            store_in(&folder).get().lists,
            ListArrangements::default(),
            "a layout from a newer version resets the arrangements"
        );
    }

    #[test]
    fn reads_picker_layouts() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(
            store_in(&folder).get().pickers,
            PickerLayouts {
                items: PickerLayout {
                    view: PickerView::Gallery,
                    size: 2,
                    hide_downloaded: false,
                    group_by_type: false,
                },
                watched: PickerLayout {
                    view: PickerView::Gallery,
                    size: 2,
                    hide_downloaded: false,
                    group_by_type: false,
                },
                post_files: PickerLayout {
                    view: PickerView::Gallery,
                    size: 1,
                    hide_downloaded: false,
                    group_by_type: false,
                },
                queue_sources: PickerLayout {
                    view: PickerView::Gallery,
                    size: 2,
                    hide_downloaded: false,
                    group_by_type: false,
                },
                pending: PickerLayout {
                    view: PickerView::List,
                    size: 2,
                    hide_downloaded: false,
                    group_by_type: false,
                },
                history: PickerLayout {
                    view: PickerView::List,
                    size: 2,
                    hide_downloaded: false,
                    group_by_type: false,
                },
                torrent_files: PickerLayout {
                    view: PickerView::Gallery,
                    size: 3,
                    hide_downloaded: false,
                    group_by_type: false,
                },
            }
        );

        fs::write(
            folder.path().join("settings.json"),
            r#"{ "pickers": { "items": { "view": "masonry", "size": 4, "hideDownloaded": true }, "postFiles": { "view": "list" } } }"#,
        )
        .unwrap();
        let pickers = store_in(&folder).get().pickers;
        assert_eq!(
            pickers.items,
            PickerLayout {
                view: PickerView::Masonry,
                size: 4,
                hide_downloaded: true,
                group_by_type: false,
            }
        );
        assert_eq!(pickers.post_files.view, PickerView::List);
        assert!(
            !pickers.post_files.hide_downloaded,
            "settings from before Hide Downloaded show everything"
        );
        // From before Watched kept a layout of its own: it starts as Gallery at 120 px.
        assert_eq!(pickers.watched, PickerLayout::default());
        // From before the Queue had views: its own starts as Gallery.
        assert_eq!(pickers.queue_sources, PickerLayout::default());
        // From before Pending and History had views: they keep their rows.
        assert_eq!(pickers.pending.view, PickerView::List);
        assert_eq!(pickers.history.view, PickerView::List);
        // From before the files picker: its cards, at 160 px.
        assert_eq!(pickers.torrent_files.view, PickerView::Gallery);
        assert_eq!(pickers.torrent_files.size, 3);
    }

    #[test]
    fn a_picker_view_from_a_newer_version_resets_only_the_pickers() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(
            folder.path().join("settings.json"),
            r#"{
                "pickers": { "items": { "view": "fromTheFuture" } },
                "adding": { "watchClipboard": true }
            }"#,
        )
        .unwrap();

        let settings = store_in(&folder).get();
        assert_eq!(settings.pickers, PickerLayouts::default());
        assert!(settings.adding.watch_clipboard);
        assert!(!folder.path().join("settings.invalid.json").exists());
    }

    #[test]
    fn saved_picker_layouts_come_back() {
        let folder = tempfile::tempdir().unwrap();
        let layouts = PickerLayouts {
            items: PickerLayout {
                view: PickerView::List,
                size: 0,
                hide_downloaded: false,
                group_by_type: false,
            },
            watched: PickerLayout {
                view: PickerView::Masonry,
                size: 3,
                hide_downloaded: true,
                group_by_type: false,
            },
            post_files: PickerLayout {
                view: PickerView::Masonry,
                size: 5,
                hide_downloaded: false,
                group_by_type: false,
            },
            queue_sources: PickerLayout {
                view: PickerView::List,
                size: 3,
                hide_downloaded: false,
                group_by_type: false,
            },
            pending: PickerLayout {
                view: PickerView::Gallery,
                size: 1,
                hide_downloaded: false,
                group_by_type: false,
            },
            history: PickerLayout {
                view: PickerView::Masonry,
                size: 4,
                hide_downloaded: false,
                group_by_type: false,
            },
            torrent_files: PickerLayout {
                view: PickerView::List,
                size: 1,
                hide_downloaded: false,
                group_by_type: false,
            },
        };
        store_in(&folder)
            .update(|settings| settings.pickers = layouts)
            .unwrap();
        assert_eq!(store_in(&folder).get().pickers, layouts);
    }

    #[test]
    fn folded_headers_persist_normalize_and_fall_back_if_unreadable() {
        let folder = tempfile::tempdir().unwrap();
        let headers = FoldedHeaders {
            pending: vec![
                "/failed".to_owned(),
                "/needsAccount".to_owned(),
                "".to_owned(),
                "/failed".to_owned(),
                "/ready/bundle:pkg:1".to_owned(),
            ],
            queue: vec!["/downloading/youtube.com".to_owned()],
            watched: vec!["/disabled-site:youtube.com".to_owned()],
            history: vec!["/2026-12".to_owned()],
            torrents: vec!["/seeding".to_owned()],
        }
        .normalized();
        assert_eq!(
            headers.pending,
            vec!["/failed", "/needsAccount", "/ready/bundle:pkg:1"]
        );

        store_in(&folder)
            .update(|settings| settings.folded_headers = headers.clone())
            .unwrap();
        assert_eq!(store_in(&folder).get().folded_headers, headers);

        fs::write(
            folder.path().join("settings.json"),
            r#"{
                "foldedHeaders": { "pending": 42 },
                "adding": { "watchClipboard": true }
            }"#,
        )
        .unwrap();
        let recovered = store_in(&folder).get();
        assert_eq!(recovered.folded_headers, FoldedHeaders::default());
        assert!(recovered.adding.watch_clipboard);
    }

    #[test]
    fn grouping_by_status_from_before_0_1_69_becomes_its_own_switch() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(
            folder.path().join("settings.json"),
            r#"{ "lists": { "queue": { "group": "status", "sort": "site" } } }"#,
        )
        .unwrap();
        let queue = store_in(&folder).get().lists.queue;
        assert_eq!(
            queue,
            ListArrangement {
                group: ListGroup::None,
                by_status: true,
                sort: ListSort::Site,
                descending: false,
            }
        );
    }

    #[test]
    fn a_list_arrangement_from_a_newer_version_resets_only_the_arrangements() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(
            folder.path().join("settings.json"),
            r#"{
                "lists": { "queue": { "group": "fromTheFuture" } },
                "adding": { "watchClipboard": true }
            }"#,
        )
        .unwrap();

        let settings = store_in(&folder).get();
        assert_eq!(settings.lists, ListArrangements::default());
        assert!(settings.adding.watch_clipboard);
        assert!(!folder.path().join("settings.invalid.json").exists());
    }

    #[test]
    fn reads_adding_links_saved_before_the_shortcut_and_notifications() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(
            folder.path().join("settings.json"),
            r#"{ "adding": { "watchClipboard": true, "downloadRightAway": true } }"#,
        )
        .unwrap();

        let settings = store_in(&folder).get();
        assert_eq!(
            settings.adding,
            AddingSettings {
                watch_clipboard: true,
                download_right_away: true,
                clipboard_shortcut: None,
                notify: true,
                notify_failures: true,
                notify_finished: true,
                click_n_load: false,
                pick_in_full_page: true,
                custom_notifications: true,
                desktop_notification_mode: DesktopNotificationMode::Custom,
                notification_corner: NotificationCorner::Br,
                notification_show_countdown: true,
                notification_sound: false,
                notification_keep_history: true,
                prefetch_profiles: false,
            },
            "Click'n'Load stays off in settings saved before it, and pickers open in full page"
        );
        assert_eq!(settings.background, BackgroundSettings::default());
    }

    #[test]
    fn pixiv_takes_its_own_pace_once() {
        let read = |json: &str| {
            Settings::from_json(json.as_bytes())
                .unwrap()
                .downloads
                .pacing
                .pixiv
        };
        let old = r#""pacing": { "pixiv": { "atOnce": 1, "pause": { "min": 0, "max": 2 } } }"#;
        assert_eq!(
            read(&format!(
                r#"{{ "lastRunVersion": "0.2.16", "downloads": {{ {old} }} }}"#
            )),
            SitePace::PIXIV,
            "the pace every paced site started with, saved before Pixiv could be read"
        );
        let (major, minor, patch) = PIXIV_PACE_SINCE;
        assert_eq!(
            read(&format!(
                r#"{{ "lastRunVersion": "{major}.{minor}.{patch}", "downloads": {{ {old} }} }}"#
            )),
            SitePace::default(),
            "chosen since"
        );
        assert_eq!(
            read(
                r#"{ "lastRunVersion": "0.2.16", "downloads": { "pacing": { "pixiv": { "atOnce": 2, "pause": { "min": 0, "max": 2 } } } } }"#
            ),
            SitePace {
                at_once: 2,
                pause: PauseRange::SHORT,
            },
            "a pace of the user's own"
        );
        assert_eq!(read("{}"), SitePace::PIXIV);
    }

    #[test]
    fn carries_pauses_from_before_per_site_pacing_over() {
        let read = |json: &str| Settings::from_json(json.as_bytes()).unwrap().downloads;
        let untouched = read(
            r#"{ "downloads": { "postPause": { "min": 5, "max": 10 },
                "sitePauses": { "x": null, "pixiv": null, "tumblr": null } } }"#,
        );
        assert_eq!(
            untouched.pacing,
            SitePacing::default(),
            "the pause Instagram started with, and no pause, take the new ones to start with"
        );
        assert_eq!(untouched.pacing.instagram.pause, PauseRange::INSTAGRAM);
        assert_eq!(untouched.pacing.x.pause, PauseRange::SHORT);

        let chosen = read(
            r#"{ "downloads": { "postPause": { "min": 10, "max": 20 },
                "sitePauses": { "pixiv": { "min": 4, "max": 8 } } } }"#,
        );
        assert_eq!(
            chosen.pacing.instagram,
            SitePace {
                at_once: 1,
                pause: PauseRange { min: 10, max: 20 },
            }
        );
        assert_eq!(chosen.pacing.pixiv.pause, PauseRange { min: 4, max: 8 });
        assert_eq!(chosen.pacing.tumblr, SitePace::default());

        let saved = serde_json::to_vec(&Settings {
            downloads: DownloadSettings {
                pacing: SitePacing {
                    instagram: SitePace {
                        at_once: 2,
                        pause: PauseRange::INSTAGRAM_BEFORE,
                    },
                    ..SitePacing::default()
                },
                ..DownloadSettings::default()
            },
            ..Settings::default()
        })
        .unwrap();
        let again = Settings::from_json(&saved).unwrap().downloads.pacing;
        assert_eq!(
            again.instagram.pause,
            PauseRange::INSTAGRAM_BEFORE,
            "5 to 10 seconds chosen since is kept"
        );
        assert_eq!(again.instagram.at_once, 2);

        let fresh = read("{}");
        assert_eq!(fresh.pacing, SitePacing::default());
    }

    #[test]
    fn paces_each_site_with_its_own_pause() {
        let mut downloads = DownloadSettings::default();
        assert_eq!(
            downloads.pause_for("https://www.instagram.com/p/DfPQchkG1tg/"),
            Some(PauseRange::INSTAGRAM)
        );
        assert_eq!(
            downloads.pause_for("https://twitter.com/NASA/status/1"),
            Some(PauseRange::SHORT)
        );
        assert_eq!(
            downloads.pause_for("https://www.youtube.com/watch?v=1"),
            None
        );
        downloads.pacing.x.pause = PauseRange { min: 0, max: 0 };
        assert_eq!(
            downloads.pause_for("https://x.com/NASA/status/1"),
            None,
            "0 seconds is no pause"
        );
    }

    #[test]
    fn names_each_clipboard_shortcut_as_saved() {
        let saved = serde_json::to_string(&Some(ClipboardShortcut::CtrlShiftD)).unwrap();
        assert_eq!(saved, r#""ctrlShiftD""#);
        assert_eq!(ClipboardShortcut::AltShiftD.keys(), "Alt+Shift+D");
    }

    #[test]
    fn follows_windows_theme_until_one_is_picked() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(
            folder.path().join("settings.json"),
            r#"{ "background": { "keepInTray": true } }"#,
        )
        .unwrap();
        assert_eq!(store_in(&folder).get().appearance.theme, Theme::Auto);

        let store = store_in(&folder);
        store
            .update(|settings| settings.appearance.theme = Theme::Dark)
            .unwrap();
        assert_eq!(store_in(&folder).get().appearance.theme, Theme::Dark);

        let saved = serde_json::to_string(&Theme::Light).unwrap();
        assert_eq!(saved, r#""light""#);
    }

    #[test]
    fn downloads_go_to_a_tsundoku_folder_unless_one_is_chosen() {
        let mut downloads = DownloadSettings::default();
        assert!(default_download_folder().ends_with("Tsundoku Dev"));
        assert_eq!(downloads.resolved_folder(), default_download_folder());

        downloads.folder = Some(r"D:\Tsundoku".to_owned());
        assert_eq!(downloads.resolved_folder(), PathBuf::from(r"D:\Tsundoku"));

        downloads.folder = Some("  ".to_owned());
        assert_eq!(
            downloads.resolved_folder(),
            default_download_folder(),
            "blank is the default"
        );
    }

    #[test]
    fn a_portable_copys_downloads_beside_it_follow_it() {
        let portable = Path::new(r"E:\Tsundoku");
        assert_eq!(
            resolve_download_folder(Some(BESIDE_APP_DOWNLOADS), Some(portable)),
            PathBuf::from(r"E:\Tsundoku\Downloads")
        );
        assert_eq!(
            resolve_download_folder(Some(r"D:\Videos"), Some(portable)),
            PathBuf::from(r"D:\Videos"),
            "a full path stays as it is"
        );
        assert_eq!(
            resolve_download_folder(None, Some(portable)),
            default_download_folder()
        );
    }

    #[test]
    fn clean_up_empty_folders_defaults_off_and_round_trips() {
        assert!(!DownloadSettings::default().clean_up_empty_folders);
        let omitted: DownloadSettings = serde_json::from_str("{}").unwrap();
        assert!(!omitted.clean_up_empty_folders);
        let enabled = DownloadSettings {
            clean_up_empty_folders: true,
            ..DownloadSettings::default()
        };
        let json = serde_json::to_string(&enabled).unwrap();
        let parsed: DownloadSettings = serde_json::from_str(&json).unwrap();
        assert!(parsed.clean_up_empty_folders);
    }

    #[test]
    fn reads_tools_settings_saved_before_the_first_run_choices() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(
            folder.path().join("settings.json"),
            r#"{ "tools": { "ytDlp": { "source": "managed" } } }"#,
        )
        .unwrap();
        let tools = store_in(&folder).get().tools;
        assert_eq!(tools.folder, None);
        assert_eq!(tools.caches, None);

        let saved = serde_json::to_string(&Some(ToolCaches::DataFolder)).unwrap();
        assert_eq!(saved, r#""dataFolder""#);
    }

    #[test]
    fn carries_the_posts_folder_into_a_rule() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(
            folder.path().join("settings.json"),
            r#"{ "downloads": { "postsFolder": "D:\\Posts", "atOnce": 3 } }"#,
        )
        .unwrap();
        let settings = store_in(&folder).get();
        assert_eq!(
            settings.rules.list,
            vec![
                catch_all_rule(),
                posts_folder_rule(r"D:\Posts"),
                small_browser_downloads_rule()
            ]
        );
        assert_eq!(settings.downloads.at_once, 3);

        fs::write(
            folder.path().join("settings.json"),
            r#"{ "downloads": { "postsFolder": "D:\\Posts" }, "rules": { "list": [] } }"#,
        )
        .unwrap();
        assert_eq!(
            store_in(&folder).get().rules.list,
            vec![
                FolderRule {
                    enabled: false,
                    ..catch_all_rule()
                },
                small_browser_downloads_rule(),
            ],
            "saved rules stay as they are, with the catch-all back but off and starter rule once on upgrade"
        );

        fs::write(
            folder.path().join("settings.json"),
            r#"{ "rules": { "list": [
                { "id": "posts", "enabled": true, "conditions": [], "folder": "{site}" },
                { "id": "rule-1", "enabled": true, "conditions": [], "folder": "Mine" }
            ] } }"#,
        )
        .unwrap();
        let ids: Vec<String> = store_in(&folder)
            .get()
            .rules
            .list
            .into_iter()
            .map(|rule| rule.id)
            .collect();
        assert_eq!(
            ids,
            ["catch-all", "rule-1", SMALL_BROWSER_RULE_ID],
            "the posts rule becomes the catch-all, first"
        );

        fs::write(folder.path().join("settings.json"), "{}").unwrap();
        assert_eq!(
            store_in(&folder).get().rules.list,
            vec![catch_all_rule(), small_browser_downloads_rule()]
        );

        // Upgrading from 0.2.111 without the starter rule adds it once.
        fs::write(
            folder.path().join("settings.json"),
            r#"{ "lastRunVersion": "0.2.111", "rules": { "lastWins": true, "list": [
                { "id": "catch-all", "enabled": true, "conditions": [], "folder": "{site}" }
            ] } }"#,
        )
        .unwrap();
        assert_eq!(
            store_in(&folder).get().rules.list,
            vec![catch_all_rule(), small_browser_downloads_rule()]
        );

        // Once on 0.2.112+, deleting the starter rule does not bring it back.
        fs::write(
            folder.path().join("settings.json"),
            r#"{ "lastRunVersion": "0.2.112", "rules": { "lastWins": true, "list": [
                { "id": "catch-all", "enabled": true, "conditions": [], "folder": "{site}" }
            ] } }"#,
        )
        .unwrap();
        assert_eq!(store_in(&folder).get().rules.list, vec![catch_all_rule()]);
    }

    #[test]
    fn reverses_rules_from_before_the_last_one_won() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(
            folder.path().join("settings.json"),
            r#"{ "rules": { "list": [
                { "id": "rule-1", "enabled": true, "conditions": [], "folder": "First" },
                { "id": "rule-2", "enabled": true, "conditions": [], "folder": "Second" },
                { "id": "catch-all", "enabled": true, "conditions": [], "folder": "{site}" }
            ] } }"#,
        )
        .unwrap();
        let store = store_in(&folder);
        let rules = store.get().rules;
        let ids: Vec<&str> = rules.list.iter().map(|rule| rule.id.as_str()).collect();
        assert_eq!(
            ids,
            ["catch-all", "rule-2", "rule-1", SMALL_BROWSER_RULE_ID],
            "rule-1 decided first, so it's last"
        );
        assert!(rules.last_wins);

        store.update(|_| {}).unwrap();
        let ids: Vec<String> = store_in(&folder)
            .get()
            .rules
            .list
            .into_iter()
            .map(|rule| rule.id)
            .collect();
        assert_eq!(
            ids,
            ["catch-all", "rule-2", "rule-1", SMALL_BROWSER_RULE_ID],
            "saved in the new order, so it isn't reversed again"
        );
    }

    #[test]
    fn sets_an_unreadable_file_aside() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("settings.json"), "not json").unwrap();

        assert_eq!(store_in(&folder).get(), Settings::default());
        assert_eq!(
            fs::read_to_string(folder.path().join("settings.invalid.json")).unwrap(),
            "not json"
        );
        assert!(!folder.path().join("settings.json").exists());
    }

    #[test]
    fn browser_settings_default_to_take_and_round_trip() {
        let folder = tempfile::tempdir().unwrap();
        let store = store_in(&folder);
        assert_eq!(store.get().browser.take, TakeBrowserAction::Take);

        store
            .update(|settings| settings.browser.take = TakeBrowserAction::Adopt)
            .unwrap();
        assert_eq!(
            store_in(&folder).get().browser.take,
            TakeBrowserAction::Adopt
        );

        // The checkbox of before 0.3.15.
        for (saved, read) in [
            ("true", TakeBrowserAction::Take),
            ("false", TakeBrowserAction::Leave),
        ] {
            fs::write(
                folder.path().join("settings.json"),
                format!(r#"{{ "browser": {{ "take": {saved} }} }}"#),
            )
            .unwrap();
            assert_eq!(store_in(&folder).get().browser.take, read);
        }

        fs::write(
            folder.path().join("settings.json"),
            r#"{ "browser": { "take": "not-a-bool" } }"#,
        )
        .unwrap();
        assert_eq!(
            store_in(&folder).get().browser.take,
            TakeBrowserAction::Take
        );
    }

    #[test]
    fn migrates_untouched_disabled_small_browser_starter_to_adopt() {
        let folder = tempfile::tempdir().unwrap();
        let legacy_starter = r#"{
            "id": "browser-small-files",
            "name": "Small Browser Downloads",
            "enabled": false,
            "conditions": [
                { "field": "source", "operator": "is", "value": "browser" },
                { "field": "size", "operator": "under", "value": "5 MB" }
            ],
            "folder": "",
            "fileName": "",
            "takeBrowser": false
        }"#;
        fs::write(
            folder.path().join("settings.json"),
            format!(
                r#"{{ "lastRunVersion": "0.2.148", "rules": {{ "lastWins": true, "list": [
                    {{ "id": "catch-all", "enabled": true, "conditions": [], "folder": "{{site}}" }},
                    {legacy_starter}
                ] }} }}"#
            ),
        )
        .unwrap();
        let migrated = store_in(&folder).get();
        assert_eq!(
            migrated.rules.list[1].take_browser,
            Some(crate::rules::TakeBrowserAction::Adopt)
        );

        let enabled_legacy =
            legacy_starter.replacen(r#""enabled": false"#, r#""enabled": true"#, 1);
        fs::write(
            folder.path().join("settings.json"),
            format!(
                r#"{{ "lastRunVersion": "0.2.148", "rules": {{ "lastWins": true, "list": [
                    {{ "id": "catch-all", "enabled": true, "conditions": [], "folder": "{{site}}" }},
                    {enabled_legacy}
                ] }} }}"#
            ),
        )
        .unwrap();
        let kept = store_in(&folder).get();
        assert_eq!(
            kept.rules.list[1].take_browser,
            Some(crate::rules::TakeBrowserAction::Leave)
        );
        assert_eq!(kept.rules.skip_clipboard, crate::rules::SkipRule::default());
        assert_eq!(kept.rules.leave_browser, crate::rules::SkipRule::default());
    }

    #[test]
    fn persists_dismissed_long_paths_offer() {
        let folder = tempfile::tempdir().unwrap();
        let store = store_in(&folder);
        assert!(!store.dismissed_long_paths_offer());
        store.set_dismissed_long_paths_offer(true).unwrap();
        let raw = fs::read_to_string(folder.path().join("settings.json")).unwrap();
        assert!(raw.contains("\"dismissedLongPathsOffer\": true"));
        let reopened = store_in(&folder);
        assert!(reopened.dismissed_long_paths_offer());
    }

    #[test]
    fn defaults_and_migrates_removed_before_header_as_folded() {
        assert_eq!(
            FoldedHeaders::default().pending,
            vec![REMOVED_BEFORE_HEADER_KEY]
        );
        let folder = tempfile::tempdir().unwrap();
        fs::write(
            folder.path().join("settings.json"),
            r#"{ "lastRunVersion": "0.2.195", "foldedHeaders": { "pending": ["/failed"] } }"#,
        )
        .unwrap();
        let upgraded = store_in(&folder).get();
        assert_eq!(
            upgraded.folded_headers.pending,
            vec!["/failed", REMOVED_BEFORE_HEADER_KEY]
        );

        // Once upgraded to 0.2.196+, explicitly unfolding Removed Before (empty list) stays empty.
        fs::write(
            folder.path().join("settings.json"),
            r#"{ "lastRunVersion": "0.2.196", "foldedHeaders": { "pending": [] } }"#,
        )
        .unwrap();
        let unfolded = store_in(&folder).get();
        assert!(unfolded.folded_headers.pending.is_empty());
    }

    #[test]
    fn migrates_legacy_site_containers_to_site_cookie_sources_without_overwriting() {
        let parsed = Settings::from_json(
            br#"{
                "downloads": {
                    "siteContainers": {
                        "https://www.X.com/i/history/likes": "firefox-container-6",
                        "bsky.app": "firefox-container-2"
                    },
                    "siteCookieSources": {
                        "bsky.app": { "browser": "chrome", "profile": "Profile 1" }
                    }
                }
            }"#,
        )
        .unwrap();
        assert_eq!(
            parsed.downloads.site_cookie_sources.get("x.com"),
            Some(&CookieSource {
                browser: None,
                profile: None,
                container: Some("firefox-container-6".to_owned()),
            })
        );
        assert_eq!(
            parsed.downloads.site_cookie_sources.get("bsky.app"),
            Some(&CookieSource {
                browser: Some(CookiesBrowser::Chrome),
                profile: Some("Profile 1".to_owned()),
                container: None,
            })
        );
    }

    #[test]
    fn adds_ask_every_time_preset_once_when_upgrading_before_0_2_202() {
        let upgraded = Settings::from_json(
            br#"{
                "lastRunVersion": "0.2.201",
                "presets": {
                    "defaultId": "best-video",
                    "list": [
                        {
                            "id": "best-video",
                            "name": "Best Video",
                            "output": { "kind": "video", "maxHeight": null, "container": "mkv" },
                            "fileName": "%(title).150B [%(id)s].%(ext)s",
                            "folder": null,
                            "embedMetadata": true,
                            "embedThumbnail": true,
                            "embedChapters": true,
                            "embedSubtitles": false,
                            "subtitleLanguages": "en.*",
                            "sponsorBlock": "off",
                            "extraArguments": ""
                        }
                    ]
                }
            }"#,
        )
        .unwrap();
        assert!(
            upgraded
                .presets
                .list
                .iter()
                .any(|preset| preset.id == crate::presets::ASK_PRESET_ID)
        );

        let after_removal = Settings::from_json(
            br#"{
                "lastRunVersion": "0.2.202",
                "presets": {
                    "defaultId": "best-video",
                    "list": [
                        {
                            "id": "best-video",
                            "name": "Best Video",
                            "output": { "kind": "video", "maxHeight": null, "container": "mkv" },
                            "fileName": "%(title).150B [%(id)s].%(ext)s",
                            "folder": null,
                            "embedMetadata": true,
                            "embedThumbnail": true,
                            "embedChapters": true,
                            "embedSubtitles": false,
                            "subtitleLanguages": "en.*",
                            "sponsorBlock": "off",
                            "extraArguments": ""
                        }
                    ]
                }
            }"#,
        )
        .unwrap();
        assert!(
            after_removal
                .presets
                .list
                .iter()
                .any(|preset| preset.id == crate::presets::ASK_PRESET_ID)
        );
    }

    #[test]
    fn navigation_remembers_working_views_only_and_survives_a_newer_choice() {
        let mut navigation = NavigationSettings::default();
        assert_eq!(navigation.start_page, StartPage::LastVisited);
        assert_eq!(navigation.last_visited, None);
        assert!(navigation.switch_when_items_arrive);
        assert!(navigation.switch_to_feeds_when_found);
        navigation.visited(StartView::Torrents);
        navigation.visited(StartView::Rules);
        navigation.visited(StartView::Presets);
        assert_eq!(navigation.last_visited, Some(StartView::Torrents));
        navigation.visited(StartView::History);
        assert_eq!(navigation.last_visited, Some(StartView::History));

        let parsed = Settings::from_json(
            br#"{ "navigation": { "startPage": "fixed", "fixedView": "watched", "lastVisited": "pending" } }"#,
        )
        .unwrap();
        assert_eq!(parsed.navigation.start_page, StartPage::Fixed);
        assert_eq!(parsed.navigation.fixed_view, StartView::Watched);
        assert_eq!(parsed.navigation.last_visited, Some(StartView::Pending));
        assert!(
            parsed.navigation.switch_when_items_arrive,
            "on unless turned off"
        );
        let newer =
            Settings::from_json(br#"{ "navigation": { "startPage": "dashboard" } }"#).unwrap();
        assert_eq!(newer.navigation, NavigationSettings::default());
    }

    #[test]
    fn double_click_settings_default_normalize_migrate_and_round_trip() {
        let defaults = DoubleClickSettings::default();
        assert_eq!(defaults.global, DoubleClickAction::InApp);
        assert_eq!(defaults.images, None);
        assert_eq!(defaults.videos, None);
        assert_eq!(defaults.audio, None);
        assert_eq!(defaults.documents, None);
        assert_eq!(defaults.text_and_code, None);
        assert_eq!(defaults.archives, None);
        assert_eq!(defaults.executables, Some(DoubleClickAction::System));
        assert!(!defaults.confirm_launch_executables);
        assert_eq!(defaults.clone().normalized(), defaults);

        let clamped = DoubleClickSettings {
            executables: Some(DoubleClickAction::InApp),
            confirm_launch_executables: true,
            ..defaults.clone()
        }
        .normalized();
        assert_eq!(clamped.executables, Some(DoubleClickAction::System));
        assert!(clamped.confirm_launch_executables);

        // The untouched default of an older version: inheriting In-App, whose confirmation could never show.
        let untouched = DoubleClickSettings {
            executables: None,
            confirm_launch_executables: true,
            ..defaults.clone()
        }
        .normalized();
        assert_eq!(untouched, defaults);

        // Inheriting System or Folder keeps the confirmation; only the In-App default never reached it.
        let inheriting_system = DoubleClickSettings {
            global: DoubleClickAction::System,
            executables: None,
            confirm_launch_executables: true,
            ..defaults.clone()
        }
        .normalized();
        assert_eq!(
            inheriting_system.executables,
            Some(DoubleClickAction::System)
        );
        assert!(inheriting_system.confirm_launch_executables);

        let chosen = DoubleClickSettings {
            executables: Some(DoubleClickAction::System),
            confirm_launch_executables: true,
            ..defaults.clone()
        }
        .normalized();
        assert!(chosen.confirm_launch_executables);
        let folder = DoubleClickSettings {
            executables: Some(DoubleClickAction::Folder),
            ..defaults.clone()
        }
        .normalized();
        assert_eq!(folder.executables, Some(DoubleClickAction::Folder));

        for legacy_json in [
            br#"{ "downloads": { "doubleClickPreview": false } }"#.as_slice(),
            br#"{ "downloads": { "doubleClickPreview": true } }"#.as_slice(),
        ] {
            let parsed = Settings::from_json(legacy_json).expect("legacy settings parse");
            assert_eq!(parsed.downloads.double_click, defaults);
        }

        let custom = br#"{
            "downloads": {
                "doubleClick": {
                    "global": "folder",
                    "videos": "system",
                    "executables": "inApp",
                    "confirmLaunchExecutables": false
                }
            }
        }"#;
        let parsed = Settings::from_json(custom).expect("custom doubleClick parse");
        assert_eq!(
            parsed.downloads.double_click.global,
            DoubleClickAction::Folder
        );
        assert_eq!(
            parsed.downloads.double_click.videos,
            Some(DoubleClickAction::System)
        );
        assert_eq!(
            parsed.downloads.double_click.executables,
            Some(DoubleClickAction::System)
        );
        assert!(!parsed.downloads.double_click.confirm_launch_executables);

        let encoded = serde_json::to_vec(&parsed).expect("serialize settings");
        let reparsed = Settings::from_json(&encoded).expect("round-trip settings");
        assert_eq!(
            reparsed.downloads.double_click,
            parsed.downloads.double_click
        );
    }

    #[test]
    fn whats_new_auto_open_defaults_to_true() {
        assert!(Settings::default().whats_new.auto_open);
        let legacy = Settings::from_json(br#"{}"#).expect("empty settings parse");
        assert!(legacy.whats_new.auto_open);
        let disabled = Settings::from_json(br#"{ "whatsNew": { "autoOpen": false } }"#)
            .expect("whatsNew settings parse");
        assert!(!disabled.whats_new.auto_open);
    }

    #[test]
    fn update_mode_defaults_to_notify_and_round_trips() {
        assert_eq!(Settings::default().update_mode, UpdateMode::Notify);
        let legacy = Settings::from_json(br#"{}"#).expect("empty settings parse");
        assert_eq!(legacy.update_mode, UpdateMode::Notify);
        let invalid = Settings::from_json(br#"{ "updateMode": "invalid" }"#)
            .expect("invalid updateMode falls back");
        assert_eq!(invalid.update_mode, UpdateMode::Notify);
        let auto = Settings::from_json(br#"{ "updateMode": "auto" }"#).expect("auto parses");
        assert_eq!(auto.update_mode, UpdateMode::Auto);
    }
}
