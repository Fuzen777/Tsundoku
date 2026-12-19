//! File kind, MIME type, text dialect, and WebView2 native-playback classification.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// High-level preview renderer kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum PreviewKind {
    Image,
    Video,
    Audio,
    Pdf,
    Text,
    Markdown,
    Html,
    Epub,
    Comic,
    Archive,
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum TextFormat {
    Plain,
    Markdown,
    Json,
    Subtitle,
    Nfo,
    Code,
    Html,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ArchiveFormat {
    Zip,
    SevenZip,
    Rar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ComicFormat {
    Cbz,
    Cbr,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileClassification {
    pub kind: PreviewKind,
    pub mime: &'static str,
    pub text_format: Option<TextFormat>,
    pub archive_format: Option<ArchiveFormat>,
    pub comic_format: Option<ComicFormat>,
    pub needs_ffmpeg: bool,
}

/// Windows executable, installer, and script extensions treated as executables on double-click.
pub const EXECUTABLE_EXTENSIONS: &[&str] = &[
    "exe",
    "msi",
    "msix",
    "msixbundle",
    "appx",
    "appxbundle",
    "bat",
    "cmd",
    "com",
    "ps1",
    "psm1",
    "psd1",
    "vbs",
    "vbe",
    "wsf",
    "wsh",
    "jse",
    "scr",
    "pif",
    "reg",
    "hta",
    "cpl",
    "msc",
    "jar",
    "lnk",
];

pub fn is_executable_extension(ext: &str) -> bool {
    let lower = ext.to_ascii_lowercase();
    EXECUTABLE_EXTENSIONS.contains(&lower.as_str())
}

pub fn is_executable_name(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(is_executable_extension)
}

pub fn classify_path(path: &Path) -> FileClassification {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let magic = read_magic(path);
    classify_extension_and_magic(&ext, &magic)
}

pub fn classify_name(name: &str) -> FileClassification {
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    classify_extension_and_magic(&ext, &[])
}

pub fn classify_extension_and_magic(ext: &str, magic: &[u8]) -> FileClassification {
    let out =
        |kind, mime, text_format, archive_format, comic_format, needs_ffmpeg| FileClassification {
            kind,
            mime,
            text_format,
            archive_format,
            comic_format,
            needs_ffmpeg,
        };
    match ext {
        // Native WebView2 images
        "jpg" | "jpeg" | "jfif" => out(PreviewKind::Image, "image/jpeg", None, None, None, false),
        "png" | "apng" => out(PreviewKind::Image, "image/png", None, None, None, false),
        "gif" => out(PreviewKind::Image, "image/gif", None, None, None, false),
        "webp" => out(PreviewKind::Image, "image/webp", None, None, None, false),
        "avif" => out(PreviewKind::Image, "image/avif", None, None, None, false),
        "bmp" => out(PreviewKind::Image, "image/bmp", None, None, None, false),
        "ico" => out(PreviewKind::Image, "image/x-icon", None, None, None, false),
        "svg" => out(PreviewKind::Image, "image/svg+xml", None, None, None, false),
        // Still images requiring ffmpeg -> PNG conversion
        "heic" | "heif" | "tif" | "tiff" | "psd" | "jxl" | "tga" | "ppm" | "pgm" | "pbm"
        | "exr" | "hdr" | "dds" | "qoi" => {
            out(PreviewKind::Image, "image/png", None, None, None, true)
        }
        // Native WebView2 video candidates (checked by extension/container; ffprobe refines further)
        "mp4" | "m4v" => out(PreviewKind::Video, "video/mp4", None, None, None, false),
        "webm" => out(PreviewKind::Video, "video/webm", None, None, None, false),
        "ogv" => out(PreviewKind::Video, "video/ogg", None, None, None, false),
        "mov" => out(
            PreviewKind::Video,
            "video/quicktime",
            None,
            None,
            None,
            true,
        ),
        // Videos requiring remux/transcode (notably Best Video `.mkv`)
        "mkv" | "avi" | "flv" | "wmv" | "ts" | "m2ts" | "mpg" | "mpeg" | "3gp" => {
            out(PreviewKind::Video, "video/mp4", None, None, None, true)
        }
        // Native WebView2 audio
        "mp3" => out(PreviewKind::Audio, "audio/mpeg", None, None, None, false),
        "m4a" | "aac" => out(PreviewKind::Audio, "audio/mp4", None, None, None, false),
        "wav" => out(PreviewKind::Audio, "audio/wav", None, None, None, false),
        "ogg" | "oga" | "opus" => out(PreviewKind::Audio, "audio/ogg", None, None, None, false),
        "flac" => out(PreviewKind::Audio, "audio/flac", None, None, None, false),
        // Audio requiring ffmpeg conversion
        "wma" | "aif" | "aiff" | "ape" | "wv" | "mka" | "ac3" | "dts" | "alac" | "amr" => {
            out(PreviewKind::Audio, "audio/mp4", None, None, None, true)
        }
        // Documents & books
        "pdf" => out(PreviewKind::Pdf, "application/pdf", None, None, None, false),
        "epub" => out(
            PreviewKind::Epub,
            "application/epub+zip",
            None,
            None,
            None,
            false,
        ),
        "cbz" => out(
            PreviewKind::Comic,
            "application/vnd.comicbook+zip",
            None,
            None,
            Some(ComicFormat::Cbz),
            false,
        ),
        "cbr" => out(
            PreviewKind::Comic,
            "application/vnd.comicbook-rar",
            None,
            None,
            Some(ComicFormat::Cbr),
            false,
        ),
        // Text & structured formats
        "md" | "markdown" => out(
            PreviewKind::Markdown,
            "text/markdown; charset=utf-8",
            Some(TextFormat::Markdown),
            None,
            None,
            false,
        ),
        "html" | "htm" => out(
            PreviewKind::Html,
            "text/html; charset=utf-8",
            Some(TextFormat::Html),
            None,
            None,
            false,
        ),
        "json" | "jsonl" => out(
            PreviewKind::Text,
            "application/json; charset=utf-8",
            Some(TextFormat::Json),
            None,
            None,
            false,
        ),
        "srt" | "vtt" | "ass" | "ssa" | "sub" => out(
            PreviewKind::Text,
            "text/plain; charset=utf-8",
            Some(TextFormat::Subtitle),
            None,
            None,
            false,
        ),
        "nfo" | "diz" => out(
            PreviewKind::Text,
            "text/plain; charset=utf-8",
            Some(TextFormat::Nfo),
            None,
            None,
            false,
        ),
        "txt" | "log" | "csv" | "tsv" | "ini" | "cfg" | "conf" | "cue" | "m3u" | "m3u8" => out(
            PreviewKind::Text,
            "text/plain; charset=utf-8",
            Some(TextFormat::Plain),
            None,
            None,
            false,
        ),
        "rs" | "tsx" | "js" | "jsx" | "py" | "toml" | "yaml" | "yml" | "xml" | "css" | "sh"
        | "ps1" | "bat" | "cmd" | "sql" | "java" | "c" | "cc" | "cpp" | "h" | "hpp" | "go" => out(
            PreviewKind::Text,
            "text/plain; charset=utf-8",
            Some(TextFormat::Code),
            None,
            None,
            false,
        ),
        // Archives
        "zip" => out(
            PreviewKind::Archive,
            "application/zip",
            None,
            Some(ArchiveFormat::Zip),
            None,
            false,
        ),
        "7z" => out(
            PreviewKind::Archive,
            "application/x-7z-compressed",
            None,
            Some(ArchiveFormat::SevenZip),
            None,
            false,
        ),
        "rar" => out(
            PreviewKind::Archive,
            "application/vnd.rar",
            None,
            Some(ArchiveFormat::Rar),
            None,
            false,
        ),
        other => {
            if let Some(split_fmt) = split_archive_format(other, magic) {
                return out(
                    PreviewKind::Archive,
                    "application/octet-stream",
                    None,
                    Some(split_fmt),
                    None,
                    false,
                );
            }
            classify_magic(magic).unwrap_or_else(|| {
                out(
                    PreviewKind::Unsupported,
                    "application/octet-stream",
                    None,
                    None,
                    None,
                    false,
                )
            })
        }
    }
}

fn split_archive_format(ext: &str, magic: &[u8]) -> Option<ArchiveFormat> {
    if (ext.starts_with('r') || ext.starts_with('s'))
        && ext.len() == 3
        && ext[1..].bytes().all(|b| b.is_ascii_digit())
    {
        return Some(ArchiveFormat::Rar);
    }
    if ext.len() >= 3 && ext.bytes().all(|b| b.is_ascii_digit()) {
        if magic.starts_with(b"7z\xBC\xAF\x27\x1C") {
            return Some(ArchiveFormat::SevenZip);
        }
        if magic.starts_with(b"PK\x03\x04") || magic.starts_with(b"PK\x05\x06") {
            return Some(ArchiveFormat::Zip);
        }
    }
    None
}

fn classify_magic(magic: &[u8]) -> Option<FileClassification> {
    let img = |mime| FileClassification {
        kind: PreviewKind::Image,
        mime,
        text_format: None,
        archive_format: None,
        comic_format: None,
        needs_ffmpeg: false,
    };
    if magic.starts_with(b"%PDF-") {
        return Some(FileClassification {
            kind: PreviewKind::Pdf,
            mime: "application/pdf",
            text_format: None,
            archive_format: None,
            comic_format: None,
            needs_ffmpeg: false,
        });
    }
    if magic.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(img("image/png"));
    }
    if magic.starts_with(b"\xFF\xD8\xFF") {
        return Some(img("image/jpeg"));
    }
    if magic.starts_with(b"GIF87a") || magic.starts_with(b"GIF89a") {
        return Some(img("image/gif"));
    }
    if magic.len() >= 12 && &magic[..4] == b"RIFF" && &magic[8..12] == b"WEBP" {
        return Some(img("image/webp"));
    }
    if magic.starts_with(b"\x1A\x45\xDF\xA3") {
        return Some(FileClassification {
            kind: PreviewKind::Video,
            mime: "video/mp4",
            text_format: None,
            archive_format: None,
            comic_format: None,
            needs_ffmpeg: true,
        });
    }
    None
}

fn read_magic(path: &Path) -> [u8; 16] {
    let mut buf = [0_u8; 16];
    if let Ok(mut file) = File::open(path) {
        let _ = file.read(&mut buf);
    }
    buf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_extensions_and_svg_strictly_as_image() {
        let svg = classify_name("vector.svg");
        assert_eq!(svg.kind, PreviewKind::Image);
        assert_eq!(svg.mime, "image/svg+xml");
        assert!(!svg.needs_ffmpeg);

        let mkv = classify_name("clip.mkv");
        assert_eq!(mkv.kind, PreviewKind::Video);
        assert!(mkv.needs_ffmpeg);

        let heic = classify_name("photo.heic");
        assert_eq!(heic.kind, PreviewKind::Image);
        assert!(heic.needs_ffmpeg);

        let epub = classify_name("novel.epub");
        assert_eq!(epub.kind, PreviewKind::Epub);

        let cbz = classify_name("chapter.cbz");
        assert_eq!(cbz.kind, PreviewKind::Comic);
        assert_eq!(cbz.comic_format, Some(ComicFormat::Cbz));

        let cbr = classify_name("chapter.cbr");
        assert_eq!(cbr.kind, PreviewKind::Comic);
        assert_eq!(cbr.comic_format, Some(ComicFormat::Cbr));

        let iso = classify_name("ubuntu.iso");
        assert_eq!(iso.kind, PreviewKind::Unsupported);
    }

    #[test]
    fn identifies_executable_extensions_case_insensitively() {
        for name in [
            "setup.exe",
            "INSTALLER.MSI",
            "bundle.msix",
            "run.bat",
            "script.cmd",
            "old.com",
            "tool.ps1",
            "hook.vbs",
            "job.wsf",
            "saver.scr",
            "patch.reg",
        ] {
            assert!(is_executable_name(name), "expected executable: {name}");
        }
        assert!(is_executable_extension("EXE"));
        for name in [
            "clip.mp4",
            "photo.jpg",
            "archive.zip",
            "module.js",
            "notes.txt",
            "ubuntu.iso",
            "README",
        ] {
            assert!(!is_executable_name(name), "unexpected executable: {name}");
        }
    }
}
