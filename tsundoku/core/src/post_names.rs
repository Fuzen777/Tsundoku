//! How the files of a post are named (Settings → Posts of Images): a name made of text and placeholders such as
//! `{account}` and `{number}`, turned into gallery-dl's `-f` format for each post. The user never sees gallery-dl's
//! own fields: each placeholder is the post's value when Tsundoku knows it from the preview (its ID, date and site),
//! and otherwise the field each site gives it under, with fallbacks so a name never says "None".

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::metadata::{TagLanguage, VideoInfo, tag_list};
use crate::name_parts::{NamePart, join_leaving_out};
use crate::rules::{self, MissingValues};

/// The account, the post's date, its ID and the file's place in it: "natgeo 2026-11-04 DfPQchkG1tg 1".
pub const DEFAULT_POST_FILE_NAME: &str = "{account} {date} {post} {number}";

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
            Self::Tags | Self::TagsJa => tag_list(&video.tags, TagLanguage::AsWritten),
            Self::TagsEn => tag_list(&video.tags, TagLanguage::English),
            Self::TagsBoth => tag_list(&video.tags, TagLanguage::Both),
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
    filled_file_name(template, video, false)
}

/// A post's first file named by a rule's or Settings' `template` (from `fill_rule_name`), as the Rules editor's
/// examples from the history show it: as `shared_file_name` fills a file host's, with `{numberIfMany}` 1 when the post
/// holds several files. gallery-dl's own fields (the account's handle on its site) aren't known here, so `{account}` is
/// the uploader's name.
pub fn example_post_file_name(template: &str, video: &VideoInfo) -> String {
    filled_file_name(template, video, video.post_file_count().unwrap_or(1) > 1)
}

/// `shared_file_name`, with `{numberIfMany}` 1 when `several` (else left out).
fn filled_file_name(template: &str, video: &VideoInfo, several: bool) -> String {
    let site = rules::site_name(video);
    let pieces: Vec<NamePart> = parse(template)
        .unwrap_or_default()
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
    let text = join_leaving_out(&pieces);
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    rules::safe_folder_name(&collapsed, &rules::safe_folder_name(&video.title, "File"))
}

/// gallery-dl's `-f` format for the files of `post`, named by `template` (from `check`; one that doesn't pass falls
/// back to the default), with the file's extension after it. A placeholder whose value isn't known (a post without
/// a date) is left out with the text that separates it from the one before, so no name has "None" or two spaces.
pub fn gallery_format(template: &str, post: &VideoInfo) -> String {
    let parts = check(template)
        .ok()
        .and_then(|template| parse(&template).ok())
        .unwrap_or_else(|| parse(DEFAULT_POST_FILE_NAME).expect("the default name parses"));
    let pieces: Vec<NamePart> = parts
        .iter()
        .map(|part| match part {
            Part::Text(text) => NamePart::Text(literal(text)),
            Part::Group(group) => NamePart::Text(literal(&format!("{{{group}}}"))),
            Part::Tag => NamePart::Text(literal(&format!("{{{TAG_PLACEHOLDER}}}"))),
            Part::Placeholder(placeholder) => NamePart::Value(value(*placeholder, post)),
        })
        .collect();
    let mut format = join_leaving_out(&pieces);
    format.push_str(".{extension}");
    format
}

/// gallery-dl's `-f` format for a single-file post with a custom stem, keeping the file's extension.
pub(crate) fn literal_file_name(stem: &str) -> String {
    format!("{}.{{extension}}", literal(stem))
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
}
