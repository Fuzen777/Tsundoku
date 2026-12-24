//! Rules: how a download goes, picked from what it is ("when the site is Instagram and the uploader is natgeo, save in
//! D:\Hydrus\natgeo"; "when the site is SoundCloud, start as Audio MP3"). A rule does up to four things: picks the
//! folder, the preset a video starts with, whether a copied or sent link downloads right away, and whether the archives
//! a download brings are unpacked, and where. For each, the last rule that's on, does it and matches decides (the
//! bottom-most in the Rules view), so one rule can pick the preset and an earlier one the folder. With no rule picking
//! the folder, the preset's own folder, then the catch-all (the first rule, which takes everything else), then the
//! download folder; with none picking the preset, the one picked by hand or the default; with none picking Download
//! Right Away or unpacking, Settings. A rule picked by hand for one link (Pending) decides everything it sets for it, before
//! any other rule (`picked_rule`). Kept in `settings.json`, edited in the Rules view.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Deserializer, Serialize};
use ts_rs::TS;

use crate::browsers::CookieSource;
use crate::file_types::{self, FileType, FileTypeList};
use crate::hosts::Host;
use crate::metadata::{PixivWorkType, TagLanguage, VideoInfo, tag_list};
use crate::name_parts::{NamePart, join_leaving_out};
use crate::post_names::{self, PostNameError};
use crate::presets::Preset;
use crate::room;
use crate::settings::{SettingsError, SettingsStore, UnpackPlace};
use crate::sites;

pub mod examples;
pub mod explain;
pub mod suggestions;
pub mod trial;

/// The ID of the catch-all, the rule every install starts with: every download the other rules don't take goes in a
/// folder for its site. It's always the first rule, so every other rule overrides it, has no conditions, and comes
/// after a preset's own folder. It can be edited or turned off but not deleted.
pub const CATCH_ALL_RULE_ID: &str = "catch-all";

/// The catch-all's ID from 0.1.11 to 0.1.29, when it was the posts rule and took only posts of images.
const POSTS_RULE_ID: &str = "posts";

/// Replaced in a rule's folder by the download's site, such as "Instagram". The others are in `placeholder_value`.
const SITE_PLACEHOLDER: &str = "site";

/// The most characters a placeholder fills in a folder, so a long title doesn't make a path longer than Windows takes.
/// A tag list is cut at a tag to as much, and a post file's name fits its tag lists to its path instead
/// (`post_names::name_room`).
pub(crate) const LONGEST_PLACEHOLDER: usize = 80;

/// The longest name a file or folder can have on NTFS, in UTF-16 units (`path_length`).
pub(crate) const LONGEST_NAME: usize = 255;

/// A conditional `Save In` destination branch on a `FolderRule`, evaluated bottom-up (last matching branch wins).
/// Relative paths resolve inside the rule's base `folder` (or the download folder when base `folder` is empty);
/// absolute paths override the base folder completely.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FolderOverride {
    pub conditions: Vec<RuleCondition>,
    pub folder: String,
}

/// When every condition matches a download, it goes in `folder` (unless a conditional `folder_overrides` branch
/// matches), starts with `preset_id`, downloads right away or not and has its archives unpacked as `unpack` says,
/// each when set. A rule sets at least one; the catch-all only its folder (and optional overrides).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FolderRule {
    /// Stays the same when the rule is edited or moved: "catch-all" for the rule every install starts with,
    /// "rule-<n>" for the others. Empty for a rule not saved yet; saving gives it one.
    pub id: String,
    /// What the UI calls it instead of "Rule 3", or empty for its number. Trimmed when saved; missing in rules saved
    /// before 0.1.91.
    #[serde(default)]
    pub name: String,
    /// A rule that's off is kept but skipped.
    pub enabled: bool,
    /// Applied only by hand, to one link at a time (Apply a Rule…), never because it matches (`applies_by_itself`):
    /// whatever its conditions, it then decides what it sets, and its conditions only fill `{1}` to `{9}` from that
    /// link. Always on, never the catch-all, it doesn't pick Download Right Away (decided before anything is picked by
    /// hand), and it comes after the other rules (`with_catch_all_first`). Missing (false) in rules saved before 0.2.7.
    #[serde(default)]
    pub manual: bool,
    /// Each joined to the one before by its own `join`: conditions joined by OR are alternatives, and AND joins those
    /// groups, so "A OR B AND C" is (A or B) and C. A rule without any matches every download.
    pub conditions: Vec<RuleCondition>,
    /// How 0.1.89 and 0.1.90 joined every condition of the rule, read only: `with_catch_all_first` moves an OR onto
    /// each condition, and it's never written again.
    #[serde(default, skip_serializing)]
    #[ts(skip)]
    pub join: ConditionJoin,
    /// Where matching downloads go, or empty to leave the folder to the rules before it. `{site}` and `{uploader}`
    /// become the download's, and a folder that isn't a full path is inside the download folder. Empty rather than
    /// missing, so a version from before 0.1.35 still reads the rule.
    pub folder: String,
    /// Conditional destination overrides evaluated bottom-up after the rule itself matches (last matching condition
    /// wins); empty falls back to `folder` above. Missing in rules saved before 0.2.146 and omitted while empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folder_overrides: Vec<FolderOverride>,
    /// How the files of matching posts, and a matching file host's link of one file, are named, as Settings → Posts
    /// of Images names posts' (`post_names`, with `{account}`, `{date}`, `{post}`, `{number}` and `{site}`), plus `{1}`
    /// to `{9}` from the rule's pattern; empty to leave it to the rules before it, then Settings or the file's own
    /// name. Videos keep their preset's name. See `file_name`. Missing in rules saved before 0.1.96.
    #[serde(default)]
    pub file_name: String,
    /// What a placeholder in `folder` or `file_name` becomes when the download has no value for it, such as `{account}`
    /// for a file host: a word in its place, or nothing. Missing in rules saved before 0.1.101.
    #[serde(default)]
    pub missing_values: MissingValues,
    /// The preset matching videos start with, by its ID, or `None` to leave it to the rules before it. A rule that
    /// checks the kind or the preset can't pick one (`can_pick_preset`), since both depend on the preset.
    #[serde(default)]
    pub preset_id: Option<String>,
    /// Whether matching links that Download Right Away covers (copied, or sent with the clipboard shortcut or from a
    /// browser) start once read, or `None` to leave it to the rules before it, then Settings.
    #[serde(default)]
    pub download_right_away: Option<bool>,
    /// Whether the archives matching downloads bring are unpacked, and where, or `None` to leave it to the rules before
    /// it, then Settings → Archives. Missing in rules saved before 0.1.136.
    #[serde(default)]
    pub unpack: Option<RuleUnpacking>,
    /// Whether matching torrents seed once their files are complete (as Settings → Torrents says), or not at all, or
    /// `None` to leave it to the rules before it, then Settings. Not seeding suits a folder another app takes files
    /// from: the torrent ends once its files are there, rather than seed from files about to go. Missing in rules saved
    /// before 0.2.74, and left out of the JSON while `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub seed: Option<bool>,
    /// The torrents' root folder for matching torrents (TSUN-083), over Settings → Torrents → Torrent Folder: where
    /// their split archives seed from, where Unfinished Torrents is by default, and what a folder that isn't a full
    /// path is inside. `None` to leave it to the rules before it, then Settings. Missing in rules saved before 0.2.169,
    /// and left out of the JSON while `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub torrent_folder: Option<String>,
    /// Whether matching browser downloads are taken into Tsundoku (`Take`), downloaded in the browser with zero probe
    /// and adopted once complete (`Adopt`), left to the browser (`Leave`), or follow Settings → Browser (`None`). Only
    /// automatic rules set this. Missing in rules saved before 0.2.112, upgraded from `bool` in 0.2.149.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub take_browser: Option<TakeBrowserAction>,
    /// Where matching downloads read browser cookies from (overrides Settings → Cookies per-site default and
    /// Automatic). Missing in rules saved before 0.2.200, and omitted from JSON while `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cookies_from: Option<CookieSource>,
    /// Override Settings → Archives → Inspect Remote ZIP Contents for matching direct HTTP `.zip` links (`TSUN-130`).
    /// `None` leaves the decision to earlier rules, then Settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub inspect_remote_zip: Option<bool>,
}

/// How browser downloads are handled, by an automatic rule (`FolderRule.take_browser`) or else by Settings
/// (`BrowserSettings.take`). Deserializes both the `true`/`false` of older settings and `"take"` / `"adopt"` / `"leave"`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum TakeBrowserAction {
    #[default]
    Take,
    Adopt,
    Leave,
}

impl TakeBrowserAction {
    /// Its name, as the UI labels the choice.
    pub fn label(self) -> &'static str {
        match self {
            Self::Take => "Take",
            Self::Adopt => "Adopt",
            Self::Leave => "Leave",
        }
    }

    /// Whether Tsundoku actively cancels and takes the stream during offer probing.
    pub fn takes_actively(self) -> bool {
        matches!(self, Self::Take)
    }

    /// Whether the browser downloads uninterrupted (zero probe) and Tsundoku adopts the file once finished.
    pub fn adopts(self) -> bool {
        matches!(self, Self::Adopt)
    }

    /// Whether Tsundoku should adopt a finished browser download (both `Take` fallback and `Adopt`).
    pub fn allows_adopt(self) -> bool {
        matches!(self, Self::Take | Self::Adopt)
    }

    /// Whether matching browser downloads stay completely with the browser.
    pub fn leaves(self) -> bool {
        matches!(self, Self::Leave)
    }
}

impl<'de> Deserialize<'de> for TakeBrowserAction {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct TakeBrowserVisitor;

        impl serde::de::Visitor<'_> for TakeBrowserVisitor {
            type Value = TakeBrowserAction;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("a boolean or \"take\", \"adopt\", or \"leave\"")
            }

            fn visit_bool<E>(self, value: bool) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                Ok(if value {
                    TakeBrowserAction::Take
                } else {
                    TakeBrowserAction::Leave
                })
            }

            fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                match value.to_ascii_lowercase().as_str() {
                    "take" => Ok(TakeBrowserAction::Take),
                    "adopt" => Ok(TakeBrowserAction::Adopt),
                    "leave" => Ok(TakeBrowserAction::Leave),
                    _ => Err(E::unknown_variant(value, &["take", "adopt", "leave"])),
                }
            }
        }

        deserializer.deserialize_any(TakeBrowserVisitor)
    }
}

/// What a rule says of the archives a matching download brings, over Settings → Archives, or a watched source of its
/// downloads' (`watched::WatchedSource::unpack`), over the rules too: left as they are, or unpacked to a place
/// (`UnpackPlace`). The passwords and what becomes of an archive after are Settings' alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum RuleUnpacking {
    /// Left as they were downloaded, even while Settings unpacks archives.
    Off,
    Smart,
    ArchiveFolder,
    InPlace,
}

impl RuleUnpacking {
    /// Where the archives go, or `None` when they're left as they are.
    pub fn place(self) -> Option<UnpackPlace> {
        match self {
            Self::Off => None,
            Self::Smart => Some(UnpackPlace::Smart),
            Self::ArchiveFolder => Some(UnpackPlace::ArchiveFolder),
            Self::InPlace => Some(UnpackPlace::InPlace),
        }
    }
}

/// How a condition joins the one before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ConditionJoin {
    /// AND: both must match, "when the site is X AND the uploader is natgeo".
    #[default]
    All,
    /// OR: either is enough, "when the site is X OR the site is Bluesky".
    Any,
}

/// What a placeholder becomes in a rule's folder and file name when the download has no value for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum MissingValues {
    /// A word stands in for it in the folder: Unknown, No Playlist for `{playlist}`, Untitled for `{title}`, the kind for
    /// `{preset}`. In the file name, `{account}` becomes the site, and an unknown date or a group the pattern didn't
    /// capture is left out (`name_parts::join_leaving_out`), as Settings → Posts of Images does.
    #[default]
    StandIn,
    /// It's left out with the text that separates it from the placeholder before it (or after it, when it's the first),
    /// and a folder of the path whose placeholders all have no value goes with its separator: `{site}\{account}` is
    /// `MediaFire`. In the file name, `{account}` too.
    LeaveOut,
}

/// One test of a download: its `field` compared to `value`, ignoring case unless `case_sensitive`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RuleCondition {
    pub field: RuleField,
    pub operator: RuleOperator,
    /// What it compares to: for Is, Is Not, Contains and Doesn't Contain, a list, one value a line, of which any is
    /// enough (`listed_values`; one value without a line break, as before 0.2.73); for Matches and Doesn't Match, one
    /// pattern. For `Kind`, file types' IDs ("videos", `FileType::id`); for `Source`, `DownloadSource`s ("post"); for
    /// `Preset`, presets' IDs; for `Size`, a number and its unit ("30 GB", `size_limit`).
    pub value: String,
    /// Whether the text, or the pattern, must match letter case too. Off by default, and for conditions saved
    /// before 0.1.90. The kind, the source, the preset and the size ignore it.
    #[serde(default)]
    pub case_sensitive: bool,
    /// How it joins the condition before it (AND unless set, and for conditions saved before 0.1.92); the first
    /// condition's is ignored.
    #[serde(default)]
    pub join: ConditionJoin,
}

/// What a condition looks at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum RuleField {
    /// The site, by any of its names: "YouTube", "youtube" or "youtube.com".
    Site,
    /// The channel or account, by its name or its handle ("National Geographic" or "natgeo").
    Uploader,
    Title,
    /// The link to the video, post, or downloaded file.
    Link,
    /// The web page a browser download came from (`DirectDetails::page`), if any.
    Page,
    /// What it holds, as a file type (Settings → File Types): Videos, Images, Archives… (`file_types::content_type`).
    /// Before 0.2.95 it was video, audio, a post, a file host's files or a torrent, which `FolderRule::with_kinds_split`
    /// turns into Kind and Source conditions.
    Kind,
    /// Where it comes from: a video site, a post, a file host or a torrent (`DownloadSource`).
    Source,
    /// The preset, by its ID or its name. A post has none.
    Preset,
    /// Its tags, each by its name or its English one (`VideoInfo::tags`): the download has one of the condition's, or
    /// none of them.
    Tags,
    /// A torrent's trackers, each by its address or its site ("tracker.example.org"): any of them matches, and Is Not
    /// or Doesn't Contain means none does. Anything but a torrent has none.
    Tracker,
    /// What the download takes (`RuleSubject::size`), compared with Over or Under. One whose size isn't known matches
    /// neither.
    Size,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum RuleOperator {
    Is,
    IsNot,
    Contains,
    DoesNotContain,
    /// The value is a pattern (a regular expression), found anywhere in the text, ignoring case. The groups it
    /// captures can go in the rule's folder as `{1}` to `{9}`.
    Matches,
    DoesNotMatch,
    /// For the size alone: larger than the value.
    Over,
    /// For the size alone: smaller than the value.
    Under,
}

/// What a download is: a video or audio by its preset, a post of images, a file host's files, or a torrent. The
/// history keeps it for its Kind filter; the rules' Kind condition looked at it before 0.2.95.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum DownloadKind {
    Video,
    Audio,
    Post,
    File,
    Torrent,
}

impl DownloadKind {
    /// As `{kind}` put it in a folder before 0.2.95, and `{preset}` still does for what has no preset: "Videos",
    /// "Audio", "Posts", "Files" or "Torrents".
    pub fn folder_name(self) -> &'static str {
        match self {
            Self::Video => "Videos",
            Self::Audio => "Audio",
            Self::Post => "Posts",
            Self::File => "Files",
            Self::Torrent => "Torrents",
        }
    }

    /// As a condition's value holds it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Video => "video",
            Self::Audio => "audio",
            Self::Post => "post",
            Self::File => "file",
            Self::Torrent => "torrent",
        }
    }
}

/// Where a download comes from, for the rules' Source condition and `{source}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum DownloadSource {
    /// A video site's video or audio, through yt-dlp.
    Media,
    /// A post of images, videos or files, through gallery-dl or Tsundoku's own readers.
    Post,
    /// A file host's file or shared folder (`hosts`).
    FileHost,
    /// A file downloaded through the browser extension (taken or adopted direct HTTP download).
    Browser,
    Torrent,
}

impl DownloadSource {
    /// As a condition's value holds it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Media => "media",
            Self::Post => "post",
            Self::FileHost => "fileHost",
            Self::Browser => "browser",
            Self::Torrent => "torrent",
        }
    }

    /// As `{source}` puts it in a folder.
    pub fn folder_name(self) -> &'static str {
        match self {
            Self::Media => "Video Sites",
            Self::Post => "Posts",
            Self::FileHost => "File Hosts",
            Self::Browser => "Browser",
            Self::Torrent => "Torrents",
        }
    }
}

/// Input for resolving a video's rule-picked preset in a batch (`rule_presets`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RulePresetQuery {
    pub video: VideoInfo,
    #[serde(default)]
    pub rule_id: Option<String>,
}

/// The preset a rule picks for a video, and which rule, for the preview card and Pending.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RulePreset {
    pub preset_id: String,
    /// The rule, numbered from 1 as the Rules view lists them.
    pub rule: u32,
}

/// Input for resolving a download's destination in a batch (`download_destinations`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DestinationQuery {
    pub video: VideoInfo,
    #[serde(default)]
    pub preset_id: Option<String>,
    #[serde(default)]
    pub rule_id: Option<String>,
}

/// Whether copied and sent links start once read, and the rule that says so, for Rules' Test a Link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RightAwayRule {
    pub download_right_away: bool,
    /// The rule, numbered from 1 as the Rules view lists them.
    pub rule: u32,
}

/// How a download's archives are unpacked by the rules, and the rule that says so, for Rules' Test a Link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct UnpackingRule {
    pub unpacking: RuleUnpacking,
    /// The rule, numbered from 1 as the Rules view lists them.
    pub rule: u32,
}

/// Whether a torrent seeds by the rules, and the rule that says so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeedingRule {
    pub seed: bool,
    /// The rule, numbered from 1 as the Rules view lists them.
    pub rule: u32,
}

/// The torrents' root folder by the rules, and the rule that says so.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TorrentFolderRule {
    pub folder: String,
    /// The rule, numbered from 1 as the Rules view lists them.
    pub rule: u32,
}

/// Where matching downloads read browser cookies from, and the rule that says so.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CookiesFromRule {
    pub cookies_from: CookieSource,
    /// The rule, numbered from 1 as the Rules view lists them.
    pub rule: u32,
}

/// Whether matching direct `.zip` links are inspected via HTTP `Range` requests, and the rule that says so (`TSUN-130`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct InspectRemoteZipRule {
    pub inspect: bool,
    /// The rule, numbered from 1 as the Rules view lists them.
    pub rule: u32,
}

/// Whether browser downloads are taken by the rules, and the rule that says so, for Rules' Test a Link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TakeBrowserRule {
    pub take_browser: TakeBrowserAction,
    /// The rule, numbered from 1 as the Rules view lists them.
    pub rule: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub name: Option<String>,
}

/// Where a download goes, and what decided it, for the preview card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Destination {
    pub folder: String,
    pub source: DestinationSource,
    /// When a rule's conditional `folder_overrides` branch decided the folder, which 1-based branch won (`1` = first).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub folder_override: Option<u32>,
    /// When the rule picked for the download is a manual one its conditions don't match, which still applies: the UI
    /// warns of it (Fuzen's answer to `manual-rule-not-matching` on Open Decisions).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub picked_mismatch: Option<PickedMismatch>,
}

/// A manual rule picked for a download whose conditions don't match it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PickedMismatch {
    /// The rule, numbered from 1 as the Rules view lists them.
    pub rule: u32,
    /// Whether its pattern found nothing in the download, so `{1}` to `{9}` have no value.
    pub nothing_captured: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum DestinationSource {
    /// A rule, numbered from 1 as the Rules view lists them.
    Rule { number: u32 },
    /// The preset's own folder.
    Preset,
    /// The download folder (Settings → Downloads).
    DownloadFolder,
    /// A folder picked for this one download, which the rules don't change.
    Chosen,
    /// A named download package (`packages`), whose folder takes precedence over automatic rules.
    Package {
        #[ts(type = "number")]
        id: i64,
        name: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, thiserror::Error)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum RuleError {
    /// The catch-all without a folder. Rules are numbered from 1.
    #[error("rule {rule} has no folder")]
    EmptyFolder { rule: u32 },
    /// A conditional Save In branch without a folder. Rules are numbered from 1.
    #[error("a conditional folder of rule {rule} is empty")]
    EmptyOverrideFolder { rule: u32 },
    /// A rule that picks neither a folder, a file name, a preset, whether to download right away, how to unpack nor
    /// whether torrents seed.
    #[error("rule {rule} does nothing")]
    NoAction { rule: u32 },
    /// A rule that picks the preset but checks the kind, the preset or the size, which all depend on it.
    #[error("rule {rule} picks the preset but checks the kind, the preset or the size")]
    CircularPreset { rule: u32 },
    /// A condition with nothing to compare to.
    #[error("a condition of rule {rule} is empty")]
    EmptyValue { rule: u32 },
    /// A file name for posts that Settings → Posts of Images would refuse too.
    #[error("rule {rule}'s file name can't be used: {error}")]
    FileName { rule: u32, error: PostNameError },
    /// A condition's pattern that isn't a valid regular expression, and what's wrong with it.
    #[error("a pattern of rule {rule} isn't valid: {detail}")]
    InvalidPattern { rule: u32, detail: String },
    /// A Size condition whose value isn't a number and a unit (`size_limit`).
    #[error("a size of rule {rule} isn't valid")]
    InvalidSize { rule: u32 },
    #[error("couldn't save: {detail}")]
    Storage { detail: String },
}

impl From<SettingsError> for RuleError {
    fn from(error: SettingsError) -> Self {
        Self::Storage {
            detail: error.to_string(),
        }
    }
}

/// The rules in `settings.json`, in the Rules view's order: the last one that matches decides.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RulesSettings {
    pub list: Vec<FolderRule>,
    /// Whether `list` is in the order of 0.1.86 and later, where the last matching rule decides and the catch-all is
    /// first. Missing (false) in a file from before, whose first matching rule decided with the catch-all last: reading
    /// it reverses the list (`Settings::from_json`), so every rule keeps deciding what it did.
    #[serde(default)]
    pub last_wins: bool,
    /// Whether the disabled starter rule for small browser downloads (`SMALL_BROWSER_RULE_ID`) was added once.
    /// Missing (`false`) in settings saved before 0.2.112, even though `Default` starts `true` for new installs.
    #[serde(default = "missing_starter_flag")]
    pub browser_starter_added: bool,
    /// Built-in condition-only rule that keeps matching copied links out of automatic clipboard watching.
    #[serde(default)]
    pub skip_clipboard: SkipRule,
    /// Built-in condition-only hard override rule that keeps matching browser downloads with the browser.
    #[serde(default)]
    pub leave_browser: SkipRule,
}

/// Built-in conditions-only skip rule (`Skip from Clipboard` or `Leave to Browser`).
/// Empty `conditions` means inactive (matches nothing).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct SkipRule {
    pub enabled: bool,
    pub conditions: Vec<RuleCondition>,
}

impl Default for SkipRule {
    fn default() -> Self {
        Self {
            enabled: true,
            conditions: Vec::new(),
        }
    }
}

/// Pair of built-in condition-only skip rules exposed together for the Rules view and storage.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct SkipRules {
    pub skip_clipboard: SkipRule,
    pub leave_browser: SkipRule,
}

fn missing_starter_flag() -> bool {
    false
}

impl Default for RulesSettings {
    fn default() -> Self {
        Self {
            list: vec![catch_all_rule(), small_browser_downloads_rule()],
            last_wins: true,
            browser_starter_added: true,
            skip_clipboard: SkipRule::default(),
            leave_browser: SkipRule::default(),
        }
    }
}

/// The ID of the disabled starter rule leaving small browser downloads to the browser (`small_browser_downloads_rule`).
pub const SMALL_BROWSER_RULE_ID: &str = "browser-small-files";

/// The rules with the catch-all first, where it always is, without conditions, since it takes everything, and picking
/// only a folder. The posts rule of 0.1.11 to 0.1.29 ("kind is post → {site}") becomes it, keeping its folder and
/// whether it's on. A list without either (the posts rule could be deleted in 0.1.11 to 0.1.18) gets it back turned
/// off, so where downloads go doesn't change. Manual rules come last, in their order, on and without Download Right
/// Away (`FolderRule::manual`).
pub fn with_catch_all_first(rules: Vec<FolderRule>) -> Vec<FolderRule> {
    let (found, rules): (Vec<_>, Vec<_>) = rules
        .into_iter()
        .map(FolderRule::with_joins_on_conditions)
        .partition(|rule| rule.id == CATCH_ALL_RULE_ID || rule.id == POSTS_RULE_ID);
    let catch_all = match found.into_iter().next() {
        Some(rule) => FolderRule {
            id: CATCH_ALL_RULE_ID.to_owned(),
            manual: false,
            conditions: Vec::new(),
            file_name: String::new(),
            preset_id: None,
            download_right_away: None,
            unpack: None,
            seed: None,
            torrent_folder: None,
            take_browser: None,
            cookies_from: None,
            inspect_remote_zip: None,
            join: ConditionJoin::All,
            ..rule
        },
        None => FolderRule {
            enabled: false,
            ..catch_all_rule()
        },
    };
    let (manual, automatic): (Vec<_>, Vec<_>) = rules.into_iter().partition(|rule| rule.manual);
    let manual = manual.into_iter().map(|rule| FolderRule {
        enabled: true,
        download_right_away: None,
        take_browser: None,
        ..rule
    });
    std::iter::once(catch_all)
        .chain(automatic)
        .chain(manual)
        .collect()
}

/// The rule every install starts with: every download no other rule takes, and whose preset has no folder of its
/// own, goes in a folder for its site ("Instagram", "YouTube") inside the download folder.
pub fn catch_all_rule() -> FolderRule {
    FolderRule {
        id: CATCH_ALL_RULE_ID.to_owned(),
        name: String::new(),
        enabled: true,
        manual: false,
        conditions: Vec::new(),
        folder: format!("{{{SITE_PLACEHOLDER}}}"),
        folder_overrides: Vec::new(),
        file_name: String::new(),
        missing_values: MissingValues::StandIn,
        preset_id: None,
        download_right_away: None,
        unpack: None,
        seed: None,
        torrent_folder: None,
        take_browser: None,
        cookies_from: None,
        inspect_remote_zip: None,
        join: ConditionJoin::All,
    }
}

/// The disabled starter rule added for browser hand-over (`SMALL_BROWSER_RULE_ID`): adopts browser files under 5 MB
/// once finished when turned on. Editable and removable like any other rule.
pub fn small_browser_downloads_rule() -> FolderRule {
    FolderRule {
        id: SMALL_BROWSER_RULE_ID.to_owned(),
        name: "Small Browser Downloads".to_owned(),
        enabled: false,
        manual: false,
        conditions: vec![
            RuleCondition {
                field: RuleField::Source,
                operator: RuleOperator::Is,
                value: DownloadSource::Browser.as_str().to_owned(),
                case_sensitive: false,
                join: ConditionJoin::All,
            },
            RuleCondition {
                field: RuleField::Size,
                operator: RuleOperator::Under,
                value: "5 MB".to_owned(),
                case_sensitive: false,
                join: ConditionJoin::All,
            },
        ],
        folder: String::new(),
        folder_overrides: Vec::new(),
        file_name: String::new(),
        missing_values: MissingValues::StandIn,
        preset_id: None,
        download_right_away: None,
        unpack: None,
        seed: None,
        torrent_folder: None,
        take_browser: Some(TakeBrowserAction::Adopt),
        cookies_from: None,
        inspect_remote_zip: None,
        join: ConditionJoin::All,
    }
}

/// Upgrades an untouched, still-disabled legacy copy of `SMALL_BROWSER_RULE_ID` from `Leave` (`false`) to `Adopt`
/// when reading settings from before 0.2.149; enabled or customized copies stay untouched.
pub fn migrate_small_browser_starter(rules: &mut [FolderRule]) {
    let starter = small_browser_downloads_rule();
    for rule in rules {
        let untouched = rule.id == SMALL_BROWSER_RULE_ID
            && !rule.enabled
            && !rule.manual
            && rule.take_browser == Some(TakeBrowserAction::Leave)
            && rule.conditions == starter.conditions
            && (rule.name.is_empty() || rule.name == starter.name)
            && rule.folder.is_empty()
            && rule.folder_overrides.is_empty()
            && rule.file_name.is_empty()
            && rule.preset_id.is_none()
            && rule.download_right_away.is_none()
            && rule.unpack.is_none()
            && rule.seed.is_none()
            && rule.torrent_folder.is_none()
            && rule.cookies_from.is_none();
        if untouched {
            rule.take_browser = Some(TakeBrowserAction::Adopt);
        }
    }
}

/// The posts folder of 0.1.8 to 0.1.10 as a rule: posts of images go in a folder for their site inside `folder`.
pub fn posts_folder_rule(folder: &str) -> FolderRule {
    FolderRule {
        id: "rule-1".to_owned(),
        name: String::new(),
        enabled: true,
        manual: false,
        conditions: vec![RuleCondition {
            field: RuleField::Source,
            operator: RuleOperator::Is,
            value: DownloadSource::Post.as_str().to_owned(),
            case_sensitive: false,
            join: ConditionJoin::All,
        }],
        folder: Path::new(folder)
            .join(format!("{{{SITE_PLACEHOLDER}}}"))
            .display()
            .to_string(),
        folder_overrides: Vec::new(),
        file_name: String::new(),
        missing_values: MissingValues::StandIn,
        preset_id: None,
        download_right_away: None,
        unpack: None,
        seed: None,
        torrent_folder: None,
        take_browser: None,
        cookies_from: None,
        inspect_remote_zip: None,
        join: ConditionJoin::All,
    }
}

/// The site a download is from, as `{site}` gives it: its sign-in name ("X"), else the file host's ("MEGA"), else
/// the tool's name for it ("tumblr"), made safe as a folder's or file's name.
pub fn site_name(video: &VideoInfo) -> String {
    site_name_of(&video.site, &video.url, file_host(video))
}

/// `site_name` for a download known by yt-dlp's name for its site, its link, and the file host it comes from when
/// Tsundoku reads it itself.
fn site_name_of(site: &str, url: &str, host: Option<Host>) -> String {
    let name = sites::sign_in_site(url)
        .map(|site| site.name)
        .or_else(|| host.map(Host::name))
        .or_else(|| (site == crate::torrents::SITE).then_some(crate::torrents::SITE_NAME))
        .unwrap_or(site);
    safe_folder_name(name, "Other")
}

/// The file host a download comes from, when Tsundoku reads it itself: a link on archive.org that yt-dlp read (a
/// video) keeps yt-dlp's name for its site.
fn file_host(video: &VideoInfo) -> Option<Host> {
    video.files.and(Host::of(&video.url))
}

/// What the history keeps a download as, with its preset (`None` for a post, a file host's files and a torrent).
pub fn download_kind(video: &VideoInfo, preset: Option<&Preset>) -> DownloadKind {
    if video.site == crate::torrents::SITE {
        DownloadKind::Torrent
    } else if video.post.is_some() {
        DownloadKind::Post
    } else if video.files.is_some() {
        DownloadKind::File
    } else if preset.is_some_and(Preset::is_audio) {
        DownloadKind::Audio
    } else {
        DownloadKind::Video
    }
}

/// A download about to be queued, as rules see it.
pub struct RuleSubject<'a> {
    pub video: &'a VideoInfo,
    /// `None` for a post, which has no preset.
    pub preset: Option<&'a Preset>,
    /// Settings → File Types, which name what it holds (`content_type`).
    pub file_types: &'a [FileType],
    /// The size the history kept for a past download (`history::RuleDetails::size`), which `size` gives instead of
    /// working it out: for the rule editor's examples. `None` for a download about to be queued.
    pub known_size: Option<Option<u64>>,
}

impl<'a> RuleSubject<'a> {
    /// What the history keeps it as (`download_kind`).
    pub fn download_kind(&self) -> DownloadKind {
        download_kind(self.video, self.preset)
    }

    /// What it holds, as a file type's ID: the Kind condition's value (`file_types::content_type`).
    pub fn content_type(&self) -> &'a str {
        file_types::content_type(self.file_types, self.video, self.preset)
    }

    /// Where it comes from: the Source condition's value.
    pub fn source(&self) -> DownloadSource {
        if self.video.site == crate::torrents::SITE {
            DownloadSource::Torrent
        } else if self
            .video
            .direct
            .as_ref()
            .is_some_and(|direct| direct.from_browser)
        {
            DownloadSource::Browser
        } else if self.video.post.is_some() {
            DownloadSource::Post
        } else if self.video.files.is_some() {
            DownloadSource::FileHost
        } else {
            DownloadSource::Media
        }
    }

    /// What the download takes, as the drive's room is checked for it (`room::expected_bytes`): a torrent's or a file
    /// host's files ticked, a video's size by yt-dlp's estimate for its preset. `None` when it isn't known: a post, a
    /// video before its preset is known, one whose site gives no size, or one read before the app last started.
    pub fn size(&self) -> Option<u64> {
        self.known_size
            .unwrap_or_else(|| room::expected_bytes(self.video, self.preset))
    }

    /// What a condition on `field` compares as text: every name the download's value goes by. The size is a number,
    /// compared by `RuleCondition::size_matches` alone.
    fn values(&self, field: RuleField) -> Vec<&str> {
        self.values_with(field, &[])
    }

    pub(crate) fn values_with<'b>(
        &'b self,
        field: RuleField,
        extra_links: &'b [&'b str],
    ) -> Vec<&'b str> {
        let video = self.video;
        match field {
            RuleField::Site => {
                let mut names = vec![video.site.as_str(), video.site_name.as_str()];
                names.extend(sites::sign_in_site(&video.url).map(|site| site.name));
                names.extend(file_host(video).map(Host::name));
                names
            }
            RuleField::Uploader => video
                .uploader
                .iter()
                .chain(&video.account)
                .map(String::as_str)
                .collect(),
            RuleField::Title => vec![video.title.as_str()],
            RuleField::Link => {
                let mut links = vec![video.url.as_str()];
                for &link in extra_links {
                    if !link.is_empty() && !links.contains(&link) {
                        links.push(link);
                    }
                }
                links
            }
            RuleField::Page => video
                .direct
                .as_ref()
                .and_then(|direct| direct.page.as_deref())
                .into_iter()
                .collect(),
            RuleField::Kind => vec![self.content_type()],
            RuleField::Source => vec![self.source().as_str()],
            RuleField::Preset => self
                .preset
                .map(|preset| vec![preset.id.as_str(), preset.name.as_str()])
                .unwrap_or_default(),
            RuleField::Tags => video
                .tags
                .iter()
                .flat_map(|tag| std::iter::once(tag.name.as_str()).chain(tag.english.as_deref()))
                .collect(),
            RuleField::Tracker => video
                .trackers
                .iter()
                .flat_map(|tracker| std::iter::once(tracker.as_str()).chain(tracker_site(tracker)))
                .collect(),
            RuleField::Size => Vec::new(),
        }
    }
}

/// Whether a rule names a site or a creator (`creator_pictures`, Fuzen's choice: one with a rule is a recurring source,
/// so its picture is worth keeping with nothing of it in Pending or the History): a condition on `field` that asks for
/// a value (Is, Contains, Matches, never their negations, which every other site or creator would meet) and that
/// `video`, a stand-in made of what's known of the site or the creator (`stand_in`), meets.
pub fn names(rules: &[FolderRule], field: RuleField, video: &VideoInfo) -> bool {
    let subject = RuleSubject {
        video,
        preset: None,
        file_types: &[],
        known_size: None,
    };
    rules
        .iter()
        .flat_map(|rule| {
            rule.conditions.iter().chain(
                rule.folder_overrides
                    .iter()
                    .flat_map(|branch| branch.conditions.iter()),
            )
        })
        .any(|condition| {
            condition.field == field
                && matches!(
                    condition.operator,
                    RuleOperator::Is | RuleOperator::Contains | RuleOperator::Matches
                )
                && condition.matches(&subject)
        })
}

/// A download made of a site's address and a creator's names alone, for `names`: its site's key and name as
/// `sites::site_of` gives them (and its first label, "mediafire" for mediafire.com, as a video's `site` often is), as a
/// file host's when it is one.
pub fn stand_in(url: &str, uploader: Option<&str>, account: Option<&str>) -> VideoInfo {
    let site = sites::site_of(url);
    let first_label = reqwest::Url::parse(url)
        .ok()
        .and_then(|parsed| parsed.host_str().map(str::to_owned))
        .and_then(|host| {
            let labels: Vec<&str> = host.split('.').collect();
            labels
                .len()
                .checked_sub(2)
                .map(|second_last| labels[second_last].to_owned())
        });
    VideoInfo {
        site: first_label.unwrap_or_default(),
        site_name: site.map(|site| site.name).unwrap_or_default(),
        video_id: String::new(),
        url: url.to_owned(),
        title: String::new(),
        uploader: uploader.map(str::to_owned),
        account: account.map(str::to_owned),
        duration_seconds: None,
        upload_date: None,
        thumbnail_url: None,
        best_height: None,
        post: None,
        files: Host::of(url).map(|_| crate::metadata::FileContents { count: 0, bytes: 0 }),
        post_files: Vec::new(),
        shared_files: Vec::new(),
        playlist: None,
        tags: Vec::new(),
        pixiv: None,
        fanbox: None,
        links: Vec::new(),
        trackers: Vec::new(),
        direct: None,
        checksum: None,
    }
}

/// A tracker's site, as `{tracker}` gives it and a Tracker condition matches it: its address's host without its port
/// ("tracker.example.org" for "udp://tracker.example.org:1337/announce"). `None` for an address that has none.
pub fn tracker_site(tracker: &str) -> Option<&str> {
    let after_scheme = tracker.split_once("://").map_or(tracker, |(_, rest)| rest);
    let authority = after_scheme.split(['/', '?', '#']).next()?;
    let host_and_port = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    let host = if let Some(bracketed) = host_and_port.strip_prefix('[') {
        bracketed.split_once(']').map(|(host, _)| host)?
    } else {
        host_and_port.split(':').next()?
    };
    (!host.is_empty()).then_some(host)
}

pub(crate) fn conditions_match(
    conditions: &[RuleCondition],
    subject: &RuleSubject<'_>,
    extra_links: &[&str],
) -> bool {
    let mut group_matched = true;
    for (index, condition) in conditions.iter().enumerate() {
        let starts_group = index == 0 || condition.join == ConditionJoin::All;
        if starts_group {
            if !group_matched {
                return false;
            }
            group_matched = false;
        }
        group_matched = group_matched || condition.matches_with(subject, extra_links);
    }
    group_matched
}

fn conditions_captured(
    conditions: &[RuleCondition],
    subject: &RuleSubject<'_>,
) -> Option<Vec<Option<String>>> {
    conditions
        .iter()
        .filter_map(|condition| condition.captured(subject))
        .find(|captured| captured.len() > 1)
}

fn conditions_matched_tag(
    conditions: &[RuleCondition],
    subject: &RuleSubject<'_>,
) -> Option<Option<String>> {
    let mut looking = conditions
        .iter()
        .filter(|condition| {
            condition.field == RuleField::Tags
                && matches!(
                    condition.operator,
                    RuleOperator::Is | RuleOperator::Contains | RuleOperator::Matches
                )
        })
        .peekable();
    looking.peek()?;
    Some(looking.find_map(|condition| condition.found_tag(subject)))
}

fn has_preset_dependent_condition(conditions: &[RuleCondition]) -> bool {
    conditions.iter().any(|condition| {
        matches!(
            condition.field,
            RuleField::Kind | RuleField::Preset | RuleField::Size
        )
    })
}

fn split_legacy_kinds(old: Vec<RuleCondition>) -> Vec<RuleCondition> {
    let mut conditions = Vec::with_capacity(old.len());
    for (index, condition) in old.iter().enumerate() {
        if condition.field != RuleField::Kind || !condition.takes_list() {
            conditions.push(condition.clone());
            continue;
        }
        let mut kinds: Vec<&str> = Vec::new();
        let mut sources: Vec<&str> = Vec::new();
        for value in condition.listed_values() {
            match value.to_ascii_lowercase().as_str() {
                "video" => kinds.push(file_types::VIDEOS),
                "post" => sources.push(DownloadSource::Post.as_str()),
                "file" => sources.push(DownloadSource::FileHost.as_str()),
                "torrent" => sources.push(DownloadSource::Torrent.as_str()),
                _ => kinds.push(value),
            }
        }
        let with = |field: RuleField, values: &[&str], join: ConditionJoin| RuleCondition {
            field,
            value: values.join("\n"),
            join,
            ..condition.clone()
        };
        if sources.is_empty() {
            conditions.push(with(RuleField::Kind, &kinds, condition.join));
            continue;
        }
        if kinds.is_empty() {
            conditions.push(with(RuleField::Source, &sources, condition.join));
            continue;
        }
        let looks_for_none = matches!(
            condition.operator,
            RuleOperator::IsNot | RuleOperator::DoesNotContain
        );
        let alone_in_group = (index == 0 || condition.join == ConditionJoin::All)
            && old
                .get(index + 1)
                .is_none_or(|next| next.join == ConditionJoin::All);
        conditions.push(with(RuleField::Kind, &kinds, condition.join));
        if !looks_for_none {
            conditions.push(with(RuleField::Source, &sources, ConditionJoin::Any));
        } else if alone_in_group {
            conditions.push(with(RuleField::Source, &sources, ConditionJoin::All));
        }
    }
    conditions
}

impl FolderOverride {
    /// Whether this branch's conditions match `subject`. A branch without any conditions never matches.
    pub fn matches(&self, subject: &RuleSubject<'_>) -> bool {
        !self.conditions.is_empty() && conditions_match(&self.conditions, subject, &[])
    }

    fn captured(&self, subject: &RuleSubject<'_>) -> Option<Vec<Option<String>>> {
        conditions_captured(&self.conditions, subject)
    }

    fn matched_tag(&self, subject: &RuleSubject<'_>) -> Option<Option<String>> {
        conditions_matched_tag(&self.conditions, subject)
    }
}

impl FolderRule {
    /// Whether it's the catch-all, which comes after a preset's own folder.
    pub fn is_catch_all(&self) -> bool {
        self.id == CATCH_ALL_RULE_ID
    }

    /// Whether takes the downloads it matches by itself: when it's on and isn't applied only by hand.
    pub(crate) fn applies_by_itself(&self) -> bool {
        self.enabled && !self.manual
    }

    /// Whether the conditions match the download: OR binds first, so the conditions joined by OR form groups of which
    /// one must match, and every group joined by AND must. A rule without conditions matches every download.
    pub fn matches(&self, subject: &RuleSubject<'_>) -> bool {
        self.matches_with(subject, &[])
    }

    fn matches_with(&self, subject: &RuleSubject<'_>, extra_links: &[&str]) -> bool {
        conditions_match(&self.conditions, subject, extra_links)
    }

    /// The rule with 0.1.89's rule-wide OR moved onto each condition after the first, as it reads since.
    fn with_joins_on_conditions(mut self) -> Self {
        if self.join == ConditionJoin::Any {
            for condition in self.conditions.iter_mut().skip(1) {
                condition.join = ConditionJoin::Any;
            }
        }
        self.join = ConditionJoin::All;
        self
    }

    /// The rule with its Kind conditions from before 0.2.95 rewritten into Kind and Source conditions.
    pub fn with_kinds_split(mut self) -> Self {
        self.conditions = split_legacy_kinds(std::mem::take(&mut self.conditions));
        for branch in &mut self.folder_overrides {
            branch.conditions = split_legacy_kinds(std::mem::take(&mut branch.conditions));
        }
        self
    }

    /// What `{1}` to `{9}` become in its folder: the groups of its first pattern that captures any, whole match
    /// first. `None` when it has no such pattern, or when that pattern didn't match (one Or left out).
    fn captured(&self, subject: &RuleSubject<'_>) -> Option<Vec<Option<String>>> {
        conditions_captured(&self.conditions, subject)
    }

    /// `captured`, for the rule picked for a download, which its pattern may not match: `{1}` to `{9}` then take
    /// nothing, as a group that took no part does, rather than staying as they are, as in a rule without such a pattern.
    fn captured_when_picked(&self, subject: &RuleSubject<'_>) -> Option<Vec<Option<String>>> {
        self.captured(subject).or_else(|| {
            self.conditions
                .iter()
                .any(|condition| {
                    condition.operator == RuleOperator::Matches
                        && condition
                            .pattern()
                            .is_ok_and(|pattern| pattern.captures_len() > 1)
                })
                .then(Vec::new)
        })
    }

    /// What `{tag}` becomes in its folder and file name: the tag found by the first of its Tags conditions that looks
    /// for tags (Is, Contains, Matches) and found one (`RuleCondition::found_tag`).
    fn matched_tag(&self, subject: &RuleSubject<'_>) -> Option<Option<String>> {
        conditions_matched_tag(&self.conditions, subject)
    }

    /// Resolves the folder this rule chooses for `subject` (returning `(path, Some(branch_number))` when a conditional
    /// override matched bottom-up, `(base_path, None)` when only base `folder` is set, or `None` if neither applies).
    pub(crate) fn resolved_folder(
        &self,
        subject: &RuleSubject<'_>,
        picked: bool,
        download_folder: &Path,
        today: &str,
    ) -> Option<(PathBuf, Option<u32>)> {
        let has_base = !self.folder.trim().is_empty();
        let has_matching_override = self
            .folder_overrides
            .iter()
            .any(|branch| !branch.folder.trim().is_empty() && branch.matches(subject));
        if !has_base && !has_matching_override {
            return None;
        }
        let rule_captured = if picked {
            self.captured_when_picked(subject)
        } else {
            self.captured(subject)
        };
        let rule_tag = self.matched_tag(subject);
        let base_path = if has_base {
            let fill_in = FillIn {
                captured: rule_captured.clone(),
                tag: rule_tag.clone(),
                today,
                missing: self.missing_values,
            };
            inside_download_folder(
                fill_placeholders(self.folder.trim(), subject, &fill_in),
                download_folder,
            )
        } else {
            download_folder.to_path_buf()
        };
        if let Some((index, branch)) = self
            .folder_overrides
            .iter()
            .enumerate()
            .rev()
            .find(|(_, branch)| !branch.folder.trim().is_empty() && branch.matches(subject))
        {
            let fill_in = FillIn {
                captured: branch.captured(subject).or(rule_captured),
                tag: branch.matched_tag(subject).or(rule_tag),
                today,
                missing: self.missing_values,
            };
            let resolved = inside_download_folder(
                fill_placeholders(branch.folder.trim(), subject, &fill_in),
                &base_path,
            );
            return Some((resolved, Some(rule_number(index))));
        }
        has_base.then_some((base_path, None))
    }

    /// Whether it picks where matching downloads go (either base `folder` or at least one conditional override).
    pub fn picks_folder(&self) -> bool {
        !self.folder.trim().is_empty() || !self.folder_overrides.is_empty()
    }

    /// Whether it may pick the preset: not when its conditions or conditional Save In branches check the kind, the
    /// preset or the size (a video's is estimated for its preset), which all depend on the preset it would pick.
    pub fn can_pick_preset(&self) -> bool {
        !has_preset_dependent_condition(&self.conditions)
            && !self
                .folder_overrides
                .iter()
                .any(|branch| has_preset_dependent_condition(&branch.conditions))
    }

    /// Checks the rule can be saved: it does something (the catch-all picks a folder), doesn't pick the preset while
    /// checking it, every condition has a value, every pattern is valid, and every size is a number and a unit.
    /// `number` counts from 1.
    fn validate(&self, number: u32) -> Result<(), RuleError> {
        if self.is_catch_all() && self.folder.trim().is_empty() {
            return Err(RuleError::EmptyFolder { rule: number });
        }
        if !self.picks_folder()
            && self.file_name.trim().is_empty()
            && self.preset_id.is_none()
            && self.download_right_away.is_none()
            && self.unpack.is_none()
            && self.seed.is_none()
            && self
                .torrent_folder
                .as_deref()
                .is_none_or(|folder| folder.trim().is_empty())
            && self.take_browser.is_none()
            && self
                .cookies_from
                .clone()
                .and_then(CookieSource::normalized)
                .is_none()
            && self.inspect_remote_zip.is_none()
        {
            return Err(RuleError::NoAction { rule: number });
        }
        if !self.file_name.trim().is_empty()
            && let Err(error) = post_names::check_text(&self.file_name)
        {
            return Err(RuleError::FileName {
                rule: number,
                error,
            });
        }
        if self.preset_id.is_some() && !self.can_pick_preset() {
            return Err(RuleError::CircularPreset { rule: number });
        }
        for branch in &self.folder_overrides {
            if branch.folder.trim().is_empty() {
                return Err(RuleError::EmptyOverrideFolder { rule: number });
            }
            if branch.conditions.is_empty() {
                return Err(RuleError::EmptyValue { rule: number });
            }
        }
        let all_conditions = self.conditions.iter().chain(
            self.folder_overrides
                .iter()
                .flat_map(|branch| branch.conditions.iter()),
        );
        validate_conditions(all_conditions, number)
    }
}

fn validate_conditions<'a>(
    conditions: impl IntoIterator<Item = &'a RuleCondition>,
    rule: u32,
) -> Result<(), RuleError> {
    for condition in conditions {
        if condition.is_empty() {
            return Err(RuleError::EmptyValue { rule });
        }
        if condition.is_pattern()
            && let Err(error) = condition.pattern()
        {
            return Err(RuleError::InvalidPattern {
                rule,
                detail: pattern_problem(&error),
            });
        }
        if condition.field == RuleField::Size && size_limit(&condition.value).is_none() {
            return Err(RuleError::InvalidSize { rule });
        }
    }
    Ok(())
}

impl SkipRule {
    /// Whether this built-in rule can match anything: must be enabled and hold at least one condition.
    pub fn is_active(&self) -> bool {
        self.enabled && !self.conditions.is_empty()
    }

    /// Whether this skip rule is active and matches `subject` (`extra_links` checked on `Link` conditions).
    pub fn matches(&self, subject: &RuleSubject<'_>, extra_links: &[&str]) -> bool {
        self.is_active() && conditions_match(&self.conditions, subject, extra_links)
    }

    /// Migrates pre-0.2.95 legacy Kind values cleanly on load.
    pub fn with_kinds_split(mut self) -> Self {
        self.conditions = split_legacy_kinds(std::mem::take(&mut self.conditions));
        self
    }

    /// Trims and validates conditions (empty `conditions` is allowed because an empty skip rule is simply inactive).
    pub fn tidy_and_validate(&mut self) -> Result<(), RuleError> {
        for condition in &mut self.conditions {
            condition.value = condition.tidied_value();
        }
        validate_conditions(&self.conditions, 0)
    }
}

impl RuleCondition {
    /// Whether any of the field's values passes the comparison. A field without a value (no uploader) passes only
    /// the negative ones. A pattern that isn't valid, which only a settings.json edited by hand can hold, matches
    /// nothing either way. The size is compared as a number (`size_matches`).
    pub fn matches(&self, subject: &RuleSubject<'_>) -> bool {
        self.matches_with(subject, &[])
    }

    fn matches_with(&self, subject: &RuleSubject<'_>, extra_links: &[&str]) -> bool {
        if self.field == RuleField::Size || self.compares_size() {
            return self.size_matches(subject);
        }
        let found = |test: &dyn Fn(&str) -> bool| {
            subject
                .values_with(self.field, extra_links)
                .into_iter()
                .any(test)
        };
        let case_sensitive = self.minds_case();
        let folded = |text: &str| {
            if case_sensitive {
                text.to_owned()
            } else {
                text.to_lowercase()
            }
        };
        let listed: Vec<String> = self.listed_values().map(folded).collect();
        let is = |value: &str| listed.contains(&folded(value));
        let contains = |value: &str| {
            let value = folded(value);
            listed.iter().any(|wanted| value.contains(wanted.as_str()))
        };
        match self.operator {
            RuleOperator::Is => found(&is),
            RuleOperator::IsNot => !found(&is),
            RuleOperator::Contains => found(&contains),
            RuleOperator::DoesNotContain => !found(&contains),
            RuleOperator::Matches => self
                .pattern()
                .is_ok_and(|pattern| found(&|value: &str| pattern.is_match(value))),
            RuleOperator::DoesNotMatch => self
                .pattern()
                .is_ok_and(|pattern| !found(&|value: &str| pattern.is_match(value))),
            // Handled above: a size's comparisons.
            RuleOperator::Over | RuleOperator::Under => false,
        }
    }

    /// Whether its comparison is a size's: Over or Under.
    pub(crate) fn compares_size(&self) -> bool {
        matches!(self.operator, RuleOperator::Over | RuleOperator::Under)
    }

    /// A Size condition: the download's size over or under its value. Neither matches a download whose size isn't
    /// known, so a rule asking for one leaves it to the rules before it. A size with a text comparison, or Over or
    /// Under on text, which only a settings.json edited by hand can hold, matches nothing, as does a value that isn't
    /// a size.
    fn size_matches(&self, subject: &RuleSubject<'_>) -> bool {
        if self.field != RuleField::Size {
            return false;
        }
        let (Some(limit), Some(size)) = (size_limit(&self.value), subject.size()) else {
            return false;
        };
        match self.operator {
            RuleOperator::Over => size > limit,
            RuleOperator::Under => size < limit,
            _ => false,
        }
    }

    /// Whether it has nothing to compare to: an empty value, or a size without its number ("GB", as the editor keeps
    /// a size whose number was cleared).
    fn is_empty(&self) -> bool {
        let value = self.value.trim();
        value.is_empty()
            || (self.field == RuleField::Size
                && !value.chars().any(|character| character.is_ascii_digit()))
    }

    /// Whether its value is a list, one value a line: for every comparison but a pattern's and a size's.
    fn takes_list(&self) -> bool {
        !self.is_pattern() && !self.compares_size() && self.field != RuleField::Size
    }

    /// What Is, Is Not, Contains and Doesn't Contain compare to: each line of its value, trimmed, blank lines left out.
    /// A pattern or a size is its whole value.
    pub(crate) fn listed_values(&self) -> Box<dyn Iterator<Item = &str> + '_> {
        let value = self.value.trim();
        if self.takes_list() {
            Box::new(value.lines().map(str::trim).filter(|line| !line.is_empty()))
        } else {
            Box::new(std::iter::once(value))
        }
    }

    /// Its value as saved: a list's values trimmed, each once, in their order, blank ones left out; anything else
    /// trimmed.
    fn tidied_value(&self) -> String {
        if !self.takes_list() {
            return self.value.trim().to_owned();
        }
        let mut kept: Vec<&str> = Vec::new();
        for value in self.listed_values() {
            if !kept.contains(&value) {
                kept.push(value);
            }
        }
        kept.join("\n")
    }

    /// For a Tags condition that looks for tags (Is, Contains, Matches), the tag it found, for `{tag}`: for Is, the
    /// first of its own list the download has, as written in the condition (so a tag found by its English name is
    /// spelled as the condition spells it); otherwise the first of the download's tags it found (containing any of
    /// its list, or matching its pattern), by the name it was found by. `None` when it found none.
    fn found_tag(&self, subject: &RuleSubject<'_>) -> Option<String> {
        let values = subject.values(RuleField::Tags);
        let folded = |text: &str| {
            if self.minds_case() {
                text.to_owned()
            } else {
                text.to_lowercase()
            }
        };
        match self.operator {
            RuleOperator::Is => self
                .listed_values()
                .find(|wanted| values.iter().any(|value| folded(value) == folded(wanted)))
                .map(str::to_owned),
            RuleOperator::Contains => {
                let listed: Vec<String> = self.listed_values().map(folded).collect();
                values
                    .into_iter()
                    .find(|value| {
                        let value = folded(value);
                        listed.iter().any(|wanted| value.contains(wanted.as_str()))
                    })
                    .map(str::to_owned)
            }
            RuleOperator::Matches => {
                let pattern = self.pattern().ok()?;
                values
                    .into_iter()
                    .find(|value| pattern.is_match(value))
                    .map(str::to_owned)
            }
            RuleOperator::IsNot
            | RuleOperator::DoesNotContain
            | RuleOperator::DoesNotMatch
            | RuleOperator::Over
            | RuleOperator::Under => None,
        }
    }

    /// Whether its value is a pattern rather than text.
    pub fn is_pattern(&self) -> bool {
        matches!(
            self.operator,
            RuleOperator::Matches | RuleOperator::DoesNotMatch
        )
    }

    /// Whether it compares letter case: when it asks to, on a field of text (not the kind, the source or the preset,
    /// whose values are picked from a list, nor the size).
    pub(crate) fn minds_case(&self) -> bool {
        self.case_sensitive
            && !matches!(
                self.field,
                RuleField::Kind | RuleField::Source | RuleField::Preset | RuleField::Size
            )
    }

    /// Its value as a pattern, ignoring case unless it minds it.
    pub(crate) fn pattern(&self) -> Result<Regex, regex::Error> {
        RegexBuilder::new(self.value.trim())
            .case_insensitive(!self.minds_case())
            .build()
    }

    /// For a Matches condition, the groups its pattern captured in the first of the field's values it's found in,
    /// whole match first (a group that took no part is `None`). `None` otherwise.
    fn captured(&self, subject: &RuleSubject<'_>) -> Option<Vec<Option<String>>> {
        if self.operator != RuleOperator::Matches {
            return None;
        }
        let pattern = self.pattern().ok()?;
        subject.values(self.field).into_iter().find_map(|value| {
            pattern.captures(value).map(|captures| {
                captures
                    .iter()
                    .map(|group| group.map(|group| group.as_str().to_owned()))
                    .collect()
            })
        })
    }
}

/// The units a Size condition's value takes, as the UI shows sizes: 1024-based, as Windows does (`formatBytes`).
const SIZE_UNITS: [(&str, u64); 4] = [
    ("KB", 1 << 10),
    ("MB", 1 << 20),
    ("GB", 1 << 30),
    ("TB", 1 << 40),
];

/// A Size condition's value in bytes: a number, with a dot or a comma before its decimals, then its unit, KB to TB in
/// any case ("30 GB", "1,5 tb"). `None` for anything else, such as a number without a unit.
pub fn size_limit(value: &str) -> Option<u64> {
    let value = value.trim();
    let unit_start = value.find(|character: char| character.is_ascii_alphabetic())?;
    let (number, unit) = value.split_at(unit_start);
    let number = number.trim().replace(',', ".");
    if number.is_empty()
        || !number
            .chars()
            .all(|character| character.is_ascii_digit() || character == '.')
    {
        return None;
    }
    let amount: f64 = number.parse().ok()?;
    let (_, unit_bytes) = SIZE_UNITS
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(unit.trim()))?;
    // Finite and not negative, and a cast past u64's range saturates.
    Some((amount * *unit_bytes as f64).round() as u64)
}

/// What's wrong with a pattern, in a line ("unclosed group"), without the copy of the pattern and the caret under it
/// that the regex crate's message starts with.
fn pattern_problem(error: &regex::Error) -> String {
    let message = error.to_string();
    message
        .lines()
        .find_map(|line| line.trim().strip_prefix("error: "))
        .map_or_else(|| message.clone(), str::to_owned)
}

/// The rule a destination came from (`DestinationSource::Rule`), if any.
pub fn rule_of<'a>(rules: &'a [FolderRule], source: &DestinationSource) -> Option<&'a FolderRule> {
    match source {
        DestinationSource::Rule { number } => (*number as usize)
            .checked_sub(1)
            .and_then(|index| rules.get(index)),
        _ => None,
    }
}

/// A rule other than the catch-all that a destination came from: what renaming an item that followed the defaults
/// would move it into (`rename::RenameMove`).
pub fn particular_rule<'a>(
    rules: &'a [FolderRule],
    source: &DestinationSource,
) -> Option<&'a FolderRule> {
    rule_of(rules, source).filter(|rule| !rule.is_catch_all())
}

/// Where a download goes: the folder of the rule picked for it (`picked`, by ID) when that one picks a folder, else of
/// the last rule that's on, picks one and matches, else the preset's own folder, else the catch-all's when it's on,
/// else the download folder.
pub fn destination(
    rules: &[FolderRule],
    subject: &RuleSubject<'_>,
    picked: Option<&str>,
    download_folder: &Path,
) -> Destination {
    destination_on(rules, subject, picked, download_folder, &local_date())
}

/// `destination` for a download added on `today` (YYYY-MM-DD), which `{added}` becomes.
fn destination_on(
    rules: &[FolderRule],
    subject: &RuleSubject<'_>,
    picked: Option<&str>,
    download_folder: &Path,
    today: &str,
) -> Destination {
    let picked_folder = || {
        let (index, rule) = picked_rule(rules, picked)?;
        let (folder, folder_override) =
            rule.resolved_folder(subject, true, download_folder, today)?;
        Some((
            folder,
            DestinationSource::Rule {
                number: rule_number(index),
            },
            folder_override,
        ))
    };
    let rule_folder_of = |catch_all: bool| {
        rules
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, rule)| {
                rule.applies_by_itself()
                    && rule.is_catch_all() == catch_all
                    && rule.picks_folder()
                    && rule.matches(subject)
            })
            .find_map(|(index, rule)| {
                let (folder, folder_override) =
                    rule.resolved_folder(subject, false, download_folder, today)?;
                Some((
                    folder,
                    DestinationSource::Rule {
                        number: rule_number(index),
                    },
                    folder_override,
                ))
            })
    };
    let preset_folder = || {
        subject
            .preset
            .and_then(Preset::own_folder)
            .map(|folder| (PathBuf::from(folder), DestinationSource::Preset, None))
    };
    let (folder, source, folder_override) = picked_folder()
        .or_else(|| rule_folder_of(false))
        .or_else(preset_folder)
        .or_else(|| rule_folder_of(true))
        .unwrap_or_else(|| {
            (
                download_folder.to_path_buf(),
                DestinationSource::DownloadFolder,
                None,
            )
        });
    Destination {
        folder: folder.display().to_string(),
        source,
        folder_override,
        picked_mismatch: picked_mismatch(rules, subject, picked),
    }
}

/// How the manual rule picked for a download misses it, when its conditions don't match it. An automatic rule picked
/// by hand is picked because it doesn't match, so it's never a mismatch.
fn picked_mismatch(
    rules: &[FolderRule],
    subject: &RuleSubject<'_>,
    picked: Option<&str>,
) -> Option<PickedMismatch> {
    let (index, rule) = picked_rule(rules, picked)?;
    (rule.manual && !rule.matches(subject)).then(|| PickedMismatch {
        rule: rule_number(index),
        nothing_captured: rule
            .captured_when_picked(subject)
            .is_some_and(|captured| captured.is_empty()),
    })
}

/// The preset a video starts with by the rules: that of the rule picked for it (`picked`, by ID) when it picks one,
/// else of the last rule that's on and matches; either must pick a preset that still exists (`exists`) and may pick
/// one. `None` when no rule picks one, and for a post or a file host's files, which have no preset.
pub fn start_preset(
    rules: &[FolderRule],
    video: &VideoInfo,
    picked: Option<&str>,
    exists: impl Fn(&str) -> bool,
) -> Option<RulePreset> {
    if video.post.is_some() || video.files.is_some() {
        return None;
    }
    // A rule that checks the kind can't pick the preset, so the file types the kind is told by don't change the answer.
    let subject = RuleSubject {
        video,
        preset: None,
        file_types: file_types::defaults(),
        known_size: None,
    };
    let preset_of = |index: usize, rule: &FolderRule| {
        let preset_id = rule.preset_id.as_deref()?;
        (rule.can_pick_preset() && exists(preset_id)).then(|| RulePreset {
            preset_id: preset_id.to_owned(),
            rule: rule_number(index),
        })
    };
    picked_rule(rules, picked)
        .and_then(|(index, rule)| preset_of(index, rule))
        .or_else(|| {
            rules.iter().enumerate().rev().find_map(|(index, rule)| {
                (rule.applies_by_itself() && rule.matches(&subject))
                    .then(|| preset_of(index, rule))
                    .flatten()
            })
        })
}

/// Whether a link that Download Right Away covers starts once read, by the last rule that's on, says so and matches.
/// `None` leaves it to Settings.
pub fn download_right_away(rules: &[FolderRule], subject: &RuleSubject<'_>) -> Option<bool> {
    right_away_rule(rules, subject).map(|decided| decided.download_right_away)
}

/// `download_right_away`, with the rule that decides it.
pub fn right_away_rule(rules: &[FolderRule], subject: &RuleSubject<'_>) -> Option<RightAwayRule> {
    rules.iter().enumerate().rev().find_map(|(index, rule)| {
        let download_right_away = rule.download_right_away?;
        (rule.applies_by_itself() && rule.matches(subject)).then(|| RightAwayRule {
            download_right_away,
            rule: rule_number(index),
        })
    })
}

/// How a download's archives are unpacked by the rules: as the rule picked for it (`picked`, by ID) says when it says,
/// else as the last rule that's on, says and matches, with that rule. `None` leaves it to Settings → Archives.
pub fn unpacking_rule(
    rules: &[FolderRule],
    subject: &RuleSubject<'_>,
    picked: Option<&str>,
) -> Option<UnpackingRule> {
    let decided = |index: usize, rule: &FolderRule| {
        rule.unpack.map(|unpacking| UnpackingRule {
            unpacking,
            rule: rule_number(index),
        })
    };
    picked_rule(rules, picked)
        .and_then(|(index, rule)| decided(index, rule))
        .or_else(|| {
            rules.iter().enumerate().rev().find_map(|(index, rule)| {
                (rule.applies_by_itself() && rule.matches(subject))
                    .then(|| decided(index, rule))
                    .flatten()
            })
        })
}

/// Whether a torrent seeds once its files are complete by the rules: as the rule picked for it (`picked`, by ID) says
/// when it says, else as the last rule that's on, says and matches, with that rule. `None` leaves it to Settings →
/// Torrents.
pub fn seeding_rule(
    rules: &[FolderRule],
    subject: &RuleSubject<'_>,
    picked: Option<&str>,
) -> Option<SeedingRule> {
    let decided = |index: usize, rule: &FolderRule| {
        rule.seed.map(|seed| SeedingRule {
            seed,
            rule: rule_number(index),
        })
    };
    picked_rule(rules, picked)
        .and_then(|(index, rule)| decided(index, rule))
        .or_else(|| {
            rules.iter().enumerate().rev().find_map(|(index, rule)| {
                (rule.applies_by_itself() && rule.matches(subject))
                    .then(|| decided(index, rule))
                    .flatten()
            })
        })
}

/// Whether matching direct HTTP `.zip` links are inspected via HTTP `Range` requests: as the picked rule says when it
/// sets one, else as the last matching automatic rule says. `None` leaves it to Settings → Archives.
pub fn inspect_remote_zip_rule(
    rules: &[FolderRule],
    subject: &RuleSubject<'_>,
    picked: Option<&str>,
) -> Option<InspectRemoteZipRule> {
    let decided = |index: usize, rule: &FolderRule| {
        rule.inspect_remote_zip.map(|inspect| InspectRemoteZipRule {
            inspect,
            rule: rule_number(index),
        })
    };
    picked_rule(rules, picked)
        .and_then(|(index, rule)| decided(index, rule))
        .or_else(|| {
            rules.iter().enumerate().rev().find_map(|(index, rule)| {
                (rule.applies_by_itself() && rule.matches(subject))
                    .then(|| decided(index, rule))
                    .flatten()
            })
        })
}

/// Effective remote `.zip` auto-inspection choice combining Rules overrides and Settings → Archives.
pub fn should_inspect_remote_zip(
    settings: &crate::settings::Settings,
    video: &VideoInfo,
    picked: Option<&str>,
) -> bool {
    let subject = RuleSubject {
        video,
        preset: None,
        file_types: &settings.file_types.0,
        known_size: None,
    };
    inspect_remote_zip_rule(&settings.rules.list, &subject, picked)
        .map_or(settings.downloads.unpack.inspect_remote_zip, |decided| {
            decided.inspect
        })
}

/// The torrents' root folder by the rules: the rule picked for a torrent (`picked`, by ID) when it sets one, else the
/// last rule that's on, sets one and matches, with that rule. `None` leaves it to Settings → Torrents.
pub fn torrent_folder_rule(
    rules: &[FolderRule],
    subject: &RuleSubject<'_>,
    picked: Option<&str>,
) -> Option<TorrentFolderRule> {
    let decided = |index: usize, rule: &FolderRule| {
        rule.torrent_folder
            .as_deref()
            .map(str::trim)
            .filter(|folder| !folder.is_empty())
            .map(|folder| TorrentFolderRule {
                folder: folder.to_owned(),
                rule: rule_number(index),
            })
    };
    picked_rule(rules, picked)
        .and_then(|(index, rule)| decided(index, rule))
        .or_else(|| {
            rules.iter().enumerate().rev().find_map(|(index, rule)| {
                (rule.applies_by_itself() && rule.matches(subject))
                    .then(|| decided(index, rule))
                    .flatten()
            })
        })
}

/// Whether matching browser downloads are taken by the rules, and the rule that decides it.
pub fn take_browser_rule(
    rules: &[FolderRule],
    subject: &RuleSubject<'_>,
) -> Option<TakeBrowserRule> {
    take_browser_rule_with_links(rules, subject, &[])
}

/// `take_browser_rule`, also matching `Link` conditions against `extra_links` (used by the browser bridge so `Link`
/// matches both the file URL and original URL before redirects even when `video.url` holds the referring page).
pub fn take_browser_rule_with_links(
    rules: &[FolderRule],
    subject: &RuleSubject<'_>,
    extra_links: &[&str],
) -> Option<TakeBrowserRule> {
    rules.iter().enumerate().rev().find_map(|(index, rule)| {
        let take_browser = rule.take_browser?;
        (rule.applies_by_itself() && rule.matches_with(subject, extra_links)).then(|| {
            let trimmed = rule.name.trim();
            TakeBrowserRule {
                take_browser,
                rule: rule_number(index),
                name: (!trimmed.is_empty()).then(|| trimmed.to_owned()),
            }
        })
    })
}

/// Whether any enabled automatic rule explicitly asks to Take or Adopt browser downloads, so connected
/// extensions hold headers and report `browserFinished` even when Settings → Browser → Take Browser Downloads is off.
pub fn has_take_browser_rules(rules: &[FolderRule]) -> bool {
    rules.iter().any(|rule| {
        rule.applies_by_itself()
            && rule
                .take_browser
                .is_some_and(TakeBrowserAction::allows_adopt)
    })
}

/// Whether any enabled automatic rule setting `take_browser` inspects `Size`.
pub fn take_browser_depends_on_size(rules: &[FolderRule]) -> bool {
    rules.iter().any(|rule| {
        rule.applies_by_itself()
            && rule.take_browser.is_some()
            && rule
                .conditions
                .iter()
                .any(|condition| condition.field == RuleField::Size)
    })
}

/// Same as `take_browser_depends_on_size`, also accounting for the built-in `Leave to Browser` skip rule.
pub fn take_browser_depends_on_size_with_skip(
    rules: &[FolderRule],
    leave_browser: &SkipRule,
) -> bool {
    take_browser_depends_on_size(rules)
        || (leave_browser.is_active()
            && leave_browser
                .conditions
                .iter()
                .any(|condition| condition.field == RuleField::Size))
}

/// Where matching downloads read browser cookies from: the rule picked for a download (`picked`, by ID) when it
/// picks one, else the last automatic rule that's on, sets one and matches, with that rule.
pub fn cookies_from_rule(
    rules: &[FolderRule],
    subject: &RuleSubject<'_>,
    picked: Option<&str>,
) -> Option<CookiesFromRule> {
    let decided = |index: usize, rule: &FolderRule| {
        rule.cookies_from
            .clone()
            .and_then(CookieSource::normalized)
            .map(|cookies_from| CookiesFromRule {
                cookies_from,
                rule: rule_number(index),
            })
    };
    picked_rule(rules, picked)
        .and_then(|(index, rule)| decided(index, rule))
        .or_else(|| {
            rules.iter().enumerate().rev().find_map(|(index, rule)| {
                (rule.applies_by_itself() && rule.matches(subject))
                    .then(|| decided(index, rule))
                    .flatten()
            })
        })
}

/// Evaluates `cookies_from_rule` from a URL/magnet link alone (used before metadata fetch when reading previews or
/// listings).
pub fn cookies_from_link(
    rules: &[FolderRule],
    file_types: &[FileType],
    link: &str,
    picked: Option<&str>,
) -> Option<CookiesFromRule> {
    if !rules.iter().any(|rule| rule.cookies_from.is_some()) {
        return None;
    }
    let video = video_for_link(link);
    let subject = RuleSubject {
        video: &video,
        preset: None,
        file_types,
        known_size: None,
    };
    let decided = |index: usize, rule: &FolderRule| {
        rule.cookies_from
            .clone()
            .and_then(CookieSource::normalized)
            .map(|cookies_from| CookiesFromRule {
                cookies_from,
                rule: rule_number(index),
            })
    };
    picked_rule(rules, picked)
        .and_then(|(index, rule)| decided(index, rule))
        .or_else(|| {
            rules.iter().enumerate().rev().find_map(|(index, rule)| {
                (rule.applies_by_itself() && rule.matches_with(&subject, &[link]))
                    .then(|| decided(index, rule))
                    .flatten()
            })
        })
}

/// Builds a lightweight `VideoInfo` from a URL or magnet link for pre-fetch rule evaluation (`should_skip_clipboard`
/// and `cookies_from_link`).
pub fn video_for_link(link: &str) -> VideoInfo {
    if let Some(magnet) = crate::torrents::links::MagnetLink::parse(link) {
        VideoInfo {
            site: crate::torrents::SITE.to_owned(),
            site_name: crate::torrents::SITE_NAME.to_owned(),
            video_id: String::new(),
            url: link.to_owned(),
            title: magnet.name.unwrap_or_default(),
            uploader: None,
            account: None,
            duration_seconds: None,
            upload_date: None,
            thumbnail_url: None,
            best_height: None,
            post: None,
            files: None,
            post_files: Vec::new(),
            shared_files: Vec::new(),
            playlist: None,
            tags: Vec::new(),
            pixiv: None,
            fanbox: None,
            links: Vec::new(),
            trackers: magnet.trackers,
            direct: None,
            checksum: None,
        }
    } else {
        let host = sites::host(link)
            .map(|h| h.strip_prefix("www.").unwrap_or(&h).to_owned())
            .unwrap_or_default();
        let file_host = Host::of(link);
        let site_info = sites::site_of(link);
        let site = sites::sign_in_site(link)
            .map(|s| s.extractor.to_owned())
            .or_else(|| file_host.map(|h| h.site().to_owned()))
            .or_else(|| site_info.as_ref().map(|s| s.key.clone()))
            .unwrap_or_else(|| host.clone());
        let site_name = if host.is_empty() { site.clone() } else { host };
        let files = file_host.map(|_| crate::metadata::FileContents { count: 1, bytes: 0 });
        VideoInfo {
            site,
            site_name,
            video_id: String::new(),
            url: link.to_owned(),
            title: String::new(),
            uploader: None,
            account: None,
            duration_seconds: None,
            upload_date: None,
            thumbnail_url: None,
            best_height: None,
            post: None,
            files,
            post_files: Vec::new(),
            shared_files: Vec::new(),
            playlist: None,
            tags: Vec::new(),
            pixiv: None,
            fanbox: None,
            links: Vec::new(),
            trackers: Vec::new(),
            direct: None,
            checksum: None,
        }
    }
}

/// Evaluates whether the built-in `Skip from Clipboard` rule matches `link` from URL/magnet fields alone (no probe).
pub fn should_skip_clipboard(rule: &SkipRule, link: &str) -> bool {
    if !rule.is_active() {
        return false;
    }
    let video = video_for_link(link);
    let subject = RuleSubject {
        video: &video,
        preset: None,
        file_types: file_types::defaults(),
        known_size: None,
    };
    rule.matches(&subject, &[link])
}

/// Evaluates whether the built-in hard-override `Leave to Browser` rule matches a browser download offer.
pub fn leaves_to_browser(rule: &SkipRule, subject: &RuleSubject<'_>, extra_links: &[&str]) -> bool {
    rule.matches(subject, extra_links)
}

/// A rule's number, from 1, as the Rules view lists them.
pub(crate) fn rule_number(index: usize) -> u32 {
    u32::try_from(index + 1).unwrap_or(u32::MAX)
}

/// The rule picked by hand for one download, by its ID, with its place in the list: it decides everything it sets
/// (its folder, preset and file name) before any other rule, whatever its conditions, and even while it's off, since
/// it was picked. What it doesn't set is left to the rules as usual. `None` when none was picked, or it's gone.
pub(crate) fn picked_rule<'a>(
    rules: &'a [FolderRule],
    picked: Option<&str>,
) -> Option<(usize, &'a FolderRule)> {
    let picked = picked?;
    rules.iter().enumerate().find(|(_, rule)| rule.id == picked)
}

/// How a download's files are named by the rules: the file name of the rule picked for it (`picked`, by ID) when it
/// names files, else of the last rule that's on, names files and matches, with `{1}` to `{9}` filled in from its
/// pattern and, when the rule leaves out what's missing, `{account}` taken out for a download without one
/// (`post_names::fill_rule_name`), or `None` to leave it to Settings (a post) or the file's own name. A post's name is
/// kept as Settings → Posts of Images writes one, with `{post}` and `{number}` added when it lacks them so no two files
/// share a name (`{post}` not when the rule's folder holds `{id}`, a folder per post), for `post_names::gallery_format`. A file host's link of one file gets its name filled in
/// (`post_names::shared_file_name`), without the extension, which the file keeps. A video keeps its preset's name, and
/// a shared folder's files their own.
pub fn file_name(
    rules: &[FolderRule],
    subject: &RuleSubject<'_>,
    picked: Option<&str>,
) -> Option<String> {
    numbered_file_name(rules, subject, picked).map(|(_, name)| name)
}

/// `file_name`, with the number of the rule that names the files (counting from 1), for Rules' Test a Link.
pub fn numbered_file_name(
    rules: &[FolderRule],
    subject: &RuleSubject<'_>,
    picked: Option<&str>,
) -> Option<(u32, String)> {
    let video = subject.video;
    let is_post = video.post.is_some();
    let is_one_file = video.files.as_ref().is_some_and(|files| files.count == 1);
    if !is_post && !is_one_file {
        return None;
    }
    let names_files = |rule: &FolderRule| !rule.is_catch_all() && !rule.file_name.trim().is_empty();
    let (index, rule) = picked_rule(rules, picked)
        .filter(|(_, rule)| names_files(rule))
        .or_else(|| {
            rules.iter().enumerate().rev().find(|(_, rule)| {
                rule.applies_by_itself() && names_files(rule) && rule.matches(subject)
            })
        })?;
    let number = rule_number(index);
    let captured = rule.captured(subject);
    let tag = rule.matched_tag(subject).flatten();
    let filled = post_names::fill_rule_name(
        rule.file_name.trim(),
        video,
        captured.as_deref(),
        tag.as_deref(),
        rule.missing_values,
    );
    let mut name = filled.trim().to_owned();
    if !is_post {
        return Some((number, post_names::shared_file_name(&name, video)));
    }
    let lowered = name.to_lowercase();
    let lacks_number = !lowered.contains("{number}") && !lowered.contains("{numberifmany}");
    // A folder of its own for each post (`{id}` in the rule's) keeps two posts' files apart already (Fuzen's ask,
    // 0.2.173: his `Pixiv\{uploader}\{id}\` and `{tagsEn} {numberIfMany}`).
    let lacks_post = !lowered.contains("{post}") && !folder_per_post(&rule.folder);
    for (lacks, placeholder) in [(lacks_post, "{post}"), (lacks_number, "{number}")] {
        if lacks {
            if !name.is_empty() {
                name.push(' ');
            }
            name.push_str(placeholder);
        }
    }
    Some((number, name))
}

/// Whether a rule's folder gives each post one of its own: it holds `{id}`, in any case.
fn folder_per_post(folder: &str) -> bool {
    folder.to_lowercase().contains("{id}")
}

/// A folder with the rules' placeholders filled in for one download added today, inside the download folder unless it's
/// a full path: a watched source's Save In. `{1}` to `{9}` stay as they are, having no pattern, and a placeholder
/// without a value gets its stand-in word.
pub fn filled_folder(template: &str, subject: &RuleSubject<'_>, download_folder: &Path) -> PathBuf {
    let today = local_date();
    let fill_in = FillIn {
        captured: None,
        tag: None,
        today: &today,
        missing: MissingValues::StandIn,
    };
    inside_download_folder(
        fill_placeholders(template.trim(), subject, &fill_in),
        download_folder,
    )
}

/// A filled-in folder as it is when it's a full path, else inside the download folder; the download folder itself when
/// nothing is left of it.
fn inside_download_folder(folder: String, download_folder: &Path) -> PathBuf {
    let folder = PathBuf::from(folder);
    if folder.is_absolute() {
        folder
    } else if folder.as_os_str().is_empty() {
        download_folder.to_path_buf()
    } else {
        download_folder.join(folder)
    }
}

/// What a rule's folder takes for one download besides the download itself.
struct FillIn<'a> {
    /// The groups of the rule's first pattern that captures any (`FolderRule::captured`).
    captured: Option<Vec<Option<String>>>,
    /// The tag its Tags condition found, for `{tag}` (`FolderRule::matched_tag`).
    tag: Option<Option<String>>,
    /// The local date it's added, as YYYY-MM-DD.
    today: &'a str,
    /// What a placeholder the download has no value for becomes.
    missing: MissingValues,
}

/// Every placeholder (`placeholder_value`), in any case, replaced by the download's value, made safe as a folder's
/// name. Other text in braces stays as it is. A placeholder the download has no value for becomes its stand-in word,
/// or, when the rule leaves out what's missing, goes with the text that separates it, and a folder of the path whose
/// placeholders all have no value goes with its separator (`fill_folder_name`).
fn fill_placeholders(folder: &str, subject: &RuleSubject<'_>, fill_in: &FillIn<'_>) -> String {
    let mut filled = String::with_capacity(folder.len());
    // The separator after the last folder kept, written once another one follows it.
    let mut separator_after_kept: Option<&str> = None;
    let mut left_out = false;
    let mut rest = folder;
    loop {
        let (name, separator, next) = match rest.find(['\\', '/']) {
            Some(at) => (&rest[..at], &rest[at..=at], Some(&rest[at + 1..])),
            None => (rest, "", None),
        };
        match fill_folder_name(name, subject, fill_in) {
            Some(name) => {
                filled.push_str(separator_after_kept.unwrap_or_default());
                filled.push_str(&name);
                separator_after_kept = Some(separator);
            }
            None => left_out = true,
        }
        let Some(next) = next else {
            break;
        };
        rest = next;
    }
    // A drive alone, as `D:\{account}` leaves, is the drive's current folder, not its root.
    if left_out && filled.ends_with(':') {
        filled.push('\\');
    }
    filled
}

/// One folder's name in a rule's folder, its placeholders filled in (`placeholder_value`), or `None` when it has
/// placeholders and none has a value. One that had a placeholder left out loses the spaces and dots at its ends, which
/// Windows doesn't keep, and goes too when nothing is left.
fn fill_folder_name(name: &str, subject: &RuleSubject<'_>, fill_in: &FillIn<'_>) -> Option<String> {
    let mut parts = Vec::new();
    let push_text = |parts: &mut Vec<NamePart>, text: &str| {
        if !text.is_empty() {
            parts.push(NamePart::text(text));
        }
    };
    let mut rest = name;
    while let Some(start) = rest.find('{') {
        push_text(&mut parts, &rest[..start]);
        rest = &rest[start..];
        let Some(end) = rest.find('}') else {
            break;
        };
        match placeholder_value(&rest[1..end], subject, fill_in) {
            Some(value) => parts.push(value),
            None => push_text(&mut parts, &rest[..=end]),
        }
        rest = &rest[end + 1..];
    }
    push_text(&mut parts, rest);
    if !parts.iter().any(NamePart::is_missing) {
        return Some(join_leaving_out(&parts));
    }
    if !parts
        .iter()
        .any(|part| matches!(part, NamePart::Value(Some(_))))
    {
        return None;
    }
    let joined = join_leaving_out(&parts);
    let trimmed = joined.trim_matches([' ', '.']);
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// What a placeholder in a rule's folder becomes: the download's value, made safe as a folder's name, else a word in
/// its place or nothing (`MissingValues`). `None` for a name that isn't a placeholder, and for `{1}` to `{9}` in a rule
/// without a pattern that captures, which then stay as they are.
fn placeholder_value(
    name: &str,
    subject: &RuleSubject<'_>,
    fill_in: &FillIn<'_>,
) -> Option<NamePart> {
    let video = subject.video;
    let uploaded = video.upload_date.as_deref();
    let kind = file_types::type_name(subject.file_types, subject.content_type()).unwrap_or("Other");
    let without_preset = subject.download_kind().folder_name();
    let pixiv = video.pixiv.as_ref();
    let pages = file_count(video).map(|count| count.to_string());
    let (value, stand_in): (Option<&str>, &str) = match name.to_ascii_lowercase().as_str() {
        SITE_PLACEHOLDER => return Some(NamePart::Value(Some(site_name(video)))),
        "uploader" => (video.uploader.as_deref(), "Unknown"),
        // The name stands in on a site without handles.
        "account" => (
            video.account.as_deref().or(video.uploader.as_deref()),
            "Unknown",
        ),
        // Only a download picked from a playlist, channel or account has one.
        "playlist" => (video.playlist.as_deref(), "No Playlist"),
        // A torrent's, a file host's or a direct link's title is its file's name: without its extension, so a folder
        // named after "Album.zip" is "Album" (Fuzen's Ex Hentai rule, 0.2.175).
        "title" if names_a_file(video) => (
            Some(file_types::without_extension(
                subject.file_types,
                &video.title,
            )),
            "Untitled",
        ),
        "title" => (Some(video.title.as_str()), "Untitled"),
        "id" => (Some(video.video_id.as_str()), "Unknown"),
        "kind" => (Some(kind), kind),
        "source" => {
            let source = subject.source().folder_name();
            (Some(source), source)
        }
        // A post, a file host's files and a torrent have no preset.
        "preset" => (
            subject.preset.map(|preset| preset.name.as_str()),
            without_preset,
        ),
        "year" => (uploaded.and_then(|date| date.get(..4)), "Unknown"),
        "month" => (uploaded.and_then(|date| date.get(5..7)), "Unknown"),
        "date" => (uploaded, "Unknown"),
        "added" => (Some(fill_in.today), "Unknown"),
        "tags" | "tagsja" | "tagsen" | "tagsboth" => {
            let language = match name.to_ascii_lowercase().as_str() {
                "tagsen" => TagLanguage::English,
                "tagsboth" => TagLanguage::Both,
                _ => TagLanguage::AsWritten,
            };
            return Some(stand_in_or_left_out(
                cut_at_tag(
                    &safe_folder_name(&tag_list(&video.tags, language), ""),
                    LONGEST_PLACEHOLDER,
                ),
                "No Tags",
                fill_in.missing,
            ));
        }
        // Only a work made by AI has a value: anything else leaves it out, with its separator.
        "ai" => {
            let ai = video.pixiv.as_ref().is_some_and(|pixiv| pixiv.ai);
            return Some(NamePart::Value(ai.then(|| "AI".to_owned())));
        }
        "rating" => (pixiv.and_then(|pixiv| pixiv.rating.as_deref()), "Unknown"),
        "worktype" => (
            pixiv
                .and_then(|pixiv| pixiv.work_type)
                .map(PixivWorkType::name),
            "Unknown",
        ),
        "series" => (pixiv.and_then(|pixiv| pixiv.series.as_deref()), "No Series"),
        "pages" => (pages.as_deref(), "Unknown"),
        // A torrent's first tracker's site; anything else has none.
        "tracker" => (
            video
                .trackers
                .first()
                .and_then(|tracker| tracker_site(tracker)),
            "No Tracker",
        ),
        "tag" => (fill_in.tag.as_ref()?.as_deref(), "Unknown"),
        other => {
            let [digit @ b'1'..=b'9'] = other.as_bytes() else {
                return None;
            };
            let captured = fill_in.captured.as_ref()?;
            let group = captured.get(usize::from(digit - b'0'));
            (group.and_then(Option::as_deref), "Unknown")
        }
    };
    Some(stand_in_or_left_out(
        folder_part(value.unwrap_or_default()),
        stand_in,
        fill_in.missing,
    ))
}

/// Whether a download's title is a file's name: a torrent's, a file host's link's or a direct link's.
fn names_a_file(video: &VideoInfo) -> bool {
    video.site == crate::torrents::SITE || video.files.is_some() || video.direct.is_some()
}

/// How many files a post or a file host's link holds, for `{pages}`: those its download takes. `None` for a video.
pub(crate) fn file_count(video: &VideoInfo) -> Option<u32> {
    video
        .post_file_count()
        .or_else(|| video.picked_contents().map(|files| files.count))
}

/// A placeholder's value (made safe already, empty when it has none), else its stand-in word or nothing, as the rule
/// says.
fn stand_in_or_left_out(value: String, stand_in: &str, missing: MissingValues) -> NamePart {
    NamePart::Value(match missing {
        _ if !value.is_empty() => Some(value),
        MissingValues::StandIn => Some(stand_in.to_owned()),
        MissingValues::LeaveOut => None,
    })
}

/// A placeholder's value as a rule's folder or a post file's name puts it: `folder_part`.
pub(crate) fn placeholder_text(value: &str) -> String {
    folder_part(value)
}

/// A tag list (`metadata::tag_list`) as a post file's name puts it: made safe, without braces, and cut at a tag to
/// `LONGEST_NAME`, which its path may shorten further (`post_names`).
pub(crate) fn tag_list_text(list: &str) -> String {
    cut_at_tag(
        &safe_folder_name(&list.replace(['{', '}'], ""), ""),
        LONGEST_NAME,
    )
}

/// How long a text is as Windows counts a path's length: in UTF-16 units.
pub(crate) fn path_length(text: &str) -> usize {
    text.encode_utf16().count()
}

/// A tag list (made safe) cut to at most `longest` (`path_length`) by leaving out its last tags, so no tag is cut
/// short; a first tag longer than that alone is cut at its end. Empty when nothing is left.
pub(crate) fn cut_at_tag(list: &str, longest: usize) -> String {
    let mut list = list.to_owned();
    while path_length(&list) > longest {
        list = one_tag_less(&list, longest);
    }
    list
}

/// `list` without its last tag, or a list of one tag cut to `longest` (`path_length`), made safe again (no space or dot
/// at its end).
pub(crate) fn one_tag_less(list: &str, longest: usize) -> String {
    let shorter = match list.rsplit_once(", ") {
        Some((kept, _)) => kept.to_owned(),
        None => {
            let mut used = 0;
            list.chars()
                .take_while(|character| {
                    used += character.len_utf16();
                    used <= longest
                })
                .collect()
        }
    };
    safe_folder_name(&shorter, "")
}

/// `value` made safe as one folder's name (`safe_folder_name`), cut to `LONGEST_PLACEHOLDER` characters; empty when
/// nothing is left.
fn folder_part(value: &str) -> String {
    let safe = safe_folder_name(value, "");
    if safe.chars().count() <= LONGEST_PLACEHOLDER {
        return safe;
    }
    let cut: String = safe.chars().take(LONGEST_PLACEHOLDER).collect();
    safe_folder_name(&cut, "")
}

/// Today's local date, as YYYY-MM-DD, for `{added}`.
#[cfg(windows)]
fn local_date() -> String {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;

    // SAFETY: GetLocalTime only writes the SYSTEMTIME it's given, which lives through the call.
    let time = unsafe {
        let mut time: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut time);
        time
    };
    format!("{:04}-{:02}-{:02}", time.wYear, time.wMonth, time.wDay)
}

/// Tsundoku only runs on Windows; elsewhere, where only its tests build, `{added}` doesn't know the day.
#[cfg(not(windows))]
fn local_date() -> String {
    String::new()
}

/// `name` made safe as one folder's name: characters Windows refuses in names, separators included, become "_", and
/// dots and spaces at its ends go. `fallback` when nothing is left.
pub fn safe_folder_name(name: &str, fallback: &str) -> String {
    let name = without_refused_characters(name);
    let name = name.trim_matches(['.', ' ']);
    if name.is_empty() {
        fallback.to_owned()
    } else {
        name.to_owned()
    }
}

/// `name` with each character Windows refuses in a name, separators included, as "_".
pub fn without_refused_characters(name: &str) -> String {
    name.chars()
        .map(|character| {
            if character.is_control() || r#"<>:"/\|?*"#.contains(character) {
                '_'
            } else {
                character
            }
        })
        .collect()
}

/// The rules, saved to `settings.json` as they change.
pub struct RuleManager {
    settings: Arc<SettingsStore>,
}

impl RuleManager {
    pub fn new(settings: Arc<SettingsStore>) -> Self {
        Self { settings }
    }

    pub fn list(&self) -> Vec<FolderRule> {
        self.settings.get().rules.list
    }

    /// Settings → File Types, which the rules' Kind condition and `{kind}` name what a download holds by.
    pub fn file_types(&self) -> FileTypeList {
        self.settings.get().file_types
    }

    /// The preset a rule picks for `video`, if any, among those for which `exists` holds, the rule `picked` for it
    /// first (`start_preset`).
    pub fn start_preset(
        &self,
        video: &VideoInfo,
        picked: Option<&str>,
        exists: impl Fn(&str) -> bool,
    ) -> Option<RulePreset> {
        start_preset(&self.list(), video, picked, exists)
    }

    /// What the rules see of `video` and what they make of it, with `preset` and the rule `picked` for it, for Rules'
    /// Test a Link (`trial::trial`).
    pub fn trial(
        &self,
        video: &VideoInfo,
        preset: Option<&Preset>,
        picked: Option<&str>,
    ) -> trial::RuleTrial {
        let settings = self.settings.get();
        let subject = RuleSubject {
            video,
            preset,
            file_types: &settings.file_types,
            known_size: None,
        };
        let folder = destination(
            &settings.rules.list,
            &subject,
            picked,
            &settings.downloads.resolved_folder(),
        )
        .folder;
        trial::trial(
            &settings.rules.list,
            &subject,
            picked,
            Path::new(&folder),
            &settings.downloads.post_file_name,
            crate::system::long_paths_enabled(),
        )
    }

    /// Where matching downloads read browser cookies from, for Rules' Test a Link (`cookies_from_rule`).
    pub fn cookies_from(
        &self,
        video: &VideoInfo,
        preset: Option<&Preset>,
        picked: Option<&str>,
    ) -> Option<CookiesFromRule> {
        let settings = self.settings.get();
        let subject = RuleSubject {
            video,
            preset,
            file_types: &settings.file_types,
            known_size: None,
        };
        cookies_from_rule(&settings.rules.list, &subject, picked)
    }

    /// The history's newest downloads `draft`, a rule being edited, matches, with what it would make of them
    /// (`examples::examples`).
    pub fn examples(
        &self,
        database: &crate::database::Database,
        draft: &FolderRule,
    ) -> Result<examples::RuleExamples, crate::history::HistoryError> {
        examples::examples(database, &self.settings.get(), draft)
    }

    /// Replaces every rule, in this order but with the catch-all first, after checking each. Folders, presets and
    /// values are trimmed (a blank preset is none), and a rule not saved before (an empty ID) gets one.
    pub fn save(&self, rules: Vec<FolderRule>) -> Result<Vec<FolderRule>, RuleError> {
        let mut rules = with_catch_all_first(rules);
        for (index, rule) in rules.iter_mut().enumerate() {
            rule.name = rule.name.trim().to_owned();
            rule.folder = rule.folder.trim().to_owned();
            rule.file_name = rule.file_name.trim().to_owned();
            rule.preset_id = rule
                .preset_id
                .take()
                .map(|id| id.trim().to_owned())
                .filter(|id| !id.is_empty());
            rule.cookies_from = rule.cookies_from.take().and_then(CookieSource::normalized);
            for condition in &mut rule.conditions {
                condition.value = condition.tidied_value();
            }
            for branch in &mut rule.folder_overrides {
                branch.folder = branch.folder.trim().to_owned();
                for condition in &mut branch.conditions {
                    condition.value = condition.tidied_value();
                }
            }
            rule.validate(rule_number(index))?;
        }
        let mut last_number = rules
            .iter()
            .filter_map(|rule| rule.id.strip_prefix("rule-")?.parse::<u32>().ok())
            .max()
            .unwrap_or(0);
        for rule in &mut rules {
            if rule.id.trim().is_empty() {
                last_number += 1;
                rule.id = format!("rule-{last_number}");
            }
        }
        self.settings.update(|settings| {
            settings.rules.list = rules.clone();
            settings.rules.last_wins = true;
        })?;
        Ok(rules)
    }

    /// Reads the two built-in condition-only skip rules (`Skip from Clipboard` and `Leave to Browser`).
    pub fn skip_rules(&self) -> SkipRules {
        let rules = self.settings.get().rules;
        SkipRules {
            skip_clipboard: rules.skip_clipboard,
            leave_browser: rules.leave_browser,
        }
    }

    /// Validates, tidies, and persists both built-in skip rules into `settings.json`.
    pub fn save_skip_rules(&self, mut skip: SkipRules) -> Result<SkipRules, RuleError> {
        skip.skip_clipboard.tidy_and_validate()?;
        skip.leave_browser.tidy_and_validate()?;
        self.settings.update(|settings| {
            settings.rules.skip_clipboard = skip.skip_clipboard.clone();
            settings.rules.leave_browser = skip.leave_browser.clone();
        })?;
        Ok(skip)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_tag_lists_at_a_tag() {
        let list = "R-18, Blue Archive, 正義実現委員会のモブ, bondage";
        assert_eq!(cut_at_tag(list, 100), list);
        assert_eq!(
            cut_at_tag(list, 30),
            "R-18, Blue Archive, 正義実現委員会のモブ"
        );
        assert_eq!(cut_at_tag(list, 29), "R-18, Blue Archive");
        assert_eq!(
            cut_at_tag(list, 3),
            "R-1",
            "a first tag too long alone is cut"
        );
        assert_eq!(cut_at_tag("a. b", 2), "a", "made safe again");
        assert_eq!(path_length("😀a"), 3, "counted as Windows counts");
        let long_tags = format!("{}, tail", "x".repeat(LONGEST_NAME));
        assert_eq!(tag_list_text(&long_tags).chars().count(), LONGEST_NAME);
    }
    use crate::metadata::VideoTag;
    use crate::metadata::{FileContents, PostContents, SharedFile};
    use crate::presets::built_in_presets;

    fn video() -> VideoInfo {
        VideoInfo {
            site: "youtube".to_owned(),
            site_name: "youtube.com".to_owned(),
            video_id: "jNQXAC9IVRw".to_owned(),
            url: "https://www.youtube.com/watch?v=jNQXAC9IVRw".to_owned(),
            title: "Me at the zoo".to_owned(),
            uploader: Some("jawed".to_owned()),
            account: None,
            duration_seconds: Some(19.0),
            upload_date: None,
            thumbnail_url: None,
            best_height: Some(240),
            post: None,
            files: None,
            post_files: Vec::new(),
            shared_files: Vec::new(),
            playlist: None,
            tags: Vec::new(),
            pixiv: None,
            fanbox: None,
            links: Vec::new(),
            trackers: Vec::new(),
            direct: None,
            checksum: None,
        }
    }

    fn tweet() -> VideoInfo {
        VideoInfo {
            site: "twitter".to_owned(),
            site_name: "x.com".to_owned(),
            video_id: "1".to_owned(),
            url: "https://x.com/NASA/status/1".to_owned(),
            title: "A photo".to_owned(),
            uploader: Some("NASA".to_owned()),
            post: Some(PostContents {
                images: 1,
                videos: 0,
                others: 0,
            }),
            ..video()
        }
    }

    fn mega_file() -> VideoInfo {
        VideoInfo {
            site: "mega".to_owned(),
            site_name: "mega.nz".to_owned(),
            video_id: "AbCdEf12".to_owned(),
            url: "https://mega.nz/file/AbCdEf12#key".to_owned(),
            title: "Pack.zip".to_owned(),
            uploader: None,
            duration_seconds: None,
            best_height: None,
            files: Some(FileContents {
                count: 1,
                bytes: 2048,
            }),
            ..video()
        }
    }

    /// A download as the rules see it, with the default file types.
    fn subject_of<'a>(video: &'a VideoInfo, preset: Option<&'a Preset>) -> RuleSubject<'a> {
        RuleSubject {
            video,
            preset,
            file_types: file_types::defaults(),
            known_size: None,
        }
    }

    /// A torrent of three files, as `torrents` describes one, with these trackers.
    fn torrent(trackers: &[&str]) -> VideoInfo {
        VideoInfo {
            site: crate::torrents::SITE.to_owned(),
            site_name: crate::torrents::SITE_NAME.to_owned(),
            video_id: "e4f19cf636409b72571766c2ae89c98fc21a109d".to_owned(),
            url: "magnet:?xt=urn:btih:e4f19cf636409b72571766c2ae89c98fc21a109d".to_owned(),
            title: "Ubuntu Server".to_owned(),
            uploader: None,
            duration_seconds: None,
            best_height: None,
            files: Some(FileContents {
                count: 3,
                bytes: 2048,
            }),
            trackers: trackers
                .iter()
                .map(|tracker| (*tracker).to_owned())
                .collect(),
            ..video()
        }
    }

    #[test]
    fn a_files_title_leaves_out_its_extension() {
        // Fuzen's Ex Hentai rule, `Import\{title}`, made "PoppaChan - Shiori.zip" a folder.
        let mut shiori = torrent(&[]);
        shiori.title = "PoppaChan - Shiori.zip".to_owned();
        let folder = |video: &VideoInfo| {
            filled_folder("{title}", &subject_of(video, None), Path::new(r"D:\D"))
        };
        assert_eq!(folder(&shiori), Path::new(r"D:\D\PoppaChan - Shiori"));
        shiori.title = "Vol. 2.5".to_owned();
        assert_eq!(
            folder(&shiori),
            Path::new(r"D:\D\Vol. 2.5"),
            "an ending no file type knows"
        );
        let mut clip = video();
        clip.title = "Making of.mp4".to_owned();
        assert_eq!(
            folder(&clip),
            Path::new(r"D:\D\Making of.mp4"),
            "a video's title is no file's name"
        );
    }

    #[test]
    fn a_torrent_is_a_kind_of_its_own_with_its_tracker_in_reach() {
        let ubuntu = torrent(&[
            "https://torrent.ubuntu.com/announce",
            "udp://[2001:db8::1]:6969/announce",
        ]);
        let subject = RuleSubject {
            video: &ubuntu,
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        };
        assert_eq!(subject.download_kind(), DownloadKind::Torrent);
        assert_eq!(subject.source(), DownloadSource::Torrent);
        assert!(condition(RuleField::Source, RuleOperator::Is, "torrent").matches(&subject));
        assert!(!condition(RuleField::Source, RuleOperator::Is, "fileHost").matches(&subject));
        // Its one file's name has no extension.
        assert!(condition(RuleField::Kind, RuleOperator::Is, "other").matches(&subject));
        let today = "2026-12-09";
        let folder = |template: &str| {
            destination_on(
                &[rule(Vec::new(), template)],
                &subject,
                None,
                Path::new(r"D:\Downloads"),
                today,
            )
            .folder
        };
        assert_eq!(
            folder(r"D:\T\{kind}\{source}\{tracker}\{site}\{title}\{id}\{pages}\{added}"),
            r"D:\T\Other\Torrents\torrent.ubuntu.com\Torrent\Ubuntu Server\e4f19cf636409b72571766c2ae89c98fc21a109d\3\2026-12-09"
        );

        // A Tracker condition looks at every tracker, by its address or its site.
        let is = |value: &str| condition(RuleField::Tracker, RuleOperator::Is, value);
        assert!(is("torrent.ubuntu.com").matches(&subject));
        assert!(
            is("2001:db8::1").matches(&subject),
            "the second tracker counts too"
        );
        assert!(is("https://torrent.ubuntu.com/announce").matches(&subject));
        assert!(!is("ubuntu.com").matches(&subject));
        assert!(condition(RuleField::Tracker, RuleOperator::Contains, "ubuntu").matches(&subject));
        assert!(condition(RuleField::Tracker, RuleOperator::Matches, r"^udp://").matches(&subject));
        assert!(
            !condition(
                RuleField::Tracker,
                RuleOperator::IsNot,
                "torrent.ubuntu.com"
            )
            .matches(&subject),
            "Is Not: none of them is"
        );

        // Without trackers (DHT only), and anything but a torrent: No Tracker, and no Tracker condition matches.
        let dht_only = torrent(&[]);
        let trackerless = RuleSubject {
            video: &dht_only,
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        };
        assert_eq!(
            destination_on(
                &[rule(Vec::new(), r"D:\T\{tracker}")],
                &trackerless,
                None,
                Path::new(r"D:\Downloads"),
                today,
            )
            .folder,
            r"D:\T\No Tracker"
        );
        assert!(!condition(RuleField::Tracker, RuleOperator::Contains, "").matches(&trackerless));
        let mega = mega_file();
        assert!(
            condition(
                RuleField::Tracker,
                RuleOperator::IsNot,
                "torrent.ubuntu.com"
            )
            .matches(&RuleSubject {
                video: &mega,
                preset: None,
                file_types: file_types::defaults(),
                known_size: None,
            })
        );
    }

    const GB: u64 = 1 << 30;

    /// A torrent of three files, 30, 8 and 2 GB, each ticked unless `unticked`.
    fn big_torrent(unticked: &[usize]) -> VideoInfo {
        let sizes = [30 * GB, 8 * GB, 2 * GB];
        VideoInfo {
            files: Some(FileContents {
                count: 3,
                bytes: sizes.iter().sum(),
            }),
            shared_files: sizes
                .iter()
                .enumerate()
                .map(|(index, size)| SharedFile {
                    path: format!("Big/{index}.mkv"),
                    size: *size,
                    picked: !unticked.contains(&index),
                    thumbnail_url: None,
                })
                .collect(),
            ..torrent(&[])
        }
    }

    #[test]
    fn a_size_condition_compares_what_the_download_takes() {
        let over = |value: &str| condition(RuleField::Size, RuleOperator::Over, value);
        let under = |value: &str| condition(RuleField::Size, RuleOperator::Under, value);
        let matches = |condition: &RuleCondition, video: &VideoInfo, preset: Option<&Preset>| {
            condition.matches(&RuleSubject {
                video,
                preset,
                file_types: file_types::defaults(),
                known_size: None,
            })
        };

        // A torrent: the files ticked.
        let whole = big_torrent(&[]);
        assert!(matches(&over("30 GB"), &whole, None), "40 GB");
        assert!(!matches(&under("30 GB"), &whole, None));
        assert!(matches(&over("39,5 gb"), &whole, None));
        assert!(!matches(&over("40 GB"), &whole, None), "over, not as large");
        let some = big_torrent(&[0]);
        assert!(!matches(&over("30 GB"), &some, None), "10 GB ticked");
        assert!(matches(&under("30 GB"), &some, None));
        // A file host's one file, by its size.
        assert!(
            !matches(&under("2 KB"), &mega_file(), None),
            "2048 bytes is 2 KB"
        );
        assert!(matches(&over("1.5 KB"), &mega_file(), None));

        // A video: yt-dlp's estimate for its preset, unknown before it's known or without one.
        let mut clip = video();
        clip.video_id = "size-condition-test".to_owned();
        room::remember_sizes(
            &clip,
            room::FormatSizes {
                formats: vec![
                    room::FormatSize {
                        height: Some(2160),
                        audio: false,
                        bytes: Some(5 * GB),
                    },
                    room::FormatSize {
                        height: None,
                        audio: true,
                        bytes: Some(GB / 4),
                    },
                ],
            },
        );
        let best = preset("best-video");
        assert!(matches(&over("5 GB"), &clip, Some(&best)), "5.25 GB");
        assert!(!matches(&over("5 GB"), &clip, None), "no preset yet");
        assert!(!matches(&under("5 GB"), &clip, None));

        // Neither matches a download whose size isn't known: a post, a video read before the app started.
        for unknown in [tweet(), video()] {
            assert!(!matches(&over("0 KB"), &unknown, Some(&best)));
            assert!(!matches(&under("1000 TB"), &unknown, Some(&best)));
        }

        // A rule on the size sends big torrents elsewhere, and leaves the others, and what has no size, to the rules
        // before it.
        let rules = [
            rule(Vec::new(), r"D:\Torrents"),
            rule(vec![over("30 GB")], r"E:\Big"),
        ];
        let folder = |video: &VideoInfo| folder_of(&rules, video, None).folder;
        assert_eq!(folder(&whole), r"E:\Big");
        assert_eq!(folder(&some), r"D:\Torrents");
        assert_eq!(folder(&tweet()), r"D:\Torrents");

        // Only Over and Under compare a size, and only a size: anything else, as a settings.json edited by hand
        // could hold, matches nothing.
        assert!(!matches(
            &condition(RuleField::Size, RuleOperator::IsNot, "30 GB"),
            &whole,
            None
        ));
        assert!(!matches(
            &condition(RuleField::Title, RuleOperator::Over, "1 B"),
            &whole,
            None
        ));
        assert!(!matches(&over("thirty GB"), &whole, None));

        // The size of a video depends on its preset, so a rule checking it can't pick one.
        let circular = preset_rule(vec![over("1 GB")], "audio-mp3");
        assert!(!circular.can_pick_preset());
    }

    #[test]
    fn reads_a_size_as_a_number_and_its_unit() {
        assert_eq!(size_limit("30 GB"), Some(30 * GB));
        assert_eq!(size_limit(" 1,5 tb "), Some(1536 * GB));
        assert_eq!(size_limit("1.5TB"), Some(1536 * GB));
        assert_eq!(size_limit("512 MB"), Some(GB / 2));
        assert_eq!(size_limit("0 KB"), Some(0));
        for wrong in [
            "30", "GB", "", "-1 GB", "1.2.3 GB", "30 PB", "100 B", "1e3 GB", "GB 30", ". GB",
        ] {
            assert_eq!(size_limit(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_trackers_site_is_its_host_without_its_port() {
        assert_eq!(
            tracker_site("udp://tracker.opentrackr.org:1337/announce"),
            Some("tracker.opentrackr.org")
        );
        assert_eq!(
            tracker_site("https://torrent.ubuntu.com/announce?passkey=x"),
            Some("torrent.ubuntu.com")
        );
        assert_eq!(
            tracker_site("http://user@tracker.example.org/a"),
            Some("tracker.example.org")
        );
        assert_eq!(
            tracker_site("udp://[2001:db8::1]:6969"),
            Some("2001:db8::1")
        );
        assert_eq!(
            tracker_site("tracker.example.org:80"),
            Some("tracker.example.org")
        );
        assert_eq!(tracker_site("udp://:80"), None);
    }

    fn preset(id: &str) -> Preset {
        built_in_presets()
            .into_iter()
            .find(|preset| preset.id == id)
            .unwrap()
    }

    #[test]
    fn a_rule_names_a_site_or_a_creator_only_by_asking_for_it() {
        let rule = |conditions: Vec<RuleCondition>| FolderRule {
            conditions,
            ..catch_all_rule()
        };
        let mediafire = stand_in("https://www.mediafire.com/", None, None);
        for (name, wanted) in [("MediaFire", true), ("mediafire", true), ("MEGA", false)] {
            let rules = [rule(vec![condition(
                RuleField::Site,
                RuleOperator::Is,
                name,
            )])];
            assert_eq!(names(&rules, RuleField::Site, &mediafire), wanted, "{name}");
        }
        // "Site is not MEGA" would keep every other site's icon: it names none.
        let negated = [rule(vec![condition(
            RuleField::Site,
            RuleOperator::IsNot,
            "MEGA",
        )])];
        assert!(!names(&negated, RuleField::Site, &mediafire));
        let by_link = [rule(vec![condition(
            RuleField::Link,
            RuleOperator::Contains,
            "mediafire.com",
        )])];
        assert!(names(&by_link, RuleField::Link, &mediafire));

        let sam = stand_in(
            "https://www.patreon.com/",
            Some("Sam's Art"),
            Some("samsart"),
        );
        let by_name = [rule(vec![condition(
            RuleField::Uploader,
            RuleOperator::Is,
            "sam's art",
        )])];
        let by_handle = [rule(vec![condition(
            RuleField::Uploader,
            RuleOperator::Matches,
            "^sams",
        )])];
        let other = [rule(vec![condition(
            RuleField::Uploader,
            RuleOperator::Is,
            "Someone Else",
        )])];
        assert!(names(&by_name, RuleField::Uploader, &sam));
        assert!(names(&by_handle, RuleField::Uploader, &sam));
        assert!(!names(&other, RuleField::Uploader, &sam));
    }

    fn condition(field: RuleField, operator: RuleOperator, value: &str) -> RuleCondition {
        RuleCondition {
            field,
            operator,
            value: value.to_owned(),
            case_sensitive: false,
            join: ConditionJoin::All,
        }
    }

    /// A condition joined to the one before it by OR.
    fn or(condition: RuleCondition) -> RuleCondition {
        RuleCondition {
            join: ConditionJoin::Any,
            ..condition
        }
    }

    fn rule(conditions: Vec<RuleCondition>, folder: &str) -> FolderRule {
        FolderRule {
            id: String::new(),
            name: String::new(),
            enabled: true,
            manual: false,
            conditions,
            folder: folder.to_owned(),
            folder_overrides: Vec::new(),
            file_name: String::new(),
            missing_values: MissingValues::StandIn,
            preset_id: None,
            download_right_away: None,
            unpack: None,
            seed: None,
            torrent_folder: None,
            take_browser: None,
            cookies_from: None,
            inspect_remote_zip: None,
            join: ConditionJoin::All,
        }
    }

    /// A rule that starts matching videos with `preset_id` and picks no folder.
    fn preset_rule(conditions: Vec<RuleCondition>, preset_id: &str) -> FolderRule {
        FolderRule {
            preset_id: Some(preset_id.to_owned()),
            ..rule(conditions, "")
        }
    }

    fn soundcloud_track() -> VideoInfo {
        VideoInfo {
            site: "soundcloud".to_owned(),
            site_name: "soundcloud.com".to_owned(),
            video_id: "123".to_owned(),
            url: "https://soundcloud.com/artist/track".to_owned(),
            title: "A track".to_owned(),
            uploader: Some("artist".to_owned()),
            best_height: None,
            ..video()
        }
    }

    fn any_preset(_: &str) -> bool {
        true
    }

    const DOWNLOADS: &str = r"D:\Tsundoku";

    fn folder_of(rules: &[FolderRule], video: &VideoInfo, preset: Option<&Preset>) -> Destination {
        destination(
            rules,
            &RuleSubject {
                video,
                preset,
                file_types: file_types::defaults(),
                known_size: None,
            },
            None,
            Path::new(DOWNLOADS),
        )
    }

    #[test]
    fn matches_a_site_by_any_of_its_names() {
        let tweet = tweet();
        let subject = RuleSubject {
            video: &tweet,
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        };
        for name in ["X", "twitter", "x.com", "TWITTER"] {
            assert!(
                condition(RuleField::Site, RuleOperator::Is, name).matches(&subject),
                "{name}"
            );
        }
        assert!(!condition(RuleField::Site, RuleOperator::Is, "instagram").matches(&subject));
        assert!(condition(RuleField::Site, RuleOperator::IsNot, "instagram").matches(&subject));
        assert!(condition(RuleField::Site, RuleOperator::Contains, "twit").matches(&subject));
    }

    #[test]
    fn knows_a_file_host_by_the_name_people_use() {
        let file = mega_file();
        let subject = RuleSubject {
            video: &file,
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        };
        for name in ["MEGA", "mega", "mega.nz"] {
            assert!(
                condition(RuleField::Site, RuleOperator::Is, name).matches(&subject),
                "{name}"
            );
        }
        let rules = [rule(Vec::new(), r"D:\Hosts\{site}")];
        assert_eq!(folder_of(&rules, &file, None).folder, r"D:\Hosts\MEGA");
    }

    #[test]
    fn compares_text_ignoring_case_and_spaces_around() {
        let video = video();
        let subject = RuleSubject {
            video: &video,
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        };
        assert!(condition(RuleField::Title, RuleOperator::Contains, " ZOO ").matches(&subject));
        assert!(
            !condition(RuleField::Title, RuleOperator::DoesNotContain, "zoo").matches(&subject)
        );
        assert!(condition(RuleField::Title, RuleOperator::DoesNotContain, "cat").matches(&subject));
        assert!(condition(RuleField::Uploader, RuleOperator::Is, "Jawed").matches(&subject));
        assert!(condition(RuleField::Link, RuleOperator::Contains, "watch?v=").matches(&subject));
    }

    #[test]
    fn a_missing_uploader_is_never_equal_and_never_contains() {
        let mut video = video();
        video.uploader = None;
        let subject = RuleSubject {
            video: &video,
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        };
        assert!(!condition(RuleField::Uploader, RuleOperator::Contains, "a").matches(&subject));
        assert!(condition(RuleField::Uploader, RuleOperator::IsNot, "a").matches(&subject));
    }

    #[test]
    fn tells_videos_audio_and_posts_apart() {
        let video = video();
        let tweet = tweet();
        let mega = mega_file();
        let best_audio = preset("best-audio");
        let best_video = preset("best-video");
        let shown = |video: &VideoInfo, preset: Option<&Preset>| {
            let subject = subject_of(video, preset);
            (
                subject.download_kind(),
                subject.content_type().to_owned(),
                subject.source(),
            )
        };
        assert_eq!(
            shown(&video, Some(&best_video)),
            (
                DownloadKind::Video,
                "videos".to_owned(),
                DownloadSource::Media
            )
        );
        assert_eq!(
            shown(&video, Some(&best_audio)),
            (
                DownloadKind::Audio,
                "audio".to_owned(),
                DownloadSource::Media
            )
        );
        assert_eq!(
            shown(&tweet, None),
            (
                DownloadKind::Post,
                "images".to_owned(),
                DownloadSource::Post
            )
        );
        assert_eq!(
            shown(&mega, None),
            (
                DownloadKind::File,
                "archives".to_owned(),
                DownloadSource::FileHost
            )
        );
        assert!(
            condition(RuleField::Source, RuleOperator::Is, "fileHost")
                .matches(&subject_of(&mega, None))
        );
        assert!(
            condition(RuleField::Kind, RuleOperator::Is, "archives")
                .matches(&subject_of(&mega, None))
        );

        let is_audio = condition(RuleField::Kind, RuleOperator::Is, "audio");
        assert!(is_audio.matches(&RuleSubject {
            video: &video,
            preset: Some(&best_audio),
            file_types: file_types::defaults(),
            known_size: None,
        }));
        let by_name = condition(RuleField::Preset, RuleOperator::Is, "best audio");
        let by_id = condition(RuleField::Preset, RuleOperator::Is, "best-audio");
        for preset_condition in [by_name, by_id] {
            assert!(preset_condition.matches(&RuleSubject {
                video: &video,
                preset: Some(&best_audio),
                file_types: file_types::defaults(),
                known_size: None,
            }));
            assert!(!preset_condition.matches(&RuleSubject {
                video: &tweet,
                preset: None,
                file_types: file_types::defaults(),
                known_size: None,
            }));
        }
    }

    #[test]
    fn the_last_rule_that_is_on_and_matches_decides() {
        let video = video();
        let youtube = || vec![condition(RuleField::Site, RuleOperator::Is, "YouTube")];
        let mut off = rule(youtube(), r"D:\Off");
        off.enabled = false;
        let rules = vec![
            rule(youtube(), r"D:\Earlier"),
            rule(youtube(), r"D:\YouTube"),
            rule(
                vec![condition(RuleField::Title, RuleOperator::Contains, "cat")],
                r"D:\Cats",
            ),
            off,
        ];
        assert_eq!(
            folder_of(&rules, &video, None),
            Destination {
                folder: r"D:\YouTube".to_owned(),
                source: DestinationSource::Rule { number: 2 },
                folder_override: None,
                picked_mismatch: None,
            }
        );
    }

    #[test]
    fn minds_case_when_asked() {
        let video = video();
        let subject = RuleSubject {
            video: &video,
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        };
        let title = video.title.clone();
        let exact = |operator: RuleOperator, value: &str| RuleCondition {
            case_sensitive: true,
            ..condition(RuleField::Title, operator, value)
        };
        assert!(exact(RuleOperator::Is, &title).matches(&subject));
        assert!(!exact(RuleOperator::Is, &title.to_uppercase()).matches(&subject));
        assert!(
            condition(RuleField::Title, RuleOperator::Is, &title.to_uppercase()).matches(&subject)
        );
        assert!(!exact(RuleOperator::Contains, &title.to_uppercase()).matches(&subject));
        assert!(exact(RuleOperator::DoesNotContain, &title.to_uppercase()).matches(&subject));
        assert!(
            !exact(
                RuleOperator::Matches,
                &format!("^{}$", title.to_uppercase())
            )
            .matches(&subject)
        );
        assert!(exact(RuleOperator::Matches, &format!("^{title}$")).matches(&subject));
        let kind = RuleCondition {
            case_sensitive: true,
            ..condition(RuleField::Kind, RuleOperator::Is, "VIDEOS")
        };
        assert!(kind.matches(&subject), "the kind ignores it");

        let saved = r#"{ "field": "title", "operator": "is", "value": "x" }"#;
        assert!(
            !serde_json::from_str::<RuleCondition>(saved)
                .unwrap()
                .case_sensitive,
            "conditions from before ignore case"
        );
    }

    #[test]
    fn names_posts_files_by_the_last_rule_that_does() {
        let post = tweet();
        let subject = RuleSubject {
            video: &post,
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        };
        let named = |name: &str| FolderRule {
            file_name: name.to_owned(),
            ..rule(Vec::new(), "")
        };
        assert_eq!(
            file_name(&[catch_all_rule()], &subject, None),
            None,
            "Settings' name"
        );
        let rules = vec![
            named("{account} {post} {number}"),
            named(" {site} {post} {number} "),
            rule(Vec::new(), r"D:\x"),
        ];
        assert_eq!(
            file_name(&rules, &subject, None).as_deref(),
            Some("{site} {post} {number}"),
            "the last one that names files, trimmed"
        );
        let video = video();
        let video_subject = RuleSubject {
            video: &video,
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        };
        assert_eq!(
            file_name(&rules, &video_subject, None),
            None,
            "a video keeps its preset's name"
        );
        let files = mega_file();
        let file_subject = RuleSubject {
            video: &files,
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        };
        assert_eq!(
            file_name(&rules, &file_subject, None).as_deref(),
            Some("MEGA AbCdEf12 1"),
            "a file host's link of one file is named too"
        );
    }

    #[test]
    fn adds_the_post_to_a_name_lacking_it_unless_each_post_has_a_folder() {
        let post = tweet();
        let subject = RuleSubject {
            video: &post,
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        };
        let named = |folder: &str, name: &str| FolderRule {
            file_name: name.to_owned(),
            ..rule(Vec::new(), folder)
        };
        assert_eq!(
            file_name(&[named("Pixiv", "{site} {numberIfMany}")], &subject, None).as_deref(),
            Some("{site} {numberIfMany} {post}")
        );
        assert_eq!(
            file_name(
                &[named(r"Pixiv\{ID}\", "{site} {numberIfMany}")],
                &subject,
                None
            )
            .as_deref(),
            Some("{site} {numberIfMany}"),
            "a folder per post"
        );
        assert_eq!(
            file_name(&[named("{id}", "{site}")], &subject, None).as_deref(),
            Some("{site} {number}"),
            "the files of one post still need their number"
        );
    }

    #[test]
    fn puts_what_a_pattern_captured_in_the_file_name() {
        let rj = |field: RuleField| condition(field, RuleOperator::Matches, r"(RJ\d+)");
        let named = |name: &str| FolderRule {
            file_name: name.to_owned(),
            ..rule(vec![rj(RuleField::Title)], "")
        };
        let shared = VideoInfo {
            title: "SomefileRJ123456.rar".to_owned(),
            ..mega_file()
        };
        let subject = RuleSubject {
            video: &shared,
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        };
        assert_eq!(
            file_name(&[named("{1}")], &subject, None).as_deref(),
            Some("RJ123456")
        );
        assert_eq!(
            file_name(&[named("{site} {1} {2}")], &subject, None).as_deref(),
            Some("MEGA RJ123456"),
            "a group the pattern doesn't have is left out"
        );

        let post = VideoInfo {
            title: "Voice work RJ01234".to_owned(),
            ..tweet()
        };
        let post_subject = RuleSubject {
            video: &post,
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        };
        assert_eq!(
            file_name(&[named("{account} {1}")], &post_subject, None).as_deref(),
            Some("{account} RJ01234 {post} {number}"),
            "a post's name gets the post and the number when it has neither"
        );
    }

    #[test]
    fn a_rule_picked_by_hand_decides_what_it_sets_before_every_other() {
        let with_id = |id: &str, rule: FolderRule| FolderRule {
            id: id.to_owned(),
            ..rule
        };
        // Rule 2 is off and never matches; rule 3 takes X; rule 4 starts every video as Best Video.
        let rules = vec![
            catch_all_rule(),
            with_id(
                "rule-2",
                FolderRule {
                    enabled: false,
                    file_name: "{account} picked".to_owned(),
                    preset_id: Some("audio".to_owned()),
                    ..rule(
                        vec![condition(
                            RuleField::Title,
                            RuleOperator::Matches,
                            r"(RJ\d+)",
                        )],
                        r"D:\Picked\{1}",
                    )
                },
            ),
            with_id(
                "rule-3",
                rule(
                    vec![condition(RuleField::Site, RuleOperator::Is, "X")],
                    r"D:\X",
                ),
            ),
            with_id("rule-4", preset_rule(Vec::new(), "best-video")),
        ];
        let tweet = tweet();
        let subject = RuleSubject {
            video: &tweet,
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        };
        let folder = |picked| destination(&rules, &subject, picked, Path::new(DOWNLOADS));
        let by_rule = |folder: &str, number| Destination {
            folder: folder.to_owned(),
            source: DestinationSource::Rule { number },
            folder_override: None,
            picked_mismatch: None,
        };
        assert_eq!(folder(None), by_rule(r"D:\X", 3));
        assert_eq!(
            folder(Some("rule-2")),
            by_rule(r"D:\Picked\Unknown", 2),
            "off, not matching, and what its pattern would capture left empty"
        );
        assert_eq!(
            folder(Some("catch-all")),
            by_rule(r"D:\Tsundoku\X", 1),
            "the catch-all too"
        );
        assert_eq!(
            folder(Some("rule-4")),
            folder(None),
            "one that picks no folder leaves it to the others"
        );
        assert_eq!(folder(Some("rule-9")), folder(None), "a rule that's gone");

        assert_eq!(
            file_name(&rules, &subject, Some("rule-2")).as_deref(),
            Some("{account} picked {post} {number}")
        );
        assert_eq!(file_name(&rules, &subject, Some("rule-3")), None);

        let track = soundcloud_track();
        let preset_of = |picked| start_preset(&rules, &track, picked, any_preset);
        assert_eq!(
            preset_of(Some("rule-2")),
            Some(RulePreset {
                preset_id: "audio".to_owned(),
                rule: 2
            })
        );
        assert_eq!(
            preset_of(Some("rule-3")),
            preset_of(None),
            "one that picks no preset leaves it to the others"
        );
        assert_eq!(preset_of(None).map(|pick| pick.rule), Some(4));
        assert_eq!(
            start_preset(&rules, &track, Some("rule-2"), |id| id != "audio").map(|pick| pick.rule),
            Some(4),
            "a preset that's gone is passed over"
        );
    }

    #[test]
    fn a_manual_rule_is_applied_only_by_hand() {
        // Rule 2 matches every title with an RJ code, but it's manual, so it's never taken by itself.
        let rules = vec![
            catch_all_rule(),
            FolderRule {
                id: "rule-2".to_owned(),
                manual: true,
                file_name: "{1}".to_owned(),
                preset_id: Some("audio".to_owned()),
                download_right_away: Some(true),
                unpack: Some(RuleUnpacking::InPlace),
                ..rule(
                    vec![condition(
                        RuleField::Title,
                        RuleOperator::Matches,
                        r"(RJ\d+)",
                    )],
                    r"D:\Voice\{1}",
                )
            },
        ];
        let track = VideoInfo {
            title: "Sleep RJ01234567".to_owned(),
            ..soundcloud_track()
        };
        let pack = VideoInfo {
            title: "Voice RJ01234567.zip".to_owned(),
            ..mega_file()
        };
        fn subject(video: &VideoInfo) -> RuleSubject<'_> {
            RuleSubject {
                video,
                preset: None,
                file_types: file_types::defaults(),
                known_size: None,
            }
        }
        let folder = |video: &VideoInfo, picked: Option<&str>| {
            destination(&rules, &subject(video), picked, Path::new(DOWNLOADS))
        };

        assert_eq!(
            folder(&track, None).source,
            DestinationSource::Rule { number: 1 },
            "the catch-all, though the manual rule matches"
        );
        assert_eq!(start_preset(&rules, &track, None, any_preset), None);
        assert_eq!(unpacking_rule(&rules, &subject(&pack), None), None);
        assert_eq!(file_name(&rules, &subject(&pack), None), None);
        assert_eq!(right_away_rule(&rules, &subject(&track)), None);

        assert_eq!(
            folder(&track, Some("rule-2")),
            Destination {
                folder: r"D:\Voice\RJ01234567".to_owned(),
                source: DestinationSource::Rule { number: 2 },
                folder_override: None,
                picked_mismatch: None,
            },
            "applied by hand, its pattern fills {{1}}"
        );
        assert_eq!(
            start_preset(&rules, &track, Some("rule-2"), any_preset),
            Some(RulePreset {
                preset_id: "audio".to_owned(),
                rule: 2
            })
        );
        assert_eq!(
            unpacking_rule(&rules, &subject(&pack), Some("rule-2")),
            Some(UnpackingRule {
                unpacking: RuleUnpacking::InPlace,
                rule: 2
            })
        );
        assert_eq!(
            file_name(&rules, &subject(&pack), Some("rule-2")).as_deref(),
            Some("RJ01234567")
        );
        assert_eq!(
            folder(&video(), Some("rule-2")).folder,
            r"D:\Voice\Unknown",
            "on a link its pattern doesn't match, whatever its conditions, with {{1}} empty"
        );
        assert_eq!(
            folder(&video(), Some("rule-2")).picked_mismatch,
            Some(PickedMismatch {
                rule: 2,
                nothing_captured: true
            }),
            "and the UI is told so"
        );
        assert_eq!(
            folder(&track, Some("rule-2")).picked_mismatch,
            None,
            "not on one it matches"
        );
    }

    #[test]
    fn tells_a_manual_rule_whose_other_conditions_dont_match_from_one_that_captured_nothing() {
        let rules = vec![
            catch_all_rule(),
            FolderRule {
                id: "rule-2".to_owned(),
                manual: true,
                ..rule(
                    vec![
                        condition(RuleField::Title, RuleOperator::Matches, r"(RJ\d+)"),
                        condition(RuleField::Site, RuleOperator::Is, "SoundCloud"),
                    ],
                    r"D:\Voice\{1}",
                )
            },
            FolderRule {
                id: "rule-3".to_owned(),
                ..rule(
                    vec![condition(RuleField::Site, RuleOperator::Is, "Vimeo")],
                    r"D:\Vimeo",
                )
            },
        ];
        let video = VideoInfo {
            title: "Voice RJ01234567".to_owned(),
            ..video()
        };
        let subject = RuleSubject {
            video: &video,
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        };
        let mismatch = |picked| {
            destination(&rules, &subject, Some(picked), Path::new(DOWNLOADS)).picked_mismatch
        };
        assert_eq!(
            mismatch("rule-2"),
            Some(PickedMismatch {
                rule: 2,
                nothing_captured: false
            }),
            "on YouTube, though its pattern found the code"
        );
        assert_eq!(
            mismatch("rule-3"),
            None,
            "an automatic rule picked by hand is picked because it doesn't match"
        );
    }

    #[test]
    fn keeps_manual_rules_last_on_and_without_download_right_away() {
        let named = |id: &str, manual: bool| FolderRule {
            id: id.to_owned(),
            manual,
            ..rule(Vec::new(), "Folder")
        };
        let rules = with_catch_all_first(vec![
            FolderRule {
                enabled: false,
                download_right_away: Some(true),
                ..named("rule-1", true)
            },
            named("rule-2", false),
            FolderRule {
                manual: true,
                ..catch_all_rule()
            },
            named("rule-3", true),
            named("rule-4", false),
        ]);
        let order: Vec<_> = rules
            .iter()
            .map(|rule| (rule.id.as_str(), rule.manual))
            .collect();
        assert_eq!(
            order,
            [
                ("catch-all", false),
                ("rule-2", false),
                ("rule-4", false),
                ("rule-1", true),
                ("rule-3", true),
            ],
            "the catch-all first and never manual, then the others, then the manual ones, each in their order"
        );
        assert!(rules[3].enabled, "a manual rule is always on");
        assert_eq!(
            rules[3].download_right_away, None,
            "and decides nothing before it's applied"
        );
    }

    #[test]
    fn refuses_a_file_name_settings_would_refuse() {
        let folder = tempfile::tempdir().unwrap();
        let manager = manager_in(&folder);
        let named = |name: &str| FolderRule {
            file_name: name.to_owned(),
            ..rule(Vec::new(), "")
        };
        assert_eq!(
            manager.save(vec![named("{account} {title}")]),
            Err(RuleError::FileName {
                rule: 2,
                error: PostNameError::UnknownPlaceholder {
                    name: "title".to_owned()
                }
            })
        );
        assert!(matches!(
            manager.save(vec![named("{post}: {number}")]),
            Err(RuleError::FileName { rule: 2, .. })
        ));
        let saved = manager.save(vec![named(" {1} ")]).unwrap();
        assert_eq!(
            saved[1].file_name, "{1}",
            "naming files is enough, trimmed; a captured group and no post or number are fine"
        );
    }

    #[test]
    fn needs_one_condition_with_or() {
        let video = video();
        let either = rule(
            vec![
                condition(RuleField::Site, RuleOperator::Is, "SoundCloud"),
                or(condition(RuleField::Site, RuleOperator::Is, "YouTube")),
            ],
            r"D:\Either",
        );
        let subject = RuleSubject {
            video: &video,
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        };
        assert!(either.matches(&subject));
        let neither = FolderRule {
            conditions: vec![
                condition(RuleField::Site, RuleOperator::Is, "X"),
                or(condition(RuleField::Site, RuleOperator::Is, "Bluesky")),
            ],
            ..either.clone()
        };
        assert!(!neither.matches(&subject));
        let without = FolderRule {
            conditions: Vec::new(),
            ..either
        };
        assert!(
            without.matches(&subject),
            "no conditions still match every download"
        );

        let saved = r#"{ "field": "title", "operator": "is", "value": "x" }"#;
        assert_eq!(
            serde_json::from_str::<RuleCondition>(saved).unwrap().join,
            ConditionJoin::All,
            "conditions from before read as AND"
        );
    }

    #[test]
    fn or_groups_bind_before_and() {
        let video = video();
        let subject = RuleSubject {
            video: &video,
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        };
        let site = |name: &str| condition(RuleField::Site, RuleOperator::Is, name);
        let title = |text: &str| condition(RuleField::Title, RuleOperator::Contains, text);
        let matches = |conditions: Vec<RuleCondition>| rule(conditions, r"D:\x").matches(&subject);
        assert!(
            matches(vec![site("SoundCloud"), or(site("YouTube")), title("zoo")]),
            "(SoundCloud OR YouTube) AND zoo"
        );
        assert!(!matches(vec![
            site("SoundCloud"),
            or(site("YouTube")),
            title("cats")
        ]));
        assert!(
            !matches(vec![site("YouTube"), title("cats"), or(site("X"))]),
            "YouTube AND (cats OR X), not (YouTube AND cats) OR X"
        );
        assert!(!matches(vec![site("X"), title("zoo"), or(site("YouTube"))]));
        assert!(matches(vec![
            site("YouTube"),
            title("cats"),
            or(title("zoo"))
        ]));
    }

    #[test]
    fn moves_a_rule_wide_or_onto_its_conditions() {
        let saved = r#"{ "id": "rule-1", "enabled": true, "folder": "D:\\x", "join": "any", "conditions": [
            { "field": "site", "operator": "is", "value": "X" },
            { "field": "site", "operator": "is", "value": "Bluesky" }
        ] }"#;
        let read: FolderRule = serde_json::from_str(saved).unwrap();
        let rules = with_catch_all_first(vec![read]);
        let joins: Vec<ConditionJoin> = rules[1]
            .conditions
            .iter()
            .map(|condition| condition.join)
            .collect();
        assert_eq!(joins, [ConditionJoin::All, ConditionJoin::Any]);
        let written = serde_json::to_value(&rules[1]).unwrap();
        assert!(written.get("join").is_none(), "never written again");
        assert_eq!(written["conditions"][1]["join"], "any");
    }

    #[test]
    fn needs_every_condition_and_matches_all_without_any() {
        let video = video();
        let both = rule(
            vec![
                condition(RuleField::Site, RuleOperator::Is, "youtube"),
                condition(RuleField::Uploader, RuleOperator::Is, "someone else"),
            ],
            r"D:\Both",
        );
        assert!(!both.matches(&RuleSubject {
            video: &video,
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        }));
        assert!(rule(Vec::new(), r"D:\All").matches(&RuleSubject {
            video: &video,
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        }));
    }

    #[test]
    fn falls_back_to_the_preset_folder_then_the_download_folder() {
        let video = video();
        let mut mine = preset("best-video");
        assert_eq!(
            folder_of(&[], &video, Some(&mine)),
            Destination {
                folder: DOWNLOADS.to_owned(),
                source: DestinationSource::DownloadFolder,
                folder_override: None,
                picked_mismatch: None,
            }
        );
        mine.folder = Some(r"D:\Videos".to_owned());
        assert_eq!(
            folder_of(&[], &video, Some(&mine)),
            Destination {
                folder: r"D:\Videos".to_owned(),
                source: DestinationSource::Preset,
                folder_override: None,
                picked_mismatch: None,
            }
        );
        let any = rule(Vec::new(), r"D:\Rule");
        assert_eq!(
            folder_of(&[any], &video, Some(&mine)).folder,
            r"D:\Rule",
            "a rule beats the preset"
        );
    }

    #[test]
    fn fills_in_the_site_and_uploader() {
        let tweet = tweet();
        let rules = [rule(Vec::new(), r"D:\Hydrus\{site}\{Uploader}\{other}")];
        assert_eq!(
            folder_of(&rules, &tweet, None).folder,
            r"D:\Hydrus\X\NASA\{other}"
        );

        let mut odd = video();
        odd.site = "a:b/c.".to_owned();
        odd.url = "https://example.org/1".to_owned();
        odd.uploader = Some("..".to_owned());
        assert_eq!(
            folder_of(&rules, &odd, None).folder,
            r"D:\Hydrus\a_b_c\Unknown\{other}"
        );
        odd.site = String::new();
        assert!(
            folder_of(&rules, &odd, None)
                .folder
                .starts_with(r"D:\Hydrus\Other\")
        );

        let unclosed = [rule(Vec::new(), r"D:\{site")];
        assert_eq!(folder_of(&unclosed, &tweet, None).folder, r"D:\{site");
    }

    fn folder_on(rules: &[FolderRule], video: &VideoInfo, preset: Option<&Preset>) -> String {
        destination_on(
            rules,
            &RuleSubject {
                video,
                preset,
                file_types: file_types::defaults(),
                known_size: None,
            },
            None,
            Path::new(DOWNLOADS),
            "2026-11-06",
        )
        .folder
    }

    #[test]
    fn fills_in_what_the_download_is_and_when() {
        let mut video = video();
        video.upload_date = Some("2005-04-23".to_owned());
        let best_video = preset("best-video");
        let rules = [rule(
            Vec::new(),
            r"D:\{title}\{ID}\{kind}\{preset}\{year}\{month}\{date}\{added}",
        )];
        assert_eq!(
            folder_on(&rules, &video, Some(&best_video)),
            format!(
                r"D:\Me at the zoo\jNQXAC9IVRw\Videos\{}\2005\04\2005-04-23\2026-11-06",
                best_video.name
            )
        );
        assert!(
            folder_on(&rules, &video, Some(&preset("best-audio"))).contains(r"\Audio\"),
            "audio by its preset"
        );

        let mut tweet = tweet();
        tweet.title = "a/b".repeat(40);
        let expected_title = "a_b".repeat(40).chars().take(80).collect::<String>();
        assert_eq!(
            folder_on(&rules, &tweet, None),
            format!(r"D:\{expected_title}\1\Images\Posts\Unknown\Unknown\Unknown\2026-11-06"),
            "a post of images has no preset or, here, upload date, and a long title is cut"
        );
        assert!(folder_on(&rules, &mega_file(), None).contains(r"\Archives\Files\"));
    }

    #[test]
    fn knows_the_uploader_by_their_handle_too() {
        let mut post = tweet();
        post.uploader = Some("National Geographic".to_owned());
        post.account = Some("natgeo".to_owned());
        let subject = RuleSubject {
            video: &post,
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        };
        assert!(condition(RuleField::Uploader, RuleOperator::Is, "NatGeo").matches(&subject));
        assert!(
            condition(RuleField::Uploader, RuleOperator::Is, "national geographic")
                .matches(&subject)
        );
        assert!(
            !condition(RuleField::Uploader, RuleOperator::IsNot, "natgeo").matches(&subject),
            "not the uploader by either name"
        );
        assert!(condition(RuleField::Uploader, RuleOperator::Matches, "^nat").matches(&subject));

        let rules = [rule(Vec::new(), r"D:\{uploader}\{Account}\{playlist}")];
        assert_eq!(
            folder_on(&rules, &post, None),
            r"D:\National Geographic\natgeo\No Playlist"
        );
        post.account = None;
        post.playlist = Some("Best of 2026".to_owned());
        assert_eq!(
            folder_on(&rules, &post, None),
            r"D:\National Geographic\National Geographic\Best of 2026",
            "the name stands in for a site without handles"
        );
    }

    #[test]
    fn matches_a_pattern_ignoring_case() {
        let video = video();
        let subject = RuleSubject {
            video: &video,
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        };
        let matches = |field, pattern| condition(field, RuleOperator::Matches, pattern);
        assert!(matches(RuleField::Title, r"^me AT\s").matches(&subject));
        assert!(!matches(RuleField::Title, "^zoo").matches(&subject));
        assert!(condition(RuleField::Title, RuleOperator::DoesNotMatch, "^zoo").matches(&subject));
        assert!(matches(RuleField::Link, r"watch\?v=[\w-]{11}$").matches(&subject));
        assert!(
            matches(RuleField::Site, "^x$").matches(&RuleSubject {
                video: &tweet(),
                preset: None,
                file_types: file_types::defaults(),
                known_size: None,
            }),
            "any of the site's names"
        );

        let mut nobody = video.clone();
        nobody.uploader = None;
        let nobody = RuleSubject {
            video: &nobody,
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        };
        assert!(!matches(RuleField::Uploader, ".*").matches(&nobody));
        assert!(condition(RuleField::Uploader, RuleOperator::DoesNotMatch, "a").matches(&nobody));

        let broken = condition(RuleField::Title, RuleOperator::DoesNotMatch, "(zoo");
        assert!(
            !broken.matches(&subject),
            "a broken pattern matches nothing"
        );
    }

    #[test]
    fn puts_what_a_pattern_captured_in_the_folder() {
        let mut episode = video();
        episode.title = "[Show: Night] Episode 12".to_owned();
        let captures = rule(
            vec![
                condition(RuleField::Title, RuleOperator::Matches, "episode"),
                condition(
                    RuleField::Title,
                    RuleOperator::Matches,
                    r"^\[(.+?)\] episode (\d+)(x)?",
                ),
            ],
            r"D:\Series\{1}\{2}\{3}\{4}",
        );
        assert_eq!(
            folder_on(&[captures], &episode, None),
            r"D:\Series\Show_ Night\12\Unknown\Unknown",
            "the first pattern with groups; a group that took no part, or isn't there, is Unknown"
        );

        let without = rule(
            vec![condition(
                RuleField::Title,
                RuleOperator::Contains,
                "episode",
            )],
            r"D:\Series\{1}",
        );
        assert_eq!(folder_on(&[without], &episode, None), r"D:\Series\{1}");
    }

    /// A rule that leaves out placeholders without a value.
    fn leaving_out(rule: FolderRule) -> FolderRule {
        FolderRule {
            missing_values: MissingValues::LeaveOut,
            ..rule
        }
    }

    #[test]
    fn leaves_out_a_folder_whose_placeholders_have_no_value() {
        let shared = mega_file();
        let by_account = rule(Vec::new(), r"{site}\{account}");
        assert_eq!(
            folder_on(std::slice::from_ref(&by_account), &shared, None),
            r"D:\Tsundoku\MEGA\Unknown",
            "Unknown to start with"
        );
        assert_eq!(
            folder_on(&[leaving_out(by_account)], &shared, None),
            r"D:\Tsundoku\MEGA"
        );
        for (folder, expected) in [
            (r"{account}\{site}", r"D:\Tsundoku\MEGA"),
            (r"D:\Hydrus\{uploader}\{playlist}\{site}", r"D:\Hydrus\MEGA"),
            (r"D:\{account}", r"D:\"),
            (r"D:\{account}\", r"D:\"),
            (r"\\server\share\{account}/{site}", r"\\server\share\MEGA"),
            (r"{site}\By {account}", r"D:\Tsundoku\MEGA"),
            (r"{site}\{account} - {year}", r"D:\Tsundoku\MEGA"),
            (r"{site}\{preset}", r"D:\Tsundoku\MEGA"),
            (
                r"{site}\{kind}\{added}",
                r"D:\Tsundoku\MEGA\Archives\2026-11-06",
            ),
            (r"{site}\{other}\{account}", r"D:\Tsundoku\MEGA\{other}"),
        ] {
            assert_eq!(
                folder_on(&[leaving_out(rule(Vec::new(), folder))], &shared, None),
                expected,
                "{folder}"
            );
        }

        let mut dated = shared.clone();
        dated.upload_date = Some("2026-11-04".to_owned());
        let named = leaving_out(rule(Vec::new(), r"{site}\{account} - {year} ({month})"));
        assert_eq!(
            folder_on(&[named], &dated, None),
            r"D:\Tsundoku\MEGA\2026 (11)",
            "a folder keeps what has a value, without the separator of what's left out"
        );
        assert_eq!(
            folder_on(
                &[leaving_out(rule(Vec::new(), r"{site}\{uploader}"))],
                &tweet(),
                None
            ),
            r"D:\Tsundoku\X\NASA",
            "a value the download has stays"
        );
        assert_eq!(
            folder_on(&[leaving_out(rule(Vec::new(), "{account}"))], &shared, None),
            DOWNLOADS,
            "nothing left is the download folder"
        );
    }

    #[test]
    fn leaves_out_a_group_the_pattern_didnt_capture() {
        let mut episode = video();
        episode.title = "[Show] Episode 12".to_owned();
        let captures = leaving_out(rule(
            vec![condition(
                RuleField::Title,
                RuleOperator::Matches,
                r"^\[(.+?)\] episode (\d+)(x)?",
            )],
            r"D:\Series\{1}\{3}\{2}",
        ));
        assert_eq!(folder_on(&[captures], &episode, None), r"D:\Series\Show\12");
        let without = leaving_out(rule(
            vec![condition(
                RuleField::Title,
                RuleOperator::Contains,
                "episode",
            )],
            r"D:\Series\{1}",
        ));
        assert_eq!(
            folder_on(&[without], &episode, None),
            r"D:\Series\{1}",
            "a rule without a pattern that captures has no {{1}}"
        );
    }

    #[test]
    fn leaves_out_what_a_file_name_has_no_value_for() {
        let rj = condition(RuleField::Title, RuleOperator::Matches, r"(RJ\d+)");
        let named = |name: &str| FolderRule {
            file_name: name.to_owned(),
            ..rule(vec![rj.clone()], "")
        };
        let shared = VideoInfo {
            title: "SomefileRJ123456.rar".to_owned(),
            ..mega_file()
        };
        let shared_subject = RuleSubject {
            video: &shared,
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        };
        assert_eq!(
            file_name(&[named("{account} - {1}")], &shared_subject, None).as_deref(),
            Some("MEGA - RJ123456"),
            "the site stands in for the account to start with"
        );
        assert_eq!(
            file_name(
                &[leaving_out(named("{account} - {1}"))],
                &shared_subject,
                None
            )
            .as_deref(),
            Some("RJ123456")
        );
        assert_eq!(
            file_name(
                &[named("{1} - {2} - {date} - {post}")],
                &shared_subject,
                None
            )
            .as_deref(),
            Some("RJ123456 - AbCdEf12"),
            "a group the pattern doesn't have and an unknown date go with their separators either way"
        );

        let mut post = tweet();
        post.title = "RJ01234".to_owned();
        post.uploader = None;
        let post_subject = RuleSubject {
            video: &post,
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        };
        assert_eq!(
            file_name(&[named("{account}_{post} {number}")], &post_subject, None).as_deref(),
            Some("{account}_{post} {number}")
        );
        assert_eq!(
            file_name(
                &[leaving_out(named("{account}_{post} {number}"))],
                &post_subject,
                None
            )
            .as_deref(),
            Some("{post} {number}")
        );
        assert_eq!(
            file_name(&[leaving_out(named("{account}"))], &post_subject, None).as_deref(),
            Some("{post} {number}"),
            "the post and the number added without a space before them"
        );
        assert_eq!(
            file_name(
                &[leaving_out(named("{account} {post} {number}"))],
                &RuleSubject {
                    video: &VideoInfo {
                        title: "RJ01234".to_owned(),
                        ..tweet()
                    },
                    preset: None,
                    file_types: file_types::defaults(),
                    known_size: None,
                },
                None
            )
            .as_deref(),
            Some("{account} {post} {number}"),
            "an account the post has stays"
        );
    }

    #[test]
    fn a_folder_that_isnt_a_full_path_is_inside_the_download_folder() {
        let tweet = tweet();
        assert_eq!(
            folder_of(&RulesSettings::default().list, &tweet, None).folder,
            r"D:\Tsundoku\X",
            "the catch-all"
        );
        let rules = [rule(Vec::new(), r"Saved\{site}")];
        assert_eq!(
            folder_of(&rules, &tweet, None).folder,
            r"D:\Tsundoku\Saved\X"
        );
    }

    #[test]
    fn the_catch_all_comes_after_the_other_rules_and_the_presets_folder() {
        let video = video();
        let mut mine = preset("best-video");
        let rules = vec![
            catch_all_rule(),
            rule(
                vec![condition(RuleField::Source, RuleOperator::Is, "post")],
                r"D:\Posts",
            ),
        ];
        assert_eq!(
            folder_of(&rules, &video, Some(&mine)),
            Destination {
                folder: r"D:\Tsundoku\YouTube".to_owned(),
                source: DestinationSource::Rule { number: 1 },
                folder_override: None,
                picked_mismatch: None,
            },
            "a video no rule takes"
        );
        assert_eq!(folder_of(&rules, &tweet(), None).folder, r"D:\Posts");
        assert_eq!(
            folder_of(&rules, &mega_file(), None).folder,
            r"D:\Tsundoku\MEGA"
        );

        mine.folder = Some(r"D:\Videos".to_owned());
        assert_eq!(
            folder_of(&rules, &video, Some(&mine)).source,
            DestinationSource::Preset,
            "a preset's own folder beats the catch-all"
        );

        mine.folder = None;
        let off = vec![FolderRule {
            enabled: false,
            ..catch_all_rule()
        }];
        assert_eq!(
            folder_of(&off, &video, Some(&mine)).source,
            DestinationSource::DownloadFolder
        );
    }

    #[test]
    fn a_rule_without_a_folder_leaves_it_to_the_one_before() {
        let track = soundcloud_track();
        let audio = preset("audio-mp3");
        let soundcloud = || vec![condition(RuleField::Site, RuleOperator::Is, "SoundCloud")];
        let rules = vec![
            catch_all_rule(),
            rule(soundcloud(), r"D:\Music"),
            preset_rule(soundcloud(), "audio-mp3"),
        ];
        assert_eq!(
            folder_of(&rules, &track, Some(&audio)),
            Destination {
                folder: r"D:\Music".to_owned(),
                source: DestinationSource::Rule { number: 2 },
                folder_override: None,
                picked_mismatch: None,
            }
        );
        let only_preset = vec![catch_all_rule(), preset_rule(soundcloud(), "audio-mp3")];
        assert_eq!(
            folder_of(&only_preset, &track, Some(&audio)).folder,
            r"D:\Tsundoku\soundcloud",
            "the catch-all, as with no rule"
        );
    }

    #[test]
    fn the_last_rule_that_picks_a_preset_and_matches_decides() {
        let track = soundcloud_track();
        let mut off = preset_rule(Vec::new(), "best-video");
        off.enabled = false;
        let rules = vec![
            catch_all_rule(),
            preset_rule(Vec::new(), "best-audio"),
            preset_rule(
                vec![condition(
                    RuleField::Site,
                    RuleOperator::Is,
                    "soundcloud.com",
                )],
                "audio-mp3",
            ),
            preset_rule(
                vec![condition(RuleField::Site, RuleOperator::Is, "YouTube")],
                "1080p-mp4",
            ),
            rule(Vec::new(), r"D:\All"),
            off,
        ];
        assert_eq!(
            start_preset(&rules, &track, None, any_preset),
            Some(RulePreset {
                preset_id: "audio-mp3".to_owned(),
                rule: 3,
            })
        );
        assert_eq!(
            start_preset(&rules, &video(), None, any_preset).map(|pick| pick.rule),
            Some(4)
        );
        assert_eq!(
            start_preset(&[rule(Vec::new(), r"D:\All")], &track, None, any_preset),
            None,
            "no rule picks one"
        );
    }

    #[test]
    fn posts_and_shared_files_get_no_preset() {
        let rules = vec![preset_rule(Vec::new(), "best-video")];
        assert_eq!(start_preset(&rules, &tweet(), None, any_preset), None);
        assert_eq!(start_preset(&rules, &mega_file(), None, any_preset), None);
    }

    #[test]
    fn a_deleted_preset_is_skipped() {
        let rules = vec![
            preset_rule(Vec::new(), "custom-1"),
            preset_rule(Vec::new(), "audio-mp3"),
        ];
        let exists = |id: &str| id != "custom-1";
        assert_eq!(
            start_preset(&rules, &soundcloud_track(), None, exists).map(|pick| pick.preset_id),
            Some("audio-mp3".to_owned())
        );
        assert_eq!(
            start_preset(&rules[..1], &soundcloud_track(), None, exists),
            None,
            "the default, then"
        );
    }

    #[test]
    fn a_rule_that_checks_the_kind_or_the_preset_cant_pick_the_preset() {
        let video = video();
        for field in [RuleField::Kind, RuleField::Preset] {
            let value = if field == RuleField::Kind {
                "video"
            } else {
                "best-video"
            };
            let circular = preset_rule(
                vec![condition(field, RuleOperator::IsNot, value)],
                "audio-mp3",
            );
            assert!(!circular.can_pick_preset());
            assert_eq!(start_preset(&[circular], &video, None, any_preset), None);
        }
        let site = preset_rule(
            vec![condition(RuleField::Site, RuleOperator::Is, "youtube")],
            "audio-mp3",
        );
        assert!(site.can_pick_preset());
    }

    #[test]
    fn the_last_rule_that_says_decides_download_right_away() {
        let track = soundcloud_track();
        let audio = preset("audio-mp3");
        let subject = RuleSubject {
            video: &track,
            preset: Some(&audio),
            file_types: file_types::defaults(),
            known_size: None,
        };
        let right_away = |on: bool, conditions: Vec<RuleCondition>| FolderRule {
            download_right_away: Some(on),
            ..rule(conditions, "")
        };
        let mut off = right_away(false, Vec::new());
        off.enabled = false;
        let rules = vec![
            right_away(false, Vec::new()),
            right_away(
                true,
                vec![condition(RuleField::Kind, RuleOperator::Is, "audio")],
            ),
            rule(Vec::new(), r"D:\All"),
            off,
        ];
        assert_eq!(download_right_away(&rules, &subject), Some(true));
        assert_eq!(
            download_right_away(
                &rules,
                &RuleSubject {
                    video: &track,
                    preset: Some(&preset("best-video")),
                    file_types: file_types::defaults(),
                    known_size: None,
                }
            ),
            Some(false)
        );
        assert_eq!(download_right_away(&rules[2..], &subject), None, "Settings");
        assert_eq!(
            right_away_rule(&rules, &subject),
            Some(RightAwayRule {
                download_right_away: true,
                rule: 2
            }),
            "numbered as listed, the rule turned off included"
        );
    }

    #[test]
    fn the_last_rule_that_says_decides_unpacking() {
        let file = mega_file();
        let subject = RuleSubject {
            video: &file,
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        };
        let unpacking = |unpack: RuleUnpacking, conditions: Vec<RuleCondition>| FolderRule {
            id: format!("{unpack:?}"),
            unpack: Some(unpack),
            ..rule(conditions, "")
        };
        let mut off = unpacking(RuleUnpacking::Smart, Vec::new());
        off.enabled = false;
        let rules = vec![
            unpacking(RuleUnpacking::InPlace, Vec::new()),
            unpacking(
                RuleUnpacking::Off,
                vec![condition(RuleField::Site, RuleOperator::Is, "MEGA")],
            ),
            unpacking(
                RuleUnpacking::ArchiveFolder,
                vec![condition(RuleField::Site, RuleOperator::Is, "Dropbox")],
            ),
            rule(Vec::new(), r"D:\All"),
            off,
        ];
        assert_eq!(
            unpacking_rule(&rules, &subject, None),
            Some(UnpackingRule {
                unpacking: RuleUnpacking::Off,
                rule: 2
            }),
            "the last that says and matches, numbered as listed"
        );
        assert_eq!(
            unpacking_rule(&rules[2..], &subject, None),
            None,
            "Settings"
        );
        assert_eq!(
            unpacking_rule(&rules, &subject, Some("ArchiveFolder"))
                .map(|decided| decided.unpacking),
            Some(RuleUnpacking::ArchiveFolder),
            "a rule picked by hand says first, whatever its conditions"
        );
        assert_eq!(
            unpacking_rule(&rules, &subject, Some("Smart")).map(|decided| decided.unpacking),
            Some(RuleUnpacking::Smart),
            "even while it's off"
        );
        assert_eq!(
            unpacking_rule(&rules[1..], &subject, Some("rule-9")).map(|decided| decided.rule),
            Some(1),
            "a picked rule that's gone leaves it to the others"
        );
        assert_eq!(RuleUnpacking::Off.place(), None);
        assert_eq!(RuleUnpacking::InPlace.place(), Some(UnpackPlace::InPlace));
    }

    #[test]
    fn the_last_rule_that_says_decides_whether_a_torrent_seeds() {
        let torrent = torrent(&["udp://tracker.example.org:1337/announce"]);
        let subject = RuleSubject {
            video: &torrent,
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        };
        let seeding = |id: &str, seed: bool, conditions: Vec<RuleCondition>| FolderRule {
            id: id.to_owned(),
            seed: Some(seed),
            ..rule(conditions, "")
        };
        let rules = vec![
            seeding("everything", true, Vec::new()),
            seeding(
                "hydrus",
                false,
                vec![condition(
                    RuleField::Tracker,
                    RuleOperator::Is,
                    "tracker.example.org",
                )],
            ),
            rule(Vec::new(), r"D:\All"),
        ];
        assert_eq!(
            seeding_rule(&rules, &subject, None),
            Some(SeedingRule {
                seed: false,
                rule: 2
            }),
            "the last that says and matches"
        );
        assert_eq!(seeding_rule(&rules[2..], &subject, None), None, "Settings");
        assert_eq!(
            seeding_rule(&rules, &subject, Some("everything")).map(|decided| decided.seed),
            Some(true),
            "a rule picked by hand says first"
        );
        // Saved without it, and left out while it says nothing.
        let saved = serde_json::to_value(&rules[2]).unwrap();
        assert!(saved.get("seed").is_none(), "{saved}");
        let read: FolderRule = serde_json::from_value(saved).unwrap();
        assert_eq!(read.seed, None);
        assert!(
            FolderRule {
                seed: Some(false),
                ..rule(Vec::new(), " ")
            }
            .validate(2)
            .is_ok(),
            "not seeding is something a rule does"
        );
    }

    #[test]
    fn the_last_rule_that_sets_one_gives_the_torrent_folder() {
        let torrent = torrent(&["udp://tracker.example.org:1337/announce"]);
        let subject = RuleSubject {
            video: &torrent,
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        };
        let rooted = |id: &str, folder: &str, conditions: Vec<RuleCondition>| FolderRule {
            id: id.to_owned(),
            torrent_folder: Some(folder.to_owned()),
            ..rule(conditions, "")
        };
        let rules = vec![
            rooted("everything", r"E:\Torrents", Vec::new()),
            rooted(
                "tracker",
                r"F:\Seeds",
                vec![condition(
                    RuleField::Tracker,
                    RuleOperator::Is,
                    "tracker.example.org",
                )],
            ),
            rooted("blank", "  ", Vec::new()),
            rule(Vec::new(), r"D:\All"),
        ];
        assert_eq!(
            torrent_folder_rule(&rules, &subject, None),
            Some(TorrentFolderRule {
                folder: r"F:\Seeds".to_owned(),
                rule: 2
            }),
            "the last that sets one and matches; a blank one sets nothing"
        );
        assert_eq!(
            torrent_folder_rule(&rules[2..], &subject, None),
            None,
            "Settings"
        );
        assert_eq!(
            torrent_folder_rule(&rules, &subject, Some("everything")).map(|decided| decided.folder),
            Some(r"E:\Torrents".to_owned()),
            "a rule picked by hand says first"
        );
        let saved = serde_json::to_value(&rules[3]).unwrap();
        assert!(saved.get("torrentFolder").is_none(), "{saved}");
        let read: FolderRule = serde_json::from_value(saved).unwrap();
        assert_eq!(read.torrent_folder, None);
        assert!(
            rooted("only", r"E:\Torrents", Vec::new())
                .validate(2)
                .is_ok(),
            "a torrent folder is something a rule does"
        );
    }

    #[test]
    fn rules_from_before_actions_read_as_folder_rules() {
        let saved = r#"{ "id": "rule-1", "enabled": true, "folder": "D:\\Music",
            "conditions": [{ "field": "site", "operator": "is", "value": "SoundCloud" }] }"#;
        let read: FolderRule = serde_json::from_str(saved).unwrap();
        assert_eq!(
            read,
            FolderRule {
                id: "rule-1".to_owned(),
                ..rule(
                    vec![condition(RuleField::Site, RuleOperator::Is, "SoundCloud")],
                    r"D:\Music"
                )
            }
        );
    }

    #[test]
    fn the_posts_folder_becomes_a_rule_for_posts() {
        let posts = posts_folder_rule(r"D:\Posts");
        assert_eq!(posts.folder, r"D:\Posts\{site}");
        assert!(posts.matches(&RuleSubject {
            video: &tweet(),
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        }));
        assert!(!posts.matches(&RuleSubject {
            video: &mega_file(),
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        }));
    }

    fn manager_in(folder: &tempfile::TempDir) -> RuleManager {
        RuleManager::new(Arc::new(
            SettingsStore::open(folder.path().join("settings.json")).unwrap(),
        ))
    }

    #[test]
    fn saves_rules_in_order_and_names_new_ones() {
        let folder = tempfile::tempdir().unwrap();
        let manager = manager_in(&folder);
        assert_eq!(
            manager.list(),
            vec![catch_all_rule(), small_browser_downloads_rule()],
            "every install starts with the catch-all and the disabled small-browser-downloads starter rule"
        );

        let mut rules = vec![catch_all_rule()];
        rules.push(FolderRule {
            name: " Nat Geo ".to_owned(),
            ..rule(
                vec![condition(RuleField::Uploader, RuleOperator::Is, " natgeo ")],
                r" D:\NatGeo ",
            )
        });
        rules.insert(0, rule(Vec::new(), r"D:\Rest"));
        let saved = manager.save(rules).unwrap();
        let ids: Vec<&str> = saved.iter().map(|rule| rule.id.as_str()).collect();
        assert_eq!(
            ids,
            ["catch-all", "rule-1", "rule-2"],
            "the catch-all stays first"
        );
        assert_eq!(saved[2].folder, r"D:\NatGeo");
        assert_eq!(saved[2].name, "Nat Geo");
        assert_eq!(saved[1].name, "", "no name: the UI calls it by its number");
        assert_eq!(saved[2].conditions[0].value, "natgeo");
        assert_eq!(manager_in(&folder).list(), saved, "kept in settings.json");

        let mut next = saved.clone();
        next.remove(1);
        next.push(rule(Vec::new(), r"D:\More"));
        assert_eq!(manager.save(next).unwrap()[2].id, "rule-3");
    }

    #[test]
    fn keeps_the_catch_all_first_and_never_loses_it() {
        let folder = tempfile::tempdir().unwrap();
        let manager = manager_in(&folder);
        let mut first = rule(Vec::new(), r"D:\First");
        first.id = "rule-1".to_owned();
        let moved = manager.save(vec![first.clone(), catch_all_rule()]).unwrap();
        assert_eq!(moved, vec![catch_all_rule(), first.clone()]);

        let without = manager.save(vec![first.clone()]).unwrap();
        assert_eq!(
            without,
            vec![
                FolderRule {
                    enabled: false,
                    ..catch_all_rule()
                },
                first.clone(),
            ],
            "it comes back, turned off"
        );

        let mut with_conditions = catch_all_rule();
        with_conditions.conditions = vec![condition(RuleField::Site, RuleOperator::Is, "X")];
        assert_eq!(
            manager.save(vec![with_conditions]).unwrap(),
            vec![catch_all_rule()],
            "it takes everything"
        );

        let with_actions = FolderRule {
            preset_id: Some("audio-mp3".to_owned()),
            download_right_away: Some(true),
            unpack: Some(RuleUnpacking::Off),
            ..catch_all_rule()
        };
        assert_eq!(
            manager.save(vec![with_actions]).unwrap(),
            vec![catch_all_rule()],
            "it only picks a folder"
        );
    }

    #[test]
    fn keeps_leaving_out_through_a_save_and_on_the_catch_all() {
        let folder = tempfile::tempdir().unwrap();
        let manager = manager_in(&folder);
        let catch_all = leaving_out(catch_all_rule());
        let saved = manager
            .save(vec![
                catch_all.clone(),
                leaving_out(rule(Vec::new(), r"D:\{account}")),
            ])
            .unwrap();
        assert_eq!(saved[0], catch_all);
        assert_eq!(saved[1].missing_values, MissingValues::LeaveOut);
        assert_eq!(manager.list(), saved);
        assert_eq!(
            serde_json::to_value(&saved[1]).unwrap()["missingValues"],
            "leaveOut"
        );
    }

    #[test]
    fn kind_conditions_from_before_file_types_become_kinds_and_sources() {
        let joined = |field: RuleField,
                      operator: RuleOperator,
                      value: &str,
                      join: ConditionJoin| RuleCondition {
            join,
            ..condition(field, operator, value)
        };
        let split = |conditions: Vec<RuleCondition>| {
            rule(conditions, r"D:\X").with_kinds_split().conditions
        };
        use ConditionJoin::{All, Any};
        use RuleField::{Kind, Site, Source};
        use RuleOperator::{Is, IsNot};

        assert_eq!(
            split(vec![condition(Kind, Is, "video\naudio")]),
            vec![condition(Kind, Is, "videos\naudio")],
            "video and audio are kinds of files"
        );
        assert_eq!(
            split(vec![condition(Kind, IsNot, "torrent\nfile")]),
            vec![condition(Source, IsNot, "torrent\nfileHost")],
            "torrents and file hosts are sources"
        );
        assert_eq!(
            split(vec![
                condition(Site, Is, "x"),
                joined(Kind, Is, "video\npost", All),
                joined(Site, Is, "y", Any),
            ]),
            vec![
                condition(Site, Is, "x"),
                joined(Kind, Is, "videos", All),
                joined(Source, Is, "post", Any),
                joined(Site, Is, "y", Any),
            ],
            "Is looks for either, so the two are ORed, in the same group"
        );
        assert_eq!(
            split(vec![
                joined(Kind, IsNot, "Video\nPost", All),
                joined(Site, Is, "x", All),
            ]),
            vec![
                joined(Kind, IsNot, "videos", All),
                joined(Source, IsNot, "post", All),
                joined(Site, Is, "x", All),
            ],
            "Is Not looks for neither, so the two are ANDed while nothing is ORed with it"
        );
        assert_eq!(
            split(vec![
                condition(Site, Is, "x"),
                joined(Kind, IsNot, "video\npost", Any)
            ]),
            vec![condition(Site, Is, "x"), joined(Kind, IsNot, "videos", Any)],
            "in an OR group, only its kind is kept"
        );
        let read_since = vec![
            condition(Kind, Is, "videos\ncustom-1"),
            condition(Source, Is, "post"),
        ];
        assert_eq!(
            split(read_since.clone()),
            read_since,
            "a rule read since stays"
        );
    }

    #[test]
    fn kind_is_the_type_of_its_files_by_name_and_source_where_it_comes_from() {
        let mut types = file_types::default_file_types();
        types.insert(
            0,
            FileType {
                id: "custom-1".to_owned(),
                name: "Comics".to_owned(),
                extensions: vec!["cbz".to_owned()],
                decides_kind: true,
            },
        );
        let types = file_types::tidied(types);
        let mut comic = mega_file();
        comic.title = "Issue 1.CBZ".to_owned();
        let subject = RuleSubject {
            video: &comic,
            preset: None,
            file_types: &types,
            known_size: None,
        };
        assert!(condition(RuleField::Kind, RuleOperator::Is, "custom-1").matches(&subject));
        assert!(!condition(RuleField::Kind, RuleOperator::Is, "documents").matches(&subject));
        let folder = destination_on(
            &[rule(Vec::new(), r"{kind}\{source}\{preset}")],
            &subject,
            None,
            Path::new(r"D:\Downloads"),
            "2026-12-10",
        )
        .folder;
        assert_eq!(folder, r"D:\Downloads\Comics\File Hosts\Files");
        let video = video();
        let best = preset("best-video");
        let watched = RuleSubject {
            video: &video,
            preset: Some(&best),
            file_types: &types,
            known_size: None,
        };
        assert!(condition(RuleField::Source, RuleOperator::Is, "media").matches(&watched));
        assert!(
            rule(
                vec![condition(RuleField::Source, RuleOperator::Is, "media")],
                ""
            )
            .can_pick_preset(),
            "the source doesn't depend on the preset"
        );
    }

    #[test]
    fn the_posts_rule_becomes_the_catch_all() {
        let posts = FolderRule {
            id: "posts".to_owned(),
            enabled: false,
            ..rule(
                vec![condition(RuleField::Source, RuleOperator::Is, "post")],
                r"D:\Hydrus\{site}",
            )
        };
        let mut first = rule(Vec::new(), r"D:\First");
        first.id = "rule-1".to_owned();
        assert_eq!(
            with_catch_all_first(vec![first.clone(), posts]),
            vec![
                FolderRule {
                    id: CATCH_ALL_RULE_ID.to_owned(),
                    enabled: false,
                    ..rule(Vec::new(), r"D:\Hydrus\{site}")
                },
                first,
            ],
            "it keeps its folder and whether it's on"
        );
    }

    #[test]
    fn refuses_a_rule_that_does_nothing_or_has_an_empty_condition() {
        let folder = tempfile::tempdir().unwrap();
        let manager = manager_in(&folder);
        let nothing = vec![catch_all_rule(), rule(Vec::new(), "  ")];
        assert_eq!(
            manager.save(nothing),
            Err(RuleError::NoAction { rule: 2 }),
            "numbered as saved, with the catch-all first"
        );
        let blank_preset = vec![FolderRule {
            preset_id: Some(" ".to_owned()),
            ..rule(Vec::new(), "")
        }];
        assert_eq!(
            manager.save(blank_preset),
            Err(RuleError::NoAction { rule: 2 })
        );
        let catch_all = vec![FolderRule {
            folder: " ".to_owned(),
            ..catch_all_rule()
        }];
        assert_eq!(
            manager.save(catch_all),
            Err(RuleError::EmptyFolder { rule: 1 })
        );
        let broken = vec![rule(
            vec![condition(RuleField::Title, RuleOperator::Matches, "(zoo")],
            r"D:\x",
        )];
        assert_eq!(
            manager.save(broken),
            Err(RuleError::InvalidPattern {
                rule: 2,
                detail: "unclosed group".to_owned()
            })
        );
        let empty = vec![rule(
            vec![condition(RuleField::Title, RuleOperator::Contains, " ")],
            r"D:\x",
        )];
        assert_eq!(manager.save(empty), Err(RuleError::EmptyValue { rule: 2 }));
        let circular = vec![preset_rule(
            vec![condition(RuleField::Kind, RuleOperator::Is, "audio")],
            "audio-mp3",
        )];
        assert_eq!(
            manager.save(circular),
            Err(RuleError::CircularPreset { rule: 2 })
        );
        let size = |value: &str| {
            vec![rule(
                vec![condition(RuleField::Size, RuleOperator::Over, value)],
                r"D:\x",
            )]
        };
        assert_eq!(
            manager.save(size("GB")),
            Err(RuleError::EmptyValue { rule: 2 }),
            "a size whose number was cleared"
        );
        for wrong in ["30", "3x GB", "30 PB"] {
            assert_eq!(
                manager.save(size(wrong)),
                Err(RuleError::InvalidSize { rule: 2 }),
                "{wrong}"
            );
        }
        assert_eq!(
            manager.list(),
            vec![catch_all_rule(), small_browser_downloads_rule()],
            "nothing saved"
        );
        let saved = manager.save(size(" 1,5 TB ")).unwrap();
        assert_eq!(
            saved[1].conditions[0].value, "1,5 TB",
            "trimmed as other values"
        );
    }

    #[test]
    fn saves_a_rule_that_only_picks_a_preset_or_download_right_away() {
        let folder = tempfile::tempdir().unwrap();
        let manager = manager_in(&folder);
        let soundcloud = || vec![condition(RuleField::Site, RuleOperator::Is, "SoundCloud")];
        let saved = manager
            .save(vec![
                catch_all_rule(),
                preset_rule(soundcloud(), " audio-mp3 "),
                FolderRule {
                    download_right_away: Some(false),
                    ..rule(soundcloud(), " ")
                },
                FolderRule {
                    unpack: Some(RuleUnpacking::InPlace),
                    ..rule(soundcloud(), "")
                },
            ])
            .unwrap();
        assert_eq!(saved[1].preset_id.as_deref(), Some("audio-mp3"));
        assert_eq!(saved[2].folder, "");
        assert_eq!(saved[2].download_right_away, Some(false));
        assert_eq!(saved[3].unpack, Some(RuleUnpacking::InPlace));
        assert_eq!(manager_in(&folder).list(), saved, "kept in settings.json");
        assert_eq!(
            manager
                .start_preset(&soundcloud_track(), None, any_preset)
                .map(|pick| pick.rule),
            Some(2)
        );
    }

    #[test]
    fn a_condition_takes_several_values_any_of_which_is_enough() {
        let zoo = video();
        let subject = RuleSubject {
            video: &zoo,
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        };
        let matches =
            |field, operator, value: &str| condition(field, operator, value).matches(&subject);
        // Is: any of them; Is Not: none of them. A value from before lists, without a line break, is a list of one.
        assert!(matches(
            RuleField::Site,
            RuleOperator::Is,
            "Instagram\nYouTube"
        ));
        assert!(!matches(
            RuleField::Site,
            RuleOperator::Is,
            "Instagram\nVimeo"
        ));
        assert!(!matches(
            RuleField::Site,
            RuleOperator::IsNot,
            "Instagram\n youtube.com "
        ));
        assert!(matches(
            RuleField::Site,
            RuleOperator::IsNot,
            "Instagram\nVimeo"
        ));
        assert!(matches(RuleField::Uploader, RuleOperator::Is, "jawed"));
        // Contains: any of them is in it; Doesn't Contain: none is.
        assert!(matches(
            RuleField::Title,
            RuleOperator::Contains,
            "cat\nzoo"
        ));
        assert!(!matches(
            RuleField::Title,
            RuleOperator::Contains,
            "cat\ndog"
        ));
        assert!(!matches(
            RuleField::Title,
            RuleOperator::DoesNotContain,
            "cat\nZOO"
        ));
        assert!(matches(
            RuleField::Title,
            RuleOperator::DoesNotContain,
            "cat\ndog"
        ));
        // The kind and the preset too.
        let best = preset("best-video");
        let with_preset = RuleSubject {
            video: &zoo,
            preset: Some(&best),
            file_types: file_types::defaults(),
            known_size: None,
        };
        assert!(
            condition(RuleField::Kind, RuleOperator::Is, "audio\nvideos").matches(&with_preset)
        );
        assert!(
            !condition(RuleField::Kind, RuleOperator::IsNot, "audio\nvideos").matches(&with_preset)
        );
        assert!(
            condition(RuleField::Preset, RuleOperator::Is, "audio-mp3\nbest-video")
                .matches(&with_preset)
        );
        // A pattern is one, whole.
        assert!(!matches(
            RuleField::Title,
            RuleOperator::Matches,
            "zoo\n^Me"
        ));
        assert!(matches(RuleField::Title, RuleOperator::Matches, "^Me at"));
    }

    #[test]
    fn saves_each_value_of_a_list_once_trimmed() {
        let folder = tempfile::tempdir().unwrap();
        let manager = manager_in(&folder);
        let saved = manager
            .save(vec![rule(
                vec![
                    condition(
                        RuleField::Site,
                        RuleOperator::Is,
                        " YouTube \n\nInstagram\nYouTube\n",
                    ),
                    condition(RuleField::Title, RuleOperator::Matches, " ^a\\s+b "),
                    condition(RuleField::Size, RuleOperator::Over, " 1 GB "),
                ],
                r"D:\x",
            )])
            .unwrap();
        let values: Vec<&str> = saved[1]
            .conditions
            .iter()
            .map(|condition| condition.value.as_str())
            .collect();
        assert_eq!(values, ["YouTube\nInstagram", "^a\\s+b", "1 GB"]);
        assert_eq!(
            manager.save(vec![rule(
                vec![condition(RuleField::Site, RuleOperator::Is, " \n \n")],
                r"D:\x",
            )]),
            Err(RuleError::EmptyValue { rule: 2 }),
            "a list of blank lines is empty"
        );
    }

    #[test]
    fn a_tags_condition_finds_a_tag_containing_any_of_its_list() {
        let tagged = tagged();
        let subject = RuleSubject {
            video: &tagged,
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        };
        let contains = condition(
            RuleField::Tags,
            RuleOperator::Contains,
            "nothing like it\nELEPH",
        );
        assert!(contains.matches(&subject));
        assert_eq!(contains.found_tag(&subject).as_deref(), Some("Elephants"));
    }

    fn tagged() -> VideoInfo {
        let mut video = video();
        video.tags = vec![
            VideoTag::named("zoo"),
            VideoTag {
                name: "原神".to_owned(),
                english: Some("Genshin Impact".to_owned()),
            },
            VideoTag::named("Elephants"),
        ];
        video
    }

    #[test]
    fn a_tags_condition_looks_for_any_tag_of_its_list() {
        let tagged = tagged();
        let subject = RuleSubject {
            video: &tagged,
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        };
        let has = |list: &str| condition(RuleField::Tags, RuleOperator::Is, list);
        assert!(
            has("cats\nZOO").matches(&subject),
            "any of the list, ignoring case"
        );
        assert!(
            has(" genshin impact ").matches(&subject),
            "by its English name"
        );
        assert!(has("原神").matches(&subject), "by its own name");
        assert!(!has("cats\ndogs").matches(&subject));
        assert!(!condition(RuleField::Tags, RuleOperator::IsNot, "dogs\nzoo").matches(&subject));
        assert!(condition(RuleField::Tags, RuleOperator::IsNot, "dogs\ncats").matches(&subject));
        assert!(condition(RuleField::Tags, RuleOperator::Contains, "phant").matches(&subject));
        assert!(condition(RuleField::Tags, RuleOperator::Matches, "^gen.*act$").matches(&subject));
        let untagged = video();
        let bare = RuleSubject {
            video: &untagged,
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        };
        assert!(
            !has("zoo").matches(&bare),
            "nothing to find on a video without tags"
        );
        assert!(condition(RuleField::Tags, RuleOperator::IsNot, "zoo").matches(&bare));
    }

    #[test]
    fn fills_in_the_tags_and_the_tag_a_condition_found() {
        let tagged = tagged();
        let franchises = rule(
            vec![condition(
                RuleField::Tags,
                RuleOperator::Is,
                "Blue Archive\nGenshin Impact\nzoo",
            )],
            r"D:\{tag}\{tags}",
        );
        assert_eq!(
            folder_on(&[franchises], &tagged, None),
            r"D:\Genshin Impact\zoo, 原神, Elephants",
            "the first of the condition's list the download has, as the condition spells it"
        );
        let found = rule(
            vec![condition(RuleField::Tags, RuleOperator::Contains, "PHANT")],
            r"D:\{tag}",
        );
        assert_eq!(
            folder_on(&[found], &tagged, None),
            r"D:\Elephants",
            "the download's tag it found, as the site writes it"
        );
        let without = rule(Vec::new(), r"D:\{tag}\{tags}");
        assert_eq!(
            folder_on(&[without], &video(), None),
            r"D:\{tag}\No Tags",
            "{{tag}} without a Tags condition stays as it is"
        );
        let left_out = FolderRule {
            missing_values: MissingValues::LeaveOut,
            ..rule(
                vec![
                    condition(RuleField::Title, RuleOperator::Contains, "zoo"),
                    or(condition(RuleField::Tags, RuleOperator::Is, "cats")),
                ],
                r"D:\x\{tag}\{tags}",
            )
        };
        assert_eq!(
            folder_on(&[left_out], &video(), None),
            r"D:\x",
            "no tag found and no tags, left out"
        );
    }

    #[test]
    fn fills_in_a_pixiv_works_own_placeholders() {
        let mut work = tweet();
        work.tags = tagged().tags;
        work.pixiv = Some(crate::metadata::PixivDetails {
            rating: Some("R-18".to_owned()),
            work_type: Some(PixivWorkType::Manga),
            ai: true,
            series: Some("Season 2".to_owned()),
        });
        let rules = [rule(
            Vec::new(),
            r"D:\{rating}\{workType} {ai}\{series}\{pages}\{tagsEn}\{tagsJa}\{tagsBoth}",
        )];
        assert_eq!(
            folder_on(&rules, &work, None),
            r"D:\R-18\Manga AI\Season 2\1\zoo, Genshin Impact, Elephants\zoo, 原神, Elephants\zoo, 原神 (Genshin Impact), Elephants"
        );
        work.pixiv = Some(crate::metadata::PixivDetails {
            rating: None,
            work_type: None,
            ai: false,
            series: None,
        });
        assert_eq!(
            folder_on(
                &[rule(Vec::new(), r"D:\{rating}\{workType} {ai}\{series}")],
                &work,
                None
            ),
            r"D:\Unknown\Unknown\No Series",
            "{{ai}} left out with its space even when others write Unknown"
        );
        assert_eq!(
            folder_on(&[rule(Vec::new(), r"D:\{pages}")], &video(), None),
            r"D:\Unknown",
            "a video has no pages"
        );
    }

    #[test]
    fn names_files_with_the_tags_and_the_tag_found() {
        let mut post = tweet();
        post.tags = tagged().tags;
        let subject = RuleSubject {
            video: &post,
            preset: None,
            file_types: file_types::defaults(),
            known_size: None,
        };
        let named = FolderRule {
            file_name: "{tag} {tags} {post} {number}".to_owned(),
            ..rule(
                vec![condition(
                    RuleField::Tags,
                    RuleOperator::Is,
                    "genshin impact",
                )],
                "",
            )
        };
        assert_eq!(
            file_name(&[named], &subject, None).as_deref(),
            Some("genshin impact {tags} {post} {number}")
        );
    }

    #[test]
    fn browser_source_page_and_take_browser_rules_work() {
        let mut dl = mega_file();
        dl.site = "cdn.example.com".to_owned();
        dl.site_name = "cdn.example.com".to_owned();
        dl.url = "https://example.com/post/42".to_owned();
        dl.files = Some(FileContents {
            count: 1,
            bytes: 2 * (1 << 20),
        });
        dl.direct = Some(crate::metadata::DirectDetails {
            from_browser: true,
            page: Some("https://example.com/post/42".to_owned()),
            size_unknown: false,
            store_id: None,
            ..crate::metadata::DirectDetails::default()
        });

        let starter = small_browser_downloads_rule();
        assert!(!starter.enabled);
        assert_eq!(starter.take_browser, Some(TakeBrowserAction::Adopt));
        assert!(starter.validate(2).is_ok());

        let mut active_starter = starter.clone();
        active_starter.enabled = true;
        let rules = vec![
            catch_all_rule(),
            active_starter,
            FolderRule {
                id: "rule-take".to_owned(),
                take_browser: Some(TakeBrowserAction::Take),
                ..rule(
                    vec![condition(RuleField::Page, RuleOperator::Contains, "/post/")],
                    "",
                )
            },
        ];
        assert!(has_take_browser_rules(&rules));
        assert!(take_browser_depends_on_size(&rules));

        // Page rule (last) overrides starter rule to Take.
        let subject = subject_of(&dl, None);
        assert_eq!(
            take_browser_rule(&rules, &subject),
            Some(TakeBrowserRule {
                take_browser: TakeBrowserAction::Take,
                rule: 3,
                name: None,
            })
        );

        // When Page doesn't match, active starter rule adopts < 5 MB once finished.
        let mut other = dl.clone();
        other.direct.as_mut().unwrap().page = Some("https://example.com/other".to_owned());
        assert_eq!(
            take_browser_rule(&rules, &subject_of(&other, None)),
            Some(TakeBrowserRule {
                take_browser: TakeBrowserAction::Adopt,
                rule: 2,
                name: Some("Small Browser Downloads".to_owned()),
            })
        );

        // Unknown size does NOT match Size is Under 5 MB.
        other.files = Some(FileContents { count: 1, bytes: 0 });
        other.direct.as_mut().unwrap().size_unknown = true;
        assert_eq!(take_browser_rule(&rules, &subject_of(&other, None)), None);

        // A torrent stays Source::Torrent even when coming from the browser.
        let tor = torrent(&[]);
        assert_eq!(subject_of(&tor, None).source(), DownloadSource::Torrent);
        assert_eq!(take_browser_rule(&rules, &subject_of(&tor, None)), None);

        // Link extra_links matches the CDN file URL even when video.url holds the referring page.
        let link_rule = vec![FolderRule {
            id: "rule-link".to_owned(),
            take_browser: Some(TakeBrowserAction::Leave),
            ..rule(
                vec![condition(
                    RuleField::Link,
                    RuleOperator::Contains,
                    "cdn.example.com/pack.zip",
                )],
                "",
            )
        }];
        assert_eq!(
            take_browser_rule_with_links(
                &link_rule,
                &subject_of(&dl, None),
                &["https://cdn.example.com/pack.zip?token=x"],
            ),
            Some(TakeBrowserRule {
                take_browser: TakeBrowserAction::Leave,
                rule: 1,
                name: None,
            })
        );

        // Negative Link operator fails when ANY candidate link (primary or extra) matches the exclusion.
        let neg_link_rule = vec![FolderRule {
            id: "rule-neg-link".to_owned(),
            take_browser: Some(TakeBrowserAction::Leave),
            ..rule(
                vec![condition(
                    RuleField::Link,
                    RuleOperator::DoesNotContain,
                    "cdn.example.com",
                )],
                "",
            )
        }];
        let mut plain_dl = dl.clone();
        plain_dl.url = "https://site.example/dl".to_owned();
        assert_eq!(
            take_browser_rule_with_links(
                &neg_link_rule,
                &subject_of(&plain_dl, None),
                &["https://cdn.example.com/archive.zip"],
            ),
            None
        );
        assert_eq!(
            take_browser_rule_with_links(
                &neg_link_rule,
                &subject_of(&plain_dl, None),
                &["https://mirror.example.org/archive.zip"],
            ),
            Some(TakeBrowserRule {
                take_browser: TakeBrowserAction::Leave,
                rule: 1,
                name: None,
            })
        );
    }

    #[test]
    fn take_browser_action_deserializes_booleans_and_strings_and_migrates_starter() {
        let bool_true: FolderRule = serde_json::from_str(
            r#"{ "id": "r1", "enabled": true, "conditions": [], "folder": "", "takeBrowser": true }"#,
        )
        .unwrap();
        let bool_false: FolderRule = serde_json::from_str(
            r#"{ "id": "r2", "enabled": true, "conditions": [], "folder": "", "takeBrowser": false }"#,
        )
        .unwrap();
        let str_adopt: FolderRule = serde_json::from_str(
            r#"{ "id": "r3", "enabled": true, "conditions": [], "folder": "", "takeBrowser": "adopt" }"#,
        )
        .unwrap();
        assert_eq!(bool_true.take_browser, Some(TakeBrowserAction::Take));
        assert_eq!(bool_false.take_browser, Some(TakeBrowserAction::Leave));
        assert_eq!(str_adopt.take_browser, Some(TakeBrowserAction::Adopt));
        assert!(has_take_browser_rules(&[bool_true]));
        assert!(!has_take_browser_rules(&[bool_false]));
        assert!(has_take_browser_rules(&[str_adopt]));

        let mut untouched = small_browser_downloads_rule();
        untouched.take_browser = Some(TakeBrowserAction::Leave);
        let mut enabled_copy = untouched.clone();
        enabled_copy.enabled = true;
        let mut modified_copy = untouched.clone();
        modified_copy.folder = "Custom".to_owned();

        let mut rules = vec![untouched, enabled_copy, modified_copy];
        migrate_small_browser_starter(&mut rules);
        assert_eq!(rules[0].take_browser, Some(TakeBrowserAction::Adopt));
        assert_eq!(rules[1].take_browser, Some(TakeBrowserAction::Leave));
        assert_eq!(rules[2].take_browser, Some(TakeBrowserAction::Leave));
    }

    #[test]
    fn conditional_save_in_overrides_precedence_paths_and_captures() {
        let mut artist_rule = rule(
            vec![
                condition(RuleField::Site, RuleOperator::Is, "X"),
                RuleCondition {
                    field: RuleField::Source,
                    operator: RuleOperator::Is,
                    value: "torrent".to_owned(),
                    case_sensitive: false,
                    join: ConditionJoin::Any,
                },
            ],
            r"D:\Collections\{uploader}",
        );
        artist_rule.folder_overrides = vec![
            FolderOverride {
                conditions: vec![condition(RuleField::Kind, RuleOperator::Is, "images")],
                folder: "Images".to_owned(),
            },
            FolderOverride {
                conditions: vec![condition(RuleField::Kind, RuleOperator::Is, "archives")],
                folder: r"E:\Archives".to_owned(),
            },
        ];

        let mut rules = vec![catch_all_rule(), artist_rule];

        // Relative override resolves inside base `Save In` (D:\Collections\NASA\Images).
        let post = tweet();
        assert_eq!(
            folder_of(&rules, &post, None),
            Destination {
                folder: r"D:\Collections\NASA\Images".to_owned(),
                source: DestinationSource::Rule { number: 2 },
                folder_override: Some(1),
                picked_mismatch: None,
            }
        );

        // Second matching override overrides base completely when absolute, AND bottom-up last match wins even if
        // another condition also matches earlier!
        let mut multi_torrent = torrent(&["https://tracker.ubuntu.com/announce"]);
        multi_torrent.title = "Ubuntu Pack.zip".to_owned();
        assert_eq!(
            folder_of(&rules, &multi_torrent, None),
            Destination {
                folder: r"E:\Archives".to_owned(),
                source: DestinationSource::Rule { number: 2 },
                folder_override: Some(2),
                picked_mismatch: None,
            }
        );

        // When no override matches, base `Save In` (Else) applies with folder_override = None.
        let mut other_torrent = torrent(&[]);
        other_torrent.uploader = Some("Linux".to_owned());
        assert_eq!(
            folder_of(&rules, &other_torrent, None),
            Destination {
                folder: r"D:\Collections\Linux".to_owned(),
                source: DestinationSource::Rule { number: 2 },
                folder_override: None,
                picked_mismatch: None,
            }
        );

        // Catch-all and manual rules support conditional Save In overrides too, including branch regex captures.
        rules[0].folder_overrides = vec![FolderOverride {
            conditions: vec![condition(
                RuleField::Title,
                RuleOperator::Matches,
                r"^(Me) ",
            )],
            folder: r"Custom\{1}".to_owned(),
        }];
        let mut manual_rule = rule(
            vec![condition(RuleField::Title, RuleOperator::Matches, r"(zoo)")],
            r"D:\Manual\{1}",
        );
        manual_rule.id = "rule-manual".to_owned();
        manual_rule.manual = true;
        manual_rule.folder_overrides = vec![FolderOverride {
            conditions: vec![condition(RuleField::Site, RuleOperator::Is, "YouTube")],
            folder: r"YT\{1}".to_owned(),
        }];
        rules.push(manual_rule);

        let yt = video();
        assert_eq!(
            destination(&rules, &subject_of(&yt, None), None, Path::new(DOWNLOADS)),
            Destination {
                folder: r"D:\Tsundoku\YouTube\Custom\Me".to_owned(),
                source: DestinationSource::Rule { number: 1 },
                folder_override: Some(1),
                picked_mismatch: None,
            }
        );
        // Manual rule applied by hand inherits main rule `{1}` capture when branch has no regex capture.
        assert_eq!(
            destination(
                &rules,
                &subject_of(&yt, None),
                Some("rule-manual"),
                Path::new(DOWNLOADS)
            ),
            Destination {
                folder: r"D:\Manual\zoo\YT\zoo".to_owned(),
                source: DestinationSource::Rule { number: 3 },
                folder_override: Some(1),
                picked_mismatch: None,
            }
        );

        // Rule with empty base Save In falls through to earlier rules when no branch matches, and uses DownloadFolder
        // as base when a relative override DOES match.
        let no_base = vec![
            catch_all_rule(),
            rule(
                vec![condition(RuleField::Site, RuleOperator::Is, "YouTube")],
                r"D:\FallbackYT",
            ),
            FolderRule {
                folder_overrides: vec![FolderOverride {
                    conditions: vec![condition(
                        RuleField::Title,
                        RuleOperator::Contains,
                        "Special",
                    )],
                    folder: "Special".to_owned(),
                }],
                ..rule(
                    vec![condition(RuleField::Site, RuleOperator::Is, "YouTube")],
                    "",
                )
            },
        ];
        assert_eq!(
            folder_of(&no_base, &yt, None),
            Destination {
                folder: r"D:\FallbackYT".to_owned(),
                source: DestinationSource::Rule { number: 2 },
                folder_override: None,
                picked_mismatch: None,
            }
        );
        let mut special = video();
        special.title = "Special video".to_owned();
        assert_eq!(
            folder_of(&no_base, &special, None),
            Destination {
                folder: r"D:\Tsundoku\Special".to_owned(),
                source: DestinationSource::Rule { number: 3 },
                folder_override: Some(1),
                picked_mismatch: None,
            }
        );
    }

    #[test]
    fn conditional_save_in_validation_and_backward_compatible_json() {
        // Legacy JSON without folderOverrides deserializes cleanly and serializes without folderOverrides.
        let legacy: FolderRule = serde_json::from_str(
            r#"{ "id": "rule-1", "enabled": true, "conditions": [], "folder": "Mine" }"#,
        )
        .unwrap();
        assert!(legacy.folder_overrides.is_empty());
        assert!(
            !serde_json::to_string(&legacy)
                .unwrap()
                .contains("folderOverrides")
        );

        // CircularPreset guards preset_id when any override inspects Kind/Preset/Size.
        let mut circular = preset_rule(
            vec![condition(RuleField::Site, RuleOperator::Is, "YouTube")],
            "best-video",
        );
        circular.folder_overrides.push(FolderOverride {
            conditions: vec![condition(RuleField::Kind, RuleOperator::Is, "videos")],
            folder: "Videos".to_owned(),
        });
        assert!(!circular.can_pick_preset());
        assert_eq!(
            circular.validate(2),
            Err(RuleError::CircularPreset { rule: 2 })
        );

        // EmptyOverrideFolder and EmptyValue validate properly.
        let mut empty_branch_folder = rule(
            vec![condition(RuleField::Site, RuleOperator::Is, "YouTube")],
            "",
        );
        empty_branch_folder.folder_overrides.push(FolderOverride {
            conditions: vec![condition(RuleField::Kind, RuleOperator::Is, "videos")],
            folder: "   ".to_owned(),
        });
        assert_eq!(
            empty_branch_folder.validate(2),
            Err(RuleError::EmptyOverrideFolder { rule: 2 })
        );

        let mut empty_branch_cond = rule(
            vec![condition(RuleField::Site, RuleOperator::Is, "YouTube")],
            "",
        );
        empty_branch_cond.folder_overrides.push(FolderOverride {
            conditions: Vec::new(),
            folder: "Videos".to_owned(),
        });
        assert_eq!(
            empty_branch_cond.validate(2),
            Err(RuleError::EmptyValue { rule: 2 })
        );
    }

    #[test]
    fn skip_rules_clipboard_and_leave_browser_matching_and_validation() {
        // Empty rules are inactive even when enabled.
        let empty = SkipRule::default();
        assert!(!empty.is_active());
        assert!(!should_skip_clipboard(
            &empty,
            "https://store.steampowered.com/app/123/"
        ));

        let steam = SkipRule {
            enabled: true,
            conditions: vec![
                condition(RuleField::Site, RuleOperator::Contains, "steam"),
                RuleCondition {
                    field: RuleField::Tracker,
                    operator: RuleOperator::Contains,
                    value: "tracker.example.org".to_owned(),
                    case_sensitive: false,
                    join: ConditionJoin::Any,
                },
            ],
        };
        assert!(should_skip_clipboard(
            &steam,
            "https://store.steampowered.com/app/123/"
        ));
        assert!(should_skip_clipboard(
            &steam,
            "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&tr=https://tracker.example.org/announce"
        ));
        assert!(!should_skip_clipboard(
            &steam,
            "https://www.youtube.com/watch?v=jNQXAC9IVRw"
        ));

        // Disabled preserves conditions but matches nothing.
        let disabled = SkipRule {
            enabled: false,
            ..steam.clone()
        };
        assert!(!disabled.is_active());
        assert!(!should_skip_clipboard(
            &disabled,
            "https://store.steampowered.com/app/123/"
        ));

        // Sign-in sites & file hosts also resolve on `Site` without network requests.
        let sites_skip = SkipRule {
            enabled: true,
            conditions: vec![condition(RuleField::Site, RuleOperator::Is, "X\nMEGA")],
        };
        assert!(should_skip_clipboard(&sites_skip, "https://x.com/NASA"));
        assert!(should_skip_clipboard(
            &sites_skip,
            "https://mega.nz/file/abc#key"
        ));

        // Leave to Browser matches browser offer Page / Size / Link / Kind / Source.
        let mut nexus = mega_file();
        nexus.site = "cf-files.cdn.net".to_owned();
        nexus.site_name = "cf-files.cdn.net".to_owned();
        nexus.url = "https://www.nexusmods.com/skyrim/mods/1".to_owned();
        nexus.files = Some(FileContents {
            count: 1,
            bytes: 2 * (1 << 20),
        });
        nexus.direct = Some(crate::metadata::DirectDetails {
            from_browser: true,
            page: Some("https://www.nexusmods.com/skyrim/mods/1".to_owned()),
            size_unknown: false,
            store_id: None,
            ..crate::metadata::DirectDetails::default()
        });
        let leave = SkipRule {
            enabled: true,
            conditions: vec![condition(
                RuleField::Page,
                RuleOperator::Contains,
                "nexusmods",
            )],
        };
        assert!(leaves_to_browser(&leave, &subject_of(&nexus, None), &[]));

        let leave_size = SkipRule {
            enabled: true,
            conditions: vec![condition(RuleField::Size, RuleOperator::Under, "5 MB")],
        };
        assert!(take_browser_depends_on_size_with_skip(&[], &leave_size));

        // Manager save_skip_rules validates & persists.
        let folder = tempfile::tempdir().unwrap();
        let store = Arc::new(SettingsStore::open(folder.path().join("settings.json")).unwrap());
        let manager = RuleManager::new(store);
        assert_eq!(manager.skip_rules(), SkipRules::default());
        let saved = manager
            .save_skip_rules(SkipRules {
                skip_clipboard: steam.clone(),
                leave_browser: leave.clone(),
            })
            .unwrap();
        assert_eq!(saved.skip_clipboard, steam);
        assert_eq!(manager.skip_rules().leave_browser, leave);

        // Invalid regex pattern rejected with rule = 0.
        let bad = SkipRules {
            skip_clipboard: SkipRule {
                enabled: true,
                conditions: vec![condition(
                    RuleField::Link,
                    RuleOperator::Matches,
                    "(unclosed",
                )],
            },
            leave_browser: SkipRule::default(),
        };
        assert!(matches!(
            manager.save_skip_rules(bad),
            Err(RuleError::InvalidPattern { rule: 0, .. })
        ));
    }

    #[test]
    fn evaluates_and_validates_cookies_from_rule_action() {
        let chrome_src = CookieSource::from_parts(
            Some(crate::settings::CookiesBrowser::Chrome),
            Some("Profile 1"),
            None,
        )
        .unwrap();
        let zen_r18 = CookieSource::from_parts(
            Some(crate::settings::CookiesBrowser::Zen),
            Some("Work"),
            Some("firefox-container-6"),
        )
        .unwrap();
        let x_rule = FolderRule {
            id: "rule-x".to_owned(),
            cookies_from: Some(chrome_src.clone()),
            ..rule(
                vec![condition(RuleField::Site, RuleOperator::Is, "x.com")],
                "",
            )
        };
        let manual_rule = FolderRule {
            id: "rule-manual".to_owned(),
            manual: true,
            cookies_from: Some(zen_r18.clone()),
            ..rule(vec![], "")
        };
        let rules = vec![catch_all_rule(), x_rule, manual_rule];

        // Validation accepts a rule whose sole action is cookies_from.
        let folder = tempfile::tempdir().unwrap();
        let store = Arc::new(SettingsStore::open(folder.path().join("settings.json")).unwrap());
        let manager = RuleManager::new(store);
        let saved = manager.save(rules.clone()).unwrap();
        assert_eq!(saved[1].cookies_from, Some(chrome_src.clone()));

        // Link-based evaluation resolves automatic matching rule and picked manual override.
        assert_eq!(
            cookies_from_link(
                &saved,
                file_types::defaults(),
                "https://x.com/i/history/likes",
                None
            ),
            Some(CookiesFromRule {
                cookies_from: chrome_src,
                rule: 2,
            })
        );
        assert_eq!(
            cookies_from_link(
                &saved,
                file_types::defaults(),
                "https://x.com/i/history/likes",
                Some("rule-manual"),
            ),
            Some(CookiesFromRule {
                cookies_from: zen_r18,
                rule: 3,
            })
        );
        assert_eq!(
            cookies_from_link(
                &saved,
                file_types::defaults(),
                "https://youtube.com/watch?v=1",
                None
            ),
            None
        );
    }

    #[test]
    fn inspect_remote_zip_rule_validates_and_overrides_global_setting() {
        let mut settings = crate::settings::Settings::default();
        assert!(!settings.downloads.unpack.inspect_remote_zip);
        let zip_video = VideoInfo {
            site: "cdn.example.org".to_owned(),
            site_name: "cdn.example.org".to_owned(),
            video_id: "z1".to_owned(),
            url: "https://cdn.example.org/pack.zip".to_owned(),
            title: "pack.zip".to_owned(),
            uploader: None,
            account: None,
            duration_seconds: None,
            upload_date: None,
            thumbnail_url: None,
            best_height: None,
            post: None,
            files: Some(FileContents {
                count: 1,
                bytes: 2048,
            }),
            post_files: Vec::new(),
            shared_files: Vec::new(),
            playlist: None,
            tags: Vec::new(),
            pixiv: None,
            fanbox: None,
            links: Vec::new(),
            trackers: Vec::new(),
            direct: Some(crate::metadata::DirectDetails {
                archive_size: Some(2048),
                remote_zip_inspectable: true,
                ..crate::metadata::DirectDetails::default()
            }),
            checksum: None,
        };
        assert!(!should_inspect_remote_zip(&settings, &zip_video, None));

        let inspect_rule = FolderRule {
            id: "r-zip-on".to_owned(),
            inspect_remote_zip: Some(true),
            ..rule(
                vec![condition(
                    RuleField::Link,
                    RuleOperator::Contains,
                    "cdn.example.org",
                )],
                "",
            )
        };
        assert!(inspect_rule.validate(2).is_ok());
        settings.rules.list = vec![catch_all_rule(), inspect_rule];
        assert!(should_inspect_remote_zip(&settings, &zip_video, None));

        settings.downloads.unpack.inspect_remote_zip = true;
        settings.rules.list.push(FolderRule {
            id: "r-zip-off".to_owned(),
            inspect_remote_zip: Some(false),
            ..rule(
                vec![condition(
                    RuleField::Link,
                    RuleOperator::Contains,
                    "pack.zip",
                )],
                "",
            )
        });
        assert!(!should_inspect_remote_zip(&settings, &zip_video, None));
        assert!(should_inspect_remote_zip(
            &settings,
            &zip_video,
            Some("r-zip-on")
        ));
    }
}
