//! What's New after an update: the sections of CHANGELOG.md newer than the version Tsundoku last ran, up to the one
//! running; opened by hand, every section up to the one running. The app crate embeds CHANGELOG.md when it's built,
//! so a copy shows its own changes without the network.

use std::cmp::Ordering;

use serde::Serialize;
use ts_rs::TS;

use crate::app_info::compare_versions;
use crate::settings::{SettingsError, SettingsStore, WhatsNewSettings};

/// One version's section of CHANGELOG.md.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ChangelogSection {
    /// Such as "0.1.47".
    pub version: String,
    /// As the heading gives it, such as "2026-11-06".
    pub date: Option<String>,
    /// The section's Markdown under its heading: `### Added` and the like, then a list of changes.
    pub body: String,
}

/// Unread changes since the version that ran last, with the previous version for version tiles and
/// the user's auto-open preference (`Settings → Info → About`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WhatsNew {
    pub sections: Vec<ChangelogSection>,
    pub previous_version: Option<String>,
    pub auto_open: bool,
}

/// Every version's section, in the order the file has them (the newest first). A section starts at a `## <version>`
/// heading, with " · <date>", " - <date>", or " – <date>" after the version if it's dated, and runs to the next
/// `## ` heading; anything before the first one (the title and the introduction) is left out, and so is a `## `
/// heading that doesn't start with a version.
pub fn sections(changelog: &str) -> Vec<ChangelogSection> {
    let mut sections: Vec<ChangelogSection> = Vec::new();
    let mut current: Option<(ChangelogSection, Vec<&str>)> = None;
    for line in changelog.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            if let Some((section, lines)) = current.take() {
                sections.push(with_body(section, &lines));
            }
            current = section_heading(heading).map(|section| (section, Vec::new()));
        } else if let Some((_, lines)) = current.as_mut() {
            lines.push(line);
        }
    }
    if let Some((section, lines)) = current {
        sections.push(with_body(section, &lines));
    }
    sections
}

fn section_heading(heading: &str) -> Option<ChangelogSection> {
    let trimmed = heading.trim();
    let (raw_version, date) = if let Some((version, date)) = trimmed.split_once('·') {
        (version.trim(), Some(date.trim().to_owned()))
    } else if let Some((version, date)) = trimmed.split_once(" - ") {
        (version.trim(), Some(date.trim().to_owned()))
    } else if let Some((version, date)) = trimmed.split_once(" – ") {
        (version.trim(), Some(date.trim().to_owned()))
    } else {
        (trimmed, None)
    };
    let unwrapped = raw_version
        .strip_prefix('[')
        .and_then(|rest| rest.split_once("](").map(|(label, _)| label))
        .unwrap_or(raw_version);
    let version = unwrapped
        .strip_prefix(['v', 'V'])
        .filter(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
        .unwrap_or(unwrapped);
    let is_version = version.starts_with(|character: char| character.is_ascii_digit())
        && version.contains('.')
        && !version.contains(char::is_whitespace);
    is_version.then(|| ChangelogSection {
        version: version.to_owned(),
        date: date.filter(|date| !date.is_empty()),
        body: String::new(),
    })
}

fn with_body(section: ChangelogSection, lines: &[&str]) -> ChangelogSection {
    ChangelogSection {
        body: lines.join("\n").trim().to_owned(),
        ..section
    }
}

/// Every version's section up to `current`, newest first: what What's New browses when it's opened by hand
/// (Settings → About). A section newer than the running version, which a build made between versions can have,
/// is left out.
pub fn up_to(changelog: &str, current: &str) -> Vec<ChangelogSection> {
    let mut shown: Vec<ChangelogSection> = sections(changelog)
        .into_iter()
        .filter(|section| compare_versions(&section.version, current) != Ordering::Greater)
        .collect();
    shown.sort_by(|left, right| compare_versions(&right.version, &left.version));
    shown
}

/// The sections to show on a start of `current` after `last_run`, newest first: those newer than `last_run`, up to
/// `current`. Without a `last_run` (an install from before Tsundoku kept it), just `current`'s own.
pub fn changes_since(
    changelog: &str,
    last_run: Option<&str>,
    current: &str,
) -> Vec<ChangelogSection> {
    up_to(changelog, current)
        .into_iter()
        .filter(|section| match last_run {
            Some(last_run) => compare_versions(&section.version, last_run) == Ordering::Greater,
            None => compare_versions(&section.version, current) == Ordering::Equal,
        })
        .collect()
}

/// At startup: a first install (whose tools aren't set up yet) has nothing new to tell, so it records the running
/// version at once, before its setup ends.
pub fn note_start(
    settings: &SettingsStore,
    current: &str,
    first_install: bool,
) -> Result<(), SettingsError> {
    if first_install && settings.get().last_run_version.is_none() {
        record(settings, current)?;
    }
    Ok(())
}

/// What's New for the running `current` version: what changed since the version that ran last. When there's
/// nothing to show (the same version, an older one, or no section for it), `current` is recorded right away;
/// otherwise once the card is dismissed (`dismiss`), so a start in the tray, with the window never opened, doesn't
/// lose it.
pub fn whats_new(settings: &SettingsStore, changelog: &str, current: &str) -> WhatsNew {
    let snapshot = settings.get();
    let previous_version = snapshot.last_run_version.clone();
    let auto_open = snapshot.whats_new.auto_open;
    let sections = changes_since(changelog, previous_version.as_deref(), current);
    if sections.is_empty() {
        // Best effort: if it can't be saved, the next start works it out again.
        let _ = record(settings, current);
    }
    WhatsNew {
        sections,
        previous_version,
        auto_open,
    }
}

/// Saves Settings → Info → About's What's New preferences.
pub fn save_options(
    settings: &SettingsStore,
    options: WhatsNewSettings,
) -> Result<(), SettingsError> {
    settings.update(|settings| settings.whats_new = options)
}

/// The What's New card was dismissed: it doesn't show again until a newer version runs.
pub fn dismiss(settings: &SettingsStore, current: &str) -> Result<(), SettingsError> {
    record(settings, current)
}

fn record(settings: &SettingsStore, current: &str) -> Result<(), SettingsError> {
    if settings.get().last_run_version.as_deref() == Some(current) {
        return Ok(());
    }
    settings.update(|settings| settings.last_run_version = Some(current.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHANGELOG: &str = "# Changelog

All notable changes to Tsundoku. Versions follow [Semantic Versioning](https://semver.org/).

## 0.2.0 · 2026-12-01

### Added

- **Big thing**: it does it.
- **Other thing**: it does it too.

### Fixed

- **A bug**: gone.

## 0.1.10 · 2026-11-07

### Changed

- **Ten**: changed.

## 0.1.9

- **Nine**: no date.

## Unreleased notes

- Not a version.

## 0.1.8 · 2026-11-05
";

    fn versions(sections: &[ChangelogSection]) -> Vec<&str> {
        sections
            .iter()
            .map(|section| section.version.as_str())
            .collect()
    }

    #[test]
    fn reads_each_versions_section() {
        let sections = sections(CHANGELOG);
        assert_eq!(versions(&sections), ["0.2.0", "0.1.10", "0.1.9", "0.1.8"]);
        assert_eq!(
            sections[0],
            ChangelogSection {
                version: "0.2.0".to_owned(),
                date: Some("2026-12-01".to_owned()),
                body: "### Added\n\n- **Big thing**: it does it.\n- **Other thing**: it does it too.\n\n### Fixed\n\n- **A bug**: gone.".to_owned(),
            }
        );
        assert_eq!(sections[2].date, None);
        assert_eq!(
            sections[2].body, "- **Nine**: no date.",
            "a heading that isn't a version ends the section before it"
        );
        assert_eq!(sections[3].body, "");
    }

    #[test]
    fn reads_windows_line_endings() {
        let sections = sections(&CHANGELOG.replace('\n', "\r\n"));
        assert_eq!(sections[1].body, "### Changed\n\n- **Ten**: changed.");
    }

    #[test]
    fn shows_what_changed_after_the_last_run_up_to_this_version() {
        assert_eq!(
            versions(&changes_since(CHANGELOG, Some("0.1.8"), "0.2.0")),
            ["0.2.0", "0.1.10", "0.1.9"]
        );
        assert_eq!(
            versions(&changes_since(CHANGELOG, Some("0.1.9"), "0.1.10")),
            ["0.1.10"],
            "nothing newer than the running version"
        );
        assert!(changes_since(CHANGELOG, Some("0.2.0"), "0.2.0").is_empty());
        assert!(
            changes_since(CHANGELOG, Some("0.2.0"), "0.1.10").is_empty(),
            "an older version tells nothing"
        );
        assert_eq!(
            versions(&changes_since(CHANGELOG, None, "0.1.10")),
            ["0.1.10"],
            "without a last run, only this version's own"
        );
    }

    #[test]
    fn browses_every_version_up_to_this_one() {
        assert_eq!(
            versions(&up_to(CHANGELOG, "0.2.0")),
            ["0.2.0", "0.1.10", "0.1.9", "0.1.8"]
        );
        assert_eq!(
            versions(&up_to(CHANGELOG, "0.1.10")),
            ["0.1.10", "0.1.9", "0.1.8"],
            "nothing newer than the running version"
        );
        assert_eq!(
            versions(&up_to(
                "## 0.1.9

- Nine.

## 0.1.10

- Ten.
",
                "0.1.10"
            )),
            ["0.1.10", "0.1.9"],
            "the newest first, whatever the file's order"
        );
        assert!(up_to(CHANGELOG, "0.1.7").is_empty());
    }

    #[test]
    fn reads_hyphen_en_dash_and_linked_version_headings() {
        let sample = "# Changelog

## 0.3.0 - 2026-12-20

- **Rollup** - Added.

## 0.2.1 – 2026-12-19

- **En dash** - Changed.

## [v0.2.0](https://example.com) · 2026-11-18

- **Linked** - Done.
";
        let parsed = sections(sample);
        assert_eq!(versions(&parsed), ["0.3.0", "0.2.1", "0.2.0"]);
        assert_eq!(parsed[0].date.as_deref(), Some("2026-12-20"));
        assert_eq!(parsed[1].date.as_deref(), Some("2026-12-19"));
        assert_eq!(parsed[2].date.as_deref(), Some("2026-11-18"));
    }

    #[test]
    fn tells_once_and_never_on_a_first_install() {
        let folder = tempfile::tempdir().unwrap();
        let settings = SettingsStore::open(folder.path().join("settings.json")).unwrap();

        note_start(&settings, "0.1.9", true).unwrap();
        let first = whats_new(&settings, CHANGELOG, "0.1.9");
        assert!(first.sections.is_empty());
        assert_eq!(first.previous_version.as_deref(), Some("0.1.9"));
        assert!(first.auto_open);
        assert_eq!(settings.get().last_run_version.as_deref(), Some("0.1.9"));

        let upgraded = whats_new(&settings, CHANGELOG, "0.2.0");
        assert_eq!(versions(&upgraded.sections), ["0.2.0", "0.1.10"]);
        assert_eq!(upgraded.previous_version.as_deref(), Some("0.1.9"));
        assert!(upgraded.auto_open);
        assert_eq!(
            versions(&whats_new(&settings, CHANGELOG, "0.2.0").sections),
            ["0.2.0", "0.1.10"],
            "it stays until it's dismissed"
        );
        save_options(&settings, WhatsNewSettings { auto_open: false }).unwrap();
        assert!(!whats_new(&settings, CHANGELOG, "0.2.0").auto_open);
        dismiss(&settings, "0.2.0").unwrap();
        assert!(whats_new(&settings, CHANGELOG, "0.2.0").sections.is_empty());
        assert_eq!(
            SettingsStore::open(folder.path().join("settings.json"))
                .unwrap()
                .get()
                .last_run_version
                .as_deref(),
            Some("0.2.0")
        );
    }

    #[test]
    fn an_install_from_before_hears_about_this_version() {
        let folder = tempfile::tempdir().unwrap();
        let settings = SettingsStore::open(folder.path().join("settings.json")).unwrap();
        note_start(&settings, "0.1.10", false).unwrap();
        let shown = whats_new(&settings, CHANGELOG, "0.1.10");
        assert_eq!(versions(&shown.sections), ["0.1.10"]);
        assert_eq!(shown.previous_version, None);
    }
}
