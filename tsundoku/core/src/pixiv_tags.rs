//! Pixiv banned tags matching and normalization (Settings → Downloads → Posts of Images).
//!
//! Matches case-insensitively against both a Pixiv tag's original Japanese name and its English translation,
//! supporting exact matching by default and optional `*` wildcards for partial matching.

use std::collections::HashSet;

use crate::metadata::{VideoInfo, VideoTag};

/// Normalizes a user-configured banned tag list: trims surrounding whitespace, strips leading `#`, drops blanks,
/// and deduplicates case-insensitively while preserving first-seen casing and order.
pub fn normalize(tags: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for raw in tags {
        let cleaned = clean(&raw);
        if !cleaned.is_empty() && seen.insert(cleaned.to_lowercase()) {
            out.push(cleaned.to_owned());
        }
    }
    out
}

/// Whether `video` comes from Pixiv (artwork or novel).
pub fn is_pixiv(video: &VideoInfo) -> bool {
    video.site.eq_ignore_ascii_case("pixiv") || video.site_name.eq_ignore_ascii_case("pixiv.net")
}

/// Matches one banned-tag `pattern` against one tag `candidate`, ignoring case and leading `#`.
/// Patterns without `*` match exactly; `*` matches zero or more Unicode characters.
pub fn pattern_matches(pattern: &str, candidate: &str) -> bool {
    let pattern = clean(pattern).to_lowercase();
    let candidate = clean(candidate).to_lowercase();
    if pattern.is_empty() || candidate.is_empty() {
        return false;
    }
    if !pattern.contains('*') {
        return pattern == candidate;
    }
    glob_match(&pattern, &candidate)
}

/// Whether a single tag matches any configured banned pattern on either its original name or its English translation.
pub fn matches_tag(tag: &VideoTag, patterns: &[String]) -> bool {
    patterns.iter().any(|pattern| {
        pattern_matches(pattern, &tag.name)
            || tag
                .english
                .as_deref()
                .is_some_and(|english| pattern_matches(pattern, english))
    })
}

/// Whether `video` is a Pixiv work (artwork or novel) carrying at least one banned tag.
pub fn is_banned(video: &VideoInfo, patterns: &[String]) -> bool {
    !patterns.is_empty()
        && is_pixiv(video)
        && video.tags.iter().any(|tag| matches_tag(tag, patterns))
}

fn clean(raw: &str) -> &str {
    raw.trim().trim_start_matches('#').trim()
}

fn glob_match(pattern: &str, candidate: &str) -> bool {
    let pat: Vec<char> = pattern.chars().collect();
    let txt: Vec<char> = candidate.chars().collect();
    let (mut pi, mut ti) = (0_usize, 0_usize);
    let mut star: Option<usize> = None;
    let mut backtrack_ti = 0_usize;

    while ti < txt.len() {
        if pi < pat.len() && pat[pi] == '*' {
            star = Some(pi);
            backtrack_ti = ti;
            pi += 1;
        } else if pi < pat.len() && pat[pi] == txt[ti] {
            pi += 1;
            ti += 1;
        } else if let Some(star_idx) = star {
            pi = star_idx + 1;
            backtrack_ti += 1;
            ti = backtrack_ti;
        } else {
            return false;
        }
    }
    while pi < pat.len() && pat[pi] == '*' {
        pi += 1;
    }
    pi == pat.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixiv_video(tags: Vec<VideoTag>) -> VideoInfo {
        VideoInfo {
            site: "pixiv".to_owned(),
            site_name: "pixiv.net".to_owned(),
            video_id: "12345".to_owned(),
            url: "https://www.pixiv.net/artworks/12345".to_owned(),
            title: "Work".to_owned(),
            uploader: Some("Artist".to_owned()),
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
            tags,
            pixiv: None,
            fanbox: None,
            links: Vec::new(),
            trackers: Vec::new(),
            direct: None,
            checksum: None,
        }
    }

    #[test]
    fn normalizes_trims_strips_hashes_and_dedupes() {
        let normalized = normalize(vec![
            " #R-18G ".to_owned(),
            "r-18g".to_owned(),
            "".to_owned(),
            "###".to_owned(),
            "  原神  ".to_owned(),
            "AI*".to_owned(),
        ]);
        assert_eq!(normalized, vec!["R-18G", "原神", "AI*"]);
    }

    #[test]
    fn matches_exact_japanese_and_english_tags_case_insensitively() {
        let video = pixiv_video(vec![
            VideoTag::named("R-18"),
            VideoTag {
                name: "原神".to_owned(),
                english: Some("Genshin Impact".to_owned()),
            },
        ]);
        assert!(!is_banned(&video, &["R-18G".to_owned()]));
        assert!(is_banned(&video, &["r-18".to_owned()]));
        assert!(is_banned(&video, &["#原神".to_owned()]));
        assert!(is_banned(&video, &["genshin impact".to_owned()]));
        assert!(!is_banned(&video, &["genshin".to_owned()]));
    }

    #[test]
    fn supports_unicode_star_wildcards() {
        assert!(pattern_matches("*guro*", "ero guro"));
        assert!(pattern_matches("AI*", "AI生成"));
        assert!(pattern_matches("*1000users*", "オリジナル1000users入り"));
        assert!(pattern_matches("a*b*c", "axxxbyyyc"));
        assert!(pattern_matches("**AI**", "AI"));
        assert!(!pattern_matches("AI*", "maid"));
        assert!(!pattern_matches("AI*", "hair"));
        assert!(!pattern_matches("a*b*c", "axxxc"));
        assert!(!pattern_matches("", "anything"));
        assert!(!pattern_matches("anything", ""));
    }

    #[test]
    fn applies_to_pixiv_artworks_and_novels_only() {
        let mut twitter = pixiv_video(vec![VideoTag::named("R-18G")]);
        twitter.site = "twitter".to_owned();
        twitter.site_name = "x.com".to_owned();
        assert!(!is_banned(&twitter, &["R-18G".to_owned()]));

        let mut novel = pixiv_video(vec![VideoTag::named("R-18G")]);
        novel.url = "https://www.pixiv.net/novel/show.php?id=999".to_owned();
        assert!(is_banned(&novel, &["R-18G".to_owned()]));
        assert!(!is_banned(&novel, &[]));
    }
}
