//! Smart primary-file selection when **Open File** (or double-click open) acts on an unpacked multi-file archive or
//! multi-file download, across Downloads, History, and Torrents.

use std::fs;
use std::path::{Component, Path, PathBuf};

/// A candidate existing file on disk considered for primary-file opening.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidateFile {
    pub path: PathBuf,
    pub size: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Tier {
    Support = 0,
    HelperExecutable = 1,
    Other = 2,
    Image = 3,
    Document = 4,
    Media = 5,
    PrimaryExecutable = 6,
}

const EXECUTABLE_EXTENSIONS: &[&str] = &["exe", "msi", "bat", "cmd"];
const BINARY_EXECUTABLE_EXTENSIONS: &[&str] = &["exe", "msi"];

const MEDIA_EXTENSIONS: &[&str] = &[
    "mp4", "mkv", "webm", "avi", "mov", "m4v", "wmv", "flv", "ts", "m2ts", "mpg", "mpeg", "ogv",
    "3gp", "mp3", "flac", "m4a", "ogg", "opus", "wav", "aac", "wma", "alac", "aiff", "ape", "wv",
];

const DOCUMENT_EXTENSIONS: &[&str] = &[
    "epub", "pdf", "cbz", "cbr", "cb7", "cbt", "mobi", "azw", "azw3", "djvu", "fb2", "docx", "doc",
    "odt", "rtf", "pptx", "xlsx", "html", "htm",
];

const IMAGE_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "webp", "gif", "avif", "jxl", "bmp", "tif", "tiff", "heic", "heif",
    "svg", "psd",
];

const SUPPORT_EXTENSIONS: &[&str] = &[
    "ico", "cur", "ani", "dll", "so", "dylib", "sys", "drv", "ocx", "pdb", "lib", "exp", "ini",
    "cfg", "conf", "toml", "yaml", "yml", "json", "xml", "plist", "manifest", "nfo", "sfv", "md5",
    "sha1", "sha256", "log", "txt", "md", "rst", "diz", "url", "bak", "tmp", "sig", "asc", "pem",
    "crt", "cat", "inf", "reg", "dat", "db", "sqlite", "bin", "pak", "idx", "sub", "srt", "ass",
    "ssa", "vtt", "lrc", "cue", "m3u", "m3u8",
];

const HELPER_SUBFOLDERS: &[&str] = &[
    "redist",
    "vcredist",
    "directx",
    "_commonredist",
    "support",
    "crashpad",
    "helpers",
];

const HELPER_NAME_PARTS: &[&str] = &[
    "unins",
    "uninstall",
    "crash",
    "crashpad",
    "crashreport",
    "crashhandler",
    "bugreport",
    "update",
    "updater",
    "autoupdate",
    "vc_redist",
    "vcredist",
    "redist",
    "dxsetup",
    "directx",
    "dotnet",
    "elevat",
    "helper",
    "reporter",
    "daemon",
    "service",
    "agent",
    "watchdog",
    "createdump",
    "squirrel",
    "webengineprocess",
];

const BOILERPLATE_PREFIXES: &[&str] = &[
    "readme",
    "license",
    "licence",
    "changelog",
    "changes",
    "history",
    "notice",
    "copying",
    "authors",
    "credits",
    "eula",
    "third_party",
    "third-party",
];

const NOISE_TITLE_TOKENS: &[&str] = &[
    "windows", "win64", "win32", "x64", "x86", "amd64", "arm64", "portable", "release", "setup",
    "zip", "rar", "7z",
];

/// Selects the best path to open for a download or torrent:
/// - Single-file items return that file directly.
/// - Multi-file items rank primary executables > media > ebooks/documents > images > other, deprioritizing helpers,
///   uninstallers, redistributables, and support/boilerplate files (`.ico`, `.dll`, `.nfo`, `README*`, …).
/// - Ambiguous top-level executables (no clear title match) and support-only packs open their folder instead.
pub fn choose_open_target(
    files: &[CandidateFile],
    title: Option<&str>,
    fallback_folder: Option<&Path>,
) -> Option<PathBuf> {
    if files.is_empty() {
        return None;
    }
    if files.len() == 1 {
        return Some(files[0].path.clone());
    }

    let common_raw = common_parent_dir(files);
    let folder_fallback = common_raw
        .as_deref()
        .filter(|dir| dir.is_dir())
        .map(Path::to_path_buf)
        .or_else(|| {
            fallback_folder
                .filter(|dir| dir.is_dir())
                .map(Path::to_path_buf)
        })
        .or_else(|| common_raw.clone())
        .or_else(|| fallback_folder.map(Path::to_path_buf));

    let classified: Vec<_> = files
        .iter()
        .enumerate()
        .map(|(index, candidate)| {
            let depth = relative_depth(&candidate.path, common_raw.as_deref());
            let tier = classify_file(&candidate.path, common_raw.as_deref());
            (index, candidate, depth, tier)
        })
        .collect();

    let best_tier = classified.iter().map(|(_, _, _, tier)| *tier).max()?;
    if best_tier == Tier::Support {
        return folder_fallback.or_else(|| Some(files[0].path.clone()));
    }

    let tier_matches: Vec<_> = classified
        .into_iter()
        .filter(|(_, _, _, tier)| *tier == best_tier)
        .collect();
    let min_depth = tier_matches
        .iter()
        .map(|(_, _, depth, _)| *depth)
        .min()
        .unwrap_or(0);
    let mut shallow: Vec<_> = tier_matches
        .into_iter()
        .filter(|(_, _, depth, _)| *depth == min_depth)
        .collect();

    if shallow.len() == 1 {
        return Some(shallow[0].1.path.clone());
    }

    let title_tokens = title.map(normalized_tokens).unwrap_or_default();
    if !title_tokens.is_empty() {
        let scored: Vec<_> = shallow
            .iter()
            .map(|item| title_match_score(&item.1.path, &title_tokens))
            .collect();
        let best_score = scored.iter().copied().max().unwrap_or(0);
        if best_score > 0 {
            shallow = shallow
                .into_iter()
                .zip(scored)
                .filter_map(|(item, score)| (score == best_score).then_some(item))
                .collect();
            if shallow.len() == 1 {
                return Some(shallow[0].1.path.clone());
            }
        }
    }

    if best_tier == Tier::PrimaryExecutable {
        let binaries: Vec<_> = shallow
            .iter()
            .copied()
            .filter(|(_, candidate, _, _)| is_binary_executable(&candidate.path))
            .collect();
        if !binaries.is_empty() && binaries.len() < shallow.len() {
            shallow = binaries;
            if shallow.len() == 1 {
                return Some(shallow[0].1.path.clone());
            }
        }
        return folder_fallback.or_else(|| Some(shallow[0].1.path.clone()));
    }

    let best = shallow
        .into_iter()
        .max_by(|(idx_a, cand_a, _, _), (idx_b, cand_b, _, _)| {
            file_size(cand_a)
                .cmp(&file_size(cand_b))
                .then_with(|| idx_b.cmp(idx_a))
        })?;
    Some(best.1.path.clone())
}

fn file_size(candidate: &CandidateFile) -> u64 {
    candidate
        .size
        .or_else(|| fs::metadata(&candidate.path).ok().map(|meta| meta.len()))
        .unwrap_or(0)
}

fn lowercase_extension(path: &Path) -> String {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default()
}

fn is_binary_executable(path: &Path) -> bool {
    let ext = lowercase_extension(path);
    BINARY_EXECUTABLE_EXTENSIONS.contains(&ext.as_str())
}

fn classify_file(path: &Path, common_root: Option<&Path>) -> Tier {
    let ext = lowercase_extension(path);
    let stem = path
        .file_stem()
        .and_then(|part| part.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();

    if EXECUTABLE_EXTENSIONS.contains(&ext.as_str()) {
        if is_helper_executable(&stem, path, common_root) {
            return Tier::HelperExecutable;
        }
        return Tier::PrimaryExecutable;
    }

    if SUPPORT_EXTENSIONS.contains(&ext.as_str())
        || BOILERPLATE_PREFIXES
            .iter()
            .any(|prefix| stem.starts_with(prefix))
    {
        return Tier::Support;
    }
    if MEDIA_EXTENSIONS.contains(&ext.as_str()) {
        return Tier::Media;
    }
    if DOCUMENT_EXTENSIONS.contains(&ext.as_str()) {
        return Tier::Document;
    }
    if IMAGE_EXTENSIONS.contains(&ext.as_str()) {
        return Tier::Image;
    }
    Tier::Other
}

fn is_helper_executable(lowercase_stem: &str, path: &Path, common_root: Option<&Path>) -> bool {
    if HELPER_NAME_PARTS
        .iter()
        .any(|needle| lowercase_stem.contains(needle))
    {
        return true;
    }
    let relative = common_root
        .and_then(|root| path.strip_prefix(root).ok())
        .unwrap_or(path);
    let Some(parent) = relative.parent() else {
        return false;
    };
    parent.components().any(|component| match component {
        Component::Normal(part) => part
            .to_str()
            .is_some_and(|name| HELPER_SUBFOLDERS.contains(&name.to_ascii_lowercase().as_str())),
        _ => false,
    })
}

fn common_parent_dir(files: &[CandidateFile]) -> Option<PathBuf> {
    let mut parents = files.iter().filter_map(|file| file.path.parent());
    let first: Vec<Component<'_>> = parents.next()?.components().collect();
    let mut prefix_len = first.len();
    for parent in parents {
        let components: Vec<Component<'_>> = parent.components().collect();
        prefix_len = first
            .iter()
            .take(prefix_len)
            .zip(components.iter())
            .take_while(|(a, b)| component_eq(a, b))
            .count();
        if prefix_len == 0 {
            return None;
        }
    }
    let mut common = PathBuf::new();
    for component in &first[..prefix_len] {
        common.push(component.as_os_str());
    }
    (!common.as_os_str().is_empty()).then_some(common)
}

fn component_eq(a: &Component<'_>, b: &Component<'_>) -> bool {
    #[cfg(windows)]
    {
        a.as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case(&b.as_os_str().to_string_lossy())
    }
    #[cfg(not(windows))]
    {
        a == b
    }
}

fn relative_depth(path: &Path, common_root: Option<&Path>) -> usize {
    let Some(root) = common_root else {
        return 0;
    };
    let Ok(relative) = path.strip_prefix(root) else {
        return 0;
    };
    relative
        .parent()
        .map_or(0, |parent| parent.components().count())
}

fn normalized_tokens(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        if ch.is_alphanumeric() {
            current.extend(ch.to_lowercase());
        } else if !current.is_empty() {
            push_meaningful_token(&mut tokens, std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        push_meaningful_token(&mut tokens, current);
    }
    tokens
}

fn push_meaningful_token(tokens: &mut Vec<String>, token: String) {
    if is_noise_or_version(&token) {
        return;
    }
    tokens.push(token);
}

fn is_noise_or_version(token: &str) -> bool {
    if NOISE_TITLE_TOKENS.contains(&token) {
        return true;
    }
    if token.chars().all(|ch| ch.is_ascii_digit()) {
        return true;
    }
    token
        .strip_prefix('v')
        .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|ch| ch.is_ascii_digit()))
}

fn title_match_score(path: &Path, title_tokens: &[String]) -> u8 {
    let stem = path
        .file_stem()
        .and_then(|part| part.to_str())
        .unwrap_or_default();
    let stem_tokens = normalized_tokens(stem);
    if stem_tokens.is_empty() || title_tokens.is_empty() {
        return 0;
    }
    let joined_stem = stem_tokens.concat();
    let joined_title = title_tokens.concat();
    if stem_tokens == title_tokens || joined_stem == joined_title {
        return 3;
    }
    let all_in_title = stem_tokens.iter().all(|token| title_tokens.contains(token));
    if all_in_title || (joined_stem.len() >= 3 && joined_title.contains(&joined_stem)) {
        return 2;
    }
    if stem_tokens
        .iter()
        .any(|token| token.len() >= 3 && title_tokens.contains(token))
    {
        return 1;
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(path: &str, size: Option<u64>) -> CandidateFile {
        CandidateFile {
            path: PathBuf::from(path),
            size,
        }
    }

    #[test]
    fn prefers_primary_exe_over_ico_dll_docs_and_helpers() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let files = vec![
            cand(&root.join("app.ico").to_string_lossy(), Some(4_096)),
            cand(&root.join("runtime.dll").to_string_lossy(), Some(200_000)),
            cand(&root.join("README.txt").to_string_lossy(), Some(1_024)),
            cand(&root.join("unins000.exe").to_string_lossy(), Some(900_000)),
            cand(
                &root.join("crashpad_handler.exe").to_string_lossy(),
                Some(600_000),
            ),
            cand(&root.join("MyApp.exe").to_string_lossy(), Some(1_500_000)),
        ];
        let picked = choose_open_target(&files, Some("MyApp-v2.0-win64.zip"), Some(root));
        assert_eq!(picked, Some(root.join("MyApp.exe")));
    }

    #[test]
    fn falls_back_to_folder_when_multiple_top_level_executables_are_ambiguous() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let files = vec![
            cand(&root.join("README.txt").to_string_lossy(), Some(512)),
            cand(&root.join("ToolA.exe").to_string_lossy(), Some(400_000)),
            cand(&root.join("ToolB.exe").to_string_lossy(), Some(420_000)),
        ];
        let picked = choose_open_target(&files, Some("Utility Pack"), Some(root));
        assert_eq!(picked, Some(root.to_path_buf()));
    }

    #[test]
    fn uses_title_tiebreaker_among_multiple_executables() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let files = vec![
            cand(&root.join("CliTool.exe").to_string_lossy(), Some(400_000)),
            cand(&root.join("MyApp.exe").to_string_lossy(), Some(350_000)),
        ];
        let picked = choose_open_target(&files, Some("MyApp-v2.0-win64.zip"), Some(root));
        assert_eq!(picked, Some(root.join("MyApp.exe")));
    }

    #[test]
    fn prefers_shallower_root_executable_over_nested_executable() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("bin")).unwrap();
        let files = vec![
            cand(
                &root.join("bin").join("sub.exe").to_string_lossy(),
                Some(2_000_000),
            ),
            cand(&root.join("Launcher.exe").to_string_lossy(), Some(500_000)),
        ];
        let picked = choose_open_target(&files, Some("Archive"), Some(root));
        assert_eq!(picked, Some(root.join("Launcher.exe")));
    }

    #[test]
    fn prefers_largest_media_and_document_over_boilerplate_or_cover_image() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let media_pack = vec![
            cand(&root.join("info.nfo").to_string_lossy(), Some(2_048)),
            cand(&root.join("cover.jpg").to_string_lossy(), Some(350_000)),
            cand(&root.join("sample.mkv").to_string_lossy(), Some(20_000_000)),
            cand(
                &root.join("Movie.mkv").to_string_lossy(),
                Some(2_000_000_000),
            ),
        ];
        assert_eq!(
            choose_open_target(&media_pack, Some("Movie Release"), Some(root)),
            Some(root.join("Movie.mkv"))
        );

        let ebook_pack = vec![
            cand(&root.join("readme.txt").to_string_lossy(), Some(300)),
            cand(&root.join("cover.jpg").to_string_lossy(), Some(500_000)),
            cand(&root.join("Book.epub").to_string_lossy(), Some(450_000)),
        ];
        assert_eq!(
            choose_open_target(&ebook_pack, Some("Novel"), Some(root)),
            Some(root.join("Book.epub"))
        );
    }

    #[test]
    fn support_only_pack_opens_common_folder_and_single_file_opens_directly() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let support_only = vec![
            cand(&root.join("a.dll").to_string_lossy(), Some(100)),
            cand(&root.join("b.ini").to_string_lossy(), Some(50)),
            cand(&root.join("README.txt").to_string_lossy(), Some(80)),
        ];
        assert_eq!(
            choose_open_target(&support_only, Some("Patch DLLs"), Some(root)),
            Some(root.to_path_buf())
        );

        let single_ico = vec![cand(&root.join("only.ico").to_string_lossy(), Some(128))];
        assert_eq!(
            choose_open_target(&single_ico, Some("Icon"), Some(root)),
            Some(root.join("only.ico"))
        );
    }
}
