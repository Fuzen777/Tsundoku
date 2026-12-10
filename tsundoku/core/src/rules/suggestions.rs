//! What the Rules editor suggests for a condition's values, from what Tsundoku has met: the sites and uploaders in the
//! history, most downloads first, and the names and trackers of the torrents in Torrents, so a rule can be made for a
//! torrent before it's downloaded.

use serde::Serialize;
use ts_rs::TS;

use crate::database::Database;
use crate::history::HistoryError;
use crate::hosts::Host;

use super::{site_name_of, tracker_site};

/// The most uploaders suggested: the history's most downloaded from.
const MOST_UPLOADERS: i64 = 2000;

/// Values a condition can take, each once, the most used first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RuleSuggestions {
    /// The history's sites, by the name `{site}` gives them ("YouTube", "MEGA", "Torrent").
    pub sites: Vec<String>,
    /// The history's uploaders, by the name their site shows.
    pub uploaders: Vec<String>,
    /// The names of the torrents in Torrents, newest first.
    pub titles: Vec<String>,
    /// The sites of those torrents' trackers ("tracker.example.org"), as `{tracker}` gives them.
    pub trackers: Vec<String>,
}

/// Reads them from the history and the torrents.
pub fn suggestions(database: &Database) -> Result<RuleSuggestions, HistoryError> {
    let connection = database.lock();
    let mut sites = Vec::new();
    // One link of each site tells its name, as `site_name` reads a download's.
    let mut statement = connection.prepare(
        "SELECT site, MIN(url), MAX(file_count IS NOT NULL) FROM videos GROUP BY site
         ORDER BY COUNT(*) DESC, site COLLATE NOCASE",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, bool>(2)?,
        ))
    })?;
    for row in rows {
        let (site, url, files) = row?;
        let host = if files { Host::of(&url) } else { None };
        push_once(&mut sites, site_name_of(&site, &url, host));
    }

    let mut statement = connection.prepare(
        "SELECT TRIM(uploader) AS name FROM videos WHERE name <> '' GROUP BY name
         ORDER BY COUNT(*) DESC, name COLLATE NOCASE LIMIT ?1",
    )?;
    let uploaders = statement
        .query_map([MOST_UPLOADERS], |row| row.get::<_, String>(0))?
        .collect::<Result<_, _>>()?;

    let mut titles = Vec::new();
    // Each tracker's site with how many torrents name it, in the order first met.
    let mut trackers: Vec<(String, usize)> = Vec::new();
    let mut statement = connection
        .prepare("SELECT name, trackers FROM torrents ORDER BY added_at DESC, id DESC")?;
    let rows = statement.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
    })?;
    for row in rows {
        let (name, addresses) = row?;
        if !name.trim().is_empty() {
            push_once(&mut titles, name.trim().to_owned());
        }
        let addresses: Vec<String> = addresses
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default();
        let mut named: Vec<&str> = Vec::new();
        for address in &addresses {
            if let Some(site) = tracker_site(address)
                && !named.contains(&site)
            {
                named.push(site);
            }
        }
        for site in named {
            match trackers.iter_mut().find(|(known, _)| known == site) {
                Some((_, count)) => *count += 1,
                None => trackers.push((site.to_owned(), 1)),
            }
        }
    }
    // Stable: trackers named by as many torrents keep the order they were met in.
    trackers.sort_by(|(_, first), (_, second)| second.cmp(first));

    Ok(RuleSuggestions {
        sites,
        uploaders,
        titles,
        trackers: trackers.into_iter().map(|(site, _)| site).collect(),
    })
}

fn push_once(list: &mut Vec<String>, value: String) {
    if !list.contains(&value) {
        list.push(value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn add_video(
        database: &Database,
        site: &str,
        id: &str,
        url: &str,
        uploader: Option<&str>,
        files: bool,
    ) {
        database
            .lock()
            .execute(
                "INSERT INTO videos (site, site_name, video_id, url, title, uploader, first_downloaded_at, file_count)
                 VALUES (?1, ?1, ?2, ?3, 'A title', ?4, 0, ?5)",
                rusqlite::params![site, id, url, uploader, files.then_some(1)],
            )
            .unwrap();
    }

    fn add_torrent(database: &Database, name: &str, added_at: i64, trackers: Option<&[&str]>) {
        database
            .lock()
            .execute(
                "INSERT INTO torrents (name, state, added_at, trackers) VALUES (?1, 'ready', ?2, ?3)",
                rusqlite::params![
                    name,
                    added_at,
                    trackers.map(|trackers| serde_json::to_string(trackers).unwrap())
                ],
            )
            .unwrap();
    }

    #[test]
    fn suggests_the_historys_sites_and_uploaders_most_used_first() {
        let database = Database::open_in_memory().unwrap();
        for id in ["a", "b", "c"] {
            add_video(
                &database,
                "youtube",
                id,
                &format!("https://www.youtube.com/watch?v={id}"),
                Some("jawed"),
                false,
            );
        }
        add_video(
            &database,
            "mega",
            "m1",
            "https://mega.nz/file/m1#key",
            None,
            true,
        );
        add_video(
            &database,
            "soundcloud",
            "s1",
            "https://soundcloud.com/artist/track",
            Some(" artist "),
            false,
        );
        add_video(
            &database,
            "soundcloud",
            "s2",
            "https://soundcloud.com/artist/other",
            Some("artist"),
            false,
        );
        add_video(
            &database,
            "vimeo",
            "v1",
            "https://vimeo.com/1",
            Some(""),
            false,
        );

        let suggested = suggestions(&database).unwrap();
        assert_eq!(
            suggested.sites,
            ["YouTube", "soundcloud", "MEGA", "vimeo"],
            "by the name {{site}} gives, the most downloads first"
        );
        assert_eq!(
            suggested.uploaders,
            ["jawed", "artist"],
            "trimmed, each once, none empty"
        );
        assert!(suggested.titles.is_empty());
        assert!(suggested.trackers.is_empty());
    }

    #[test]
    fn suggests_the_torrents_names_and_their_trackers_sites() {
        let database = Database::open_in_memory().unwrap();
        add_torrent(
            &database,
            "Older",
            1,
            Some(&[
                "udp://tracker.opentrackr.org:1337/announce",
                "https://torrent.ubuntu.com/announce",
            ]),
        );
        add_torrent(
            &database,
            "Newer",
            2,
            Some(&[
                "https://torrent.ubuntu.com/announce",
                "http://torrent.ubuntu.com:6969/announce",
            ]),
        );
        add_torrent(&database, " ", 3, None);

        let suggested = suggestions(&database).unwrap();
        assert_eq!(suggested.titles, ["Newer", "Older"], "newest first");
        assert_eq!(
            suggested.trackers,
            ["torrent.ubuntu.com", "tracker.opentrackr.org"],
            "named by two torrents, then by one"
        );
    }
}
