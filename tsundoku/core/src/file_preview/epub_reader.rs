//! EPUB 3/2 book parser for sandboxed built-in reading (`container.xml` -> OPF -> TOC -> chapter XHTML).

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::LazyLock;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use regex::Regex;
use serde::Serialize;
use ts_rs::TS;
use zip::ZipArchive;

use super::text::sanitize_html;

const MAX_CHAPTER_BYTES: u64 = 2 * 1024 * 1024;
const MAX_INLINE_IMAGE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_INLINE_IMAGES_TOTAL: u64 = 8 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EpubChapterInfo {
    pub index: u32,
    pub title: String,
    pub href: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EpubChapterContent {
    pub index: u32,
    pub title: String,
    pub html: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpubBookSummary {
    pub title: Option<String>,
    pub author: Option<String>,
    pub chapters: Vec<EpubChapterInfo>,
}

static FULL_PATH_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)full-path\s*=\s*["']([^"']+)["']"#).expect("valid regex"));
static DC_TITLE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<dc:title[^>]*>(.*?)</dc:title>").expect("valid regex"));
static DC_CREATOR_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<dc:creator[^>]*>(.*?)</dc:creator>").expect("valid regex"));
static MANIFEST_ITEM_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<item\b([^>]+)>").expect("valid regex"));
static SPINE_ITEMREF_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<itemref\b([^>]+)>").expect("valid regex"));
static NAV_LINK_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?is)<a\b[^>]*href\s*=\s*["']([^"'#]+)(?:#[^"']*)?["'][^>]*>(.*?)</a>"#)
        .expect("valid regex")
});
static IMG_SRC_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?is)(<img\b[^>]*\bsrc\s*=\s*["'])([^"']+)(["'])"#).expect("valid regex")
});
static SVG_IMAGE_HREF_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?is)(<image\b[^>]*\b(?:xlink:)?href\s*=\s*["'])([^"']+)(["'])"#)
        .expect("valid regex")
});
static TAG_STRIP_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<[^>]+>").expect("valid regex"));

fn attr_value(attrs: &str, name: &str) -> Option<String> {
    let pattern = format!(r#"(?is)\b{name}\s*=\s*(?:"([^"]*)"|'([^']*)')"#);
    let re = Regex::new(&pattern).ok()?;
    let caps = re.captures(attrs)?;
    caps.get(1)
        .or_else(|| caps.get(2))
        .map(|m| m.as_str().to_owned())
}

fn decode_entities(text: &str) -> String {
    text.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .trim()
        .to_owned()
}

fn read_zip_text(archive: &mut ZipArchive<File>, zip_path: &str, max_bytes: u64) -> Option<String> {
    let bytes = read_zip_bytes(archive, zip_path, max_bytes)?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn read_zip_bytes(
    archive: &mut ZipArchive<File>,
    zip_path: &str,
    max_bytes: u64,
) -> Option<Vec<u8>> {
    let normalized = zip_path.trim_start_matches('/');
    let mut entry = archive.by_name(normalized).ok()?;
    if entry.size() > max_bytes {
        return None;
    }
    let mut out = Vec::with_capacity(usize::try_from(entry.size()).unwrap_or(0));
    (&mut entry)
        .take(max_bytes + 1)
        .read_to_end(&mut out)
        .ok()?;
    if out.len() as u64 > max_bytes {
        return None;
    }
    Some(out)
}

fn resolve_zip_relative(base_dir: &str, rel: &str) -> String {
    let clean_rel = rel.split(['#', '?']).next().unwrap_or(rel);
    let mut parts: Vec<&str> = if clean_rel.starts_with('/') {
        Vec::new()
    } else {
        base_dir
            .split('/')
            .filter(|part| !part.is_empty())
            .collect()
    };
    let normalized = clean_rel.replace('\\', "/");
    for segment in normalized.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            seg => parts.push(seg),
        }
    }
    parts.join("/")
}

struct ParsedEpub {
    title: Option<String>,
    author: Option<String>,
    chapters: Vec<EpubChapterInfo>,
    archive: ZipArchive<File>,
}

fn open_and_parse(path: &Path) -> Result<ParsedEpub, super::FilePreviewError> {
    let file = File::open(path).map_err(|_| super::FilePreviewError::FileMissing {
        path: path.display().to_string(),
    })?;
    let mut archive =
        ZipArchive::new(file).map_err(|error| super::FilePreviewError::DamagedArchive {
            detail: error.to_string(),
        })?;
    let container = read_zip_text(&mut archive, "META-INF/container.xml", MAX_CHAPTER_BYTES)
        .ok_or_else(|| super::FilePreviewError::DamagedArchive {
            detail: "EPUB is missing META-INF/container.xml".to_owned(),
        })?;
    let opf_path = FULL_PATH_RE
        .captures(&container)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_owned())
        .ok_or_else(|| super::FilePreviewError::DamagedArchive {
            detail: "EPUB container.xml has no rootfile".to_owned(),
        })?;
    let opf_dir = opf_path
        .rsplit_once('/')
        .map_or("", |(dir, _)| dir)
        .to_owned();
    let opf = read_zip_text(&mut archive, &opf_path, MAX_CHAPTER_BYTES).ok_or_else(|| {
        super::FilePreviewError::DamagedArchive {
            detail: format!("EPUB is missing {opf_path}"),
        }
    })?;

    let title = DC_TITLE_RE
        .captures(&opf)
        .and_then(|c| c.get(1))
        .map(|m| decode_entities(&TAG_STRIP_RE.replace_all(m.as_str(), "")))
        .filter(|s| !s.is_empty());
    let author = DC_CREATOR_RE
        .captures(&opf)
        .and_then(|c| c.get(1))
        .map(|m| decode_entities(&TAG_STRIP_RE.replace_all(m.as_str(), "")))
        .filter(|s| !s.is_empty());

    let mut manifest_hrefs: HashMap<String, String> = HashMap::new();
    let mut nav_zip_path: Option<String> = None;
    for caps in MANIFEST_ITEM_RE.captures_iter(&opf) {
        let attrs = &caps[1];
        if let (Some(id), Some(href)) = (attr_value(attrs, "id"), attr_value(attrs, "href")) {
            let full = resolve_zip_relative(&opf_dir, &href);
            if attr_value(attrs, "properties")
                .is_some_and(|props| props.split_whitespace().any(|p| p == "nav"))
            {
                nav_zip_path = Some(full.clone());
            }
            manifest_hrefs.insert(id, full);
        }
    }

    let mut nav_titles: HashMap<String, String> = HashMap::new();
    if let Some(ref nav_path) = nav_zip_path
        && let Some(nav_html) = read_zip_text(&mut archive, nav_path, MAX_CHAPTER_BYTES)
    {
        let nav_dir = nav_path.rsplit_once('/').map_or("", |(dir, _)| dir);
        for caps in NAV_LINK_RE.captures_iter(&nav_html) {
            let target = resolve_zip_relative(nav_dir, &caps[1]);
            let label = decode_entities(&TAG_STRIP_RE.replace_all(&caps[2], ""));
            if !label.is_empty() {
                nav_titles.entry(target).or_insert(label);
            }
        }
    }

    let mut chapters = Vec::new();
    for caps in SPINE_ITEMREF_RE.captures_iter(&opf) {
        if let Some(idref) = attr_value(&caps[1], "idref")
            && let Some(href) = manifest_hrefs.get(&idref)
        {
            let index = u32::try_from(chapters.len()).unwrap_or(u32::MAX);
            let label = nav_titles
                .get(href)
                .cloned()
                .unwrap_or_else(|| format!("Chapter {}", index + 1));
            chapters.push(EpubChapterInfo {
                index,
                title: label,
                href: href.clone(),
            });
        }
    }

    Ok(ParsedEpub {
        title,
        author,
        chapters,
        archive,
    })
}

pub fn inspect_epub(path: &Path) -> Result<EpubBookSummary, super::FilePreviewError> {
    let parsed = open_and_parse(path)?;
    Ok(EpubBookSummary {
        title: parsed.title,
        author: parsed.author,
        chapters: parsed.chapters,
    })
}

pub fn read_epub_chapter(
    path: &Path,
    chapter_index: u32,
) -> Result<EpubChapterContent, super::FilePreviewError> {
    let mut parsed = open_and_parse(path)?;
    let chapter = parsed
        .chapters
        .get(chapter_index as usize)
        .cloned()
        .ok_or(super::FilePreviewError::NotFound)?;
    let raw_xhtml = read_zip_text(&mut parsed.archive, &chapter.href, MAX_CHAPTER_BYTES)
        .ok_or(super::FilePreviewError::NotFound)?;
    let sanitized = sanitize_html(&raw_xhtml);
    let chapter_dir = chapter
        .href
        .rsplit_once('/')
        .map_or("", |(dir, _)| dir)
        .to_owned();
    let inlined = inline_epub_images(&mut parsed.archive, &chapter_dir, &sanitized);
    let themed = wrap_epub_html(&chapter.title, &inlined);
    Ok(EpubChapterContent {
        index: chapter.index,
        title: chapter.title,
        html: themed,
    })
}

fn image_mime_for_zip_path(path: &str) -> &'static str {
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match ext.as_str() {
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        _ => "image/jpeg",
    }
}

fn inline_epub_images(archive: &mut ZipArchive<File>, base_dir: &str, html: &str) -> String {
    let mut remaining = MAX_INLINE_IMAGES_TOTAL;
    let mut replace_refs = |input: &str, regex: &Regex| -> String {
        regex
            .replace_all(input, |caps: &regex::Captures| {
                let prefix = &caps[1];
                let src = &caps[2];
                let suffix = &caps[3];
                if src.starts_with("data:") || src.starts_with("http:") || src.starts_with("https:")
                {
                    return format!("{prefix}{suffix}");
                }
                let full_path = resolve_zip_relative(base_dir, src);
                let budget = remaining.min(MAX_INLINE_IMAGE_BYTES);
                if let Some(bytes) = read_zip_bytes(archive, &full_path, budget) {
                    remaining = remaining.saturating_sub(bytes.len() as u64);
                    let mime = image_mime_for_zip_path(&full_path);
                    let b64 = STANDARD.encode(&bytes);
                    format!("{prefix}data:{mime};base64,{b64}{suffix}")
                } else {
                    format!("{prefix}{src}{suffix}")
                }
            })
            .into_owned()
    };
    let step1 = replace_refs(html, &IMG_SRC_RE);
    replace_refs(&step1, &SVG_IMAGE_HREF_RE)
}

fn wrap_epub_html(title: &str, body_or_doc: &str) -> String {
    let escaped_title = crate::epub::escape(title);
    let style = r#"
<style>
  :root { color-scheme: light dark; }
  html, body {
    margin: 0;
    padding: 0;
    font-family: "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif;
    font-size: 16px;
    line-height: 1.7;
    background: light-dark(#ffffff, #1b1b1f);
    color: light-dark(#1a1a1d, #e7e7ec);
  }
  body {
    max-width: 46rem;
    margin: 0 auto;
    padding: 2rem 1.75rem 3rem;
    overflow-wrap: anywhere;
  }
  img, svg { max-width: 100%; height: auto; }
  ruby rt { font-size: 0.65em; opacity: 0.85; }
  a { color: light-dark(#165e83, #74bce3); }
</style>"#;
    if body_or_doc.contains("<head") {
        body_or_doc.replacen("<head>", &format!("<head>{style}"), 1)
    } else {
        format!(
            "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><title>{escaped_title}</title>{style}</head><body>{body_or_doc}</body></html>"
        )
    }
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use crate::epub::{self, Book, Cover, Page};

    use super::*;

    #[test]
    fn parses_tsundoku_epub_chapters_and_reads_sanitized_html() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("Novel.epub");
        let book = Book {
            identifier: "urn:uuid:1234".to_owned(),
            title: "Starlight Story".to_owned(),
            author: Some("Author Name".to_owned()),
            language: "en".to_owned(),
            date: Some("2026-12-01".to_owned()),
            description: None,
            subjects: Vec::new(),
            cover: Some(Cover {
                bytes: b"fakeimg".to_vec(),
                media_type: "image/png".to_owned(),
            }),
            pages: vec![
                Page {
                    title: Some("Opening".to_owned()),
                    body: "<p>First chapter<script>alert(1)</script></p>".to_owned(),
                },
                Page {
                    title: Some("Second".to_owned()),
                    body: "<p>Second chapter</p>".to_owned(),
                },
            ],
        };
        epub::write(&book, &path).unwrap();

        let summary = inspect_epub(&path).unwrap();
        assert_eq!(summary.title.as_deref(), Some("Starlight Story"));
        assert_eq!(summary.author.as_deref(), Some("Author Name"));
        assert!(summary.chapters.iter().any(|c| c.title == "Opening"));

        let opening_idx = summary
            .chapters
            .iter()
            .find(|c| c.title == "Opening")
            .unwrap()
            .index;
        let chapter = read_epub_chapter(&path, opening_idx).unwrap();
        assert!(chapter.html.contains("First chapter"));
        assert!(!chapter.html.contains("alert(1)"));
    }
}
