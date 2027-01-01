//! `tsundoku.db`: the SQLite database the history and the download queue share, and its migrations.

use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use rusqlite::Connection;

use crate::history::HistoryError;
use crate::sync::lock;

/// Each entry upgrades the database by one version, recorded in `PRAGMA user_version`. Never change an entry once
/// released; add one.
const MIGRATIONS: &[&str] = &[
    // 1: videos, and one row per finished download of each (history.rs).
    "CREATE TABLE videos (
        id INTEGER PRIMARY KEY,
        site TEXT NOT NULL,
        site_name TEXT NOT NULL,
        video_id TEXT NOT NULL,
        url TEXT NOT NULL,
        title TEXT NOT NULL,
        uploader TEXT,
        duration_seconds REAL,
        upload_date TEXT,
        thumbnail_url TEXT,
        best_height INTEGER,
        first_downloaded_at INTEGER NOT NULL,
        UNIQUE (site, video_id)
    );
    CREATE TABLE downloads (
        id INTEGER PRIMARY KEY,
        video INTEGER NOT NULL REFERENCES videos (id) ON DELETE CASCADE,
        preset TEXT NOT NULL,
        file_path TEXT NOT NULL,
        file_size INTEGER,
        format TEXT,
        downloaded_at INTEGER NOT NULL
    );
    CREATE INDEX downloads_by_video ON downloads (video, downloaded_at);",
    // 2: the download queue (downloads/store.rs). The video, preset, result and error are JSON. AUTOINCREMENT, so an
    // ID, which names the item's temporary folder and log, is never reused.
    "CREATE TABLE queue_items (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        video TEXT NOT NULL,
        preset TEXT NOT NULL,
        folder TEXT NOT NULL,
        state TEXT NOT NULL,
        overwrite INTEGER NOT NULL,
        added_at INTEGER NOT NULL,
        result TEXT,
        error TEXT
    );",
    // 3: what a post held, and every file of a download that made several (a post of images). A download of one file
    // has no rows here: its `file_path` is the file.
    "ALTER TABLE videos ADD COLUMN post_images INTEGER;
    ALTER TABLE videos ADD COLUMN post_videos INTEGER;
    CREATE TABLE download_files (
        download INTEGER NOT NULL REFERENCES downloads (id) ON DELETE CASCADE,
        position INTEGER NOT NULL,
        file_path TEXT NOT NULL,
        file_size INTEGER,
        PRIMARY KEY (download, position)
    );",
    // 4: what a file host's link held (a MEGA folder, say): how many files, and their size together.
    "ALTER TABLE videos ADD COLUMN file_count INTEGER;
    ALTER TABLE videos ADD COLUMN file_bytes INTEGER;",
    // 5: links waiting to be started (pending/store.rs). The video and error are JSON, set once the link is read.
    // AUTOINCREMENT, so a removed link's ID is never given to another while the UI may still name it.
    "CREATE TABLE pending_links (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        link TEXT NOT NULL,
        state TEXT NOT NULL,
        video TEXT,
        missing_js_runtime INTEGER NOT NULL DEFAULT 0,
        error TEXT,
        preset TEXT,
        start_when_read INTEGER NOT NULL DEFAULT 0,
        added_at INTEGER NOT NULL
    );",
    // 6: links copied in another app and caught from the clipboard, which leave quietly when nothing can download them.
    "ALTER TABLE pending_links ADD COLUMN caught INTEGER NOT NULL DEFAULT 0;",
    // 7: the queue's order. Items are added at 0 and start by position, then ID; Download Next gives one a position
    // below every other.
    "ALTER TABLE queue_items ADD COLUMN position INTEGER NOT NULL DEFAULT 0;",
    // 8: what each download is (`DownloadKind`: video, audio, post or file), for the history's Kind filter. Downloads
    // from before are worked out from their video and format: a post or a file host's files by what the video held,
    // and audio when the format is only an audio file's type, or names no codecs and the preset says audio.
    "ALTER TABLE downloads ADD COLUMN kind TEXT NOT NULL DEFAULT 'video';
    UPDATE downloads SET kind = CASE
        WHEN (SELECT post_images FROM videos v WHERE v.id = downloads.video) IS NOT NULL THEN 'post'
        WHEN (SELECT file_count FROM videos v WHERE v.id = downloads.video) IS NOT NULL THEN 'file'
        WHEN lower(coalesce(format, '')) IN ('mp3', 'm4a', 'opus', 'ogg', 'oga', 'flac', 'wav', 'aac', 'alac', 'mka')
            THEN 'audio'
        WHEN instr(coalesce(format, ''), ' · ') = 0 AND instr(coalesce(format, ''), ' + ') = 0
            AND lower(preset) LIKE '%audio%' THEN 'audio'
        ELSE 'video'
    END;",
    // 9: each file's number in its post (`PostFile::number`), so a post downloaded again shows which files were left
    // out. NULL for posts downloaded before, which took every file.
    "ALTER TABLE download_files ADD COLUMN post_number INTEGER;",
    // 10: the thumbnail kept in the data folder's `thumbnails\` for each video (thumbnails.rs), by its name: NULL until
    // it's made, "" when none can be.
    "ALTER TABLE videos ADD COLUMN thumbnail_file TEXT;",
    // 11: a folder picked for one link or download instead of the one the rules give: a pending link's (NULL when
    // none), and whether a queue item's folder was picked so.
    "ALTER TABLE pending_links ADD COLUMN folder TEXT;
    ALTER TABLE queue_items ADD COLUMN folder_chosen INTEGER NOT NULL DEFAULT 0;",
    // 12: watched channels, playlists and accounts (watched/store.rs), and every item each has met, with its state:
    // new, skipped, queued or seen. The last error and each item's video are JSON. AUTOINCREMENT, so a removed source's
    // ID is never given to another while the UI may still name it.
    "CREATE TABLE watched_sources (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        url TEXT NOT NULL UNIQUE,
        kind TEXT NOT NULL,
        name TEXT NOT NULL,
        site_name TEXT NOT NULL,
        thumbnail_url TEXT,
        folder TEXT,
        preset TEXT,
        added_at INTEGER NOT NULL,
        last_checked_at INTEGER,
        last_error TEXT
    );
    CREATE TABLE watched_items (
        source INTEGER NOT NULL REFERENCES watched_sources (id) ON DELETE CASCADE,
        site TEXT NOT NULL,
        item_id TEXT NOT NULL,
        video TEXT NOT NULL,
        approximate_date TEXT,
        state TEXT NOT NULL,
        first_seen_at INTEGER NOT NULL,
        position INTEGER NOT NULL,
        PRIMARY KEY (source, site, item_id)
    );",
    // 13: how a queue item's post's files are named by a rule (`rules::file_name`), or NULL for Settings' name.
    "ALTER TABLE queue_items ADD COLUMN file_name TEXT;",
    // 14: the rule picked by hand for one link or download, by its ID, which decides everything it sets before any
    // other rule (`rules::picked_rule`); NULL when none was.
    "ALTER TABLE pending_links ADD COLUMN rule TEXT;
    ALTER TABLE queue_items ADD COLUMN rule TEXT;",
    // 15: the password a person typed for a link that needs one (`passwords`): a pending link's, a queue item's, and
    // the history's for each video, so Retry and Download Again don't ask again. NULL for none.
    "ALTER TABLE pending_links ADD COLUMN password TEXT;
    ALTER TABLE queue_items ADD COLUMN password TEXT;
    ALTER TABLE videos ADD COLUMN password TEXT;",
    // 16: the paths in its shared folder (`hosts::shared_path`) of the files a file host's download took, as a JSON
    // list, so a folder downloaded again shows which files it didn't take. Kept on the download rather than on its
    // files, which unpacking replaces with what the archives held. NULL for downloads made before, which took every
    // file, and for videos and posts.
    "ALTER TABLE downloads ADD COLUMN share_paths TEXT;",
    // 17: the channel, playlist or account a queue item was picked from (`downloads::QueueSource`), as JSON, so the
    // Queue keeps showing the downloads of one source together. NULL for a link added on its own.
    "ALTER TABLE queue_items ADD COLUMN source TEXT;",
    // 18: what a listing's picker loaded past its first items (listing/saved.rs), by the listing's page: what the
    // listing is and where its next items start, as JSON, and each item once, in the order they were listed. Kept so
    // opening the listing again goes on from there; forgotten 30 days after its last load.
    "CREATE TABLE saved_listings (
        link TEXT PRIMARY KEY,
        listing TEXT NOT NULL,
        more TEXT,
        total INTEGER,
        saved_at INTEGER NOT NULL
    );
    CREATE TABLE saved_listing_items (
        id INTEGER PRIMARY KEY,
        link TEXT NOT NULL REFERENCES saved_listings (link) ON DELETE CASCADE,
        site TEXT NOT NULL,
        video_id TEXT NOT NULL,
        item TEXT NOT NULL,
        UNIQUE (link, site, video_id)
    );",
    // 19: the passwords used before (`passwords::known`), kept while Save Past Passwords is on: one that opened a
    // link or an archive, with the site it came from (`sites::site_of`'s key) and when it last opened something, in
    // seconds since 1970. They're tried by themselves after Settings → Passwords' list.
    "CREATE TABLE past_passwords (
        site TEXT NOT NULL,
        password TEXT NOT NULL,
        used_at INTEGER NOT NULL,
        PRIMARY KEY (site, password)
    );",
    // 20: what gave a queue item its folder when the rules did (`downloads::FolderFrom`: a rule by its ID, the preset's
    // folder or the download folder), as JSON, so the Downloads view groups it by the rule it was added with rather than
    // the one that matches now. NULL for a folder picked for it, and for items added before.
    "ALTER TABLE queue_items ADD COLUMN folder_from TEXT;",
    // 21: the picture picked by hand for a watched source (`watched::picture::SourcePicture`: its file in the data
    // folder's `pictures\` and the area of it shown), as JSON; NULL for the listing's own picture.
    "ALTER TABLE watched_sources ADD COLUMN picture TEXT;",
    // 22: a watched source's New Items Start (`watched::NewItemsStart`: "ticked" or "unticked"); NULL for Settings →
    // Watched's choice, as every source watched before has it.
    "ALTER TABLE watched_sources ADD COLUMN new_items_start TEXT;",
    // 23: Pixiv works picked from an artist's works, the following feed or a tag search (0.2.19 to 0.2.22) were kept
    // with the listing's page as their own (`gallery::post_page`), so downloading one read the whole listing: each gets
    // its work's page back, wherever it's kept.
    "UPDATE queue_items
        SET video = json_set(video, '$.url', 'https://www.pixiv.net/artworks/' || json_extract(video, '$.videoId'))
        WHERE json_extract(video, '$.site') = 'pixiv' AND (json_extract(video, '$.url') LIKE 'https://www.pixiv.net/users/%'
            OR json_extract(video, '$.url') LIKE 'https://www.pixiv.net/bookmark_new_illust.php%'
            OR json_extract(video, '$.url') LIKE 'https://www.pixiv.net/tags/%');
    UPDATE pending_links
        SET video = json_set(video, '$.url', 'https://www.pixiv.net/artworks/' || json_extract(video, '$.videoId'))
        WHERE json_extract(video, '$.site') = 'pixiv' AND (json_extract(video, '$.url') LIKE 'https://www.pixiv.net/users/%'
            OR json_extract(video, '$.url') LIKE 'https://www.pixiv.net/bookmark_new_illust.php%'
            OR json_extract(video, '$.url') LIKE 'https://www.pixiv.net/tags/%');
    UPDATE watched_items
        SET video = json_set(video, '$.url', 'https://www.pixiv.net/artworks/' || item_id)
        WHERE site = 'pixiv' AND (json_extract(video, '$.url') LIKE 'https://www.pixiv.net/users/%'
            OR json_extract(video, '$.url') LIKE 'https://www.pixiv.net/bookmark_new_illust.php%'
            OR json_extract(video, '$.url') LIKE 'https://www.pixiv.net/tags/%');
    UPDATE saved_listing_items
        SET item = json_set(item, '$.video.url', 'https://www.pixiv.net/artworks/' || video_id)
        WHERE site = 'pixiv' AND (json_extract(item, '$.video.url') LIKE 'https://www.pixiv.net/users/%'
            OR json_extract(item, '$.video.url') LIKE 'https://www.pixiv.net/bookmark_new_illust.php%'
            OR json_extract(item, '$.video.url') LIKE 'https://www.pixiv.net/tags/%');
    UPDATE videos SET url = 'https://www.pixiv.net/artworks/' || video_id
        WHERE site = 'pixiv' AND (url LIKE 'https://www.pixiv.net/users/%'
            OR url LIKE 'https://www.pixiv.net/bookmark_new_illust.php%' OR url LIKE 'https://www.pixiv.net/tags/%');",
    // 24: Fanbox's posts and Pixiv's novels (0.2.25 to 0.2.30) were kept with their day as YYYYMMDD rather than the
    // YYYY-MM-DD every other date is in, which the UI couldn't show (Pending stayed blank): each gets the dashes,
    // wherever it's kept.
    "UPDATE queue_items SET video = json_set(video, '$.uploadDate', substr(json_extract(video, '$.uploadDate'), 1, 4) || '-' || substr(json_extract(video, '$.uploadDate'), 5, 2) || '-' || substr(json_extract(video, '$.uploadDate'), 7, 2))
        WHERE json_extract(video, '$.site') IN ('fanbox', 'pixiv-novel') AND length(json_extract(video, '$.uploadDate')) = 8;
    UPDATE pending_links SET video = json_set(video, '$.uploadDate', substr(json_extract(video, '$.uploadDate'), 1, 4) || '-' || substr(json_extract(video, '$.uploadDate'), 5, 2) || '-' || substr(json_extract(video, '$.uploadDate'), 7, 2))
        WHERE json_extract(video, '$.site') IN ('fanbox', 'pixiv-novel') AND length(json_extract(video, '$.uploadDate')) = 8;
    UPDATE watched_items SET video = json_set(video, '$.uploadDate', substr(json_extract(video, '$.uploadDate'), 1, 4) || '-' || substr(json_extract(video, '$.uploadDate'), 5, 2) || '-' || substr(json_extract(video, '$.uploadDate'), 7, 2))
        WHERE site IN ('fanbox', 'pixiv-novel') AND length(json_extract(video, '$.uploadDate')) = 8;
    UPDATE saved_listing_items SET item = json_set(item, '$.video.uploadDate', substr(json_extract(item, '$.video.uploadDate'), 1, 4) || '-' || substr(json_extract(item, '$.video.uploadDate'), 5, 2) || '-' || substr(json_extract(item, '$.video.uploadDate'), 7, 2))
        WHERE site IN ('fanbox', 'pixiv-novel') AND length(json_extract(item, '$.video.uploadDate')) = 8;
    UPDATE videos SET upload_date = substr(upload_date, 1, 4) || '-' || substr(upload_date, 5, 2) || '-' || substr(upload_date, 7, 2)
        WHERE site IN ('fanbox', 'pixiv-novel') AND length(upload_date) = 8;",
    // 25: a watched source's Unpack Archives (`rules::RuleUnpacking` by its name: "off", "smart", "archiveFolder",
    // "inPlace"), over the rules and Settings → Archives for its downloads; NULL leaves it to them, as every source
    // watched before does.
    "ALTER TABLE watched_sources ADD COLUMN unpack TEXT;",
    // 26: the items of a channel's, playlist's or account's list left unticked when its picker downloaded others
    // (listing/skipped.rs), by the listing's page, with when, in seconds since 1970: its picker starts them unticked,
    // marked Skipped. One picked since leaves.
    "CREATE TABLE skipped_items (
        listing TEXT NOT NULL,
        site TEXT NOT NULL,
        video_id TEXT NOT NULL,
        skipped_at INTEGER NOT NULL,
        PRIMARY KEY (listing, site, video_id)
    );",
    // 27: the torrents (`torrents`), from the moment one is added until it's removed. `v1_hash` and `v2_hash` tell them
    // apart (SHA-1 and SHA-256 in lowercase hex, as far as they're known: a hybrid torrent has both; both NULL for a
    // dropped file that isn't a torrent), `link` is the magnet link one was added by, `state` "reading" (its file list asked of its peers), "ready" or
    // "attention" with `problem` (`TorrentError`, as JSON), `files` its files once read with their ticks
    // (`SharedFile`s, as JSON), `folder` and `rule` a folder or a rule picked for it, `origin` 0 added in the window,
    // 1 copied, 2 a .torrent file. Its metadata is kept apart, in the data folder's `torrents\`.
    "CREATE TABLE torrents (
        id INTEGER PRIMARY KEY,
        v1_hash TEXT UNIQUE,
        v2_hash TEXT UNIQUE,
        link TEXT,
        name TEXT NOT NULL,
        state TEXT NOT NULL,
        problem TEXT,
        files TEXT,
        private INTEGER NOT NULL DEFAULT 0,
        folder TEXT,
        rule TEXT,
        added_at INTEGER NOT NULL,
        origin INTEGER NOT NULL DEFAULT 0
    );",
    // 28: torrents download (torrents/downloading.rs). `trackers` its trackers (JSON, a magnet link's and a .torrent
    // file's), `download_folder` the folder it downloads into once started, `done` the bytes of its files picked
    // downloaded as last known, `downloaded` and `uploaded` everything it moved over all its runs, `queued_at` when
    // it went in line (milliseconds since 1970), `finished_at` when it finished (seconds). `state` gains "waiting",
    // "downloading" (back as stopped after a restart), "stopped" and "finished".
    "ALTER TABLE torrents ADD COLUMN trackers TEXT;
    ALTER TABLE torrents ADD COLUMN download_folder TEXT;
    ALTER TABLE torrents ADD COLUMN done INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE torrents ADD COLUMN downloaded INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE torrents ADD COLUMN uploaded INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE torrents ADD COLUMN queued_at INTEGER;
    ALTER TABLE torrents ADD COLUMN finished_at INTEGER;",
    // 29: `history_id`, a finished torrent's download in the history once recorded (torrents/finishing.rs): one that
    // finished as the app closed, before its entry was made, gets it at the next start.
    "ALTER TABLE torrents ADD COLUMN history_id INTEGER;",
    // 30: `start_when_read`, Start pressed while a magnet link's file list was read (torrents): it starts once read.
    // `origin` gains 3, sent by the clipboard shortcut.
    "ALTER TABLE torrents ADD COLUMN start_when_read INTEGER NOT NULL DEFAULT 0;",
    // 31: torrents seed (torrents/seeding.rs). `seeding_time` how long it seeded over all its runs (milliseconds,
    // counted only while it seeds), `seed_past_target` Resume Seeding pressed once its target was behind it: it seeds
    // until stopped by hand. `state` gains "seeding", which seeds again at the next start.
    "ALTER TABLE torrents ADD COLUMN seeding_time INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE torrents ADD COLUMN seed_past_target INTEGER NOT NULL DEFAULT 0;",
    // 32: unfinished torrents download apart (torrents/moving.rs). `move_to` the folder its files move into once
    // complete, while `download_folder` is where they are until then. `state` gains "moving", which moves on at the next
    // start.
    "ALTER TABLE torrents ADD COLUMN move_to TEXT;",
    // 33: a started torrent's files move to another folder of its own (Apply a Rule… or Choose Folder… once started,
    // torrents/moving.rs): `moving_then` the state it goes back to once they're there ("waiting", "stopped", "seeding",
    // "finished" or "attention"), NULL for a move out of the folder apart once complete. `state` gains "missing", a
    // torrent whose files went missing once complete (torrents/missing.rs).
    "ALTER TABLE torrents ADD COLUMN moving_then TEXT;",
    // 34: creators' pictures (creator_pictures.rs): one file per creator in the data folder's `creator-pictures\`, by
    // site and the site's ID for them, with the address it came from; `creator_posts` which creator each post read is
    // by, so a History item finds its creator's; `pending_links.creator` the creator a link's read noted (`Creator`,
    // as JSON), also when the post couldn't be read.
    "CREATE TABLE creator_pictures (
        site TEXT NOT NULL,
        creator TEXT NOT NULL,
        source_url TEXT NOT NULL,
        file TEXT NOT NULL,
        PRIMARY KEY (site, creator)
    );
    CREATE TABLE creator_posts (
        site TEXT NOT NULL,
        video_id TEXT NOT NULL,
        creator TEXT NOT NULL,
        PRIMARY KEY (site, video_id)
    );
    ALTER TABLE pending_links ADD COLUMN creator TEXT;",
    // 35: a creator's name and handle as last read (creator_pictures.rs), so a rule's Uploader condition naming them
    // keeps their picture with nothing of theirs in Pending or the History.
    "ALTER TABLE creator_pictures ADD COLUMN name TEXT;
    ALTER TABLE creator_pictures ADD COLUMN handle TEXT;",
    // 36: locked Patreon and Fanbox posts that couldn't be read before creators were noted (0.2.100) are read again,
    // so their rows find their creator's picture.
    "UPDATE pending_links SET state = 'waiting', error = NULL
    WHERE state = 'failed' AND creator IS NULL
        AND (error LIKE '%\"kind\":\"patreonLocked\"%' OR error LIKE '%\"kind\":\"fanboxLocked\"%');",
    // 37: a custom name chosen for a watched source (`watched::WatchedSource::custom_name`), kept across checks that
    // refresh `name` from the site; NULL shows the site's name.
    "ALTER TABLE watched_sources ADD COLUMN custom_name TEXT;",
    // 38: locked posts (Fanbox posts behind a plan the account didn't support) get their own `locked` state in
    // `watched_items` instead of `new` or `skipped` (TSUN-025: previously they were unselectable and got forced into
    // `skipped` on confirm).
    "UPDATE watched_items
    SET state = 'locked'
    WHERE state IN ('new', 'skipped')
        AND json_extract(video, '$.fanbox.locked') = 1;",
    // 39: a direct HTTP file download (taken from the browser, or pasted directly later): `DirectFile` as JSON
    // (download URL, safe file name, expected size, browser name, container store ID; never cookies or request headers).
    "ALTER TABLE queue_items ADD COLUMN direct TEXT;",
    // 40: listings saved for links waiting in Pending (`listing::saved::PendingListings`): header, cursor, total, item
    // count, manual ticks and picked count, plus each listed item once by site and ID, in order. Never auto-pruned
    // while in Pending, and without ON DELETE CASCADE from `pending_links` so Remove → Undo keeps the saved list.
    "CREATE TABLE pending_listings (
        pending_id INTEGER PRIMARY KEY,
        listing TEXT NOT NULL,
        more TEXT,
        total INTEGER,
        item_count INTEGER NOT NULL DEFAULT 0,
        ticks TEXT,
        picked_count INTEGER,
        saved_at INTEGER NOT NULL
    );
    CREATE TABLE pending_listing_items (
        id INTEGER PRIMARY KEY,
        pending_id INTEGER NOT NULL REFERENCES pending_listings (pending_id) ON DELETE CASCADE,
        site TEXT NOT NULL,
        video_id TEXT NOT NULL,
        item TEXT NOT NULL,
        UNIQUE (pending_id, site, video_id)
    );",
    // 41: paused duplicate row for a browser download that matched Downloaded Before (`PastDownload` JSON).
    "ALTER TABLE queue_items ADD COLUMN previous_download TEXT;",
    // 42: manual picker tick override on watched_items (`watched::WatchedItem::picked`, TSUN-030): NULL follows the
    // source/Settings default (or unticked for locked/skipped), 1 = Selected, 0 = Discarded.
    "ALTER TABLE watched_items ADD COLUMN picked INTEGER;",
    // 43: pure-archive split seeding/extraction and post-seeding cleanup state (TSUN-044).
    "ALTER TABLE torrents ADD COLUMN extracted_to TEXT;
     ALTER TABLE torrents ADD COLUMN extracted_paths TEXT NOT NULL DEFAULT '[]';
     ALTER TABLE torrents ADD COLUMN archives_unpacked INTEGER NOT NULL DEFAULT 0;
     ALTER TABLE torrents ADD COLUMN cleanup_pending INTEGER NOT NULL DEFAULT 0;
     ALTER TABLE torrents ADD COLUMN archives_cleaned INTEGER NOT NULL DEFAULT 0;",
    // 44: custom file/folder renames and original title/name tracking for Reset to Default (TSUN-026).
    "ALTER TABLE pending_links ADD COLUMN custom_name TEXT;
     ALTER TABLE queue_items ADD COLUMN custom_name TEXT;
     ALTER TABLE queue_items ADD COLUMN original_title TEXT;
     ALTER TABLE torrents ADD COLUMN custom_name TEXT;
     ALTER TABLE torrents ADD COLUMN original_name TEXT;",
    // 45: per-source disable toggle for Watched sources (TSUN-010).
    "ALTER TABLE watched_sources ADD COLUMN disabled INTEGER NOT NULL DEFAULT 0;",
    // 46: direct HTTP browser download metadata on Pending links (`DirectFile` JSON, no cookies or headers; TSUN-056).
    "ALTER TABLE pending_links ADD COLUMN direct TEXT;",
    // 47: named JDownloader-style download packages and nullable foreign keys on pending_links and queue_items (TSUN-068).
    "CREATE TABLE packages (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        name TEXT NOT NULL,
        folder TEXT NOT NULL,
        base_folder TEXT NOT NULL,
        subfolder_by_name INTEGER NOT NULL DEFAULT 1,
        created_at INTEGER NOT NULL,
        last_used_at INTEGER NOT NULL
    );
    CREATE INDEX idx_packages_last_used_at ON packages (last_used_at DESC, id DESC);
    ALTER TABLE pending_links ADD COLUMN package_id INTEGER REFERENCES packages (id) ON DELETE SET NULL;
    ALTER TABLE queue_items ADD COLUMN package_id INTEGER REFERENCES packages (id) ON DELETE SET NULL;",
    // 48: optional Firefox/Zen cookie container override (`firefox-default` or `firefox-container-<id>`) on pending
    // links, queued downloads, and watched sources; `watched_sources` allows the same URL across distinct containers.
    "ALTER TABLE pending_links ADD COLUMN cookie_container TEXT;
    ALTER TABLE queue_items ADD COLUMN cookie_container TEXT;
    CREATE TABLE watched_sources_new (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        url TEXT NOT NULL,
        kind TEXT NOT NULL,
        name TEXT NOT NULL,
        site_name TEXT NOT NULL,
        thumbnail_url TEXT,
        folder TEXT,
        preset TEXT,
        added_at INTEGER NOT NULL,
        last_checked_at INTEGER,
        last_error TEXT,
        picture TEXT,
        new_items_start TEXT,
        unpack TEXT,
        custom_name TEXT,
        disabled INTEGER NOT NULL DEFAULT 0,
        cookie_container TEXT
    );
    INSERT INTO watched_sources_new (
        id, url, kind, name, site_name, thumbnail_url, folder, preset, added_at, last_checked_at, last_error,
        picture, new_items_start, unpack, custom_name, disabled, cookie_container
    )
    SELECT
        id, url, kind, name, site_name, thumbnail_url, folder, preset, added_at, last_checked_at, last_error,
        picture, new_items_start, unpack, custom_name, disabled, NULL
    FROM watched_sources;
    DROP TABLE watched_sources;
    ALTER TABLE watched_sources_new RENAME TO watched_sources;
    CREATE UNIQUE INDEX watched_sources_url_container
        ON watched_sources (url, COALESCE(cookie_container, ''));",
    // 49: whether a followed feed source is pinned to the top Pinned section in Feeds (TSUN-081).
    "ALTER TABLE watched_sources ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;",
    // 50: `rule_details`, what a download's rules matched on that the history kept nowhere else (`RuleDetails`, JSON:
    // a key that's there is known, null when the rules saw none), for the rule editor's examples (TSUN-104). Downloads
    // from before get only what's certain: no page and not from a browser unless a file host's or direct file, no
    // trackers unless a torrent, a torrent's trackers while it's still in Torrents (by its entry or its hash) and its
    // size (its files', as its rules saw them), no tags for a torrent or a file, and no size for a post. A video's
    // size (yt-dlp's estimate) stays unknown.
    "ALTER TABLE downloads ADD COLUMN rule_details TEXT;
    UPDATE downloads SET rule_details = json_object('page', NULL, 'fromBrowser', json('false'))
        WHERE kind <> 'file';
    UPDATE downloads SET rule_details = json_set(coalesce(rule_details, '{}'), '$.trackers', json('[]'))
        WHERE kind <> 'torrent';
    UPDATE downloads SET rule_details = json_set(coalesce(rule_details, '{}'), '$.tags', json('[]'))
        WHERE kind IN ('torrent', 'file');
    UPDATE downloads SET rule_details = json_set(rule_details, '$.size', NULL) WHERE kind = 'post';
    UPDATE downloads SET rule_details = json_set(rule_details, '$.size', file_size)
        WHERE kind = 'torrent' AND file_size IS NOT NULL;
    UPDATE downloads SET rule_details = json_set(rule_details, '$.trackers', json((SELECT t.trackers FROM torrents t
            JOIN videos v ON v.id = downloads.video
            WHERE t.trackers IS NOT NULL AND (t.history_id = downloads.id OR v.video_id IN (t.v1_hash, t.v2_hash))
            LIMIT 1)))
        WHERE kind = 'torrent' AND EXISTS (SELECT 1 FROM torrents t JOIN videos v ON v.id = downloads.video
            WHERE t.trackers IS NOT NULL AND (t.history_id = downloads.id OR v.video_id IN (t.v1_hash, t.v2_hash)));",
    // 51: canonical site key and display stem on `videos` for sanitized History site grouping, sorting, and filtering
    // (TSUN-091), leaving raw `videos.site` and `videos.video_id` untouched.
    "ALTER TABLE videos ADD COLUMN canonical_site TEXT NOT NULL DEFAULT '';
    ALTER TABLE videos ADD COLUMN site_stem TEXT NOT NULL DEFAULT '';
    CREATE INDEX idx_videos_canonical_site ON videos (canonical_site);
    CREATE INDEX idx_videos_site_stem ON videos (site_stem COLLATE NOCASE, canonical_site);",
    // 52: durable memory of removed Pending links so re-adds land under 'Removed Before' (TSUN-114).
    "CREATE TABLE removed_links (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        url TEXT NOT NULL,
        site TEXT,
        video_id TEXT,
        removed_at INTEGER NOT NULL
    );
    CREATE UNIQUE INDEX idx_removed_links_url ON removed_links (url);
    CREATE INDEX idx_removed_links_site_video ON removed_links (site, video_id)
        WHERE site IS NOT NULL AND video_id IS NOT NULL;",
    // 53: download origin ('tsundoku' | 'browser' | 'torrent') on `downloads` for first-class Origin tabs in
    // History (TSUN-086). Backfill existing torrents by `kind` and best-effort browser origin from
    // `rule_details.fromBrowser` or matching `queue_items` entries.
    "ALTER TABLE downloads ADD COLUMN origin TEXT NOT NULL DEFAULT 'tsundoku';
    UPDATE downloads SET origin = 'torrent' WHERE kind = 'torrent';
    UPDATE downloads SET origin = 'browser'
        WHERE kind <> 'torrent'
          AND (
            json_extract(rule_details, '$.fromBrowser') = 1
            OR EXISTS (
                SELECT 1 FROM queue_items q
                WHERE json_extract(q.result, '$.downloadId') = downloads.id
                  AND (
                    json_extract(q.direct, '$.fromBrowser') = 1
                    OR json_extract(q.direct, '$.browser') IS NOT NULL
                    OR json_extract(q.video, '$.direct.fromBrowser') = 1
                  )
            )
          );
    CREATE INDEX idx_downloads_origin ON downloads (origin);",
    // 54: unified CookieSource (cookie_browser, cookie_profile, cookie_container) on pending_links, queue_items,
    // and watched_sources, plus persisted resolved_cookies attribution on watched_sources (TSUN-088).
    "ALTER TABLE pending_links ADD COLUMN cookie_browser TEXT;
    ALTER TABLE pending_links ADD COLUMN cookie_profile TEXT;
    ALTER TABLE queue_items ADD COLUMN cookie_browser TEXT;
    ALTER TABLE queue_items ADD COLUMN cookie_profile TEXT;
    ALTER TABLE watched_sources ADD COLUMN cookie_browser TEXT;
    ALTER TABLE watched_sources ADD COLUMN cookie_profile TEXT;
    ALTER TABLE watched_sources ADD COLUMN resolved_cookies TEXT;
    DROP INDEX IF EXISTS watched_sources_url_container;
    CREATE UNIQUE INDEX watched_sources_url_cookie_source
        ON watched_sources (
            url,
            COALESCE(cookie_browser, ''),
            COALESCE(cookie_profile, ''),
            COALESCE(cookie_container, '')
        );",
    // 55: persisted paused download progress snapshot on queue_items (TSUN-120).
    "ALTER TABLE queue_items ADD COLUMN progress TEXT;",
    // 56: mirror lists on pending_links / queue_items and durable History alias table (TSUN-121).
    "ALTER TABLE pending_links ADD COLUMN mirrors TEXT;
    ALTER TABLE queue_items ADD COLUMN mirrors TEXT;
    CREATE TABLE download_aliases (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        video INTEGER NOT NULL REFERENCES videos (id) ON DELETE CASCADE,
        url TEXT NOT NULL,
        canonical_url TEXT NOT NULL,
        host_name TEXT NOT NULL,
        kind TEXT NOT NULL DEFAULT 'mirror',
        site TEXT,
        video_id TEXT,
        checksum TEXT,
        created_at INTEGER NOT NULL,
        UNIQUE (video, canonical_url)
    );
    CREATE INDEX idx_download_aliases_video ON download_aliases (video);
    CREATE INDEX idx_download_aliases_canonical_url ON download_aliases (canonical_url);
    CREATE INDEX idx_download_aliases_site_video ON download_aliases (site, video_id)
        WHERE site IS NOT NULL AND video_id IS NOT NULL;
    CREATE INDEX idx_download_aliases_checksum ON download_aliases (checksum)
        WHERE checksum IS NOT NULL;",
    // 57: optional clip time range and exact-cut flag on queue_items (TSUN-131).
    "ALTER TABLE queue_items ADD COLUMN clip_range TEXT;
    ALTER TABLE queue_items ADD COLUMN exact_cut INTEGER NOT NULL DEFAULT 0;",
    // 58: per-source check schedule override JSON (`SourceScheduleOverride`, NULL = Follow Global; TSUN-144).
    "ALTER TABLE watched_sources ADD COLUMN schedule TEXT;",
    // 59: where a download renamed while it ran goes once done (`PlannedMove` JSON; TSUN-167).
    "ALTER TABLE queue_items ADD COLUMN move_when_done TEXT;",
    // 60: what makes a watched source dormant (TSUN-206), in seconds since 1970: when a check last found something, when
    // one last worked, and when it was woken up by hand. A source that failed last starts without `last_worked_at`.
    "ALTER TABLE watched_sources ADD COLUMN last_found_at INTEGER;
    ALTER TABLE watched_sources ADD COLUMN last_worked_at INTEGER;
    ALTER TABLE watched_sources ADD COLUMN woken_at INTEGER;
    UPDATE watched_sources SET
        last_found_at = (SELECT MAX(first_seen_at) FROM watched_items WHERE source = watched_sources.id),
        last_worked_at = CASE WHEN last_error IS NULL THEN last_checked_at END;",
    // 61: the links browser files were taken from, to know them again on their page (`browser::FileLink`; TSUN-232).
    "CREATE TABLE file_links (
        video INTEGER NOT NULL REFERENCES videos (id) ON DELETE CASCADE,
        fingerprint TEXT NOT NULL,
        address TEXT,
        PRIMARY KEY (video, fingerprint)
    ) WITHOUT ROWID;
    CREATE INDEX idx_file_links_fingerprint ON file_links (fingerprint);
    CREATE INDEX idx_file_links_address ON file_links (address) WHERE address IS NOT NULL;",
];

pub struct Database {
    connection: Mutex<Connection>,
}

impl Database {
    /// Opens the database, creating or upgrading it as needed. A database from a newer version of Tsundoku is
    /// refused rather than read.
    pub fn open(path: &Path) -> Result<Self, HistoryError> {
        Self::with_connection(Connection::open(path)?)
    }

    /// A database kept in memory, for tests.
    pub fn open_in_memory() -> Result<Self, HistoryError> {
        Self::with_connection(Connection::open_in_memory()?)
    }

    fn with_connection(mut connection: Connection) -> Result<Self, HistoryError> {
        connection.pragma_update(None, "foreign_keys", true)?;
        // Write-ahead logging: a crash mid-write can't damage the database, and reads don't wait on writes.
        connection
            .pragma_update_and_check(None, "journal_mode", "WAL", |row| row.get::<_, String>(0))?;
        connection.set_prepared_statement_cache_capacity(64);
        migrate(&mut connection)?;
        Ok(Self {
            connection: Mutex::new(connection),
        })
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, Connection> {
        lock(&self.connection)
    }
}

fn migrate(connection: &mut Connection) -> Result<(), HistoryError> {
    let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    let latest = MIGRATIONS.len() as i64;
    if version > latest {
        return Err(HistoryError::NewerVersion { version });
    }
    for (index, migration) in MIGRATIONS.iter().enumerate().skip(version as usize) {
        run_migration(connection, index, migration)?;
    }
    Ok(())
}

fn run_migration(
    connection: &mut Connection,
    index: usize,
    migration: &str,
) -> Result<(), HistoryError> {
    let rebuilds_fk_parent = migration.contains("DROP TABLE watched_sources");
    if rebuilds_fk_parent {
        // SQLite ignores PRAGMA foreign_keys inside a transaction, and dropping a parent with foreign_keys ON would
        // cascade-delete child rows (`watched_items`).
        connection.pragma_update(None, "foreign_keys", false)?;
    }
    let outcome = (|| -> Result<(), HistoryError> {
        let transaction = connection.transaction()?;
        transaction.execute_batch(migration)?;
        if rebuilds_fk_parent {
            let mut check = transaction.prepare("PRAGMA foreign_key_check")?;
            if check.query([])?.next()?.is_some() {
                return Err(HistoryError::Database {
                    detail: "foreign key check failed after watched_sources migration".to_owned(),
                });
            }
        }
        transaction.pragma_update(None, "user_version", index as i64 + 1)?;
        transaction.commit()?;
        Ok(())
    })();
    if rebuilds_fk_parent {
        let restore = connection.pragma_update(None, "foreign_keys", true);
        if outcome.is_ok() {
            restore?;
        }
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(database: &Database) -> i64 {
        database
            .lock()
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap()
    }

    #[test]
    fn creates_the_database_at_the_latest_version() {
        let database = Database::open_in_memory().unwrap();
        assert_eq!(version(&database), MIGRATIONS.len() as i64);
    }

    #[test]
    fn upgrades_an_older_database() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("tsundoku.db");
        {
            let connection = Connection::open(&path).unwrap();
            connection.execute_batch(MIGRATIONS[0]).unwrap();
            connection.pragma_update(None, "user_version", 1).unwrap();
            connection
                .execute(
                    "INSERT INTO videos (site, site_name, video_id, url, title, first_downloaded_at)
                    VALUES ('youtube', 'youtube.com', 'a', 'https://youtube.com/a', 'A', 1)",
                    [],
                )
                .unwrap();
        }
        let database = Database::open(&path).unwrap();
        assert_eq!(version(&database), MIGRATIONS.len() as i64);
        let videos: i64 = database
            .lock()
            .query_row("SELECT COUNT(*) FROM videos", [], |row| row.get(0))
            .unwrap();
        assert_eq!(videos, 1, "the data survives");
    }

    #[test]
    fn works_out_what_older_downloads_were() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("tsundoku.db");
        let kinds_migration = MIGRATIONS
            .iter()
            .position(|migration| migration.contains("ADD COLUMN kind"))
            .unwrap();
        {
            let connection = Connection::open(&path).unwrap();
            for migration in &MIGRATIONS[..kinds_migration] {
                connection.execute_batch(migration).unwrap();
            }
            connection
                .pragma_update(None, "user_version", kinds_migration as i64)
                .unwrap();
            connection
                .execute_batch(
                    "INSERT INTO videos (id, site, site_name, video_id, url, title, first_downloaded_at, post_images,
                        post_videos, file_count, file_bytes)
                    VALUES (1, 'youtube', 'YouTube', 'a', 'https://a', 'A', 1, NULL, NULL, NULL, NULL),
                        (2, 'instagram', 'Instagram', 'b', 'https://b', 'B', 1, 2, 0, NULL, NULL),
                        (3, 'mega', 'MEGA', 'c', 'https://c', 'C', 1, NULL, NULL, 2, 10);
                    INSERT INTO downloads (id, video, preset, file_path, format, downloaded_at) VALUES
                        (1, 1, 'Best Video', 'a.mkv', '1080p · avc1 + mp4a', 1),
                        (2, 1, 'Audio MP3', 'a.mp3', 'mp3', 2),
                        (3, 1, 'Best Audio', 'a.webm', 'webm', 3),
                        (4, 1, 'My Audio Copy', 'a.m4a', NULL, 4),
                        (5, 1, 'Old Videos', 'a.mp4', 'mp4', 5),
                        (6, 2, '', 'b.jpg', NULL, 6),
                        (7, 3, '', 'c.zip', NULL, 7);",
                )
                .unwrap();
        }
        let database = Database::open(&path).unwrap();
        let connection = database.lock();
        let mut statement = connection
            .prepare("SELECT kind FROM downloads ORDER BY id")
            .unwrap();
        let kinds: Vec<String> = statement
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            kinds,
            ["video", "audio", "audio", "audio", "video", "post", "file"]
        );
    }

    #[test]
    fn keeps_no_share_paths_for_older_downloads() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("tsundoku.db");
        let paths_migration = MIGRATIONS
            .iter()
            .position(|migration| migration.contains("ADD COLUMN share_paths"))
            .unwrap();
        {
            let connection = Connection::open(&path).unwrap();
            for migration in &MIGRATIONS[..paths_migration] {
                connection.execute_batch(migration).unwrap();
            }
            connection
                .pragma_update(None, "user_version", paths_migration as i64)
                .unwrap();
            connection
                .execute_batch(
                    "INSERT INTO videos (id, site, site_name, video_id, url, title, first_downloaded_at, file_count,
                        file_bytes)
                    VALUES (1, 'mega', 'mega.nz', 'c', 'https://c', 'C', 1, 2, 10);
                    INSERT INTO downloads (id, video, preset, file_path, downloaded_at, kind)
                    VALUES (1, 1, '', 'C\\a.zip', 1, 'file');
                    INSERT INTO download_files (download, position, file_path, file_size)
                    VALUES (1, 0, 'C\\a.zip', 5), (1, 1, 'C\\b.zip', 5);",
                )
                .unwrap();
        }
        let database = Database::open(&path).unwrap();
        let connection = database.lock();
        let paths: Vec<Option<String>> = connection
            .prepare("SELECT share_paths FROM downloads")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(paths, [None], "the download is kept, without paths");
        let files: i64 = connection
            .query_row("SELECT COUNT(*) FROM download_files", [], |row| row.get(0))
            .unwrap();
        assert_eq!(files, 2, "with its files");
    }

    #[test]
    fn keeps_only_what_is_certain_of_older_downloads_rule_details() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("tsundoku.db");
        let details_migration = MIGRATIONS
            .iter()
            .position(|migration| migration.contains("ADD COLUMN rule_details"))
            .unwrap();
        {
            let connection = Connection::open(&path).unwrap();
            for migration in &MIGRATIONS[..details_migration] {
                connection.execute_batch(migration).unwrap();
            }
            connection
                .pragma_update(None, "user_version", details_migration as i64)
                .unwrap();
            connection
                .execute_batch(
                    "INSERT INTO videos (id, site, site_name, video_id, url, title, first_downloaded_at)
                    VALUES (1, 'youtube', 'YouTube', 'v', 'https://v', 'V', 1),
                        (2, 'instagram', 'Instagram', 'p', 'https://p', 'P', 1),
                        (3, 'mega', 'mega.nz', 'f', 'https://f', 'F', 1),
                        (4, 'torrent', 'Torrent', 'listed', 'magnet:?a', 'Listed', 1),
                        (5, 'torrent', 'Torrent', 'gone', 'magnet:?b', 'Gone', 1),
                        (6, 'torrent', 'Torrent', 'byhash', 'magnet:?c', 'By Hash', 1);
                    INSERT INTO downloads (id, video, preset, file_path, file_size, downloaded_at, kind)
                    VALUES (1, 1, 'Best', 'v.mp4', 700, 1, 'video'),
                        (2, 2, '', 'p 1.jpg', 30, 1, 'post'),
                        (3, 3, '', 'f.zip', 40, 1, 'file'),
                        (4, 4, '', 'listed.iso', 5000, 1, 'torrent'),
                        (5, 5, '', 'gone.iso', NULL, 1, 'torrent'),
                        (6, 6, '', 'byhash.iso', 10, 1, 'torrent');
                    INSERT INTO torrents (name, state, added_at, trackers, history_id, v1_hash)
                    VALUES ('Listed', 'finished', 1, '[\"udp://tracker.example.org:80\"]', 4, NULL),
                        ('By Hash', 'ready', 1, '[\"https://ehtracker.org/1/announce\"]', NULL, 'byhash');",
                )
                .unwrap();
        }
        let database = Database::open(&path).unwrap();
        let connection = database.lock();
        let details: Vec<Option<serde_json::Value>> = connection
            .prepare("SELECT rule_details FROM downloads ORDER BY id")
            .unwrap()
            .query_map([], |row| row.get::<_, Option<String>>(0))
            .unwrap()
            .map(|text| {
                text.unwrap()
                    .map(|text| serde_json::from_str(&text).unwrap())
            })
            .collect();
        let json = |text: &str| Some(serde_json::from_str::<serde_json::Value>(text).unwrap());
        assert_eq!(
            details,
            [
                json(r#"{"page": null, "fromBrowser": false, "trackers": []}"#),
                json(r#"{"page": null, "fromBrowser": false, "trackers": [], "size": null}"#),
                json(r#"{"trackers": [], "tags": []}"#),
                json(
                    r#"{"page": null, "fromBrowser": false, "tags": [], "size": 5000,
                        "trackers": ["udp://tracker.example.org:80"]}"#
                ),
                json(r#"{"page": null, "fromBrowser": false, "tags": []}"#),
                json(
                    r#"{"page": null, "fromBrowser": false, "tags": [], "size": 10,
                        "trackers": ["https://ehtracker.org/1/announce"]}"#
                ),
            ],
            "a video's size and tags, a post's tags, a file's page, size and browser, a torrent's trackers once it \
             left Torrents and a size not recorded stay unknown"
        );
    }

    #[test]
    fn gives_fanbox_and_novel_dates_their_dashes() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("tsundoku.db");
        let dates_migration = MIGRATIONS
            .iter()
            .position(|migration| migration.contains("$.uploadDate"))
            .unwrap();
        let video = |site: &str, date: &str| {
            format!(
                r#"{{"site": "{site}", "videoId": "1", "url": "https://x/1", "title": "Post", "uploadDate": "{date}"}}"#
            )
        };
        {
            let connection = Connection::open(&path).unwrap();
            for migration in &MIGRATIONS[..dates_migration] {
                connection.execute_batch(migration).unwrap();
            }
            connection
                .pragma_update(None, "user_version", dates_migration as i64)
                .unwrap();
            for (site, date) in [
                ("fanbox", "20261121"),
                ("pixiv-novel", "20261120"),
                ("youtube", "2005-04-24"),
                ("fanbox", "2026-11-19"),
            ] {
                connection
                    .execute(
                        "INSERT INTO pending_links (link, state, video, added_at) VALUES ('x', 'read', ?1, 1)",
                        [video(site, date)],
                    )
                    .unwrap();
            }
            connection
                .execute_batch(
                    "INSERT INTO videos (site, site_name, video_id, url, title, upload_date, first_downloaded_at)
                    VALUES ('fanbox', 'fanbox.cc', '1', 'https://x/1', 'Post', '20261121', 1);",
                )
                .unwrap();
        }
        let database = Database::open(&path).unwrap();
        let connection = database.lock();
        let dates: Vec<String> = connection
            .prepare("SELECT json_extract(video, '$.uploadDate') FROM pending_links ORDER BY id")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            dates,
            ["2026-11-21", "2026-11-20", "2005-04-24", "2026-11-19"]
        );
        let kept: String = connection
            .query_row("SELECT upload_date FROM videos", [], |row| row.get(0))
            .unwrap();
        assert_eq!(kept, "2026-11-21");
    }

    #[test]
    fn gives_pixiv_works_listed_before_their_own_page() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("tsundoku.db");
        let pages_migration = MIGRATIONS
            .iter()
            .position(|migration| migration.contains("https://www.pixiv.net/artworks/"))
            .unwrap();
        let feed = "https://www.pixiv.net/bookmark_new_illust.php";
        let video = |id: &str, url: &str| {
            format!(r#"{{"site": "pixiv", "videoId": "{id}", "url": "{url}", "title": "Work"}}"#)
        };
        {
            let connection = Connection::open(&path).unwrap();
            for migration in &MIGRATIONS[..pages_migration] {
                connection.execute_batch(migration).unwrap();
            }
            connection
                .pragma_update(None, "user_version", pages_migration as i64)
                .unwrap();
            let insert_item = |id: &str, url: &str| {
                connection
                    .execute(
                        "INSERT INTO queue_items (video, preset, folder, state, overwrite, added_at)
                        VALUES (?1, 'null', 'D:\\', 'waiting', 0, 1)",
                        [video(id, url)],
                    )
                    .unwrap();
            };
            insert_item("1", feed);
            insert_item("2", "https://www.pixiv.net/users/11/artworks");
            insert_item(
                "3",
                "https://www.pixiv.net/tags/%E5%8E%9F%E7%A5%9E/artworks?s_mode=s_tag",
            );
            insert_item("4", "https://www.pixiv.net/en/artworks/4");
            connection
                .execute(
                    "INSERT INTO pending_links (link, state, video, added_at) VALUES (?1, 'read', ?2, 1)",
                    [feed.to_owned(), video("5", feed)],
                )
                .unwrap();
            connection
                .execute_batch(
                    "INSERT INTO watched_sources (id, url, kind, name, site_name, added_at)
                    VALUES (1, 'https://www.pixiv.net/bookmark_new_illust.php', 'account', 'Following', 'pixiv.net', 1);
                    INSERT INTO saved_listings (link, listing, saved_at)
                    VALUES ('https://www.pixiv.net/bookmark_new_illust.php', '{}', 1);
                    INSERT INTO videos (site, site_name, video_id, url, title, first_downloaded_at)
                    VALUES ('pixiv', 'pixiv.net', '8', 'https://www.pixiv.net/bookmark_new_illust.php', 'Work', 1),
                        ('youtube', 'youtube.com', '9', 'https://www.pixiv.net/users/9', 'Not Pixiv', 1);",
                )
                .unwrap();
            connection
                .execute(
                    "INSERT INTO watched_items (source, site, item_id, video, state, first_seen_at, position)
                    VALUES (1, 'pixiv', '6', ?1, 'new', 1, 0)",
                    [video("6", feed)],
                )
                .unwrap();
            connection
                .execute(
                    "INSERT INTO saved_listing_items (link, site, video_id, item) VALUES (?1, 'pixiv', '7', ?2)",
                    [
                        feed.to_owned(),
                        format!(r#"{{"video": {}, "approximateDate": null}}"#, video("7", feed)),
                    ],
                )
                .unwrap();
        }
        let database = Database::open(&path).unwrap();
        let connection = database.lock();
        let urls = |sql: &str| -> Vec<String> {
            connection
                .prepare(sql)
                .unwrap()
                .query_map([], |row| row.get(0))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
        };
        assert_eq!(
            urls("SELECT json_extract(video, '$.url') FROM queue_items ORDER BY id"),
            [
                "https://www.pixiv.net/artworks/1",
                "https://www.pixiv.net/artworks/2",
                "https://www.pixiv.net/artworks/3",
                "https://www.pixiv.net/en/artworks/4"
            ]
        );
        assert_eq!(
            urls("SELECT json_extract(video, '$.url') FROM pending_links"),
            ["https://www.pixiv.net/artworks/5"]
        );
        assert_eq!(
            urls("SELECT json_extract(video, '$.url') FROM watched_items"),
            ["https://www.pixiv.net/artworks/6"]
        );
        assert_eq!(
            urls("SELECT json_extract(item, '$.video.url') FROM saved_listing_items"),
            ["https://www.pixiv.net/artworks/7"]
        );
        assert_eq!(
            urls("SELECT url FROM videos ORDER BY id"),
            [
                "https://www.pixiv.net/artworks/8",
                "https://www.pixiv.net/users/9"
            ]
        );
    }

    #[test]
    fn moves_locked_watched_items_to_locked_state() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("tsundoku.db");
        let locked_migration = MIGRATIONS
            .iter()
            .position(|migration| migration.contains("SET state = 'locked'"))
            .unwrap();
        let video = |id: &str, fanbox: Option<bool>| {
            let fanbox_json = match fanbox {
                Some(locked) => format!(r#", "fanbox": {{"fee": 500, "locked": {locked}}}"#),
                None => String::new(),
            };
            format!(
                r#"{{"site": "fanbox", "videoId": "{id}", "url": "https://www.fanbox.cc/@c/posts/{id}", "title": "Post {id}"{fanbox_json}}}"#
            )
        };
        {
            let connection = Connection::open(&path).unwrap();
            for migration in &MIGRATIONS[..locked_migration] {
                connection.execute_batch(migration).unwrap();
            }
            connection
                .pragma_update(None, "user_version", locked_migration as i64)
                .unwrap();
            connection
                .execute(
                    "INSERT INTO watched_sources (id, url, kind, name, site_name, added_at)
                    VALUES (1, 'https://www.fanbox.cc/@c/posts', 'account', 'Creator', 'fanbox.cc', 1)",
                    [],
                )
                .unwrap();
            let items = [
                ("1", "new", Some(true)),
                ("2", "skipped", Some(true)),
                ("3", "queued", Some(true)),
                ("4", "seen", Some(true)),
                ("5", "new", Some(false)),
                ("6", "skipped", Some(false)),
                ("7", "new", None),
            ];
            for (position, (id, state, locked)) in items.iter().enumerate() {
                connection
                    .execute(
                        "INSERT INTO watched_items (source, site, item_id, video, state, first_seen_at, position)
                        VALUES (1, 'fanbox', ?1, ?2, ?3, 1, ?4)",
                        rusqlite::params![id, video(id, *locked), state, position as i64],
                    )
                    .unwrap();
            }
        }
        let database = Database::open(&path).unwrap();
        let connection = database.lock();
        let states: Vec<(String, String)> = connection
            .prepare("SELECT item_id, state FROM watched_items ORDER BY position")
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            states,
            [
                ("1".to_owned(), "locked".to_owned()),
                ("2".to_owned(), "locked".to_owned()),
                ("3".to_owned(), "queued".to_owned()),
                ("4".to_owned(), "seen".to_owned()),
                ("5".to_owned(), "new".to_owned()),
                ("6".to_owned(), "skipped".to_owned()),
                ("7".to_owned(), "new".to_owned()),
            ]
        );
    }

    #[test]
    fn migration_48_preserves_watched_items_and_allows_distinct_containers_per_url() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("tsundoku.db");
        let target_migration = MIGRATIONS
            .iter()
            .position(|sql| sql.contains("watched_sources_url_container"))
            .unwrap();
        {
            let connection = Connection::open(&path).unwrap();
            connection
                .pragma_update(None, "foreign_keys", true)
                .unwrap();
            for migration in &MIGRATIONS[..target_migration] {
                connection.execute_batch(migration).unwrap();
            }
            connection
                .pragma_update(None, "user_version", target_migration as i64)
                .unwrap();
            connection
                .execute_batch(
                    "INSERT INTO watched_sources (id, url, kind, name, site_name, added_at)
                     VALUES (1, 'https://x.com/i/history/likes', 'account', 'X Likes', 'x.com', 100);
                     INSERT INTO watched_items (source, site, item_id, video, state, first_seen_at, position)
                     VALUES (1, 'twitter', '42', '{\"site\":\"twitter\",\"videoId\":\"42\",\"url\":\"https://x.com/u/status/42\",\"title\":\"T\"}', 'seen', 100, 0);",
                )
                .unwrap();
        }

        let database = Database::open(&path).unwrap();
        let connection = database.lock();
        let items: Vec<(i64, String, String)> = connection
            .prepare("SELECT source, item_id, state FROM watched_items")
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(items, [(1, "42".to_owned(), "seen".to_owned())]);

        // Second watched source with same URL in another container succeeds; duplicate (url, container) fails.
        connection
            .execute(
                "INSERT INTO watched_sources (url, kind, name, site_name, added_at, cookie_container)
                 VALUES ('https://x.com/i/history/likes', 'account', 'X Likes', 'x.com', 200, 'firefox-container-6')",
                [],
            )
            .unwrap();
        assert!(
            connection
                .execute(
                    "INSERT INTO watched_sources (url, kind, name, site_name, added_at, cookie_container)
                     VALUES ('https://x.com/i/history/likes', 'account', 'X Likes', 'x.com', 201, NULL)",
                    [],
                )
                .is_err(),
            "duplicate (url, default/NULL) must be rejected"
        );
        assert!(
            connection
                .execute(
                    "INSERT INTO watched_sources (url, kind, name, site_name, added_at, cookie_container)
                     VALUES ('https://x.com/i/history/likes', 'account', 'X Likes', 'x.com', 202, 'firefox-container-6')",
                    [],
                )
                .is_err(),
            "duplicate (url, container) must be rejected"
        );
    }

    #[test]
    fn backfills_download_origin_column_from_kind_rule_details_and_queue_items() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("tsundoku.db");
        let origin_migration = MIGRATIONS
            .iter()
            .position(|migration| migration.contains("ADD COLUMN origin TEXT"))
            .unwrap();
        {
            let connection = Connection::open(&path).unwrap();
            for migration in &MIGRATIONS[..origin_migration] {
                connection.execute_batch(migration).unwrap();
            }
            connection
                .pragma_update(None, "user_version", origin_migration as i64)
                .unwrap();
            connection
                .execute_batch(
                    "INSERT INTO videos (id, site, site_name, video_id, url, title, first_downloaded_at)
                    VALUES (1, 'youtube', 'YouTube', 'v1', 'https://v1', 'Normal Video', 1),
                        (2, 'example', 'example.com', 'b1', 'https://example.com/a.zip', 'Rule Browser File', 1),
                        (3, 'example', 'example.com', 'b2', 'https://example.com/stream.mp4', 'Queue Browser Stream', 1),
                        (4, 'torrent', 'Torrent', 't1', 'magnet:?xt=urn:btih:1', 'Linux ISO', 1);
                    INSERT INTO downloads (id, video, preset, file_path, downloaded_at, kind, rule_details)
                    VALUES (1, 1, 'Best', 'v1.mp4', 1, 'video', NULL),
                        (2, 2, '', 'a.zip', 1, 'file', '{\"fromBrowser\":true}'),
                        (3, 3, 'Best', 'stream.mp4', 1, 'video', NULL),
                        (4, 4, '', 'iso', 1, 'torrent', NULL);
                    INSERT INTO queue_items (id, video, preset, folder, state, overwrite, added_at, result, direct)
                    VALUES (10, '{\"direct\":{\"fromBrowser\":true}}', 'Best', 'C:\\DL', 'Done', 0, 1,
                        '{\"downloadId\":3}', NULL);",
                )
                .unwrap();
        }

        let database = Database::open(&path).unwrap();
        let connection = database.lock();
        let origins: Vec<(i64, String)> = connection
            .prepare("SELECT id, origin FROM downloads ORDER BY id")
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            origins,
            [
                (1, "tsundoku".to_owned()),
                (2, "browser".to_owned()),
                (3, "browser".to_owned()),
                (4, "torrent".to_owned()),
            ]
        );
    }

    #[test]
    fn migrates_cookie_sources_and_allows_same_watched_url_across_browsers_and_profiles() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("tsundoku.db");
        let cookie_migration = MIGRATIONS
            .iter()
            .position(|migration| migration.contains("watched_sources_url_cookie_source"))
            .unwrap();
        {
            let connection = Connection::open(&path).unwrap();
            for migration in &MIGRATIONS[..cookie_migration] {
                connection.execute_batch(migration).unwrap();
            }
            connection
                .pragma_update(None, "user_version", cookie_migration as i64)
                .unwrap();
            connection
                .execute_batch(
                    "INSERT INTO pending_links (link, state, added_at, cookie_container)
                     VALUES ('https://x.com/i/history/likes', 'needsPicking', 1, 'firefox-container-6');
                     INSERT INTO queue_items (video, preset, folder, state, overwrite, added_at, cookie_container)
                     VALUES ('{}', 'null', 'D:\\', 'waiting', 0, 1, 'firefox-container-6');
                     INSERT INTO watched_sources (url, kind, name, site_name, added_at, cookie_container)
                     VALUES ('https://x.com/i/history/likes', 'account', 'X Likes', 'x.com', 1, 'firefox-container-6');",
                )
                .unwrap();
        }

        let database = Database::open(&path).unwrap();
        let connection = database.lock();
        let (p_browser, p_profile, p_container): (Option<String>, Option<String>, Option<String>) =
            connection
                .query_row(
                    "SELECT cookie_browser, cookie_profile, cookie_container FROM pending_links",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .unwrap();
        assert_eq!(p_browser, None);
        assert_eq!(p_profile, None);
        assert_eq!(p_container.as_deref(), Some("firefox-container-6"));

        let (q_browser, q_container): (Option<String>, Option<String>) = connection
            .query_row(
                "SELECT cookie_browser, cookie_container FROM queue_items",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(q_browser, None);
        assert_eq!(q_container.as_deref(), Some("firefox-container-6"));

        // Same URL across distinct (browser, profile, container) tuples succeeds.
        connection
            .execute_batch(
                "INSERT INTO watched_sources (url, kind, name, site_name, added_at, cookie_browser, cookie_profile, cookie_container)
                 VALUES
                    ('https://x.com/i/history/likes', 'account', 'X Likes (Zen Main)', 'x.com', 2, 'zen', 'Default', 'firefox-container-6'),
                    ('https://x.com/i/history/likes', 'account', 'X Likes (Zen Work)', 'x.com', 3, 'zen', 'Work', 'firefox-container-6'),
                    ('https://x.com/i/history/likes', 'account', 'X Likes (Chrome)', 'x.com', 4, 'chrome', 'Profile 1', NULL);",
            )
            .unwrap();
        let count: i64 = connection
            .query_row("SELECT COUNT(*) FROM watched_sources", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 4);

        // Exact duplicate 4-tuple is rejected.
        let dup = connection.execute(
            "INSERT INTO watched_sources (url, kind, name, site_name, added_at, cookie_browser, cookie_profile, cookie_container)
             VALUES ('https://x.com/i/history/likes', 'account', 'Dup', 'x.com', 5, 'zen', 'Work', 'firefox-container-6')",
            [],
        );
        assert!(dup.is_err());
    }

    #[test]
    fn adds_progress_column_to_queue_items() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("tsundoku.db");
        let progress_migration = MIGRATIONS
            .iter()
            .position(|migration| migration.contains("ALTER TABLE queue_items ADD COLUMN progress"))
            .unwrap();
        {
            let connection = Connection::open(&path).unwrap();
            for migration in &MIGRATIONS[..progress_migration] {
                connection.execute_batch(migration).unwrap();
            }
            connection
                .pragma_update(None, "user_version", progress_migration as i64)
                .unwrap();
            connection
                .execute_batch(
                    "INSERT INTO queue_items (video, preset, folder, state, overwrite, added_at)
                     VALUES ('{}', 'null', 'D:\\', 'stopped', 0, 1);",
                )
                .unwrap();
        }

        let database = Database::open(&path).unwrap();
        assert_eq!(version(&database), MIGRATIONS.len() as i64);
        let stored: Option<String> = database
            .lock()
            .query_row("SELECT progress FROM queue_items", [], |row| row.get(0))
            .unwrap();
        assert_eq!(stored, None);
    }

    #[test]
    fn migration_56_adds_mirror_columns_and_download_aliases_table() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("tsundoku.db");
        let target_migration = MIGRATIONS
            .iter()
            .position(|sql| sql.contains("CREATE TABLE download_aliases"))
            .unwrap();
        {
            let connection = Connection::open(&path).unwrap();
            connection
                .pragma_update(None, "foreign_keys", true)
                .unwrap();
            for migration in &MIGRATIONS[..target_migration] {
                connection.execute_batch(migration).unwrap();
            }
            connection
                .pragma_update(None, "user_version", target_migration as i64)
                .unwrap();
            connection
                .execute_batch(
                    "INSERT INTO pending_links (link, state, added_at)
                     VALUES ('https://www.mediafire.com/file/abc/pack.zip/file', 'waiting', 1);
                     INSERT INTO queue_items (video, preset, folder, state, overwrite, added_at)
                     VALUES ('{}', 'null', 'D:\\', 'waiting', 0, 1);",
                )
                .unwrap();
        }

        let database = Database::open(&path).unwrap();
        assert_eq!(version(&database), MIGRATIONS.len() as i64);
        let connection = database.lock();
        let pending_mirrors: Option<String> = connection
            .query_row("SELECT mirrors FROM pending_links", [], |row| row.get(0))
            .unwrap();
        let queue_mirrors: Option<String> = connection
            .query_row("SELECT mirrors FROM queue_items", [], |row| row.get(0))
            .unwrap();
        assert_eq!(pending_mirrors, None);
        assert_eq!(queue_mirrors, None);

        let table_exists: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'download_aliases'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(table_exists, 1);

        let index_count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND tbl_name = 'download_aliases' AND name LIKE 'idx_download_aliases_%'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(index_count, 4);
    }

    #[test]
    fn migration_57_adds_clip_columns_to_queue_items() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("tsundoku.db");
        let target_migration = MIGRATIONS
            .iter()
            .position(|sql| sql.contains("ALTER TABLE queue_items ADD COLUMN clip_range"))
            .unwrap();
        {
            let connection = Connection::open(&path).unwrap();
            for sql in &MIGRATIONS[..target_migration] {
                connection.execute_batch(sql).unwrap();
            }
            connection
                .pragma_update(None, "user_version", target_migration as i64)
                .unwrap();
            connection
                .execute_batch(
                    "INSERT INTO queue_items (video, preset, folder, state, overwrite, added_at)
                     VALUES ('{}', 'null', 'D:\\', 'waiting', 0, 1);",
                )
                .unwrap();
        }

        let database = Database::open(&path).unwrap();
        assert_eq!(version(&database), MIGRATIONS.len() as i64);
        let (clip_range, exact_cut): (Option<String>, i64) = database
            .lock()
            .query_row("SELECT clip_range, exact_cut FROM queue_items", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .unwrap();
        assert_eq!(clip_range, None);
        assert_eq!(exact_cut, 0);
    }

    #[test]
    fn adds_schedule_column_to_watched_sources() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("tsundoku.db");
        let schedule_migration = MIGRATIONS
            .iter()
            .position(|migration| {
                migration.contains("ALTER TABLE watched_sources ADD COLUMN schedule")
            })
            .unwrap();
        {
            let mut connection = Connection::open(&path).unwrap();
            for (index, migration) in MIGRATIONS.iter().take(schedule_migration).enumerate() {
                run_migration(&mut connection, index, migration).unwrap();
            }
            connection
                .execute(
                    "INSERT INTO watched_sources (url, kind, name, site_name, added_at)
                     VALUES ('https://youtube.com/@artist', 'channel', 'Artist', 'youtube.com', 10)",
                    [],
                )
                .unwrap();
        }
        let database = Database::open(&path).unwrap();
        assert_eq!(version(&database), MIGRATIONS.len() as i64);
        let schedule: Option<String> = database
            .lock()
            .query_row("SELECT schedule FROM watched_sources", [], |row| row.get(0))
            .unwrap();
        assert_eq!(schedule, None);
    }

    #[test]
    fn works_out_since_when_watched_sources_are_quiet() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("tsundoku.db");
        let quiet_migration = MIGRATIONS
            .iter()
            .position(|migration| migration.contains("ADD COLUMN last_found_at"))
            .unwrap();
        {
            let mut connection = Connection::open(&path).unwrap();
            for (index, migration) in MIGRATIONS.iter().take(quiet_migration).enumerate() {
                run_migration(&mut connection, index, migration).unwrap();
            }
            connection
                .execute_batch(
                    r#"INSERT INTO watched_sources (id, url, kind, name, site_name, added_at, last_checked_at, last_error)
                    VALUES (1, 'https://a.example', 'channel', 'Works', 'a', 10, 90, NULL),
                        (2, 'https://b.example', 'channel', 'Fails', 'b', 20, 90, '{"kind":"unsupportedSite"}'),
                        (3, 'https://c.example', 'channel', 'Never checked', 'c', 30, NULL, NULL);
                    INSERT INTO watched_items (source, site, item_id, video, state, first_seen_at, position)
                    VALUES (1, 'a', 'old', '{}', 'seen', 10, 1), (1, 'a', 'found', '{}', 'queued', 50, 0),
                        (2, 'b', 'old', '{}', 'seen', 20, 0);"#,
                )
                .unwrap();
        }
        let database = Database::open(&path).unwrap();
        let connection = database.lock();
        let quiet: Vec<(Option<i64>, Option<i64>, Option<i64>)> = connection
            .prepare(
                "SELECT last_found_at, last_worked_at, woken_at FROM watched_sources ORDER BY id",
            )
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            quiet,
            [
                (Some(50), Some(90), None),
                (Some(20), None, None),
                (None, None, None)
            ]
        );
    }

    #[test]
    fn refuses_a_database_from_a_newer_version() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("tsundoku.db");
        Connection::open(&path)
            .unwrap()
            .pragma_update(None, "user_version", 99)
            .unwrap();
        assert_eq!(
            Database::open(&path).err(),
            Some(HistoryError::NewerVersion { version: 99 })
        );
    }
}
