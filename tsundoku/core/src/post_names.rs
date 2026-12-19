//! How the files of a post are named (Settings → Posts of Images): a name made of text and placeholders such as
//! `{account}` and `{number}`, turned into gallery-dl's `-f` format for each post. The user never sees gallery-dl's
//! own fields: each placeholder is the post's value when Tsundoku knows it from the preview (its ID, date and site),
//! and otherwise the field each site gives it under, with fallbacks so a name never says "None".

use std::path::Path;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::metadata::{TagLanguage, VideoInfo, tag_list};
use crate::name_parts::{NamePart, join_leaving_out};
use crate::rules::{self, MissingValues};

/// The account, the post's date, its ID and the file's place in it: "natgeo 2026-11-04 DfPQchkG1tg 1".
pub const DEFAULT_POST_FILE_NAME: &str = "{account} {date} {post} {number}";

/// The longest full path a post's file gets while Windows keeps the MAX_PATH limit (260 characters with the closing
/// null), counted as Windows counts (`rules::path_length`).
const LONGEST_PATH: usize = 259;

/// What a file's extension takes at most while it isn't known yet: ".jpeg", ".webm".
const EXTENSION_ROOM: usize = 5;

/// gallery-dl's field for a file's place in its post, else its name on the site.
const NUMBER_FIELD: &str = "{num|filename}";

/// Pixiv's, which counts a work's pages from 0 (gallery-dl's `num`, which `NUMBER_FIELD` would take as missing on the
/// first page): from 1, as other sites count.
const PIXIV_NUMBER_FIELD: &str = "{num:A+1/}";

/// The number field for a post's site.
fn number_field(post: &VideoInfo) -> &'static str {
    if post.site == "pixiv" {
        PIXIV_NUMBER_FIELD
    } else {
        NUMBER_FIELD
    }
}

/// Characters Windows refuses in a file name, besides control characters. `\` and `/` would also make folders.
const FORBIDDEN_CHARACTERS: &str = r#"<>:"/\|?*"#;

/// What a post file's name can hold besides text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum PostNamePlaceholder {
    /// The account that posted: its handle, such as "natgeo".
    Account,
    /// The day it was posted, as YYYY-MM-DD.
    Date,
    /// The post's ID on its site.
    Post,
    /// The file's place in the post, from 1.
    Number,
    /// The file's place in the post when the download takes several of its files; nothing for one alone.
    NumberIfMany,
    /// The site, as rules name it ("Instagram", "X").
    Site,
    /// The post's tags, as the site writes them, separated by commas; nothing when it has none.
    Tags,
    /// A Pixiv work's tags as Pixiv writes them, in Japanese.
    TagsJa,
    /// A Pixiv work's tags by their English names where Pixiv gives them.
    TagsEn,
    /// A Pixiv work's tags in Japanese, each with its English name after it in brackets.
    TagsBoth,
    /// A Pixiv work's rating: General, R-18 or R-18G.
    Rating,
    /// A Pixiv work's kind: Illustration, Manga or Animation.
    WorkType,
    /// "AI" for a Pixiv work its artist marked made by AI; nothing otherwise.
    Ai,
    /// A Pixiv work's series.
    Series,
    /// How many files the post holds (those its download takes).
    Pages,
}

impl PostNamePlaceholder {
    pub const ALL: [Self; 15] = [
        Self::Account,
        Self::Date,
        Self::Post,
        Self::Number,
        Self::NumberIfMany,
        Self::Site,
        Self::Tags,
        Self::TagsJa,
        Self::TagsEn,
        Self::TagsBoth,
        Self::Rating,
        Self::WorkType,
        Self::Ai,
        Self::Series,
        Self::Pages,
    ];

    /// Its name between braces.
    pub fn name(self) -> &'static str {
        match self {
            Self::Account => "account",
            Self::Date => "date",
            Self::Post => "post",
            Self::Number => "number",
            Self::NumberIfMany => "numberIfMany",
            Self::Site => "site",
            Self::Tags => "tags",
            Self::TagsJa => "tagsJa",
            Self::TagsEn => "tagsEn",
            Self::TagsBoth => "tagsBoth",
            Self::Rating => "rating",
            Self::WorkType => "workType",
            Self::Ai => "ai",
            Self::Series => "series",
            Self::Pages => "pages",
        }
    }

    /// The download's own value for it, as text, when it's one the preview knows whole (none of gallery-dl's fields):
    /// its tags and Pixiv's details. `None` for the others, and when the download has no value.
    fn known_value(self, video: &VideoInfo) -> Option<String> {
        let pixiv = video.pixiv.as_ref();
        let value = match self {
            Self::Tags | Self::TagsJa => return tag_list_value(video, TagLanguage::AsWritten),
            Self::TagsEn => return tag_list_value(video, TagLanguage::English),
            Self::TagsBoth => return tag_list_value(video, TagLanguage::Both),
            Self::Rating => pixiv?.rating.clone()?,
            Self::WorkType => pixiv?.work_type?.name().to_owned(),
            Self::Ai => pixiv.filter(|pixiv| pixiv.ai).map(|_| "AI".to_owned())?,
            Self::Series => pixiv?.series.clone()?,
            Self::Pages => rules::file_count(video)?.to_string(),
            _ => return None,
        };
        let value = rules::placeholder_text(&value.replace(['{', '}'], ""));
        (!value.is_empty()).then_some(value)
    }

    /// Whether it's one of the tag lists, which a name too long for its path shortens by whole tags (`fit_tag_lists`).
    fn is_tag_list(self) -> bool {
        matches!(
            self,
            Self::Tags | Self::TagsJa | Self::TagsEn | Self::TagsBoth
        )
    }

    /// Whether it's one `known_value` gives.
    fn is_known_value(self) -> bool {
        !matches!(
            self,
            Self::Account
                | Self::Date
                | Self::Post
                | Self::Number
                | Self::NumberIfMany
                | Self::Site
        )
    }

    fn named(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|placeholder| placeholder.name().eq_ignore_ascii_case(name))
    }
}

/// A tag list as a post file's name puts it (`rules::tag_list_text`), `None` without tags.
fn tag_list_value(video: &VideoInfo, language: TagLanguage) -> Option<String> {
    let value = rules::tag_list_text(&tag_list(&video.tags, language));
    (!value.is_empty()).then_some(value)
}

/// How long a post file's name can be in `folder`, without its extension (`extension`, with its dot, else
/// `EXTENSION_ROOM`), as Windows counts (`rules::path_length`): what keeps the name within NTFS's `LONGEST_NAME` and,
/// unless Windows has long paths on (`long_paths`, `system::long_paths_enabled`), the whole path within MAX_PATH
/// (`LONGEST_PATH`). With long paths on, Tsundoku, gallery-dl (which writes through `\\?\` paths) and yt-dlp handle
/// longer paths, though Explorer and some other apps can still struggle with them. A name only shortens its tag lists to
/// fit (`fit_tag_lists`).
pub fn name_room(folder: &Path, extension: Option<&str>, long_paths: bool) -> usize {
    let extension = extension.map_or(EXTENSION_ROOM, rules::path_length);
    let in_name = rules::LONGEST_NAME.saturating_sub(extension);
    if long_paths {
        return in_name;
    }
    let folder = folder.to_string_lossy();
    let separator = usize::from(!folder.ends_with(['\\', '/']));
    LONGEST_PATH
        .saturating_sub(rules::path_length(&folder) + separator + extension)
        .min(in_name)
}

/// Shortens the tag lists among `pieces` (those at `tag_lists`) until the joined name is at most `room` long
/// (`rules::path_length`): returns `true` when at least one tag was shortened or dropped.
fn fit_tag_lists(pieces: &mut [NamePart], tag_lists: &[usize], room: usize) -> bool {
    let mut trimmed = false;
    loop {
        let length = rules::path_length(&join_leaving_out(pieces));
        if length <= room {
            return trimmed;
        }
        let longest = tag_lists
            .iter()
            .filter_map(|&index| match &pieces[index] {
                NamePart::Value(Some(value)) => Some((index, rules::path_length(value))),
                _ => None,
            })
            .max_by_key(|(_, value_length)| *value_length);
        let Some((index, value_length)) = longest else {
            return trimmed;
        };
        let NamePart::Value(Some(value)) = &pieces[index] else {
            return trimmed;
        };
        let shorter = rules::one_tag_less(value, value_length - (length - room).min(value_length));
        pieces[index] = NamePart::Value((!shorter.is_empty()).then_some(shorter));
        trimmed = true;
    }
}

/// Where the tag lists are among a name's parts.
fn tag_list_indexes(parts: &[Part]) -> Vec<usize> {
    parts
        .iter()
        .enumerate()
        .filter(
            |(_, part)| matches!(part, Part::Placeholder(placeholder) if placeholder.is_tag_list()),
        )
        .map(|(index, _)| index)
        .collect()
}

/// Why a post file name can't be used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, thiserror::Error)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum PostNameError {
    /// Without the post and the file's place in it, two files could get the same name and one would be lost.
    #[error("the name needs {{{}}}", placeholder.name())]
    MissingPlaceholder { placeholder: PostNamePlaceholder },
    /// Text in braces that isn't a placeholder, such as a misspelled one.
    #[error("{{{name}}} isn't a placeholder")]
    UnknownPlaceholder { name: String },
    /// A character Windows refuses in a file name, or a separator, which would put the file in another folder.
    #[error("{character} can't be in a file name")]
    ForbiddenCharacter { character: String },
}

/// A piece of a name: text as it is, a placeholder, `{1}` to `{9}`, which a rule fills in with what its pattern
/// captured (`fill_rule_name`), or `{tag}`, the tag its Tags condition found; those two are text anywhere else.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    Text(String),
    Placeholder(PostNamePlaceholder),
    Group(u8),
    Tag,
}

/// The name of the rules' placeholder for the tag a rule's Tags condition found.
const TAG_PLACEHOLDER: &str = "tag";

/// Checks a post file name and returns it trimmed, or the default when it's blank. It must hold `{post}` and
/// `{number}`, so each file of each post gets its own name, and nothing Windows refuses in a name.
pub fn check(template: &str) -> Result<String, PostNameError> {
    let template = template.trim();
    if template.is_empty() {
        return Ok(DEFAULT_POST_FILE_NAME.to_owned());
    }
    if let Some(character) = template
        .chars()
        .find(|character| character.is_control() || FORBIDDEN_CHARACTERS.contains(*character))
    {
        return Err(PostNameError::ForbiddenCharacter {
            character: if character.is_control() {
                format!("U+{:04X}", u32::from(character))
            } else {
                character.to_string()
            },
        });
    }
    let parts = parse(template)?;
    for required in [PostNamePlaceholder::Post, PostNamePlaceholder::Number] {
        // A number only when there are several files is as good: one file alone needs none.
        let numbered = required == PostNamePlaceholder::Number
            && parts.contains(&Part::Placeholder(PostNamePlaceholder::NumberIfMany));
        if !numbered && !parts.contains(&Part::Placeholder(required)) {
            return Err(PostNameError::MissingPlaceholder {
                placeholder: required,
            });
        }
    }
    Ok(template.to_owned())
}

/// The name's text, placeholders and groups. `{word}` must be a placeholder; other braces are text.
fn parse(template: &str) -> Result<Vec<Part>, PostNameError> {
    let mut parts = Vec::new();
    let mut text = String::new();
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        text.push_str(&rest[..start]);
        rest = &rest[start..];
        if let [b'{', digit @ b'1'..=b'9', b'}', ..] = rest.as_bytes() {
            if !text.is_empty() {
                parts.push(Part::Text(std::mem::take(&mut text)));
            }
            parts.push(Part::Group(digit - b'0'));
            rest = &rest[3..];
            continue;
        }
        let word_length = rest[1..]
            .find(|character: char| !character.is_ascii_alphabetic())
            .unwrap_or(rest.len() - 1);
        let word = &rest[1..=word_length];
        if word.is_empty() || !rest[1 + word_length..].starts_with('}') {
            text.push('{');
            rest = &rest[1..];
            continue;
        }
        if word.eq_ignore_ascii_case(TAG_PLACEHOLDER) {
            if !text.is_empty() {
                parts.push(Part::Text(std::mem::take(&mut text)));
            }
            parts.push(Part::Tag);
            rest = &rest[word_length + 2..];
            continue;
        }
        let placeholder =
            PostNamePlaceholder::named(word).ok_or_else(|| PostNameError::UnknownPlaceholder {
                name: word.to_owned(),
            })?;
        if !text.is_empty() {
            parts.push(Part::Text(std::mem::take(&mut text)));
        }
        parts.push(Part::Placeholder(placeholder));
        rest = &rest[word_length + 2..];
    }
    text.push_str(rest);
    if !text.is_empty() {
        parts.push(Part::Text(text));
    }
    Ok(parts)
}

/// Whether a rule's file name (`rules::FolderRule::file_name`, its `{1}` to `{9}` filled in) can be used: like `check`,
/// without needing `{post}` and `{number}`, which a post's name gets added (`rules::file_name`) and a file host's one
/// file doesn't need.
pub fn check_text(template: &str) -> Result<(), PostNameError> {
    if let Some(character) = template
        .chars()
        .find(|character| character.is_control() || FORBIDDEN_CHARACTERS.contains(*character))
    {
        return Err(PostNameError::ForbiddenCharacter {
            character: character.to_string(),
        });
    }
    parse(template).map(|_| ())
}

/// A rule's file name (`rules::FolderRule::file_name`) for one download, ready for `gallery_format` or
/// `shared_file_name`: `{1}` to `{9}` filled in with what the rule's pattern captured (`captured`, whole match first)
/// and `{tag}` with the tag its Tags condition found (`tag`), made safe for a file name and without braces, `{date}`
/// and `{tags}` taken out when the download has none, as those would, and, when the rule leaves out what's missing
/// (`missing`), `{account}` when the download has no account. A group or a placeholder taken out goes with the text that
/// separates it (`join_leaving_out`), here, where what the groups captured still counts as values. A name that doesn't
/// parse, which only a settings.json edited by hand can hold, stays as it is.
pub fn fill_rule_name(
    template: &str,
    video: &VideoInfo,
    captured: Option<&[Option<String>]>,
    tag: Option<&str>,
    missing: MissingValues,
) -> String {
    let Ok(parts) = parse(template) else {
        return template.to_owned();
    };
    let pieces: Vec<NamePart> = parts
        .into_iter()
        .map(|part| match part {
            Part::Text(text) => NamePart::Text(text),
            Part::Group(group) => NamePart::Value(
                captured
                    .and_then(|groups| groups.get(usize::from(group)))
                    .and_then(Option::as_deref)
                    .map(|value| rules::safe_folder_name(&value.replace(['{', '}'], ""), ""))
                    .filter(|value| !value.is_empty()),
            ),
            Part::Tag => NamePart::Value(
                tag.map(|tag| rules::safe_folder_name(&tag.replace(['{', '}'], ""), ""))
                    .filter(|tag| !tag.is_empty()),
            ),
            Part::Placeholder(placeholder) => {
                let known = match placeholder {
                    PostNamePlaceholder::Date => video.upload_date.is_some(),
                    known if known.is_known_value() => known.known_value(video).is_some(),
                    PostNamePlaceholder::Account => {
                        missing == MissingValues::StandIn || has_account(video)
                    }
                    _ => true,
                };
                NamePart::Value(known.then(|| format!("{{{}}}", placeholder.name())))
            }
        })
        .collect();
    join_leaving_out(&pieces)
}

/// Whether the download has an account or an uploader, for `{account}`.
fn has_account(video: &VideoInfo) -> bool {
    video
        .account
        .iter()
        .chain(&video.uploader)
        .any(|name| !name.trim().is_empty())
}

/// A file host's file named by a rule's `template` (from `fill_rule_name`): the account (the uploader, else the site),
/// the date it was uploaded, the share's ID as `{post}`, 1 as `{number}` and the site, with spaces collapsed and made
/// safe for a file name, without the extension. An unknown date and `{numberIfMany}` (a single file) are left out with
/// the text that separates them. The file's title when nothing is left.
pub fn shared_file_name(template: &str, video: &VideoInfo) -> String {
    filled_file_name(template, video, false, None)
}

/// A post's first file named by a rule's or Settings' `template` (from `fill_rule_name`), as the Rules editor's
/// examples from the history show it: as `shared_file_name` fills a file host's, with `{numberIfMany}` 1 when the post
/// holds several files. gallery-dl's own fields (the account's handle on its site) aren't known here, so `{account}` is
/// the uploader's name. Its tag lists fit `room` (`name_room`), as `gallery_format` fits them.
pub fn example_post_file_name(template: &str, video: &VideoInfo, room: usize) -> String {
    filled_file_name(
        template,
        video,
        video.post_file_count().unwrap_or(1) > 1,
        Some(room),
    )
}

/// `shared_file_name`, with `{numberIfMany}` 1 when `several` (else left out), its tag lists fit to `room`, else each
/// cut at a tag to `rules::LONGEST_PLACEHOLDER` (a file host's file, whose folder isn't known here).
fn filled_file_name(
    template: &str,
    video: &VideoInfo,
    several: bool,
    room: Option<usize>,
) -> String {
    let site = rules::site_name(video);
    let parts = parse(template).unwrap_or_default();
    let tag_lists = tag_list_indexes(&parts);
    let mut pieces: Vec<NamePart> = parts
        .into_iter()
        .map(|part| match part {
            Part::Text(text) => NamePart::Text(text),
            Part::Group(group) => NamePart::Text(format!("{{{group}}}")),
            Part::Tag => NamePart::Text(format!("{{{TAG_PLACEHOLDER}}}")),
            Part::Placeholder(placeholder) => NamePart::Value(match placeholder {
                PostNamePlaceholder::Account => {
                    Some(video.uploader.clone().unwrap_or_else(|| site.clone()))
                }
                PostNamePlaceholder::Date => video.upload_date.clone(),
                PostNamePlaceholder::Post => Some(video.video_id.clone()),
                PostNamePlaceholder::Number => Some("1".to_owned()),
                PostNamePlaceholder::NumberIfMany => several.then(|| "1".to_owned()),
                PostNamePlaceholder::Site => Some(site.clone()),
                known => known.known_value(video),
            }),
        })
        .collect();
    match room {
        Some(room) => {
            fit_tag_lists(&mut pieces, &tag_lists, room);
        }
        None => {
            for &index in &tag_lists {
                if let NamePart::Value(Some(value)) = &pieces[index] {
                    let cut = rules::cut_at_tag(value, rules::LONGEST_PLACEHOLDER);
                    pieces[index] = NamePart::Value((!cut.is_empty()).then_some(cut));
                }
            }
        }
    }
    let text = join_leaving_out(&pieces);
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    rules::safe_folder_name(&collapsed, &rules::safe_folder_name(&video.title, "File"))
}

/// gallery-dl's `-f` format for the files of `post`, named by `template` (Settings' name, from `check`, or a rule's,
/// from `rules::file_name`, which may lack `{post}` when its folder holds `{id}`; one without a number, with a
/// character Windows refuses or with an unknown placeholder falls back to the default, as a blank one does), with the file's extension after it. A
/// placeholder whose value isn't known (a post without a date) is left out with the text that separates it from the one
/// before, so no name has "None" or two spaces. Its tag lists lose their last tags when the name would be longer than
/// `room` (`name_room`), gallery-dl's own fields counted at the longest value the preview knows for them.
/// Like [`gallery_format`], also returning whether tag lists were truncated to fit `room` (`TSUN-107`).
pub fn gallery_format(template: &str, post: &VideoInfo, room: usize) -> String {
    gallery_format_checked(template, post, room).0
}

pub fn gallery_format_checked(template: &str, post: &VideoInfo, room: usize) -> (String, bool) {
    let template = template.trim();
    let numbered = |parts: &Vec<Part>| {
        parts.iter().any(|part| {
            matches!(
                part,
                Part::Placeholder(PostNamePlaceholder::Number | PostNamePlaceholder::NumberIfMany)
            )
        })
    };
    let parts = Some(template)
        .filter(|template| check_text(template).is_ok())
        .and_then(|template| parse(template).ok())
        .filter(numbered)
        .unwrap_or_else(|| parse(DEFAULT_POST_FILE_NAME).expect("the default name parses"));
    let mut shown: Vec<NamePart> = parts
        .iter()
        .map(|part| match part {
            Part::Text(text) => NamePart::Text(text.clone()),
            Part::Group(group) => NamePart::Text(format!("{{{group}}}")),
            Part::Tag => NamePart::Text(format!("{{{TAG_PLACEHOLDER}}}")),
            Part::Placeholder(placeholder) => NamePart::Value(shown_value(*placeholder, post)),
        })
        .collect();
    let truncated = fit_tag_lists(&mut shown, &tag_list_indexes(&parts), room);
    let pieces: Vec<NamePart> = parts
        .iter()
        .zip(shown)
        .map(|(part, shown)| match part {
            Part::Text(text) => NamePart::Text(literal(text)),
            Part::Group(group) => NamePart::Text(literal(&format!("{{{group}}}"))),
            Part::Tag => NamePart::Text(literal(&format!("{{{TAG_PLACEHOLDER}}}"))),
            Part::Placeholder(placeholder) if placeholder.is_tag_list() => match shown {
                NamePart::Value(value) => NamePart::Value(value.as_deref().map(literal)),
                text @ NamePart::Text(_) => text,
            },
            Part::Placeholder(placeholder) => NamePart::Value(value(*placeholder, post)),
        })
        .collect();
    let mut format = join_leaving_out(&pieces);
    format.push_str(".{extension}");
    (format, truncated)
}

/// gallery-dl's `-f` format for a single-file post with a custom stem, keeping the file's extension.
pub(crate) fn literal_file_name(stem: &str) -> String {
    format!("{}.{{extension}}", literal(stem))
}

/// What a placeholder will come out as, for fitting a name to its path: its value, and for gallery-dl's fields the
/// longest the preview knows (the account's handle or name, or the site; as many digits as the post has files).
fn shown_value(placeholder: PostNamePlaceholder, post: &VideoInfo) -> Option<String> {
    let files = post.post_file_count().unwrap_or(1);
    let digits = || "9".repeat(files.to_string().len());
    match placeholder {
        PostNamePlaceholder::Post => Some(post.video_id.clone()),
        PostNamePlaceholder::Date => post.upload_date.clone(),
        PostNamePlaceholder::Site => Some(rules::site_name(post)),
        PostNamePlaceholder::Number => Some(digits()),
        PostNamePlaceholder::NumberIfMany => (files > 1).then(digits),
        PostNamePlaceholder::Account => [post.account.as_deref(), post.uploader.as_deref()]
            .into_iter()
            .flatten()
            .map(str::to_owned)
            .chain([rules::site_name(post)])
            .max_by_key(|name| rules::path_length(name)),
        known => known.known_value(post),
    }
}

/// What a placeholder becomes in the format: the post's own value as text when the preview knows it, else the
/// fields gallery-dl gives it under on the post's site, ending with a value that's always there.
fn value(placeholder: PostNamePlaceholder, post: &VideoInfo) -> Option<String> {
    match placeholder {
        PostNamePlaceholder::Post => Some(literal(&post.video_id)),
        PostNamePlaceholder::Date => post.upload_date.as_deref().map(literal),
        PostNamePlaceholder::Site => Some(literal(&rules::site_name(post))),
        known @ (PostNamePlaceholder::Tags
        | PostNamePlaceholder::TagsJa
        | PostNamePlaceholder::TagsEn
        | PostNamePlaceholder::TagsBoth
        | PostNamePlaceholder::Rating
        | PostNamePlaceholder::WorkType
        | PostNamePlaceholder::Ai
        | PostNamePlaceholder::Series
        | PostNamePlaceholder::Pages) => known.known_value(post).as_deref().map(literal),
        // A post's file without a number of its own (on a site that gives none) keeps the name it has on the site,
        // so no two files of the post share a name.
        PostNamePlaceholder::Number => Some(number_field(post).to_owned()),
        // Left out, with the text before it, for a post of one file or one file picked from it.
        PostNamePlaceholder::NumberIfMany => {
            (post.post_file_count().unwrap_or(1) > 1).then(|| number_field(post).to_owned())
        }
        PostNamePlaceholder::Account => {
            let fields: &[&str] = match post.site.as_str() {
                "instagram" => &["username"],
                "twitter" => &["author[name]", "user[name]"],
                _ => &[
                    "username",
                    "author[name]",
                    "author[username]",
                    "author[handle]",
                    "user[account]",
                    "user[name]",
                    "user[username]",
                    "blog[name]",
                ],
            };
            let fallback = post
                .uploader
                .as_deref()
                .map(quotable)
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| quotable(&rules::site_name(post)));
            Some(format!("{{{}|'{fallback}'}}", fields.join("|")))
        }
    }
}

/// Text that stays as it is in a gallery-dl format: its braces doubled.
fn literal(text: &str) -> String {
    text.replace('{', "{{").replace('}', "}}")
}

/// Text that can go between quotes in a gallery-dl field (`{username|'…'}`): without the characters that end a quote
/// or a field, with spaces collapsed.
fn quotable(text: &str) -> String {
    let kept: String = text
        .chars()
        .filter(|character| !character.is_control() && !r#"'"{}[]|:!\/"#.contains(*character))
        .collect();
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `gallery_format` with no path to fit.
    fn gallery_format(template: &str, post: &VideoInfo) -> String {
        super::gallery_format(template, post, usize::MAX)
    }

    fn tagged(names: &[&str]) -> Vec<crate::metadata::VideoTag> {
        names
            .iter()
            .map(|name| crate::metadata::VideoTag::named(name))
            .collect()
    }

    #[test]
    fn keeps_a_rule_name_without_post() {
        // 0.2.173 gave Fuzen's `{tagsEn} {numberIfMany}` (folder `Pixiv\{uploader}\{id}\`) Settings' name instead.
        let mut work = post("pixiv", "https://www.pixiv.net/artworks/153328308");
        work.tags = tagged(&["R-18", "bondage"]);
        work.post_files = Vec::new();
        work.post = Some(crate::metadata::PostContents {
            images: 1,
            videos: 0,
            others: 0,
        });
        assert_eq!(
            gallery_format("{tagsEn} {numberIfMany}", &work),
            "R-18, bondage.{extension}"
        );
        work.post = Some(crate::metadata::PostContents {
            images: 2,
            videos: 0,
            others: 0,
        });
        assert_eq!(
            gallery_format("{tagsEn} {numberIfMany}", &work),
            "R-18, bondage {num:A+1/}.{extension}"
        );
        assert_eq!(
            gallery_format("bad?{post} {number}", &work),
            gallery_format(DEFAULT_POST_FILE_NAME, &work),
            "a refused character still falls back"
        );
    }

    #[test]
    fn fits_tag_lists_to_the_path_by_whole_tags() {
        let mut work = post("pixiv", "https://www.pixiv.net/artworks/1");
        work.post = Some(crate::metadata::PostContents {
            images: 1,
            videos: 0,
            others: 0,
        });
        work.tags = tagged(&["R-18", "Blue Archive", "long gloves", "thigh-high boots"]);
        // "R-18, Blue Archive, long gloves, thigh-high boots" is 49, " DfPQchkG1tg" 12; one file, so no number.
        assert_eq!(
            super::gallery_format("{tags} {post} {numberIfMany}", &work, 61),
            "R-18, Blue Archive, long gloves, thigh-high boots DfPQchkG1tg.{extension}"
        );
        assert_eq!(
            super::gallery_format("{tags} {post} {numberIfMany}", &work, 50),
            "R-18, Blue Archive, long gloves DfPQchkG1tg.{extension}",
            "the last tags go whole, never cut mid-word"
        );
        assert_eq!(
            super::gallery_format("{tags} {post} {numberIfMany}", &work, 16),
            "R-18 DfPQchkG1tg.{extension}"
        );
        assert_eq!(
            super::gallery_format("{tags} {post} {numberIfMany}", &work, 14),
            "R- DfPQchkG1tg.{extension}",
            "a single tag that can't fit whole is cut"
        );
        assert_eq!(
            super::gallery_format("{tags} {post} {numberIfMany}", &work, 5),
            "DfPQchkG1tg.{extension}",
            "nothing else shortens"
        );
        assert_eq!(
            example_post_file_name("{tags} {post}", &work, 50),
            "R-18, Blue Archive, long gloves DfPQchkG1tg"
        );
    }

    #[test]
    fn lifts_the_old_80_character_cut_on_tags() {
        let mut work = post("pixiv", "https://www.pixiv.net/artworks/1");
        work.tags = tagged(&[
            "a long tag name",
            "second tag here",
            "third tag here",
            "fourth tag here",
            "fifth tag here",
            "sixth tag here",
            "seventh tag",
        ]);
        let format = gallery_format("{tags} {post} {number}", &work);
        assert!(
            format.contains("sixth tag here, seventh tag DfPQchkG1tg"),
            "{format}"
        );
        assert_eq!(
            shared_file_name("{tags}", &work),
            "a long tag name, second tag here, third tag here, fourth tag here",
            "a file host's file, whose folder isn't known, keeps 80, cut at a tag"
        );
    }

    #[test]
    fn leaves_a_post_file_room_in_its_path() {
        let folder = Path::new(r"C:\Users\Fuzen\Downloads\Pixiv\");
        // 259 − 31 for the folder − 5 for the extension.
        assert_eq!(name_room(folder, None, false), 223);
        assert_eq!(
            name_room(
                Path::new(r"C:\Users\Fuzen\Downloads\Pixiv"),
                Some(".jpg"),
                false
            ),
            224,
            "a separator added, a known extension"
        );
        assert_eq!(
            name_room(folder, None, true),
            250,
            "only NTFS's 255 per name"
        );
        let deep = format!(r"C:\{}", "x".repeat(300));
        assert_eq!(name_room(Path::new(&deep), None, false), 0);
        assert_eq!(
            name_room(Path::new(r"C:\かつてん"), None, false),
            259 - 8 - 5
        );
    }

    fn post(site: &str, url: &str) -> VideoInfo {
        VideoInfo {
            site: site.to_owned(),
            site_name: "instagram.com".to_owned(),
            video_id: "DfPQchkG1tg".to_owned(),
            url: url.to_owned(),
            title: "A carousel".to_owned(),
            uploader: Some("National Geographic".to_owned()),
            account: None,
            duration_seconds: None,
            upload_date: Some("2026-11-04".to_owned()),
            thumbnail_url: None,
            best_height: None,
            post: Some(crate::metadata::PostContents {
                images: 2,
                videos: 1,
                others: 0,
            }),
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

    fn instagram() -> VideoInfo {
        post("instagram", "https://www.instagram.com/p/DfPQchkG1tg/")
    }

    #[test]
    fn reads_placeholders_in_any_case_and_other_braces_as_text() {
        assert_eq!(
            parse("{Account} {date}-{post} #{NUMBER} {x").unwrap(),
            [
                Part::Placeholder(PostNamePlaceholder::Account),
                Part::Text(" ".to_owned()),
                Part::Placeholder(PostNamePlaceholder::Date),
                Part::Text("-".to_owned()),
                Part::Placeholder(PostNamePlaceholder::Post),
                Part::Text(" #".to_owned()),
                Part::Placeholder(PostNamePlaceholder::Number),
                Part::Text(" {x".to_owned()),
            ]
        );
        assert_eq!(
            parse("{} {1} {post} {0}").unwrap(),
            [
                Part::Text("{} ".to_owned()),
                Part::Group(1),
                Part::Text(" ".to_owned()),
                Part::Placeholder(PostNamePlaceholder::Post),
                Part::Text(" {0}".to_owned()),
            ]
        );
    }

    #[test]
    fn checks_names() {
        assert_eq!(
            check("  {site} {post} {number}  "),
            Ok("{site} {post} {number}".to_owned())
        );
        assert_eq!(check("   "), Ok(DEFAULT_POST_FILE_NAME.to_owned()));
        assert_eq!(
            check(DEFAULT_POST_FILE_NAME),
            Ok(DEFAULT_POST_FILE_NAME.to_owned())
        );
        assert_eq!(
            check("{account} {number}"),
            Err(PostNameError::MissingPlaceholder {
                placeholder: PostNamePlaceholder::Post
            })
        );
        assert_eq!(
            check("{account} {post}"),
            Err(PostNameError::MissingPlaceholder {
                placeholder: PostNamePlaceholder::Number
            })
        );
        assert_eq!(
            check("{post} {number} {title}"),
            Err(PostNameError::UnknownPlaceholder {
                name: "title".to_owned()
            })
        );
        for (name, character) in [
            (r"{account}\{post} {number}", r"\"),
            ("{account}/{post} {number}", "/"),
            ("{post} {number}?", "?"),
            ("{post}: {number}", ":"),
        ] {
            assert_eq!(
                check(name),
                Err(PostNameError::ForbiddenCharacter {
                    character: character.to_owned()
                }),
                "{name}"
            );
        }
        assert_eq!(
            check("{post}\t{number}"),
            Err(PostNameError::ForbiddenCharacter {
                character: "U+0009".to_owned()
            })
        );
    }

    #[test]
    fn names_instagram_files_by_the_account_date_post_and_number() {
        assert_eq!(
            gallery_format(DEFAULT_POST_FILE_NAME, &instagram()),
            "{username|'National Geographic'} 2026-11-04 DfPQchkG1tg {num|filename}.{extension}"
        );
    }

    #[test]
    fn numbers_files_only_when_there_are_several() {
        let name = "{post} {numberIfMany}";
        assert_eq!(
            check(name).as_deref(),
            Ok(name),
            "it's as good as {{number}}"
        );
        assert_eq!(
            gallery_format(name, &instagram()),
            "DfPQchkG1tg {num|filename}.{extension}"
        );
        let mut single = instagram();
        single.post = Some(crate::metadata::PostContents {
            images: 1,
            videos: 0,
            others: 0,
        });
        assert_eq!(
            gallery_format(name, &single),
            "DfPQchkG1tg.{extension}",
            "left out with its space"
        );
    }

    #[test]
    fn names_x_files_by_the_authors_handle() {
        let mut tweet = post("twitter", "https://x.com/NASA/status/2105698284354367897");
        tweet.video_id = "2105698284354367897".to_owned();
        tweet.uploader = Some("NASA".to_owned());
        assert_eq!(
            gallery_format("{site} {account} {post} {number}", &tweet),
            "X {author[name]|user[name]|'NASA'} 2105698284354367897 {num|filename}.{extension}"
        );
    }

    #[test]
    fn falls_back_to_the_uploader_or_the_site_on_other_sites() {
        let mut other = post("tumblr", "https://example.tumblr.com/post/1");
        other.uploader = Some("it's {me}: [a|b]".to_owned());
        let format = gallery_format("{account} {post} {number}", &other);
        assert!(format.starts_with("{username|author[name]|"), "{format}");
        assert!(format.contains("|blog[name]|'its me ab'}"), "{format}");

        other.uploader = None;
        assert!(
            gallery_format("{account} {post} {number}", &other).contains("|'tumblr'}"),
            "the site's name when nothing else is known"
        );
    }

    #[test]
    fn leaves_out_an_unknown_date_with_its_separator() {
        let mut undated = instagram();
        undated.upload_date = None;
        assert_eq!(
            gallery_format("{account} - {date} - {post} {number}", &undated),
            "{username|'National Geographic'} - DfPQchkG1tg {num|filename}.{extension}"
        );
        assert_eq!(
            gallery_format("{date} {post} {number}", &undated),
            "DfPQchkG1tg {num|filename}.{extension}"
        );
        assert_eq!(
            gallery_format("Saved {date}", &undated).as_str(),
            // Not a name that passes `check`, so the default is used.
            "{username|'National Geographic'} DfPQchkG1tg {num|filename}.{extension}"
        );
    }

    #[test]
    fn keeps_text_braces_and_falls_back_to_the_default_for_a_bad_name() {
        assert_eq!(
            gallery_format("{post} {1} {number}", &instagram()),
            "DfPQchkG1tg {{1}} {num|filename}.{extension}"
        );
        assert_eq!(
            gallery_format("{post} {number} {title}", &instagram()),
            gallery_format(DEFAULT_POST_FILE_NAME, &instagram())
        );
    }

    #[test]
    fn puts_a_pixiv_works_details_in_its_files_names() {
        let mut work = post("pixiv", "https://www.pixiv.net/artworks/1");
        work.tags = vec![crate::metadata::VideoTag {
            name: "原神".to_owned(),
            english: Some("Genshin Impact".to_owned()),
        }];
        work.pixiv = Some(crate::metadata::PixivDetails {
            rating: Some("General".to_owned()),
            work_type: Some(crate::metadata::PixivWorkType::Illustration),
            ai: false,
            series: None,
        });
        assert_eq!(
            check("{rating} {ai} {workType} {post} {number}").map(|_| ()),
            Ok(())
        );
        assert_eq!(
            gallery_format(
                "{rating} {ai} {workType} {series} {tagsEn} {tagsBoth} {pages} {post} {number}",
                &work
            ),
            "General Illustration Genshin Impact 原神 (Genshin Impact) 3 DfPQchkG1tg {num:A+1/}.{extension}",
            "{{ai}} and {{series}} left out without a value"
        );
    }

    #[test]
    fn counts_a_pixiv_works_pages_from_one() {
        let work = post("pixiv", "https://www.pixiv.net/artworks/1");
        assert_eq!(
            gallery_format("{post} {number}", &work),
            "DfPQchkG1tg {num:A+1/}.{extension}"
        );
    }

    #[test]
    fn puts_the_tags_in_a_posts_names() {
        let mut post = post("instagram", "https://www.instagram.com/p/DfPQchkG1tg/");
        assert_eq!(
            gallery_format("{tags} {post} {number}", &post),
            "DfPQchkG1tg {num|filename}.{extension}",
            "left out without tags"
        );
        post.tags = vec![
            crate::metadata::VideoTag::named("a/b"),
            crate::metadata::VideoTag::named("{c}"),
        ];
        assert_eq!(
            gallery_format("{tags} {post} {number}", &post),
            "a_b, c DfPQchkG1tg {num|filename}.{extension}",
            "made safe for a file name, braces dropped"
        );
        assert_eq!(
            check("{tag} {post} {number}"),
            Ok("{tag} {post} {number}".to_owned())
        );
        assert_eq!(
            gallery_format("{tag} {post} {number}", &post),
            "{{tag}} DfPQchkG1tg {num|filename}.{extension}",
            "{{tag}} is text outside a rule"
        );
        assert_eq!(
            fill_rule_name(
                "{tag} {tags} {post}",
                &post,
                None,
                Some("Blue Archive"),
                MissingValues::StandIn
            ),
            "Blue Archive {tags} {post}"
        );
        assert_eq!(
            fill_rule_name("{tag} {post}", &post, None, None, MissingValues::StandIn),
            "{post}",
            "no tag found, left out with its space"
        );
    }

    #[test]
    fn reports_whether_long_path_limit_truncated_tags() {
        let mut item = post("instagram", "https://www.instagram.com/p/DfPQchkG1tg/");
        item.tags = (0..12)
            .map(|index| crate::metadata::VideoTag::named(&format!("very_long_tag_{index:02}")))
            .collect();
        let deep_folder = Path::new(
            r"C:\Users\Collector\Downloads\Tsundoku\VeryLongAccountFolderName\Archive\Subfolder\DeepNested",
        );
        let short_room = name_room(deep_folder, None, false);
        let long_room = name_room(deep_folder, None, true);
        let (_, short_truncated) =
            gallery_format_checked("{tags} {post} {number}", &item, short_room);
        let (_, long_truncated) =
            gallery_format_checked("{tags} {post} {number}", &item, long_room);
        assert!(short_truncated);
        assert!(!long_truncated);
    }
}
