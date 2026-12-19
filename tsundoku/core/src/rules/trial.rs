//! Rules' Test a Link (TSUN-110): what the rules see of a read link and what they make of it, beyond the folder, the
//! preset, Download Right Away and unpacking, which have their own commands. The values each condition compares
//! (`RuleSubject::values`), so a rule can be written without guessing; every automatic rule that matches, not only the
//! ones that decide; and the file name it would be saved as, with what names it.
//!
//! A video's name comes from its preset's yt-dlp output template, filled here from what the preview read
//! (`fill_output_template`): close to yt-dlp's own, but yt-dlp only knows some fields (the format's extension, the
//! exact title it writes) once it runs, so it's an estimate.

use std::path::Path;

use serde::Serialize;
use ts_rs::TS;

use crate::metadata::VideoInfo;
use crate::post_names::{self, DEFAULT_POST_FILE_NAME};
use crate::presets::{AudioFormat, Preset, PresetOutput, VideoContainer};

use super::{FolderRule, RuleField, RuleSubject, numbered_file_name, rule_number, site_name};

/// What the rules see of a read link and what they make of it, for Test a Link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RuleTrial {
    /// What each condition compares, in the editor's order of fields, each value once (ignoring case); a field
    /// without a value is left out. The size is `size`.
    pub values: Vec<TrialValues>,
    /// What a Size condition compares, in bytes, or `None` when it isn't known (a post, a site giving no size).
    #[ts(type = "number | null")]
    pub size: Option<u64>,
    /// The site as `{site}` gives it, for a rule made from the link.
    pub site: String,
    /// The automatic rules that are on and whose conditions match, by number (counting from 1), in their order. The
    /// catch-all, which takes everything, is left out.
    pub matching: Vec<u32>,
    /// What its file would be named, or `None` when its files keep their own names (a torrent, a shared folder).
    pub name: Option<TrialName>,
}

/// The values one condition's field compares.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TrialValues {
    pub field: RuleField,
    /// For Kind, the file type's ID; for Source, the `DownloadSource`; for Preset, its name.
    pub values: Vec<String>,
}

/// The name a download's file would get.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TrialName {
    /// With its extension when it's known; "…" in its place otherwise.
    pub file_name: String,
    pub from: NameFrom,
}

/// What gives a download's file its name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum NameFrom {
    /// A rule's File Name, by the rule's number.
    Rule { number: u32 },
    /// Settings → Posts of Images.
    PostsSetting,
    /// The preset's file name, yt-dlp's output template.
    Preset,
    /// The name the file has where it comes from.
    OwnName,
}

/// The fields the trial shows, in the rule editor's order. The size is a number, given apart.
const FIELDS: [RuleField; 10] = [
    RuleField::Site,
    RuleField::Uploader,
    RuleField::Title,
    RuleField::Link,
    RuleField::Page,
    RuleField::Kind,
    RuleField::Source,
    RuleField::Preset,
    RuleField::Tags,
    RuleField::Tracker,
];

/// Shown in place of an extension that isn't known before the download.
const UNKNOWN_EXTENSION: &str = "…";

/// The trial of `subject` among `rules`, the one `picked` for it (by ID) naming it first; `folder` is where it would
/// go, and `post_name` Settings' name for a post's files.
pub fn trial(
    rules: &[FolderRule],
    subject: &RuleSubject<'_>,
    picked: Option<&str>,
    folder: &Path,
    post_name: &str,
    long_paths: bool,
) -> RuleTrial {
    let values = FIELDS
        .into_iter()
        .filter_map(|field| {
            let values = shown_values(subject, field);
            (!values.is_empty()).then_some(TrialValues { field, values })
        })
        .collect();
    let matching = rules
        .iter()
        .enumerate()
        .filter(|(_, rule)| {
            rule.applies_by_itself() && !rule.is_catch_all() && rule.matches(subject)
        })
        .map(|(index, _)| rule_number(index))
        .collect();
    RuleTrial {
        values,
        size: subject.size(),
        site: site_name(subject.video),
        matching,
        name: name(rules, subject, picked, folder, post_name, long_paths),
    }
}

/// A field's values, each once whatever its case; the preset by its name alone.
fn shown_values(subject: &RuleSubject<'_>, field: RuleField) -> Vec<String> {
    let found = match field {
        RuleField::Preset => subject
            .preset
            .map(|preset| vec![preset.name.as_str()])
            .unwrap_or_default(),
        _ => subject.values(field),
    };
    let mut shown: Vec<String> = Vec::new();
    for value in found {
        let value = value.trim();
        if !value.is_empty()
            && !shown
                .iter()
                .any(|kept| kept.to_lowercase() == value.to_lowercase())
        {
            shown.push(value.to_owned());
        }
    }
    shown
}

/// What the file would be named, and what names it (`numbered_file_name` for a post or a file host's one file, else the
/// preset for a video).
fn name(
    rules: &[FolderRule],
    subject: &RuleSubject<'_>,
    picked: Option<&str>,
    folder: &Path,
    post_name: &str,
    long_paths: bool,
) -> Option<TrialName> {
    let video = subject.video;
    if video.site == crate::torrents::SITE {
        return None;
    }
    let by_rule = numbered_file_name(rules, subject, picked);
    let (number, rule_name) =
        by_rule.map_or((None, None), |(number, name)| (Some(number), Some(name)));
    let from_rule = |or: NameFrom| number.map_or(or, |number| NameFrom::Rule { number });
    if video.post.is_some() {
        let extension = post_extension(video);
        let dotted = extension.as_ref().map(|extension| format!(".{extension}"));
        let room = post_names::name_room(folder, dotted.as_deref(), long_paths);
        let settings_name = Some(post_name.trim())
            .filter(|name| !name.is_empty())
            .unwrap_or(DEFAULT_POST_FILE_NAME);
        let template = rule_name.unwrap_or_else(|| settings_name.to_owned());
        let stem = post_names::example_post_file_name(&template, video, room);
        return Some(TrialName {
            file_name: with_extension(stem, extension.as_deref()),
            from: from_rule(NameFrom::PostsSetting),
        });
    }
    if let Some(files) = video.files {
        if files.count != 1 {
            return None;
        }
        let extension = Path::new(&video.title)
            .extension()
            .map(|extension| extension.to_string_lossy().into_owned());
        return Some(match rule_name {
            Some(stem) => TrialName {
                file_name: with_extension(stem, extension.as_deref()),
                from: from_rule(NameFrom::OwnName),
            },
            None => TrialName {
                file_name: video.title.clone(),
                from: NameFrom::OwnName,
            },
        });
    }
    let preset = subject.preset?;
    Some(TrialName {
        file_name: fill_output_template(&preset.file_name, video, preset_extension(preset)),
        from: NameFrom::Preset,
    })
}

fn with_extension(stem: String, extension: Option<&str>) -> String {
    format!("{stem}.{}", extension.unwrap_or(UNKNOWN_EXTENSION))
}

/// The extension of a post's first file taken: its name's, else its picture's link's.
fn post_extension(video: &VideoInfo) -> Option<String> {
    let file = video.post_files.iter().find(|file| file.picked)?;
    let from_link = || {
        let link = file.thumbnail_url.as_deref()?;
        let path = link.split(['?', '#']).next()?;
        let last = path.rsplit('/').next()?;
        let (_, extension) = last.rsplit_once('.')?;
        (1..=4)
            .contains(&extension.len())
            .then(|| extension.to_owned())
    };
    file.name
        .as_deref()
        .and_then(|name| Path::new(name).extension())
        .map(|extension| extension.to_string_lossy().into_owned())
        .or_else(from_link)
        .map(|extension| extension.to_lowercase())
}

/// The extension a preset's file ends up with, when the preset says: `None` for the site's own format.
fn preset_extension(preset: &Preset) -> Option<&'static str> {
    match preset.output {
        PresetOutput::Video { container, .. } => match container {
            VideoContainer::Mkv => Some("mkv"),
            VideoContainer::Mp4 => Some("mp4"),
            VideoContainer::Original => None,
        },
        PresetOutput::Audio { format } => match format {
            AudioFormat::Mp3 => Some("mp3"),
            AudioFormat::M4a => Some("m4a"),
            AudioFormat::Opus => Some("opus"),
            AudioFormat::Flac => Some("flac"),
            AudioFormat::Original => None,
        },
        PresetOutput::Ask => None,
    }
}

/// yt-dlp's placeholder for a field without a value (`--output-na-placeholder`).
const NOT_AVAILABLE: &str = "NA";

/// A yt-dlp output template (`%(title).150B [%(id)s].%(ext)s`) filled from what the preview read, as yt-dlp would:
/// `%(field)s` with a precision (`.150B` bytes, `.50s` characters), alternatives (`%(uploader,channel)s`), a default
/// (`%(uploader|Unknown)s`), a date's format (`%(upload_date>%Y-%m-%d)s`) and `%%`. Each value is made safe as yt-dlp
/// makes it (`\/:*?"<>|` become their full-width look-alikes). A field the preview doesn't know becomes "NA", and the
/// extension `extension`, or "…" when it isn't known before the download.
pub fn fill_output_template(template: &str, video: &VideoInfo, extension: Option<&str>) -> String {
    let mut filled = String::new();
    let mut rest = template;
    while let Some(start) = rest.find('%') {
        filled.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(tail) = after.strip_prefix('%') {
            filled.push('%');
            rest = tail;
            continue;
        }
        let Some(inner) = after.strip_prefix('(') else {
            filled.push('%');
            rest = after;
            continue;
        };
        let Some(close) = inner.find(')') else {
            filled.push_str(&rest[start..]);
            rest = "";
            break;
        };
        let key = &inner[..close];
        let spec_end = inner[close + 1..]
            .find(|character: char| character.is_ascii_alphabetic())
            .map(|index| close + 1 + index);
        let Some(spec_end) = spec_end else {
            filled.push_str(&rest[start..]);
            rest = "";
            break;
        };
        let flags = &inner[close + 1..spec_end];
        let conversion = inner[spec_end..].chars().next().unwrap_or('s');
        let value = field_value(key, video, extension);
        filled.push_str(&formatted(&value, flags, conversion, key));
        rest = &inner[spec_end + conversion.len_utf8()..];
    }
    filled.push_str(rest);
    filled
}

/// A field's value, with its alternatives, date format and default (`a,b>%Y|default`).
fn field_value(key: &str, video: &VideoInfo, extension: Option<&str>) -> String {
    let (key, default) = key
        .split_once('|')
        .map_or((key, None), |(key, default)| (key, Some(default)));
    let (key, date_format) = key
        .split_once('>')
        .map_or((key, None), |(key, format)| (key, Some(format)));
    let found = key
        .split(',')
        .find_map(|name| known_field(name.trim(), video, extension));
    match (found, date_format) {
        (Some(value), Some(format)) => date_formatted(&value, format),
        (Some(value), None) => value,
        (None, _) => default.unwrap_or(NOT_AVAILABLE).to_owned(),
    }
}

/// A yt-dlp field the preview knows, by yt-dlp's name for it.
fn known_field(name: &str, video: &VideoInfo, extension: Option<&str>) -> Option<String> {
    let text = |value: &Option<String>| {
        value
            .as_ref()
            .filter(|value| !value.trim().is_empty())
            .cloned()
    };
    match name {
        "title" | "fulltitle" => Some(video.title.clone()),
        "id" | "display_id" => Some(video.video_id.clone()),
        "ext" => Some(extension.unwrap_or(UNKNOWN_EXTENSION).to_owned()),
        "uploader" | "channel" | "creator" | "artist" => text(&video.uploader),
        "uploader_id" | "channel_id" => text(&video.account),
        "upload_date" | "release_date" => {
            text(&video.upload_date).map(|date| date.replace('-', ""))
        }
        "extractor" => Some(video.site.clone()),
        "extractor_key" => Some(video.site_name.clone()),
        "webpage_url" | "original_url" => Some(video.url.clone()),
        "duration" => video
            .duration_seconds
            .map(|seconds| format!("{seconds:.0}")),
        "height" => video.best_height.map(|height| height.to_string()),
        "playlist" | "playlist_title" => text(&video.playlist),
        _ => None,
    }
}

/// A YYYYMMDD date in a strftime format: `%Y`, `%m`, `%d`, `%y` and `%%`; anything else is kept.
fn date_formatted(date: &str, format: &str) -> String {
    if date.len() != 8 || !date.chars().all(|character| character.is_ascii_digit()) {
        return date.to_owned();
    }
    let (year, month, day) = (&date[..4], &date[4..6], &date[6..]);
    let mut formatted = String::new();
    let mut characters = format.chars();
    while let Some(character) = characters.next() {
        if character != '%' {
            formatted.push(character);
            continue;
        }
        match characters.next() {
            Some('Y') => formatted.push_str(year),
            Some('y') => formatted.push_str(&year[2..]),
            Some('m') => formatted.push_str(month),
            Some('d') => formatted.push_str(day),
            Some('%') => formatted.push('%'),
            Some(other) => {
                formatted.push('%');
                formatted.push(other);
            }
            None => formatted.push('%'),
        }
    }
    formatted
}

/// A value as a conversion writes it: its precision applied (`B` in bytes, cut at a character), and a number padded
/// (`05d`), then made safe for a file name; the extension is left as it is.
fn formatted(value: &str, flags: &str, conversion: char, key: &str) -> String {
    let (width, precision) = flags
        .split_once('.')
        .map_or((flags, None), |(width, precision)| (width, Some(precision)));
    let precision: Option<usize> = precision.and_then(|precision| precision.parse().ok());
    let mut value = value.to_owned();
    match conversion {
        'B' => {
            if let Some(most) = precision {
                let mut end = most.min(value.len());
                while !value.is_char_boundary(end) {
                    end -= 1;
                }
                value.truncate(end);
            }
        }
        'd' | 'i' => {
            let zero_padded = width.starts_with('0');
            if let (Ok(width), true) = (width.trim_start_matches('0').parse::<usize>(), zero_padded)
                && value.chars().all(|character| character.is_ascii_digit())
                && value.len() < width
            {
                value = format!("{}{value}", "0".repeat(width - value.len()));
            }
        }
        _ => {
            if let Some(most) = precision {
                value = value.chars().take(most).collect();
            }
        }
    }
    if key.split(['|', '>']).next() == Some("ext") {
        value
    } else {
        safe_for_yt_dlp(&value)
    }
}

/// A value made safe as yt-dlp makes one (`sanitize_filename`, not restricted): characters Windows refuses become their
/// full-width look-alikes, and control characters go.
fn safe_for_yt_dlp(value: &str) -> String {
    value
        .chars()
        .filter(|character| !character.is_control())
        .map(|character| match character {
            '"' => '＂',
            '*' => '＊',
            ':' => '：',
            '<' => '＜',
            '>' => '＞',
            '?' => '？',
            '|' => '｜',
            '/' => '⧸',
            '\\' => '⧹',
            other => other,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata::{FileContents, PostContents, PostFile};
    use crate::presets::built_in_presets;
    use crate::rules::{RuleCondition, RuleOperator, catch_all_rule};

    fn video() -> VideoInfo {
        let mut video = crate::rules::stand_in(
            "https://www.youtube.com/watch?v=abc",
            Some("Nat Geo"),
            Some("natgeo"),
        );
        video.site = "youtube".to_owned();
        video.site_name = "youtube.com".to_owned();
        video.video_id = "abc".to_owned();
        video.title = "Whales: Up Close?".to_owned();
        video.upload_date = Some("2024-03-05".to_owned());
        video
    }

    fn rule(field: RuleField, value: &str, file_name: &str) -> FolderRule {
        FolderRule {
            id: format!("rule-{value}"),
            conditions: vec![RuleCondition {
                field,
                operator: RuleOperator::Is,
                value: value.to_owned(),
                case_sensitive: false,
                join: Default::default(),
            }],
            folder: "D:\\Saved".to_owned(),
            file_name: file_name.to_owned(),
            ..catch_all_rule()
        }
    }

    fn subject<'a>(video: &'a VideoInfo, preset: Option<&'a Preset>) -> RuleSubject<'a> {
        RuleSubject {
            video,
            preset,
            file_types: &[],
            known_size: None,
        }
    }

    #[test]
    fn fills_the_default_template_as_yt_dlp_would() {
        let filled = fill_output_template(crate::presets::DEFAULT_FILE_NAME, &video(), Some("mkv"));
        assert_eq!(filled, "Whales： Up Close？ [abc].mkv");
    }

    #[test]
    fn fills_alternatives_defaults_dates_and_precision() {
        let mut video = video();
        video.uploader = None;
        let template = "%(uploader,uploader_id)s - %(playlist|Loose)s - %(upload_date>%Y-%m-%d)s - %(title).6B - %%.%(ext)s";
        assert_eq!(
            fill_output_template(template, &video, None),
            "natgeo - Loose - 2024-03-05 - Whales - %.…"
        );
        assert_eq!(fill_output_template("%(series)s", &video, None), "NA");
    }

    #[test]
    fn cuts_bytes_at_a_character() {
        let mut video = video();
        video.title = "ééé".to_owned();
        assert_eq!(fill_output_template("%(title).3B", &video, None), "é");
    }

    #[test]
    fn a_video_is_named_by_its_preset_and_lists_what_rules_compare() {
        let video = video();
        let presets = built_in_presets();
        let preset = presets
            .iter()
            .find(|preset| !preset.is_audio())
            .expect("a video preset");
        let rules = vec![
            catch_all_rule(),
            rule(RuleField::Site, "YouTube", ""),
            rule(RuleField::Site, "Vimeo", ""),
        ];
        let trial = trial(
            &rules,
            &subject(&video, Some(preset)),
            None,
            Path::new("D:\\Saved"),
            "",
            false,
        );
        assert_eq!(trial.matching, vec![2]);
        assert_eq!(trial.name.expect("a name").from, NameFrom::Preset);
        let uploader = trial
            .values
            .iter()
            .find(|values| values.field == RuleField::Uploader)
            .expect("an uploader");
        assert_eq!(uploader.values, vec!["Nat Geo", "natgeo"]);
        let preset_values = trial
            .values
            .iter()
            .find(|values| values.field == RuleField::Preset)
            .expect("a preset");
        assert_eq!(preset_values.values, vec![preset.name.clone()]);
        assert!(
            trial
                .values
                .iter()
                .all(|values| values.field != RuleField::Tracker)
        );
    }

    #[test]
    fn a_post_is_named_by_its_rule_else_by_settings() {
        let mut video = video();
        video.post = Some(PostContents {
            images: 2,
            videos: 0,
            others: 0,
        });
        video.post_files = vec![PostFile {
            number: 1,
            video: false,
            thumbnail_url: Some("https://example.com/a/1.PNG?w=2".to_owned()),
            picked: true,
            name: None,
            size: None,
        }];
        let rules = vec![
            catch_all_rule(),
            rule(RuleField::Uploader, "natgeo", "{account} {number}"),
        ];
        let named = trial(
            &rules,
            &subject(&video, None),
            None,
            Path::new("D:\\Saved"),
            "",
            false,
        )
        .name
        .expect("named");
        assert_eq!(named.from, NameFrom::Rule { number: 2 });
        assert!(named.file_name.ends_with(".png"), "{}", named.file_name);
        let by_settings = trial(
            &rules[..1],
            &subject(&video, None),
            None,
            Path::new("D:\\Saved"),
            "",
            false,
        );
        assert_eq!(
            by_settings.name.expect("named").from,
            NameFrom::PostsSetting
        );
    }

    #[test]
    fn a_shared_folder_keeps_its_files_names() {
        let mut video = video();
        video.files = Some(FileContents {
            count: 3,
            bytes: 10,
        });
        assert!(
            trial(
                &[],
                &subject(&video, None),
                None,
                Path::new("D:\\"),
                "",
                false
            )
            .name
            .is_none()
        );
        video.files = Some(FileContents {
            count: 1,
            bytes: 10,
        });
        video.title = "report.pdf".to_owned();
        let named = trial(
            &[],
            &subject(&video, None),
            None,
            Path::new("D:\\"),
            "",
            false,
        )
        .name
        .expect("named");
        assert_eq!(
            named,
            TrialName {
                file_name: "report.pdf".to_owned(),
                from: NameFrom::OwnName
            }
        );
    }
}
