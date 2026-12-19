//! File types (Settings → File Types): the kinds of file Tsundoku tells apart by their name's extension, such as Videos
//! (mp4, mkv…) or Archives (zip, rar…), which the person can rename, add extensions to or take them from, add and
//! remove. They name a download's kind, `{kind}` in a rule's folder and the rules' Kind condition (`content_type`), and
//! the UI's type boxes over a list of files and a torrent's tile. Kept in `settings.json` (`Settings::file_types`).
//!
//! The types every install starts with, and the cases both the core and the UI check their decisions against, are in
//! `file_types.json`.

use std::collections::HashSet;
use std::ops::Deref;
use std::sync::{Arc, LazyLock};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::metadata::VideoInfo;
use crate::presets::{AudioFormat, Preset, PresetOutput, VideoContainer};
use crate::settings::{SettingsError, SettingsStore};

pub const VIDEOS: &str = "videos";
pub const IMAGES: &str = "images";
pub const ARCHIVES: &str = "archives";
/// Several files, none of whose types holds most of them. It holds no extensions.
pub const MIXED: &str = "mixed";
/// A file whose extension no type lists. It holds no extensions.
pub const OTHER: &str = "other";

/// The start of the ID of a type the person added: "custom-1", "custom-2"…
const CUSTOM_PREFIX: &str = "custom-";

/// The types every install starts with, and the cases the tests check, shared with the UI.
const DEFAULTS_JSON: &str = include_str!("file_types.json");

/// One kind of file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FileType {
    /// Stays the same when the type is renamed: a built-in's own ("videos", "discImages"), "custom-<n>" for one the
    /// person added. Empty for a type not saved yet; saving gives it one. The Kind condition holds these.
    pub id: String,
    /// What `{kind}` writes and the UI shows: "Videos", "Disc Images".
    pub name: String,
    /// Its extensions, in lowercase without the dot ("mp4"). An extension belongs to one type only. Mixed and Other
    /// hold none.
    #[serde(default)]
    pub extensions: Vec<String>,
    /// Whether its files decide a download's kind (`content_type`): every type but Subtitles, so a video with its
    /// subtitles stays Videos.
    #[serde(default = "decides_by_default")]
    pub decides_kind: bool,
}

fn decides_by_default() -> bool {
    true
}

/// The types as `settings.json` keeps them (`Settings::file_types`): the defaults when there are none, as in a file
/// from before 0.2.95.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FileTypeList(pub Vec<FileType>);

impl Default for FileTypeList {
    fn default() -> Self {
        Self(default_file_types())
    }
}

impl Deref for FileTypeList {
    type Target = [FileType];

    fn deref(&self) -> &[FileType] {
        &self.0
    }
}

impl FileTypeList {
    /// The list as read from `settings.json`, tidied (`tidied`): the defaults when it holds no type.
    pub fn read(types: Vec<FileType>) -> Self {
        if types.is_empty() {
            Self::default()
        } else {
            Self(tidied(types))
        }
    }
}

/// Why the file types can't be saved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, thiserror::Error)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum FileTypeError {
    /// A type without a name, by its place in the list, from 1.
    #[error("file type {number} has no name")]
    EmptyName { number: u32 },
    #[error("couldn't save: {detail}")]
    Storage { detail: String },
}

impl From<SettingsError> for FileTypeError {
    fn from(error: SettingsError) -> Self {
        Self::Storage {
            detail: error.to_string(),
        }
    }
}

#[derive(Deserialize)]
struct DefaultsFile {
    types: Vec<FileType>,
}

static DEFAULTS: LazyLock<Vec<FileType>> = LazyLock::new(|| {
    serde_json::from_str::<DefaultsFile>(DEFAULTS_JSON)
        .expect("file_types.json holds the default types")
        .types
});

/// The types every install starts with, in their order: Videos, Images, Audio, Archives, Disc Images, Documents,
/// Programs, Subtitles, Mixed and Other.
pub fn default_file_types() -> Vec<FileType> {
    DEFAULTS.clone()
}

/// `default_file_types`, borrowed: for what has no settings at hand, such as a test's rule subject.
pub fn defaults() -> &'static [FileType] {
    &DEFAULTS
}

/// Whether a type is Mixed or Other, which can't be removed and hold no extensions.
pub fn is_fixed(id: &str) -> bool {
    id == MIXED || id == OTHER
}

/// An extension as a type holds it: without spaces around it or dots before it, in lowercase ("MP4", ".mp4" and
/// " mp4 " are "mp4").
pub fn normalized_extension(text: &str) -> String {
    text.trim().trim_start_matches('.').trim().to_lowercase()
}

/// The types as they're kept: names and IDs trimmed, a type not saved yet given its "custom-<n>" ID, a type whose ID
/// another before it has dropped, extensions normalized (`normalized_extension`) and each held by the first type that
/// lists it, Mixed and Other holding none and deciding, and each of those two added at the end when missing, with its
/// default name. A built-in left without a name takes its default one back; another stays nameless, which `save`
/// refuses.
pub fn tidied(types: Vec<FileType>) -> Vec<FileType> {
    let mut last_number = types
        .iter()
        .filter_map(|file_type| custom_number(&file_type.id))
        .max()
        .unwrap_or(0);
    let mut ids = HashSet::new();
    let mut held = HashSet::new();
    let mut kept = Vec::with_capacity(types.len() + 2);
    for mut file_type in types {
        file_type.id = file_type.id.trim().to_owned();
        if file_type.id.is_empty() {
            last_number += 1;
            file_type.id = format!("{CUSTOM_PREFIX}{last_number}");
        }
        if !ids.insert(file_type.id.clone()) {
            continue;
        }
        file_type.name = file_type.name.trim().to_owned();
        if file_type.name.is_empty()
            && let Some(built_in) = defaults()
                .iter()
                .find(|built_in| built_in.id == file_type.id)
        {
            file_type.name.clone_from(&built_in.name);
        }
        if is_fixed(&file_type.id) {
            file_type.extensions.clear();
            file_type.decides_kind = true;
        }
        file_type.extensions = file_type
            .extensions
            .iter()
            .map(|extension| normalized_extension(extension))
            .filter(|extension| !extension.is_empty() && held.insert(extension.clone()))
            .collect();
        kept.push(file_type);
    }
    for fixed in [MIXED, OTHER] {
        if !ids.contains(fixed)
            && let Some(built_in) = defaults().iter().find(|built_in| built_in.id == fixed)
        {
            kept.push(built_in.clone());
        }
    }
    kept
}

/// The number in a type's "custom-<n>" ID.
fn custom_number(id: &str) -> Option<u32> {
    id.strip_prefix(CUSTOM_PREFIX)?.parse().ok()
}

/// The type of a file by its name's extension, in any case, as an ID: the type listing it, else Archives for a split
/// archive's part (".001", ".r00") while Archives is a type, else Other. `path` may hold folders.
pub fn type_of_file<'a>(types: &'a [FileType], path: &str) -> &'a str {
    let Some(extension) = extension_of(path) else {
        return other(types);
    };
    if let Some(file_type) = types
        .iter()
        .find(|file_type| file_type.extensions.contains(&extension))
    {
        return &file_type.id;
    }
    if is_split_part(&extension)
        && let Some(archives) = find(types, ARCHIVES)
    {
        return &archives.id;
    }
    other(types)
}

/// A file's name without its extension when a type lists it (`types`) or it's a split archive's part's, along with the
/// archive's own extension and part number before it: "Album" for "Album.zip", "Album.7z.001" and "Album.part2.rar". A
/// name whose ending no type knows stays whole, so "Vol. 2.5" keeps its ".5". For a torrent's or a shared file's
/// title in `{title}`.
pub fn without_extension<'a>(types: &[FileType], name: &'a str) -> &'a str {
    let known = |extension: &str| {
        types.iter().any(|file_type| {
            file_type
                .extensions
                .iter()
                .any(|listed| listed == extension)
        })
    };
    let Some(extension) = extension_of(name) else {
        return name;
    };
    let split = is_split_part(&extension);
    if !split && !known(&extension) {
        return name;
    }
    let stem = &name[..name.len() - extension.len() - 1];
    let stem = if split {
        // "Album.7z.001": the archive's own extension goes too.
        match extension_of(stem) {
            Some(inner) if known(&inner) => &stem[..stem.len() - inner.len() - 1],
            _ => stem,
        }
    } else {
        stem
    };
    // "Album.part2.rar": its part number too.
    let stem = match stem.rsplit_once('.') {
        Some((before, part))
            if !before.is_empty()
                && part.len() > 4
                && part[..4].eq_ignore_ascii_case("part")
                && part[4..].bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            before
        }
        _ => stem,
    };
    if stem.trim().is_empty() { name } else { stem }
}

/// A name's extension, in lowercase, from its last dot: `None` for a name without one, or one that starts with it
/// (".hidden").
fn extension_of(path: &str) -> Option<String> {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let dot = name.rfind('.')?;
    (dot > 0 && dot + 1 < name.len()).then(|| name[dot + 1..].to_lowercase())
}

/// Whether an extension is a split archive's part's: ".r00" to ".r99", or three digits (".001").
fn is_split_part(extension: &str) -> bool {
    let digits = extension.strip_prefix('r').unwrap_or(extension);
    let wanted = if digits.len() < extension.len() { 2 } else { 3 };
    digits.len() == wanted && digits.bytes().all(|byte| byte.is_ascii_digit())
}

fn find<'a>(types: &'a [FileType], id: &str) -> Option<&'a FileType> {
    types.iter().find(|file_type| file_type.id == id)
}

/// Other's ID as the list holds it (always, once `tidied`).
fn other(types: &[FileType]) -> &str {
    find(types, OTHER).map_or(OTHER, |other| other.id.as_str())
}

/// Mixed's ID as the list holds it.
fn mixed(types: &[FileType]) -> &str {
    find(types, MIXED).map_or(MIXED, |mixed| mixed.id.as_str())
}

/// A type's name by its ID: `None` for a type that isn't in the list (removed since).
pub fn type_name<'a>(types: &'a [FileType], id: &str) -> Option<&'a str> {
    find(types, id).map(|file_type| file_type.name.as_str())
}

/// What a download holds, as a type's ID (the Kind condition, `{kind}`):
/// - a torrent's or a file host's files, or a post's: among the files picked (every one while none is), leaving out
///   the types that don't decide (unless only those are there), the type holding at least half of the bytes, or of the
///   files when a size isn't known; Mixed when none does (`most_of`). One file is its own type;
/// - a post's file without a name: Videos for a video, else Images (Other when the type was removed);
/// - a video site's download: its preset's file (`preset_extension`), mp4 before its preset is known;
/// - Other when nothing is known yet.
pub fn content_type<'a>(
    types: &'a [FileType],
    video: &VideoInfo,
    preset: Option<&Preset>,
) -> &'a str {
    if video.files.is_some() {
        if video.shared_files.is_empty() {
            return type_of_file(types, &video.title);
        }
        let any_picked = video.shared_files.iter().any(|file| file.picked);
        return most_of(
            types,
            video
                .shared_files
                .iter()
                .filter(|file| file.picked || !any_picked)
                .map(|file| (type_of_file(types, &file.path), Some(file.size))),
        );
    }
    if let Some(post) = video.post {
        if video.post_files.is_empty() {
            let images = present_or_other(types, IMAGES);
            let videos = present_or_other(types, VIDEOS);
            let counted = [
                (images, post.images),
                (videos, post.videos),
                (other(types), post.others),
            ];
            return most_of(
                types,
                counted
                    .into_iter()
                    .flat_map(|(id, count)| std::iter::repeat_n((id, None), count as usize)),
            );
        }
        let any_picked = video.post_files.iter().any(|file| file.picked);
        return most_of(
            types,
            video
                .post_files
                .iter()
                .filter(|file| file.picked || !any_picked)
                .map(|file| {
                    let id = match &file.name {
                        Some(name) => type_of_file(types, name),
                        None if file.video => present_or_other(types, VIDEOS),
                        None => present_or_other(types, IMAGES),
                    };
                    (id, file.size)
                }),
        );
    }
    if video.site == crate::torrents::SITE {
        return other(types);
    }
    let extension = preset.map_or("mp4", |preset| preset_extension(preset.output));
    types
        .iter()
        .find(|file_type| file_type.extensions.iter().any(|held| held == extension))
        .map_or_else(|| other(types), |file_type| file_type.id.as_str())
}

/// The ID of a built-in type, or Other's when the person removed it.
fn present_or_other<'a>(types: &'a [FileType], id: &str) -> &'a str {
    find(types, id).map_or_else(|| other(types), |file_type| file_type.id.as_str())
}

/// The extension a preset's file gets: its container or audio format; as yt-dlp merges it (Original), mp4 for a
/// video and m4a for audio, the commonest.
pub fn preset_extension(output: PresetOutput) -> &'static str {
    match output {
        PresetOutput::Video { container, .. } => match container {
            VideoContainer::Mkv => "mkv",
            VideoContainer::Mp4 | VideoContainer::Original => "mp4",
        },
        PresetOutput::Audio { format } => match format {
            AudioFormat::Mp3 => "mp3",
            AudioFormat::M4a | AudioFormat::Original => "m4a",
            AudioFormat::Opus => "opus",
            AudioFormat::Flac => "flac",
        },
        PresetOutput::Ask => "mp4",
    }
}

/// The type of most of `files` (each a type's ID and its size, when known): leaving out those whose type doesn't decide
/// unless nothing else is there, the type holding at least half of their bytes (an empty file counting for one), or of
/// the files when a size isn't known, the one listed first on a tie; Mixed when none does, Other without files.
fn most_of<'a>(
    types: &'a [FileType],
    files: impl Iterator<Item = (&'a str, Option<u64>)>,
) -> &'a str {
    let files: Vec<(&str, Option<u64>)> = files.collect();
    if files.is_empty() {
        return other(types);
    }
    let decides = |id: &str| find(types, id).is_none_or(|file_type| file_type.decides_kind);
    let deciding: Vec<(&str, Option<u64>)> = files
        .iter()
        .copied()
        .filter(|(id, _)| decides(id))
        .collect();
    let counted = if deciding.is_empty() { files } else { deciding };
    let by_bytes = counted.iter().all(|(_, size)| size.is_some());
    let weight = |size: Option<u64>| {
        if by_bytes {
            size.unwrap_or(0).max(1)
        } else {
            1
        }
    };
    let total: u64 = counted.iter().map(|(_, size)| weight(*size)).sum();
    let mut best: Option<(&str, u64)> = None;
    for file_type in types {
        let held: u64 = counted
            .iter()
            .filter(|(id, _)| *id == file_type.id)
            .map(|(_, size)| weight(*size))
            .sum();
        if held > 0 && best.is_none_or(|(_, most)| held > most) {
            best = Some((&file_type.id, held));
        }
    }
    match best {
        Some((id, held)) if held * 2 >= total => id,
        _ => mixed(types),
    }
}

/// The file types as kept in `settings.json`, for the commands.
pub struct FileTypeManager {
    settings: Arc<SettingsStore>,
}

impl FileTypeManager {
    pub fn new(settings: Arc<SettingsStore>) -> Self {
        Self { settings }
    }

    pub fn list(&self) -> Vec<FileType> {
        self.settings.get().file_types.0
    }

    /// Replaces every type, in this order, tidied (`tidied`): each must have a name.
    pub fn save(&self, types: Vec<FileType>) -> Result<Vec<FileType>, FileTypeError> {
        let types = tidied(types);
        if let Some(index) = types.iter().position(|file_type| file_type.name.is_empty()) {
            return Err(FileTypeError::EmptyName {
                number: u32::try_from(index + 1).unwrap_or(u32::MAX),
            });
        }
        self.settings
            .update(|settings| settings.file_types = FileTypeList(types.clone()))?;
        Ok(types)
    }

    /// Puts the types every install starts with back.
    pub fn reset(&self) -> Result<Vec<FileType>, FileTypeError> {
        self.save(default_file_types())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata::{FileContents, PostContents, PostFile, SharedFile};
    use serde_json::Value;

    fn cases() -> Value {
        serde_json::from_str(DEFAULTS_JSON).unwrap()
    }

    /// A list of types the cases name ("comics", "withoutImages"), or the defaults.
    fn types_named(name: Option<&str>) -> Vec<FileType> {
        let mut types = default_file_types();
        match name {
            None => {}
            Some("comics") => {
                for file_type in &mut types {
                    file_type
                        .extensions
                        .retain(|extension| extension != "cbz" && extension != "cbr");
                }
                let mixed_at = types
                    .iter()
                    .position(|file_type| file_type.id == MIXED)
                    .unwrap();
                types.insert(
                    mixed_at,
                    FileType {
                        id: String::new(),
                        name: "Comics".to_owned(),
                        extensions: vec!["CBZ".to_owned(), ".cbr".to_owned()],
                        decides_kind: true,
                    },
                );
            }
            Some("withoutImages") => types.retain(|file_type| file_type.id != IMAGES),
            Some(other) => panic!("no type list {other}"),
        }
        tidied(types)
    }

    fn base_video() -> VideoInfo {
        serde_json::from_value(serde_json::json!({
            "site": "youtube", "siteName": "youtube.com", "videoId": "x", "url": "https://example.com/x",
            "title": "", "uploader": null, "account": null, "durationSeconds": null, "uploadDate": null,
            "thumbnailUrl": null, "bestHeight": null, "post": null, "files": null, "postFiles": [], "sharedFiles": [],
            "playlist": null, "tags": [], "pixiv": null, "fanbox": null, "links": [], "trackers": []
        }))
        .unwrap()
    }

    /// The download a kind case describes, with its preset's output for a video site's.
    fn subject_of(case: &Value) -> (VideoInfo, Option<PresetOutput>) {
        let mut video = base_video();
        video.title = case["title"].as_str().unwrap_or_default().to_owned();
        let source = case["source"].as_str().unwrap();
        if source == "torrent" {
            crate::torrents::SITE.clone_into(&mut video.site);
        }
        if source == "torrent" || source == "fileHost" {
            let files = case["files"].as_array().unwrap();
            video.shared_files = files
                .iter()
                .map(|file| SharedFile {
                    path: file[0].as_str().unwrap().to_owned(),
                    size: file[1].as_u64().unwrap(),
                    picked: file[2].as_bool().unwrap(),
                    thumbnail_url: None,
                })
                .collect();
            video.files = Some(FileContents {
                count: u32::try_from(files.len().max(1)).unwrap(),
                bytes: video.shared_files.iter().map(|file| file.size).sum(),
            });
        }
        if source == "post" {
            let counts = &case["counts"];
            let count = |name: &str| u32::try_from(counts[name].as_u64().unwrap_or(0)).unwrap();
            video.post = Some(PostContents {
                images: count("images"),
                videos: count("videos"),
                others: count("others"),
            });
            video.post_files = case["postFiles"]
                .as_array()
                .map(|files| {
                    files
                        .iter()
                        .enumerate()
                        .map(|(index, file)| PostFile {
                            number: u32::try_from(index + 1).unwrap(),
                            video: file["video"].as_bool().unwrap(),
                            thumbnail_url: None,
                            picked: file["picked"].as_bool().unwrap_or(true),
                            name: file["name"].as_str().map(str::to_owned),
                            size: file["size"].as_u64(),
                        })
                        .collect()
                })
                .unwrap_or_default();
        }
        let output =
            (source == "media").then(|| serde_json::from_value(case["output"].clone()).unwrap());
        (video, output)
    }

    #[test]
    fn the_defaults_are_tidy_and_end_with_mixed_and_other() {
        let types = default_file_types();
        assert_eq!(tidied(types.clone()), types);
        let ids: Vec<&str> = types
            .iter()
            .map(|file_type| file_type.id.as_str())
            .collect();
        assert_eq!(
            ids,
            [
                "videos",
                "images",
                "audio",
                "archives",
                "discImages",
                "documents",
                "programs",
                "subtitles",
                "mixed",
                "other"
            ]
        );
        assert!(
            !types
                .iter()
                .find(|file_type| file_type.id == "subtitles")
                .unwrap()
                .decides_kind
        );
    }

    #[test]
    fn a_file_is_the_type_of_its_extension() {
        let types = default_file_types();
        for case in cases()["fileCases"].as_array().unwrap() {
            let path = case["path"].as_str().unwrap();
            assert_eq!(
                type_of_file(&types, path),
                case["expect"].as_str().unwrap(),
                "{path}"
            );
        }
    }

    #[test]
    fn a_download_is_the_type_of_most_of_its_files() {
        for case in cases()["kindCases"].as_array().unwrap() {
            let types = types_named(case["types"].as_str());
            let (video, output) = subject_of(case);
            let preset = output.map(|output| Preset {
                output,
                ..crate::presets::built_in_presets().remove(0)
            });
            assert_eq!(
                content_type(&types, &video, preset.as_ref()),
                case["expect"].as_str().unwrap(),
                "{}",
                case["about"]
            );
        }
    }

    #[test]
    fn tidying_gives_ids_moves_nothing_and_keeps_mixed_and_other() {
        let types = tidied(vec![
            FileType {
                id: "custom-4".to_owned(),
                name: " Comics ".to_owned(),
                extensions: vec![".CBZ".to_owned(), "cbz".to_owned(), " ".to_owned()],
                decides_kind: true,
            },
            FileType {
                id: String::new(),
                name: "Books".to_owned(),
                extensions: vec!["cbz".to_owned(), "epub".to_owned()],
                decides_kind: true,
            },
            FileType {
                id: "videos".to_owned(),
                name: String::new(),
                extensions: vec!["mp4".to_owned()],
                decides_kind: true,
            },
            FileType {
                id: "videos".to_owned(),
                name: "Again".to_owned(),
                extensions: vec!["mkv".to_owned()],
                decides_kind: true,
            },
            FileType {
                id: "other".to_owned(),
                name: "Rest".to_owned(),
                extensions: vec!["dat".to_owned()],
                decides_kind: false,
            },
        ]);
        let shown: Vec<(&str, &str, Vec<&str>, bool)> = types
            .iter()
            .map(|file_type| {
                (
                    file_type.id.as_str(),
                    file_type.name.as_str(),
                    file_type.extensions.iter().map(String::as_str).collect(),
                    file_type.decides_kind,
                )
            })
            .collect();
        assert_eq!(
            shown,
            [
                ("custom-4", "Comics", vec!["cbz"], true),
                ("custom-5", "Books", vec!["epub"], true),
                ("videos", "Videos", vec!["mp4"], true),
                ("other", "Rest", vec![], true),
                ("mixed", "Mixed", vec![], true),
            ]
        );
    }

    #[test]
    fn saving_refuses_a_type_without_a_name_and_reset_brings_the_defaults_back() {
        let folder = tempfile::tempdir().unwrap();
        let store = Arc::new(SettingsStore::open(folder.path().join("settings.json")).unwrap());
        let manager = FileTypeManager::new(Arc::clone(&store));
        assert_eq!(manager.list(), default_file_types());
        let mut types = default_file_types();
        types.insert(
            0,
            FileType {
                id: String::new(),
                name: " ".to_owned(),
                extensions: Vec::new(),
                decides_kind: true,
            },
        );
        assert_eq!(
            manager.save(types),
            Err(FileTypeError::EmptyName { number: 1 })
        );
        let mut types = default_file_types();
        types.retain(|file_type| file_type.id != IMAGES);
        let saved = manager.save(types).unwrap();
        assert!(saved.iter().all(|file_type| file_type.id != IMAGES));
        let reopened = SettingsStore::open(folder.path().join("settings.json")).unwrap();
        assert_eq!(reopened.get().file_types.0, saved);
        assert_eq!(manager.reset().unwrap(), default_file_types());
    }

    #[test]
    fn takes_off_a_known_extension() {
        let types = default_file_types();
        assert_eq!(
            without_extension(&types, "PoppaChan - Shiori.zip"),
            "PoppaChan - Shiori"
        );
        assert_eq!(without_extension(&types, "Album.7z.001"), "Album");
        assert_eq!(without_extension(&types, "Album.part2.rar"), "Album");
        assert_eq!(without_extension(&types, "Album.r00"), "Album");
        assert_eq!(without_extension(&types, "Movie.MKV"), "Movie");
        assert_eq!(
            without_extension(&types, "Vol. 2.5"),
            "Vol. 2.5",
            "an ending no type knows stays"
        );
        assert_eq!(
            without_extension(&types, "Show.S01.1080p"),
            "Show.S01.1080p"
        );
        assert_eq!(without_extension(&types, ".zip"), ".zip");
        assert_eq!(without_extension(&types, "No Extension"), "No Extension");
    }
}
