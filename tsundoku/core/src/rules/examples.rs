//! The Rules editor's examples from the history (TSUN-103): the newest downloads the rule being edited matches, each
//! with the folder and file name the rule would give it, so its placeholders show with real values.
//!
//! The history keeps less than a download had when it was read (`history::newest_downloads`): no handle, tags,
//! trackers, page or size. A rule whose conditions look at the tags, the trackers, the page or the size gets no
//! examples (`RuleExamples::unchecked_fields`) rather than ones that may be wrong; an Uploader condition matches the
//! uploader's name only, and `{account}` is that name. Rules are as the queue applies them: the folder is
//! `destination`'s with the rule picked, so its conditional folders, Missing Values and `{1}` to `{9}` apply, and what
//! it leaves unset goes to the other rules.

use std::collections::HashSet;
use std::path::Path;

use serde::Serialize;
use ts_rs::TS;

use crate::database::Database;
use crate::history::{self, ExampleDownload, HistoryError};
use crate::post_names;
use crate::presets::Preset;
use crate::settings::Settings;

use super::{FolderRule, RuleField, RuleSubject, destination, file_name, site_name};

/// How many of the history's newest downloads are looked at.
pub const NEWEST_DOWNLOADS: u32 = 3000;

/// The most examples given.
pub const MOST_EXAMPLES: usize = 5;

/// The ID a rule not saved yet takes while its examples are worked out, so it can be picked.
const UNSAVED_RULE_ID: &str = "rule-examples-unsaved";

/// The fields the history doesn't keep, so a condition on one can't be checked against it.
const UNKEPT_FIELDS: [RuleField; 4] = [
    RuleField::Tags,
    RuleField::Tracker,
    RuleField::Page,
    RuleField::Size,
];

/// The placeholders whose value the history doesn't keep (the playlist, the tags, Pixiv's details, the tracker), as
/// written in the editor: an example shows their stand-in or leaves them out.
const UNKEPT_PLACEHOLDERS: [&str; 10] = [
    "playlist", "tags", "tagsJa", "tagsEn", "tagsBoth", "ai", "rating", "workType", "series",
    "tracker",
];

/// What the history says of a rule being edited.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RuleExamples {
    /// At most `MOST_EXAMPLES` downloads the rule matches, the newest first, those that go to different folders
    /// before the others.
    pub examples: Vec<RuleExample>,
    /// How many of the downloads looked at the rule matches.
    pub matched: u32,
    /// How many downloads were looked at: the history's newest, at most `NEWEST_DOWNLOADS`.
    pub looked_at: u32,
    /// The fields the rule's conditions look at that the history doesn't keep, each once: no download is looked at
    /// while there's one.
    pub unchecked_fields: Vec<RuleField>,
    /// The placeholders in its folders and file name whose value the history doesn't keep (`UNKEPT_PLACEHOLDERS`), as
    /// written there ("{tagsEn}"), each once: the examples show them without a value.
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
    let unchecked_fields = unchecked_fields(&draft);
    if !unchecked_fields.is_empty() {
        return Ok(RuleExamples {
            unchecked_fields,
            ..RuleExamples::default()
        });
    }
    let unknown_placeholders = unknown_placeholders(&draft);
    let downloads = history::newest_downloads(database, NEWEST_DOWNLOADS)?;
    let (rules, draft_id) = rules_with(&settings.rules.list, draft);
    let draft = rules
        .iter()
        .find(|rule| rule.id == draft_id)
        .expect("the draft is in the list");
    let download_folder = settings.downloads.resolved_folder();
    let mut found: Vec<RuleExample> = Vec::new();
    for download in &downloads {
        let subject = RuleSubject {
            video: &download.video,
            preset: preset_of(download, &settings.presets.list),
            file_types: &settings.file_types.0,
        };
        if !draft.matches(&subject) {
            continue;
        }
        found.push(RuleExample {
            title: download.video.title.clone(),
            site: site_name(&download.video),
            folder: destination(&rules, &subject, Some(&draft_id), &download_folder).folder,
            file_name: example_file_name(
                download,
                file_name(&rules, &subject, Some(&draft_id)),
                &settings.downloads.post_file_name,
            ),
        });
    }
    Ok(RuleExamples {
        matched: u32::try_from(found.len()).unwrap_or(u32::MAX),
        looked_at: u32::try_from(downloads.len()).unwrap_or(u32::MAX),
        examples: varied(found),
        unchecked_fields,
        unknown_placeholders,
    })
}

/// The fields of `UNKEPT_FIELDS` that the rule's conditions, or its conditional folders', look at.
fn unchecked_fields(rule: &FolderRule) -> Vec<RuleField> {
    let mut fields = Vec::new();
    let conditions = rule.conditions.iter().chain(
        rule.folder_overrides
            .iter()
            .flat_map(|branch| branch.conditions.iter()),
    );
    for condition in conditions {
        if UNKEPT_FIELDS.contains(&condition.field) && !fields.contains(&condition.field) {
            fields.push(condition.field);
        }
    }
    fields
}

/// The placeholders of `UNKEPT_PLACEHOLDERS` in the rule's folder, its conditional folders and its file name, each
/// once, in the order met, named as `UNKEPT_PLACEHOLDERS` writes them whatever the case they're written in.
fn unknown_placeholders(rule: &FolderRule) -> Vec<String> {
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
fn preset_of<'a>(download: &ExampleDownload, presets: &'a [Preset]) -> Option<&'a Preset> {
    let video = &download.video;
    if video.post.is_some() || video.files.is_some() || video.site == crate::torrents::SITE {
        return None;
    }
    presets
        .iter()
        .find(|preset| preset.name == download.preset || preset.id == download.preset)
}

/// What the download's file would be named (`RuleExample::file_name`), from what the rules give a post or a file
/// host's link of one file (`rule_name`, from `file_name`).
fn example_file_name(
    download: &ExampleDownload,
    rule_name: Option<String>,
    settings_post_name: &str,
) -> Option<String> {
    let video = &download.video;
    let path = Path::new(&download.file_path);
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
        Some(with_extension(post_names::example_post_file_name(
            &template, video,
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
fn varied(found: Vec<RuleExample>) -> Vec<RuleExample> {
    let mut folders = HashSet::new();
    let (mut first, mut then): (Vec<_>, Vec<_>) = found
        .into_iter()
        .enumerate()
        .partition(|(_, example)| folders.insert(example.folder.to_lowercase()));
    first.truncate(MOST_EXAMPLES);
    then.truncate(MOST_EXAMPLES - first.len());
    first.append(&mut then);
    first.sort_by_key(|(index, _)| *index);
    first.into_iter().map(|(_, example)| example).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::{ConditionJoin, FolderOverride, MissingValues, RuleCondition, RuleOperator};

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
                "INSERT INTO downloads (video, preset, file_path, downloaded_at) VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![video, download.preset, download.file_path, download.at],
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
    fn looks_at_nothing_when_a_condition_needs_what_the_history_doesnt_keep() {
        let database = Database::open_in_memory().unwrap();
        record(&database, Recorded::default());
        let draft = rule(
            vec![
                condition(RuleField::Tags, RuleOperator::Is, "cats"),
                condition(RuleField::Site, RuleOperator::Is, "YouTube"),
            ],
            "Cats",
        );
        let found = examples(&database, &settings(), &draft).unwrap();
        assert_eq!(found.unchecked_fields, [RuleField::Tags]);
        assert!(found.examples.is_empty());
        assert_eq!(found.looked_at, 0);
    }

    #[test]
    fn names_the_placeholders_the_history_has_no_value_for() {
        let database = Database::open_in_memory().unwrap();
        record(&database, Recorded::default());
        let mut draft = rule(
            vec![condition(RuleField::Site, RuleOperator::Is, "YouTube")],
            r"{site}\{TAGSEN}\{uploader}",
        );
        draft.file_name = "{tagsEn} {rating} {tagsen}".to_owned();
        let found = examples(&database, &settings(), &draft).unwrap();
        assert_eq!(found.unknown_placeholders, ["{tagsEn}", "{rating}"]);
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
