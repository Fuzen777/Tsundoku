//! Whether libtorrent has a release newer than the one this build links, so the pin (`tsundoku/libtorrent/vcpkg/
//! pins.json`) gets bumped: looked for at most once a day in GitHub's list of arvidn/libtorrent's releases, and said
//! in Settings → About and once in a toast. Only copies built by whoever builds Tsundoku ask (the app crate decides:
//! a dev build, a portable copy built on a PC); a look that fails says nothing.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::app_info::compare_versions;
use crate::atomic_file::write_atomically;
use crate::debug_log::{self, Area};
use crate::tools::ToolError;
use crate::tools::github::{GitHub, Tries};

/// arvidn/libtorrent's latest releases, newest first. Its 2.0 and 2.1 lines release on the same days, so the newest
/// version is picked from the list rather than from `releases/latest`, which may name either.
const RELEASES_URL: &str = "https://api.github.com/repos/arvidn/libtorrent/releases?per_page=30";
/// The shortest time between two looks, in milliseconds: a day.
const LOOK_EVERY_MS: i64 = 24 * 60 * 60 * 1000;
/// Where the last look is kept, in the data folder.
const FILE_NAME: &str = "libtorrent-release.json";

/// A libtorrent release on GitHub.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LibtorrentRelease {
    /// Its version, as "2.1.4".
    pub version: String,
    /// Its page on GitHub.
    pub page: String,
}

/// What a copy that looks says about libtorrent: the version it links, and a newer release once one is out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LibtorrentNotice {
    /// The version this build links, as "2.1.3".
    pub linked: String,
    /// The newest release, when it's newer than `linked`.
    pub newer: Option<LibtorrentRelease>,
    /// `newer` is told for the first time: the UI shows a toast for it, once for each version.
    pub announce: bool,
}

/// What's kept between looks.
#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Kept {
    /// When GitHub was last asked (milliseconds), whether it answered or not.
    looked_at: Option<i64>,
    /// The newest release it named.
    newest: Option<LibtorrentRelease>,
    /// The last newer version announced.
    announced: Option<String>,
}

/// One release in GitHub's list.
#[derive(Debug, Deserialize)]
struct ListedRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    draft: bool,
}

/// libtorrent's releases, as last looked at, kept in the data folder.
pub struct LibtorrentReleases {
    file: PathBuf,
    app_version: String,
}

impl LibtorrentReleases {
    pub fn new(data_folder: &Path, app_version: &str) -> Self {
        Self {
            file: data_folder.join(FILE_NAME),
            app_version: app_version.to_owned(),
        }
    }

    /// What to say about libtorrent `linked` (the version it names itself by, as "2.1.3.0"), asking GitHub first when
    /// the last look is a day old. Blocks while it asks.
    pub fn notice(&self, linked: &str, now_ms: i64) -> LibtorrentNotice {
        notice_with(&self.file, linked, now_ms, || {
            GitHub::new(&self.app_version)?.json(RELEASES_URL, Tries::Once)
        })
    }
}

fn notice_with(
    file: &Path,
    linked: &str,
    now_ms: i64,
    ask: impl FnOnce() -> Result<Vec<ListedRelease>, ToolError>,
) -> LibtorrentNotice {
    let mut kept = read(file);
    // A clock set back counts as a day gone by, so a look in the future doesn't put the next one off.
    let due = kept
        .looked_at
        .is_none_or(|looked_at| now_ms >= looked_at + LOOK_EVERY_MS || now_ms < looked_at);
    if due {
        match ask() {
            Ok(releases) => kept.newest = newest(&releases),
            Err(error) => debug_log::write(
                Area::Web,
                format_args!("libtorrent's releases couldn't be read: {error}"),
            ),
        }
        kept.looked_at = Some(now_ms);
    }
    let linked = short_version(linked);
    let newer = kept
        .newest
        .clone()
        .filter(|release| compare_versions(&release.version, &linked).is_gt());
    let announce = newer
        .as_ref()
        .is_some_and(|release| kept.announced.as_deref() != Some(release.version.as_str()));
    if announce {
        kept.announced = newer.as_ref().map(|release| release.version.clone());
    }
    if due || announce {
        // Best effort: unsaved, the next start looks again and announces it again.
        if let Ok(contents) = serde_json::to_vec_pretty(&kept) {
            let _ = write_atomically(file, &contents);
        }
    }
    LibtorrentNotice {
        linked,
        newer,
        announce,
    }
}

/// The last look, or none when there's no file or it can't be read.
fn read(file: &Path) -> Kept {
    fs::read(file)
        .ok()
        .and_then(|contents| serde_json::from_slice(&contents).ok())
        .unwrap_or_default()
}

/// The newest release that isn't a draft or a pre-release, by version.
fn newest(releases: &[ListedRelease]) -> Option<LibtorrentRelease> {
    releases
        .iter()
        .filter(|release| !release.draft && !release.prerelease)
        .filter_map(|release| {
            let version = release.tag_name.strip_prefix('v')?;
            let numbered = !version.is_empty()
                && version
                    .split('.')
                    .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()));
            numbered.then(|| LibtorrentRelease {
                version: version.to_owned(),
                page: release.html_url.clone(),
            })
        })
        .max_by(|left, right| compare_versions(&left.version, &right.version))
}

/// libtorrent's own version ("2.1.3.0") as its releases name it ("2.1.3").
fn short_version(version: &str) -> String {
    let parts: Vec<&str> = version.trim().split('.').collect();
    if parts.len() > 3 {
        parts[..3].join(".")
    } else {
        version.trim().to_owned()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    const NOW: i64 = 1_765_000_000_000;

    fn listed(tag: &str) -> ListedRelease {
        ListedRelease {
            tag_name: tag.to_owned(),
            html_url: format!("https://github.com/arvidn/libtorrent/releases/tag/{tag}"),
            prerelease: tag.contains("-rc"),
            draft: false,
        }
    }

    /// GitHub's list as it was on 2026-12-10, newest first: the 2.0 and 2.1 lines side by side.
    fn releases(newest_tags: &[&str]) -> Vec<ListedRelease> {
        let mut tags = newest_tags.to_vec();
        tags.extend(["v2.1.3", "v2.0.16", "v2.1.2", "v2.1.0-rc3", "v1.2.20"]);
        tags.into_iter().map(listed).collect()
    }

    #[test]
    fn picks_the_newest_version_whatever_the_order() {
        let picked = newest(&releases(&["v2.0.17", "v2.2.0-rc1"])).unwrap();
        assert_eq!(picked.version, "2.1.3");
        assert_eq!(
            picked.page,
            "https://github.com/arvidn/libtorrent/releases/tag/v2.1.3"
        );

        let mut list = releases(&["v2.1.10"]);
        list.push(ListedRelease {
            draft: true,
            ..listed("v3.0.0")
        });
        list.push(listed("libtorrent-1_2_3"));
        assert_eq!(newest(&list).unwrap().version, "2.1.10");
        assert_eq!(newest(&[]), None);
    }

    #[test]
    fn names_its_own_version_as_releases_do() {
        assert_eq!(short_version("2.1.3.0"), "2.1.3");
        assert_eq!(short_version("2.1.3"), "2.1.3");
    }

    #[test]
    fn announces_a_newer_release_once_and_keeps_saying_it() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join(FILE_NAME);

        let first = notice_with(&file, "2.1.3.0", NOW, || Ok(releases(&["v2.1.4"])));
        let release = LibtorrentRelease {
            version: "2.1.4".to_owned(),
            page: "https://github.com/arvidn/libtorrent/releases/tag/v2.1.4".to_owned(),
        };
        assert_eq!(
            first,
            LibtorrentNotice {
                linked: "2.1.3".to_owned(),
                newer: Some(release.clone()),
                announce: true,
            }
        );

        // Within the day: GitHub isn't asked, and the release is still said, without a toast.
        let later = notice_with(&file, "2.1.3.0", NOW + 60_000, || {
            panic!("asked GitHub again within the day")
        });
        assert_eq!(later.newer, Some(release));
        assert!(!later.announce);

        // A day on, a newer one still is announced.
        let next_day = notice_with(&file, "2.1.3.0", NOW + LOOK_EVERY_MS, || {
            Ok(releases(&["v2.1.5", "v2.1.4"]))
        });
        assert_eq!(next_day.newer.unwrap().version, "2.1.5");
        assert!(next_day.announce);
    }

    #[test]
    fn says_nothing_once_the_build_links_the_newest() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join(FILE_NAME);
        let notice = notice_with(&file, "2.1.3.0", NOW, || Ok(releases(&[])));
        assert_eq!(notice.newer, None);
        assert!(!notice.announce);

        // The pin bumped after 2.1.4 was announced: nothing more to say.
        notice_with(&file, "2.1.3.0", NOW + LOOK_EVERY_MS, || {
            Ok(releases(&["v2.1.4"]))
        });
        let bumped = notice_with(&file, "2.1.4.0", NOW + LOOK_EVERY_MS + 1, || {
            panic!("asked GitHub again within the day")
        });
        assert_eq!(bumped.linked, "2.1.4");
        assert_eq!(bumped.newer, None);
        assert!(!bumped.announce);
    }

    #[test]
    fn a_failed_look_keeps_what_was_known_and_waits_a_day() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join(FILE_NAME);
        notice_with(&file, "2.1.3.0", NOW, || Ok(releases(&["v2.1.4"])));

        let asked = Cell::new(0);
        let offline = || {
            asked.set(asked.get() + 1);
            Err(ToolError::Network {
                detail: "offline".to_owned(),
            })
        };
        let failed = notice_with(&file, "2.1.3.0", NOW + LOOK_EVERY_MS, offline);
        assert_eq!(failed.newer.unwrap().version, "2.1.4");
        assert!(!failed.announce);
        notice_with(&file, "2.1.3.0", NOW + LOOK_EVERY_MS + 1, offline);
        assert_eq!(asked.get(), 1);
    }

    #[test]
    fn a_clock_set_back_looks_again() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join(FILE_NAME);
        notice_with(&file, "2.1.3.0", NOW, || Ok(releases(&[])));
        let asked = Cell::new(false);
        notice_with(&file, "2.1.3.0", NOW - 60_000, || {
            asked.set(true);
            Ok(releases(&[]))
        });
        assert!(asked.get());
    }

    #[test]
    fn a_damaged_file_counts_as_no_look() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join(FILE_NAME);
        fs::write(&file, b"{ not json").unwrap();
        let notice = notice_with(&file, "2.1.3.0", NOW, || Ok(releases(&["v2.1.4"])));
        assert!(notice.announce);
        assert_eq!(read(&file).looked_at, Some(NOW));
    }
}
