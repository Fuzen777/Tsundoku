# Tsundoku

*For people whose Downloads folder is a graveyard of things they swear they’ll get to later.*

Juggling JDownloader, qBittorrent and regular browser downloads was turning into a chore. One has a very arcane rules system, the other doesn’t really have a usable one, and adding the browser on top leaves you with several sources of truth. None of them stopped me from downloading the same thing twice either ; downloading was becoming more about bookkeeping than just getting stuff on my PC.

Tsundoku (積ん読 : buying things and letting them pile up unread) puts all of that in one place on Windows. Videos, image posts, file hosts, direct links, browser downloads and torrents go through one queue, one set of rules and one searchable history that warns you before grabbing something you already have.

Drop a link on the window or hit **Ctrl+V**, and explore the tabs from there. Below is a quick tour of what it covers ; [FEATURES.md](FEATURES.md) has the full breakdown if you want every detail.

*So far I’ve only tested Tsundoku myself, with no outside user reports yet. Newer or rougher areas are noted in their sections below.*

## What It Downloads

You don’t pick a tool for each link : Tsundoku figures out what it is and sends it to the right backend (or downloads it itself). Settings → **Info → Supported Sites** lists every supported site in one searchable list.

- **Videos and Audio** - Anything `yt-dlp` supports (YouTube and well over a thousand other sites), with editable presets for quality, format, embeds and SponsorBlock.
- **Image Posts** - Instagram, X, Bluesky, Tumblr and other gallery sites through `gallery-dl`. Paced sites wait between files to avoid rate limits, and multi-file posts let you pick only what you want.
  - **Pixiv, Fanbox and Patreon** - Signed in through Settings → **Accounts → Sign-Ins** for Pixiv and Fanbox ; covers Pixiv animations (lossless WebM) and novels (EPUB), plus links inside Fanbox and Patreon posts sent to **Pending**. *Lightly tested so far ; Patreon only covers free posts for images and files (members’ videos go through browser cookies).*
- **File Hosts and Direct Links** - Files and shared folders from hosts like MEGA, MediaFire, Google Drive, Dropbox, OneDrive, 1fichier, WeTransfer and a dozen more, plus mirror pages (MultiUp, Mirrored.to), short links and direct HTTP file links. Shared folders open as a file tree, and sites that throw up a human check pause in a built-in window until you pass it instead of failing.
- **Torrents** - Built-in `libtorrent` client (v1, hybrid and v2) in its own **Torrents** tab, with magnet links, `.torrent` files, watch-folder pickup, file selection, seeding limits and a separate unfinished folder so half-done files don’t land in your destination folders. *Newer addition, only tested by me so far.*
- **Browser Downloads** - An optional extension that hands regular browser downloads, `.torrent` files and `magnet:` links straight to Tsundoku with duplicate warnings and rules. Hold **Alt** while clicking to let the browser handle one yourself. *Zen and Firefox only for now ; ships as an unsigned `.xpi` you install from Settings → **Browser & Capture → Browser Extension**.*
- **Archives** - Zip, 7z and RAR archives (including split parts) can unpack automatically once downloaded, trying passwords you’ve listed or used before.

## Getting Links In

One link opens a preview card with what it is, where it’ll go and whether you already have it. Anything larger – multiple pasted links, dropped text or bookmark files, copied links via **Watch Clipboard** or a global shortcut, FileCrypt **Click’n’Load** buttons, or the optional browser send buttons – lands in **Pending** to check in the background and start in batches.

Channels, playlists and accounts (YouTube, Instagram, X and Pixiv) open in a visual picker instead of queuing everything at once. You can also follow them in **Feeds** and either hit **Check All** or turn on automatic background checks (adaptive or on a schedule) to pull up only what’s been posted since last time.

The title bar’s **Pause** button pauses downloads, torrents, seeding, clipboard watching and scheduled checks in one click, and **Keep Running in the Tray** lets everything finish in the background.

## Rules

Rules read like plain sentences ("When the site is Instagram and the uploader is…") and run in order, last match wins. Match on site, uploader, title, tags, file type, source (including browser downloads and torrent trackers), size or regular expressions, then set the destination folder, preset, file name, archive unpacking, seeding or whether to take a browser download.

Folders and file names take placeholders like `{site}`, `{uploader}`, `{tag}` or regex captures (`{1}`). **Manual Rules** sit in their own list for one-off rules you apply by hand from a preview or **Pending**, and **Test a Link** at the top of the tab shows what your rules would do without downloading anything. New installs start with one catch-all rule that sorts downloads into a folder per site.

## History

Finished downloads go into a searchable **History** and stay in sync with a standard `yt-dlp` `archive.txt` if you still use the command line. Any link to something you already got – `youtu.be`, Shorts, timestamps, playlist links, posts, shared folders or torrents – triggers a warning showing when you downloaded it and where the file is.

Posts, shared folders and torrents remember which individual files you picked : downloading again pre-ticks only what you left out last time. You can move files straight from **History** without breaking paths, or **Forget** an entry if you want the warning gone.

## Technical

### Install

Download the `-setup.exe` from the [latest release](https://github.com/Fuzen777/Tsundoku/releases/latest) and run it. It installs for your account only (no admin rights) and updates itself from GitHub releases. The installer isn’t code-signed, so Windows SmartScreen warns on first run : choose **More info**, then **Run anyway**.

On first start, Tsundoku finds `yt-dlp`, `gallery-dl`, `FFmpeg` and `Deno` on your PC or downloads their official builds itself and keeps them up to date. Browser cookies default to **Automatic**, picking whichever browser profile is signed in to each link’s site.

Portable mode works by placing an empty `.portable.txt` next to `Tsundoku.exe`, which keeps settings, history, tools and logs in a local `data` folder (portable copies don’t self-update). You can back up and restore your settings, rules and history from Settings → **Advanced → Data & Maintenance**.

*New features land in this repository before a release is cut, so the latest release may not have everything listed above yet.*

### Requirements

Windows 11, 64-bit. Windows 10 should work, but I haven’t tested it.

### Known Limitations

- Live streams and upcoming premieres aren’t supported.
- Chromium browsers (Chrome, Edge, Brave…) lock and encrypt their cookies on Windows, so automatic browser cookie reading only works reliably with Firefox-based browsers like Zen. Use Tsundoku’s built-in **Sign-Ins** (Settings → **Accounts → Sign-Ins**) or import a `cookies.txt` file instead.
- Password-protected links on file hosts aren’t supported yet (video passwords and archive passwords are).

### Building

Requires [Rust](https://rustup.rs/) (MSVC), [Node.js](https://nodejs.org/), Visual Studio C++ build tools, and `libtorrent` set up through `Scripts\Setup-Libtorrent.ps1 -Folder <a folder off C:>` (around 35 minutes the first time), with `VCPKG_ROOT` pointed at that folder.

```powershell
cd tsundoku
npm install
npm run tauri dev
```

`Scripts\Check.cmd` runs formatting, Clippy, Rust tests, TypeScript, ESLint and Vitest ; `npm run tauri build` creates the installer.

## Credits and License

Built with [Tauri](https://tauri.app/), [yt-dlp](https://github.com/yt-dlp/yt-dlp), [gallery-dl](https://codeberg.org/mikf/gallery-dl), [FFmpeg](https://ffmpeg.org/) (through [yt-dlp’s builds](https://github.com/yt-dlp/FFmpeg-Builds)) and [Deno](https://deno.com/).

Torrents run on [libtorrent](https://libtorrent.org/) with [Boost](https://www.boost.org/) and [OpenSSL](https://www.openssl.org/) ; their licenses are in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

Archives unpack with [zip](https://github.com/zip-rs/zip2), [sevenz-rust2](https://github.com/hasenbanck/sevenz-rust) and RARLAB’s [UnRAR](https://www.rarlab.com/rar_add.htm) source through [unrar.rs](https://github.com/muja/unrar.rs), read-only and unmodified. Its license states :

> UnRAR source code may be used in any software to handle RAR archives without limitations free of charge, but cannot be used to develop RAR (WinRAR) compatible archiver and to re-create RAR compression algorithm, which is proprietary. Distribution of modified UnRAR source code in separate form or as a part of other software is permitted, provided that full text of this paragraph, starting from "UnRAR source code" words, is included in license, or in documentation if license is not available, and in source code comments of resulting package.

Tsundoku is licensed under [MIT](LICENSE).
