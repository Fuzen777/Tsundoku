//! The Rules editor's examples from the history (TSUN-103): the newest downloads the rule being edited matches, each
//! with the folder and file name the rule would give it, so its placeholders show with real values.
//!
//! The history keeps less than a download had when it was read (`history::newest_downloads`): no handle, playlist or
//! Pixiv details. Since 0.2.173 (TSUN-104) it keeps what the rules matched on besides (`history::RuleDetails`: the
//! size, the page, whether the browser gave it, the trackers and the tags), but not for every older download. One
//! missing a value a condition looks at is skipped rather than guessed, and counted (`RuleExamples::unchecked`); an
//! Uploader condition matches the uploader's name only, and `{account}` is that name. Rules are as the queue applies
//! them: the folder is `destination`'s with the rule picked, so its conditional folders, Missing Values and `{1}` to
//! `{9}` apply, and what it leaves unset goes to the other rules.

use std::collections::HashSet;
use std::path::Path;

use serde::Serialize;
use ts_rs::TS;

use crate::database::Database;
use crate::history::{self, ExampleDownload, HistoryError};
use crate::metadata::{DirectDetails, VideoInfo};
use crate::post_names;
use crate::presets::Preset;
use crate::settings::Settings;

use super::{
    ConditionJoin, FolderRule, RuleCondition, RuleField, RuleSubject, destination, file_host,
    file_name, site_name,
};

/// How many of the history's newest downloads are looked at.
pub const NEWEST_DOWNLOADS: u32 = 3000;

/// The most examples given.
pub const MOST_EXAMPLES: usize = 5;

/// The ID a rule not saved yet takes while its examples are worked out, so it can be picked.
const UNSAVED_RULE_ID: &str = "rule-examples-unsaved";

/// The fields whose value the history keeps only for some downloads (`history::RuleDetails`): the Browser source
/// among the Source condition's.
const SOMETIMES_KEPT_FIELDS: [RuleField; 5] = [
    RuleField::Tags,
    RuleField::Tracker,
    RuleField::Page,
    RuleField::Size,
    RuleField::Source,
];

/// The placeholders whose value the history doesn't keep (the playlist, Pixiv's details), as written in the editor:
/// an example shows their stand-in or leaves them out.
const UNKEPT_PLACEHOLDERS: [&str; 5] = ["playlist", "ai", "rating", "workType", "series"];

/// The placeholders of the tags, whose value the history keeps for downloads since 0.2.173.
const TAG_PLACEHOLDERS: [&str; 4] = ["tags", "tagsJa", "tagsEn", "tagsBoth"];

/// The tracker's placeholder, whose value the history keeps for torrents since 0.2.173, or while still in Torrents.
const TRACKER_PLACEHOLDER: &str = "tracker";

/// What the history says of a rule being edited.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RuleExamples {
    /// At most `MOST_EXAMPLES` downloads the rule matches, the newest first, those that go to different folders
    /// before the others.
    pub examples: Vec<RuleExample>,
    /// How many of the downloads checked the rule matches.
    pub matched: u32,
    /// How many downloads were looked at: the history's newest, at most `NEWEST_DOWNLOADS`.
    pub looked_at: u32,
    /// How many of those couldn't be checked: a condition looks at a value the history didn't keep for them, such as
    /// a download's size from before 0.2.173. The others were checked.
    pub unchecked: u32,
    /// The fields whose value those downloads lack, each once, in the conditions' order.
    pub unchecked_fields: Vec<RuleField>,
    /// The placeholders in its folders and file name whose value the history doesn't keep, as written there
    /// ("{playlist}"), each once: the examples show them without a value. The tags' and the tracker's are among them
    /// when an example shown has no value kept for them.
    pub unknown_placeholders: Vec<String>,
}

/// One download from the history, with what the rule would make of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RuleExample {
    pub title: String,
    /// Its site, as `{site}` gives it.
    pub site: String,
    /// Where it would go.
    pub folder: String,
    /// What its file would be named, with its extension: the rule's file name (else Settings') for a post or a file
    /// host's link of one file, the name it has for a video, which its preset names. `None` for a torrent and a shared
    /// folder, whose files keep their own names.
    pub file_name: Option<String>,
}

/// The examples for `draft`, the rule as it's being edited, among `settings`' rules (where it replaces the rule with its
/// ID, if saved).
pub fn examples(
    database: &Database,
    settings: &Settings,
    draft: &FolderRule,
) -> Result<RuleExamples, HistoryError> {
    let draft = draft.clone().with_kinds_split();
    let placeholders = placeholders_in(&draft);
    let downloads = history::newest_downloads(database, NEWEST_DOWNLOADS)?;
    let (rules, draft_id) = rules_with(&settings.rules.list, draft);
    let draft = rules
        .iter()
        .find(|rule| rule.id == draft_id)
        .expect("the draft is in the list");
    let needed = needed_conditions(draft);
    let download_folder = settings.downloads.resolved_folder();
    let long_paths = crate::system::long_paths_enabled();
    let mut found: Vec<Found> = Vec::new();
    let mut unchecked = 0_u32;
    let mut unchecked_fields: Vec<RuleField> = Vec::new();
    for download in &downloads {
        let past = Past::of(download);
        let subject = RuleSubject {
            video: &past.video,
            preset: preset_of(download, &settings.presets.list),
            file_types: &settings.file_types.0,
            known_size: download.rule_details.size,
        };
        let missing: Vec<RuleField> = needed
            .iter()
            .filter(|condition| !past.knows(condition, &subject))
            .map(|condition| condition.field)
            .collect();
        if !missing.is_empty() {
            if !surely_fails(draft, &subject, &past) {
                unchecked += 1;
                for field in missing {
                    if !unchecked_fields.contains(&field) {
                        unchecked_fields.push(field);
                    }
                }
            }
            continue;
        }
        if !draft.matches(&subject) {
            continue;
        }
        let folder = destination(&rules, &subject, Some(&draft_id), &download_folder).folder;
        found.push(Found {
            example: RuleExample {
                title: past.video.title.clone(),
                site: site_name(&past.video),
                file_name: example_file_name(
                    &past.video,
                    &download.file_path,
                    file_name(&rules, &subject, Some(&draft_id)),
                    &settings.downloads.post_file_name,
                    (Path::new(&folder), long_paths),
                ),
                folder,
            },
            tags_known: download.rule_details.tags.is_some(),
            trackers_known: download.rule_details.trackers.is_some(),
        });
    }
    unchecked_fields.sort_by_key(|field| needed.iter().position(|need| need.field == *field));
    let matched = u32::try_from(found.len()).unwrap_or(u32::MAX);
    let shown = varied(found);
    let unknown_placeholders = placeholders
        .into_iter()
        .filter(|placeholder| {
            let name = &placeholder[1..placeholder.len() - 1];
            if TAG_PLACEHOLDERS.contains(&name) {
                shown.iter().any(|found| !found.tags_known)
            } else if name == TRACKER_PLACEHOLDER {
                shown.iter().any(|found| !found.trackers_known)
            } else {
                true
            }
        })
        .collect();
    Ok(RuleExamples {
        examples: shown.into_iter().map(|found| found.example).collect(),
        matched,
        looked_at: u32::try_from(downloads.len()).unwrap_or(u32::MAX),
        unchecked,
        unchecked_fields,
        unknown_placeholders,
    })
}

/// An example found, with whether the history kept the values of its tags' and tracker's placeholders.
struct Found {
    example: RuleExample,
    tags_known: bool,
    trackers_known: bool,
}

/// A download from the history as its rules saw it: its video with what `history::RuleDetails` kept put back.
pub struct Past {
    pub video: VideoInfo,
    pub size_known: bool,
    pub page_known: bool,
    pub tags_known: bool,
    pub trackers_known: bool,
    /// The video as if the browser gave it, when it isn't known whether it did: a Source condition that comes out the
    /// same either way is known, since that only tells the Browser source from a file host's.
    pub as_if_from_browser: Option<VideoInfo>,
}

impl Past {
    pub fn of(download: &ExampleDownload) -> Self {
        let details = &download.rule_details;
        let mut video = download.video.clone();
        // A file host's link is never a direct file, kept or not.
        let host = file_host(&video).is_some();
        let page = details.page.clone().or(host.then_some(None));
        let from_browser = details.from_browser.or(host.then_some(false));
        if let Some(tags) = &details.tags {
            video.tags.clone_from(tags);
        }
        if let Some(trackers) = &details.trackers {
            video.trackers.clone_from(trackers);
        }
        let browser = from_browser == Some(true);
        if browser || matches!(page, Some(Some(_))) {
            video.direct = Some(DirectDetails {
                from_browser: browser,
                page: page.clone().flatten(),
                size_unknown: details.size == Some(None),
                store_id: None,
                ..DirectDetails::default()
            });
        }
        let as_if_from_browser = from_browser.is_none().then(|| VideoInfo {
            direct: Some(DirectDetails {
                from_browser: true,
                page: None,
                size_unknown: false,
                store_id: None,
                ..DirectDetails::default()
            }),
            ..video.clone()
        });
        Self {
            video,
            size_known: details.size.is_some(),
            page_known: page.is_some(),
            as_if_from_browser,
            tags_known: details.tags.is_some(),
            trackers_known: details.trackers.is_some(),
        }
    }

    /// Whether the history kept what `condition` needs to be checked against `subject`, the download.
    fn knows(&self, condition: &RuleCondition, subject: &RuleSubject<'_>) -> bool {
        match condition.field {
            RuleField::Tags => self.tags_known,
            RuleField::Tracker => self.trackers_known,
            RuleField::Page => self.page_known,
            RuleField::Size => self.size_known,
            RuleField::Source => self.as_if_from_browser.as_ref().is_none_or(|browser| {
                let from_browser = RuleSubject {
                    video: browser,
                    preset: subject.preset,
                    file_types: subject.file_types,
                    known_size: subject.known_size,
                };
                condition.matches(subject) == condition.matches(&from_browser)
            }),
            _ => true,
        }
    }
}

/// Whether the rule can't match `subject`, whatever the values the history didn't keep for it: a group of its
/// conditions joined by OR (as `conditions_match` groups them) looks only at kept values, and none of them matches. So a
/// rule for browser downloads under 5 MB needs no size to leave a post out.
fn surely_fails(rule: &FolderRule, subject: &RuleSubject<'_>, past: &Past) -> bool {
    let mut groups: Vec<Vec<&RuleCondition>> = Vec::new();
    for (index, condition) in rule.conditions.iter().enumerate() {
        if index == 0 || condition.join == ConditionJoin::All {
            groups.push(Vec::new());
        }
        if let Some(group) = groups.last_mut() {
            group.push(condition);
        }
    }
    groups.iter().any(|group| {
        group
            .iter()
            .all(|condition| past.knows(condition, subject) && !condition.matches(subject))
    })
}

/// The rule's conditions, and its conditional folders', on a field of `SOMETIMES_KEPT_FIELDS`, in order.
fn needed_conditions(rule: &FolderRule) -> Vec<&RuleCondition> {
    let conditions = rule.conditions.iter().chain(
        rule.folder_overrides
            .iter()
            .flat_map(|branch| branch.conditions.iter()),
    );
    conditions
        .filter(|condition| SOMETIMES_KEPT_FIELDS.contains(&condition.field))
        .collect()
}

/// The placeholders whose value the history may lack (`UNKEPT_PLACEHOLDERS`, the tags', the tracker's) in the rule's
/// folder, its conditional folders and its file name, each once, in the order met, named as those lists write them
/// whatever the case they're written in.
fn placeholders_in(rule: &FolderRule) -> Vec<String> {
    let texts = std::iter::once(rule.folder.as_str())
        .chain(
            rule.folder_overrides
                .iter()
                .map(|branch| branch.folder.as_str()),
        )
        .chain(std::iter::once(rule.file_name.as_str()));
    let mut found = Vec::new();
    for text in texts {
        for piece in text.split('{').skip(1) {
            let Some((name, _)) = piece.split_once('}') else {
                continue;
            };
            if let Some(&known) = UNKEPT_PLACEHOLDERS
                .iter()
                .chain(&TAG_PLACEHOLDERS)
                .chain(std::iter::once(&TRACKER_PLACEHOLDER))
                .find(|unkept| unkept.eq_ignore_ascii_case(name.trim()))
            {
                let written = format!("{{{known}}}");
                if !found.contains(&written) {
                    found.push(written);
                }
            }
        }
    }
    found
}

/// The saved rules with `draft` in place of the one with its ID, or after them when it's not saved yet (with an ID of
/// its own), and the ID it has in the list.
fn rules_with(saved: &[FolderRule], mut draft: FolderRule) -> (Vec<FolderRule>, String) {
    let mut rules = saved.to_vec();
    if draft.id.is_empty() {
        draft.id = UNSAVED_RULE_ID.to_owned();
    }
    let id = draft.id.clone();
    match rules.iter_mut().find(|rule| rule.id == id) {
        Some(saved) => *saved = draft,
        None => rules.push(draft),
    }
    (rules, id)
}

/// The preset a video was downloaded with, found by the name the history keeps (or its ID), while it still exists. A
/// post, a file host's files and a torrent have none.
pub fn preset_of<'a>(download: &ExampleDownload, presets: &'a [Preset]) -> Option<&'a Preset> {
    let video = &download.video;
    if video.post.is_some() || video.files.is_some() || video.site == crate::torrents::SITE {
        return None;
    }
    presets
        .iter()
        .find(|preset| preset.name == download.preset || preset.id == download.preset)
}

/// What the file of `video` (the history's at `file_path`) would be named (`RuleExample::file_name`), from what the
/// rules give a post or a file host's link of one file (`rule_name`, from `file_name`); a post's tag lists fit the path
/// in its folder (`post_names::name_room`, with Windows' long paths on or not).
fn example_file_name(
    video: &VideoInfo,
    file_path: &str,
    rule_name: Option<String>,
    settings_post_name: &str,
    (folder, long_paths): (&Path, bool),
) -> Option<String> {
    let path = Path::new(file_path);
    let own_name = || {
        path.file_name()
            .map(|name| name.to_string_lossy().into_owned())
    };
    // A shared file keeps the extension of its name in the share (`file_runner::destination_of`), which is its title:
    // the history's file may be what its archive held, once unpacked.
    let extension = if video.files.is_some() {
        Path::new(&video.title).extension().or(path.extension())
    } else {
        path.extension()
    };
    let with_extension = |stem: String| match extension {
        Some(extension) => format!("{stem}.{}", extension.to_string_lossy()),
        None => stem,
    };
    if video.site == crate::torrents::SITE {
        None
    } else if video.post.is_some() {
        let template = rule_name.unwrap_or_else(|| settings_post_name.to_owned());
        let dotted = extension.map(|extension| format!(".{}", extension.to_string_lossy()));
        let room = post_names::name_room(folder, dotted.as_deref(), long_paths);
        Some(with_extension(post_names::example_post_file_name(
            &template, video, room,
        )))
    } else if let Some(files) = video.files {
        if files.count != 1 {
            return None;
        }
        rule_name.map(with_extension).or_else(own_name)
    } else {
        own_name()
    }
}

/// At most `MOST_EXAMPLES` of `found`, in its order: those whose folder no example before has first, then the others.
fn varied(found: Vec<Found>) -> Vec<Found> {
    let mut folders = HashSet::new();
    let (mut first, mut then): (Vec<_>, Vec<_>) = found
        .into_iter()
        .enumerate()
        .partition(|(_, found)| folders.insert(found.example.folder.to_lowercase()));
    first.truncate(MOST_EXAMPLES);
    then.truncate(MOST_EXAMPLES - first.len());
    first.append(&mut then);
    first.sort_by_key(|(index, _)| *index);
    first.into_iter().map(|(_, example)| example).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::{FolderOverride, MissingValues, RuleOperator};

    /// A download recorded at `at` (seconds since 1970).
    struct Recorded<'a> {
        site: &'a str,
        id: &'a str,
        url: &'a str,
        title: &'a str,
        uploader: Option<&'a str>,
        upload_date: Option<&'a str>,
        /// `(images, videos)` for a post.
        post: Option<(u32, u32)>,
        /// How many files, for a file host's link.
        files: Option<i64>,
        preset: &'a str,
        file_path: &'a str,
        at: i64,
        kind: &'a str,
        /// `downloads.rule_details`, as JSON.
        rule_details: Option<&'a str>,
    }

    impl Default for Recorded<'_> {
        fn default() -> Self {
            Self {
                site: "youtube",
                id: "id",
                url: "https://www.youtube.com/watch?v=id",
                title: "A Title",
                uploader: Some("Someone"),
                upload_date: Some("2026-11-04"),
                post: None,
                files: None,
                preset: "Best Video",
                file_path: r"D:\Videos\A Title.mp4",
                at: 1,
                kind: "video",
                rule_details: None,
            }
        }
    }

    fn record(database: &Database, download: Recorded<'_>) {
        let connection = database.lock();
        connection
            .execute(
                "INSERT INTO videos (site, site_name, video_id, url, title, uploader, upload_date,
                    first_downloaded_at, post_images, post_videos, file_count, file_bytes)
                 VALUES (?1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                rusqlite::params![
                    download.site,
                    download.id,
                    download.url,
                    download.title,
                    download.uploader,
                    download.upload_date,
                    download.at,
                    download.post.map(|(images, _)| images),
                    download.post.map(|(_, videos)| videos),
                    download.files,
                    download.files.map(|_| 1000),
                ],
            )
            .unwrap();
        let video = connection.last_insert_rowid();
        connection
            .execute(
                "INSERT INTO downloads (video, preset, file_path, downloaded_at, kind, rule_details)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                rusqlite::params![
                    video,
                    download.preset,
                    download.file_path,
                    download.at,
                    download.kind,
                    download.rule_details
                ],
            )
            .unwrap();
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

    fn rule(conditions: Vec<RuleCondition>, folder: &str) -> FolderRule {
        FolderRule {
            id: String::new(),
            name: String::new(),
            enabled: true,
            manual: false,
            conditions,
            join: ConditionJoin::All,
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
        }
    }

    fn settings() -> Settings {
        let mut settings = Settings::default();
        settings.downloads.folder = Some(r"D:\Downloads".to_owned());
        settings
    }

    #[test]
    fn gives_the_newest_matching_downloads_with_their_folder_filled_in() {
        let database = Database::open_in_memory().unwrap();
        record(
            &database,
            Recorded {
                id: "a",
                title: "Older",
                uploader: Some("natgeo"),
                at: 1,
                ..Recorded::default()
            },
        );
        record(
            &database,
            Recorded {
                id: "b",
                title: "Newer",
                uploader: Some("natgeo"),
                at: 2,
                ..Recorded::default()
            },
        );
        record(
            &database,
            Recorded {
                site: "vimeo",
                id: "c",
                url: "https://vimeo.com/1",
                title: "Elsewhere",
                at: 3,
                ..Recorded::default()
            },
        );
        let draft = rule(
            vec![condition(RuleField::Site, RuleOperator::Is, "YouTube")],
            r"Videos\{site}\{uploader}\{title}",
        );

        let found = examples(&database, &settings(), &draft).unwrap();
        assert_eq!(found.matched, 2);
        assert_eq!(found.looked_at, 3);
        assert!(found.unchecked_fields.is_empty());
        let folders: Vec<&str> = found
            .examples
            .iter()
            .map(|example| example.folder.as_str())
            .collect();
        assert_eq!(
            folders,
            [
                r"D:\Downloads\Videos\YouTube\natgeo\Newer",
                r"D:\Downloads\Videos\YouTube\natgeo\Older"
            ],
            "newest first, inside the download folder"
        );
        assert_eq!(found.examples[0].site, "YouTube");
        assert_eq!(
            found.examples[0].file_name.as_deref(),
            Some("A Title.mp4"),
            "a video keeps the name its preset gave it"
        );
    }

    #[test]
    fn honours_missing_values_conditional_folders_and_captured_groups() {
        let database = Database::open_in_memory().unwrap();
        record(
            &database,
            Recorded {
                id: "a",
                title: "Episode 12 - Pilot",
                uploader: None,
                ..Recorded::default()
            },
        );
        let mut draft = rule(
            vec![condition(
                RuleField::Title,
                RuleOperator::Matches,
                r"Episode (\d+)",
            )],
            r"Shows\{uploader}\{1}",
        );
        draft.missing_values = MissingValues::LeaveOut;
        let found = examples(&database, &settings(), &draft).unwrap();
        assert_eq!(
            found.examples[0].folder, r"D:\Downloads\Shows\12",
            "the missing uploader left out, the group filled in"
        );

        draft.folder_overrides = vec![FolderOverride {
            conditions: vec![condition(RuleField::Title, RuleOperator::Contains, "Pilot")],
            folder: "Pilots".to_owned(),
        }];
        let found = examples(&database, &settings(), &draft).unwrap();
        assert_eq!(
            found.examples[0].folder, r"D:\Downloads\Shows\12\Pilots",
            "the conditional folder inside the rule's"
        );
    }

    #[test]
    fn names_a_posts_first_file_by_the_rule_else_by_settings() {
        let database = Database::open_in_memory().unwrap();
        record(
            &database,
            Recorded {
                site: "instagram",
                id: "DfPQ",
                url: "https://www.instagram.com/p/DfPQ/",
                uploader: Some("natgeo"),
                post: Some((3, 0)),
                preset: "Post",
                file_path: r"D:\Posts\natgeo 2026-11-04 DfPQ 1.jpg",
                ..Recorded::default()
            },
        );
        let mut draft = rule(
            vec![condition(RuleField::Site, RuleOperator::Is, "Instagram")],
            r"{site}\{account}",
        );
        let found = examples(&database, &settings(), &draft).unwrap();
        assert_eq!(found.examples[0].folder, r"D:\Downloads\Instagram\natgeo");
        assert_eq!(
            found.examples[0].file_name.as_deref(),
            Some("natgeo 2026-11-04 DfPQ 1.jpg"),
            "Settings' name, filled in"
        );

        draft.file_name = "{site} {post} {numberIfMany}".to_owned();
        let found = examples(&database, &settings(), &draft).unwrap();
        assert_eq!(
            found.examples[0].file_name.as_deref(),
            Some("Instagram DfPQ 1.jpg"),
            "the rule's name, with the number of a post of several files"
        );
    }

    #[test]
    fn names_a_file_hosts_single_file_by_the_rule_and_leaves_a_folders_files_alone() {
        let database = Database::open_in_memory().unwrap();
        record(
            &database,
            Recorded {
                site: "mega",
                id: "one",
                url: "https://mega.nz/file/one#key",
                title: "Report.zip",
                uploader: None,
                upload_date: None,
                files: Some(1),
                preset: "Files",
                file_path: r"D:\Files\Report\page 1.pdf",
                at: 2,
                ..Recorded::default()
            },
        );
        record(
            &database,
            Recorded {
                site: "mega",
                id: "many",
                url: "https://mega.nz/folder/many#key",
                title: "Folder",
                files: Some(4),
                preset: "Files",
                file_path: r"D:\Files\Folder\a.txt",
                at: 1,
                ..Recorded::default()
            },
        );
        let mut draft = rule(
            vec![condition(RuleField::Site, RuleOperator::Is, "MEGA")],
            "{site}",
        );
        draft.file_name = "{site} {post}".to_owned();
        let found = examples(&database, &settings(), &draft).unwrap();
        let names: Vec<Option<&str>> = found
            .examples
            .iter()
            .map(|example| example.file_name.as_deref())
            .collect();
        assert_eq!(
            names,
            [Some("MEGA one.zip"), None],
            "the shared file's extension, not that of what it unpacked to"
        );
    }

    #[test]
    fn skips_and_counts_downloads_missing_a_value_a_condition_needs() {
        let database = Database::open_in_memory().unwrap();
        record(
            &database,
            Recorded {
                id: "old",
                title: "Before Tags Were Kept",
                at: 1,
                ..Recorded::default()
            },
        );
        record(
            &database,
            Recorded {
                id: "cats",
                title: "Cats",
                at: 2,
                rule_details: Some(r#"{"tags": [{"name": "cats"}]}"#),
                ..Recorded::default()
            },
        );
        record(
            &database,
            Recorded {
                id: "dogs",
                title: "Dogs",
                at: 3,
                rule_details: Some(r#"{"tags": [{"name": "dogs"}]}"#),
                ..Recorded::default()
            },
        );
        let draft = rule(
            vec![
                condition(RuleField::Site, RuleOperator::Is, "YouTube"),
                condition(RuleField::Tags, RuleOperator::Is, "cats"),
            ],
            r"Cats\{tags}",
        );
        let found = examples(&database, &settings(), &draft).unwrap();
        assert_eq!(found.looked_at, 3);
        assert_eq!(found.unchecked, 1, "the download from before isn't guessed");
        assert_eq!(found.unchecked_fields, [RuleField::Tags]);
        assert_eq!(found.matched, 1);
        assert_eq!(found.examples[0].folder, r"D:\Downloads\Cats\cats");
        assert!(
            found.unknown_placeholders.is_empty(),
            "the example shown has its tags kept"
        );
    }

    #[test]
    fn matches_a_torrents_kept_trackers_and_size() {
        let database = Database::open_in_memory().unwrap();
        let torrent = |id, title, at, details| Recorded {
            site: crate::torrents::SITE,
            id,
            url: "magnet:?xt=urn:btih:a",
            title,
            uploader: None,
            upload_date: None,
            files: Some(1),
            preset: "",
            file_path: r"D:\Torrents\file.zip",
            at,
            kind: "torrent",
            rule_details: Some(details),
            ..Recorded::default()
        };
        record(
            &database,
            torrent(
                "big",
                "Big",
                1,
                r#"{"size": 3000000000, "trackers": ["https://ehtracker.org/1/announce"]}"#,
            ),
        );
        record(
            &database,
            torrent(
                "small",
                "Small",
                2,
                r#"{"size": 1000, "trackers": ["https://ehtracker.org/1/announce"]}"#,
            ),
        );
        record(
            &database,
            torrent(
                "elsewhere",
                "Elsewhere",
                3,
                r#"{"size": 1000, "trackers": ["udp://tracker.example.org:80"]}"#,
            ),
        );
        record(
            &database,
            torrent("gone", "Left Torrents", 4, r#"{"size": 1000}"#),
        );
        let mut draft = rule(
            vec![condition(
                RuleField::Tracker,
                RuleOperator::Contains,
                "ehtracker",
            )],
            r"EH\{tracker}",
        );
        let found = examples(&database, &settings(), &draft).unwrap();
        let titles: Vec<&str> = found
            .examples
            .iter()
            .map(|example| example.title.as_str())
            .collect();
        assert_eq!(titles, ["Small", "Big"]);
        assert_eq!((found.unchecked, found.matched), (1, 2));
        assert_eq!(found.unchecked_fields, [RuleField::Tracker]);
        assert_eq!(found.examples[0].folder, r"D:\Downloads\EH\ehtracker.org");

        draft
            .conditions
            .push(condition(RuleField::Size, RuleOperator::Under, "1 GB"));
        let found = examples(&database, &settings(), &draft).unwrap();
        let titles: Vec<&str> = found
            .examples
            .iter()
            .map(|example| example.title.as_str())
            .collect();
        assert_eq!(titles, ["Small"], "the size kept, not worked out again");
    }

    #[test]
    fn tells_browser_downloads_by_what_was_kept() {
        let database = Database::open_in_memory().unwrap();
        let direct = |id, title, at, details| Recorded {
            site: "example.com",
            id,
            url: "https://example.com/file.pdf",
            title,
            uploader: None,
            upload_date: None,
            files: Some(1),
            preset: "",
            file_path: r"D:\Files\file.pdf",
            at,
            kind: "file",
            rule_details: details,
            ..Recorded::default()
        };
        record(
            &database,
            direct(
                "small",
                "Small.pdf",
                1,
                Some(r#"{"size": 1000, "page": "https://example.com/", "fromBrowser": true}"#),
            ),
        );
        record(
            &database,
            direct(
                "pasted",
                "Pasted.pdf",
                2,
                Some(r#"{"size": 1000, "page": null, "fromBrowser": false}"#),
            ),
        );
        record(&database, direct("old", "Old.pdf", 3, None));
        record(
            &database,
            Recorded {
                site: "mega",
                id: "host",
                url: "https://mega.nz/file/host#key",
                title: "Host.zip",
                files: Some(1),
                preset: "Files",
                kind: "file",
                at: 4,
                ..Recorded::default()
            },
        );
        let draft = crate::rules::small_browser_downloads_rule();
        let found = examples(&database, &settings(), &draft).unwrap();
        let titles: Vec<&str> = found
            .examples
            .iter()
            .map(|example| example.title.as_str())
            .collect();
        assert_eq!(titles, ["Small.pdf"]);
        assert_eq!(
            found.unchecked, 1,
            "the old direct file; the file host's link isn't from the browser, whatever its size"
        );
        assert_eq!(found.unchecked_fields, [RuleField::Source, RuleField::Size]);

        let torrents = rule(
            vec![
                condition(RuleField::Source, RuleOperator::Is, "torrent"),
                condition(RuleField::Size, RuleOperator::Over, "10 GB"),
            ],
            "Torrents",
        );
        let found = examples(&database, &settings(), &torrents).unwrap();
        assert_eq!(
            found.unchecked, 0,
            "an old direct file is no torrent, whether or not the browser gave it"
        );

        let page = rule(
            vec![condition(
                RuleField::Page,
                RuleOperator::Contains,
                "example.com",
            )],
            "{site}",
        );
        let found = examples(&database, &settings(), &page).unwrap();
        assert_eq!(found.matched, 1);
        assert_eq!(
            found.unchecked, 1,
            "the old direct file, while a file host's link has no page, kept or not"
        );
    }

    #[test]
    fn names_a_pixiv_post_by_its_kept_english_tags_as_a_real_download_is() {
        let database = Database::open_in_memory().unwrap();
        let pixiv = |id, at, details| Recorded {
            site: "pixiv",
            id,
            url: "https://www.pixiv.net/artworks/1",
            uploader: Some("Mobius"),
            post: Some((3, 0)),
            preset: "",
            file_path: r"D:\Pixiv\1.jpg",
            kind: "post",
            at,
            rule_details: details,
            ..Recorded::default()
        };
        record(
            &database,
            pixiv(
                "141256712",
                2,
                Some(r#"{"tags": [{"name": "原神", "english": "Genshin Impact"}]}"#),
            ),
        );
        record(&database, pixiv("139556608", 1, None));
        let mut draft = rule(
            vec![condition(RuleField::Site, RuleOperator::Is, "pixiv")],
            r"Pixiv\{uploader}\{id}",
        );
        draft.file_name = "{tagsEn} {numberIfMany}".to_owned();
        let names = |draft: &FolderRule| {
            examples(&database, &settings(), draft)
                .unwrap()
                .examples
                .into_iter()
                .map(|example| example.file_name.unwrap_or_default())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names(&draft),
            ["Genshin Impact 1.jpg", "1.jpg"],
            "a folder per post needs no ID in the name; the older post's tags weren't kept"
        );
        draft.folder = r"Pixiv\{uploader}".to_owned();
        assert_eq!(
            names(&draft),
            ["Genshin Impact 1 141256712.jpg", "1 139556608.jpg"],
            "the ID added after the name, as for a real download, to keep the posts' files apart"
        );
        let found = examples(&database, &settings(), &draft).unwrap();
        assert_eq!(found.unknown_placeholders, ["{tagsEn}"]);
    }

    #[test]
    fn names_the_placeholders_the_history_has_no_value_for() {
        let database = Database::open_in_memory().unwrap();
        record(&database, Recorded::default());
        let mut draft = rule(
            vec![condition(RuleField::Site, RuleOperator::Is, "YouTube")],
            r"{site}\{TAGSEN}\{uploader}",
        );
        draft.file_name = "{tagsEn} {rating} {tagsen} {playlist}".to_owned();
        let found = examples(&database, &settings(), &draft).unwrap();
        assert_eq!(
            found.unknown_placeholders,
            ["{tagsEn}", "{rating}", "{playlist}"],
            "the tags weren't kept for the example shown"
        );
        assert_eq!(
            found.examples[0].folder,
            r"D:\Downloads\YouTube\No Tags\Someone"
        );
    }

    #[test]
    fn replaces_the_saved_rule_and_shows_different_folders_first() {
        let database = Database::open_in_memory().unwrap();
        for (index, uploader) in ["a", "a", "a", "a", "a", "b"].into_iter().enumerate() {
            let id = format!("v{index}");
            record(
                &database,
                Recorded {
                    id: &id,
                    uploader: Some(uploader),
                    at: 10 - index as i64,
                    ..Recorded::default()
                },
            );
        }
        let mut settings = settings();
        let mut saved = rule(Vec::new(), "Old");
        saved.id = "rule-1".to_owned();
        settings.rules.list.push(saved.clone());
        let draft = FolderRule {
            folder: "{uploader}".to_owned(),
            ..saved
        };
        let found = examples(&database, &settings, &draft).unwrap();
        assert_eq!(found.matched, 6);
        let folders: Vec<&str> = found
            .examples
            .iter()
            .map(|example| example.folder.as_str())
            .collect();
        assert_eq!(
            folders,
            [
                r"D:\Downloads\a",
                r"D:\Downloads\a",
                r"D:\Downloads\a",
                r"D:\Downloads\a",
                r"D:\Downloads\b"
            ],
            "the edited folder, b's kept though older, in the history's order"
        );
    }
}
