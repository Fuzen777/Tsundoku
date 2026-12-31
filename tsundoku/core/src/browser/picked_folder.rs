//! Detects whether a browser download caught once started (`OfferVia::Downloads`) was saved into a folder the
//! user picked by hand (Save Link As… / Save Image As…), so Tsundoku leaves it completely untouched.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::browsers::{self, BrowserProfile, BrowserRoots};

/// The browser's configured download folder(s) and whether it asks every time.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct BrowserDownloadConfig {
    pub default_dirs: Vec<PathBuf>,
    pub always_ask: bool,
}

/// Whether `path` (from `downloads.onCreated`) was saved outside the browser's default download folder (or while the
/// browser is set to always ask where to save), meaning the user picked a folder by hand.
pub fn is_picked_folder(path: &str, browser: Option<&str>) -> bool {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return false;
    }
    let config = load_config(browser);
    is_picked_folder_in(Path::new(trimmed), &config)
}

pub(crate) fn is_picked_folder_in(path: &Path, config: &BrowserDownloadConfig) -> bool {
    if config.always_ask {
        return true;
    }
    let Some(parent) = path.parent() else {
        return false;
    };
    if config.default_dirs.is_empty() {
        return false;
    }
    !config
        .default_dirs
        .iter()
        .any(|dir| same_folder(parent, dir))
}

fn load_config(browser: Option<&str>) -> BrowserDownloadConfig {
    if let Ok(profile_dir) = std::env::var("TSUNDOKU_BROWSER_PROFILE")
        && !profile_dir.trim().is_empty()
    {
        let profile = Path::new(profile_dir.trim());
        return if profile.join("Preferences").is_file() {
            chromium_profile_config(profile)
        } else {
            firefox_profile_config(profile)
        };
    }

    let wanted = browser.and_then(browsers::browser_named);
    let profiles: Vec<BrowserProfile> = BrowserRoots::of_this_user()
        .map(|roots| browsers::find_profiles(&roots))
        .unwrap_or_default()
        .into_iter()
        .filter(|profile| wanted.is_none_or(|browser| profile.browser == browser))
        .collect();

    if profiles.is_empty() {
        return BrowserDownloadConfig {
            default_dirs: dirs::download_dir().into_iter().collect(),
            always_ask: false,
        };
    }

    let mut config = BrowserDownloadConfig::default();
    let has_default = profiles.iter().any(|profile| profile.default);
    for profile in &profiles {
        let single = if profile.browser.is_firefox_family() {
            firefox_profile_config(&profile.path)
        } else {
            chromium_profile_config(&profile.path)
        };
        if !has_default || profile.default {
            config.always_ask |= single.always_ask;
        }
        for dir in single.default_dirs {
            if !config
                .default_dirs
                .iter()
                .any(|existing| same_folder(existing, &dir))
            {
                config.default_dirs.push(dir);
            }
        }
    }
    if config.default_dirs.is_empty()
        && let Some(downloads) = dirs::download_dir()
    {
        config.default_dirs.push(downloads);
    }
    config
}

pub(crate) fn firefox_profile_config(profile_dir: &Path) -> BrowserDownloadConfig {
    let mut folder_list: u64 = 1;
    let mut custom_dir: Option<PathBuf> = None;
    let mut use_download_dir = true;

    for name in ["prefs.js", "user.js"] {
        let Ok(text) = fs::read_to_string(profile_dir.join(name)) else {
            continue;
        };
        for (key, value) in parse_firefox_prefs(&text) {
            match key.as_str() {
                "browser.download.folderList" => {
                    if let Ok(list) = value.parse::<u64>() {
                        folder_list = list;
                    }
                }
                "browser.download.dir" => {
                    let unquoted = unescape_js_string(&value);
                    if !unquoted.is_empty() {
                        custom_dir = Some(PathBuf::from(unquoted));
                    }
                }
                "browser.download.useDownloadDir" => {
                    use_download_dir = value == "true";
                }
                _ => {}
            }
        }
    }

    let default_dir = match folder_list {
        0 => dirs::desktop_dir(),
        2 => custom_dir.or_else(dirs::download_dir),
        _ => dirs::download_dir(),
    };
    BrowserDownloadConfig {
        default_dirs: default_dir.into_iter().collect(),
        always_ask: !use_download_dir,
    }
}

pub(crate) fn chromium_profile_config(profile_dir: &Path) -> BrowserDownloadConfig {
    let Ok(bytes) = fs::read(profile_dir.join("Preferences")) else {
        return BrowserDownloadConfig {
            default_dirs: dirs::download_dir().into_iter().collect(),
            always_ask: false,
        };
    };
    let Ok(json) = serde_json::from_slice::<Value>(&bytes) else {
        return BrowserDownloadConfig {
            default_dirs: dirs::download_dir().into_iter().collect(),
            always_ask: false,
        };
    };
    let download = json.get("download");
    let custom_dir = download
        .and_then(|node| node.get("default_directory"))
        .and_then(Value::as_str)
        .filter(|path| !path.trim().is_empty())
        .map(PathBuf::from);
    let always_ask = download
        .and_then(|node| node.get("prompt_for_download"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    BrowserDownloadConfig {
        default_dirs: custom_dir.or_else(dirs::download_dir).into_iter().collect(),
        always_ask,
    }
}

fn parse_firefox_prefs(text: &str) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed
            .strip_prefix("user_pref(")
            .or_else(|| trimmed.strip_prefix("pref("))
        else {
            continue;
        };
        let Some(rest) = rest.strip_suffix(");").or_else(|| rest.strip_suffix(')')) else {
            continue;
        };
        let Some((raw_key, raw_value)) = rest.split_once(',') else {
            continue;
        };
        let key = raw_key.trim().trim_matches('"').to_owned();
        let value = raw_value.trim().to_owned();
        entries.push((key, value));
    }
    entries
}

fn unescape_js_string(raw: &str) -> String {
    let inner = raw
        .trim()
        .strip_prefix('"')
        .and_then(|text| text.strip_suffix('"'))
        .unwrap_or(raw.trim());
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('"') => out.push('"'),
                Some('\'') => out.push('\''),
                Some('/') => out.push('/'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn same_folder(first: &Path, second: &Path) -> bool {
    normalize_folder(first) == normalize_folder(second)
}

fn normalize_folder(path: &Path) -> String {
    path.to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_save_as_outside_default_download_folder() {
        let config = BrowserDownloadConfig {
            default_dirs: vec![PathBuf::from(r"C:\Users\Fuzen\Downloads")],
            always_ask: false,
        };
        assert!(!is_picked_folder_in(
            Path::new(r"C:\Users\Fuzen\Downloads\file.zip"),
            &config
        ));
        assert!(!is_picked_folder_in(
            Path::new(r"c:/users/fuzen/downloads/file.zip"),
            &config
        ));
        assert!(is_picked_folder_in(
            Path::new(r"D:\Mods\Picked\file.zip"),
            &config
        ));
        assert!(is_picked_folder_in(
            Path::new(r"C:\Users\Fuzen\Downloads\Sub\file.zip"),
            &config
        ));
    }

    #[test]
    fn reads_firefox_prefs_and_user_js_overrides() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(
            folder.path().join("prefs.js"),
            r#"user_pref("browser.download.folderList", 2);
user_pref("browser.download.dir", "D:\\ZenDownloads");
user_pref("browser.download.useDownloadDir", true);
"#,
        )
        .unwrap();
        fs::write(
            folder.path().join("user.js"),
            r#"user_pref("browser.download.dir", "D:\\Override\\Downloads");
"#,
        )
        .unwrap();

        let config = firefox_profile_config(folder.path());
        assert!(!config.always_ask);
        assert_eq!(
            config.default_dirs,
            vec![PathBuf::from(r"D:\Override\Downloads")]
        );
        assert!(!is_picked_folder_in(
            Path::new(r"D:\Override\Downloads\mod.zip"),
            &config
        ));
        assert!(is_picked_folder_in(
            Path::new(r"D:\Picked\mod.zip"),
            &config
        ));

        fs::write(
            folder.path().join("user.js"),
            r#"user_pref("browser.download.useDownloadDir", false);"#,
        )
        .unwrap();
        let ask_config = firefox_profile_config(folder.path());
        assert!(ask_config.always_ask);
        assert!(is_picked_folder_in(
            Path::new(r"D:\ZenDownloads\mod.zip"),
            &ask_config
        ));
    }

    #[test]
    fn reads_chromium_preferences_json() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(
            folder.path().join("Preferences"),
            r#"{"download":{"default_directory":"E:\\ChromeDownloads","prompt_for_download":false}}"#,
        )
        .unwrap();
        let config = chromium_profile_config(folder.path());
        assert!(!config.always_ask);
        assert_eq!(
            config.default_dirs,
            vec![PathBuf::from(r"E:\ChromeDownloads")]
        );
        assert!(!is_picked_folder_in(
            Path::new(r"E:\ChromeDownloads\a.zip"),
            &config
        ));
        assert!(is_picked_folder_in(Path::new(r"D:\Other\a.zip"), &config));
    }
}
