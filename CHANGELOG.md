# Changelog

All notable changes to Tsundoku. Versions follow [Semantic Versioning](https://semver.org/): every change bumps the patch number, and a release bumps the minor or major number, folding in the patch entries since the previous release.

## 0.5.0 - 2027-01-01

### Features

- **Browser Extension for Dia, Chrome, Edge and Vivaldi** - Tsundoku's extension now works in these browsers as it does in Zen: it takes downloads and torrents, sends links and marks pages. **Settings → Browser & Capture** has a row for each browser with its steps, and what needs your sign-in from a closed browser waits, then goes on by itself once it's open. <!-- icon: globe -->
- **File Host Pages** - Opening a file's page on MediaFire, MEGA, Buzzheavier and 12 other hosts can send its link to Tsundoku or copy it, and on Buzzheavier start the download too. One switch in the extension's options turns it on, and each host can be changed under it. <!-- icon: link -->
- **Count and Hide Downloaded Works** - The browser extension's popup says how many of a page's works you already downloaded, and one switch hides them on that site until you turn it off. <!-- icon: eye-off -->
- **A Menu on Every Badge** - Clicking a badge on a web page opens a small menu: **Show in Folder**, **Open in Tsundoku**, **Download Again**, or **Pause**, **Resume** and **Retry** for a download still going. <!-- icon: menu -->
- **Followed Creators on Web Pages** - Creators you follow in **Feeds** now have a small blue "Following" mark after their name wherever a page links to them. <!-- icon: user-check -->
- **Posts Downloaded in Part** - On web pages, a post you only took some images from now shows how many, such as "3 / 12", in amber instead of a green check. <!-- icon: images -->

### Improved

- **Removing Unfinished Torrents** - Removing a torrent that isn't finished now deletes its files too, after a second click. Only files ticked in the torrent are ever deleted or written to, so files you already had and left unticked stay as they are. <!-- icon: trash-2 -->
- **Badges That Say More** - Marks on web pages now show what is happening: a clock for pending, a ring that fills while it downloads, and an amber exclamation mark when a download is paused, failed or needs you. <!-- icon: badge-info -->
- **Page Restyling That Fits the Page** - A site's popups and menus now cover the marks, badges sit right after a link's text, and a work whose picture is marked no longer gets a second mark on its title. Images and links each have their own style in the extension's options. <!-- icon: palette -->

### Fixed

- **Large MEGA Files** - A MEGA file larger than your free quota now downloads as far as the quota goes, then continues by itself as more frees up. <!-- icon: cloud-download -->
- **Downloads Without a Name** - When a site sends an empty file name, a download taken from your browser now gets the name at the end of its address, extension included, instead of "file". <!-- icon: file-check -->
- **Names of Buzzheavier and Workupload Files** - These files show their name instead of a code as soon as your browser has their page open, or once you pass their check, and your folder rules now use that name. <!-- icon: file-type -->
- **Browser Downloads Stay Marked** - With Page Restyling on, the link to a file you downloaded from your browser is still marked once you reload its page, and a site's front page is no longer marked because a file came from it. <!-- icon: badge-check -->
- **Restarted Torrents in History** - A torrent restarted while Tsundoku was still finishing it, such as while its archives were unpacking, now always gets its second download in **History**. <!-- icon: history -->
- **Steadier Tool Downloads** - When Codeberg or GitHub doesn't answer, Tsundoku tries again by itself, names the site that isn't answering, and keeps your current copy. gallery-dl then updates again about an hour later instead of the next day. <!-- icon: refresh-cw -->

### Upgrading

- **Browser Extension in Zen and Firefox** - Install the new extension file once after updating: **Settings → Browser & Capture** shows it and its steps. <!-- icon: puzzle -->

## 0.4.0 - 2026-12-30

### Features

- **Portable Self-Updating** - Portable copies check for, verify, and install signed updates directly from GitHub Releases while keeping your settings, data, and downloads untouched. <!-- icon: refresh-cw -->
- **Remote 7z & RAR Peeking** - Inspect direct HTTP `.7z` and single-volume `.rar` links alongside `.zip` under **Inspect Remote Archives**, picking individual files to download where supported. <!-- icon: file-archive -->
- **Exact Bandwidth** - Turn on an optional Windows service in **Settings → General → Interface & Behavior** to measure everything Tsundoku sends and receives, down and up apart, right in the title bar. <!-- icon: gauge -->
- **Look for Files on This Page & Group by Type** - Scan unsupported web pages for images, videos, archives, and supported links to pick by type into one package, group torrent files by type in the files picker, and capture visible page content with **Send This Page**. <!-- icon: scan-search -->
- **Background Load More in Pending** - **Load More**, **Load 50 New**, and **Load All** in a Pending picker keep running per site in the background if you close the picker, saving batches and thumbnails and re-attaching live when reopened. <!-- icon: loader -->
- **Pixiv Banned Tags** - Block unwanted Pixiv tags (with `*` wildcards across Japanese and English names) in **Settings → Downloads → Posts of Images** to filter them out of **Feeds**, **Watch Clipboard**, and the picker while still allowing manual adds. <!-- icon: tag -->
- **Dormant Sources & Batched Feed Checks** - Sources in **Feeds** with nothing new for 180 days move to a **Dormant** group with a **Wake Up** action, and Feed checks now deliver new finds together with a tab checkmark once every source finishes (both configurable in **Settings → Downloads → Feeds**). <!-- icon: rss -->
- **Window Transparency** - Choose **Mica**, **Mica Alt**, or **Acrylic** in **Settings → Appearance** with a **Transparency Strength** slider and separate choices for Dark and Light themes. <!-- icon: app-window -->
- **Open With Tsundoku** - Manage magnet link and `.torrent` file associations from a new picker in **Settings → Torrents** that shows the current handler and guides you through Windows confirmation when required. <!-- icon: magnet -->
- **Start Page & Background Tab Switching** - Pick **Last Visited**, **Fixed Tab**, or **Smart** as your Start Page in **Settings → General → Interface & Behavior**, and optionally switch tabs automatically when items arrive in the background or a Feed check finds something new. <!-- icon: compass -->
- **Quick Settings per View** - Open the most relevant toggles and options straight from a **Settings** gear button in the header of **Downloads**, **Pending**, **Torrents**, **Feeds**, and **History**. <!-- icon: sliders-horizontal -->
- **Size Totals & Empty Folder Cleanup** - Show combined file sizes after list, group, and bundle counts in **Downloads**, **Pending**, and **Torrents**, and optionally remove empty subfolders inside your download folder in **Settings → Downloads**. <!-- icon: hard-drive -->
- **Rename With F2 & Rule Re-Evaluation** - Press **F2** to rename the focused or selected item across views, and when renaming a default-placed download or torrent matches a folder rule, move it there in one click. <!-- icon: pencil -->
- **Preferred Hosts & Mirrors on Pictures** - Set your preferred mirror host order in **Settings → Downloads → Preferred Hosts**, and click the mirror count badge on pictures in **Pending** and **Downloads** to view or switch mirrors. <!-- icon: link -->
- **This Item Submenu** - Right-click any item inside a multi-item selection in **Pending**, **Torrents**, or **History** and open **This Item** for single-item actions like **Rename** or **Switch Mirror**. <!-- icon: list -->

### Improved

- **First Launch Setup** - Rebuilt the first-run wizard into four steps with progress and an optional **Extras** step covering **Watch Clipboard**, the browser extension, torrents, **Windows Long Paths**, and **Exact Bandwidth**. <!-- icon: list-checks -->
- **Cleaner Tab Badges** - The **Pending** tab badge no longer counts **Downloaded Before** links, and the **Torrents** tab badge no longer counts **Seeding** torrents. <!-- icon: bell -->
- **Feeds Navigation & Check All** - Right-click the **Feeds** tab to run **Check All** from anywhere, stay in **Pending** after clicking **Follow** while other links remain, and jump back to **Pending** or your most recent tab needing attention after clearing **All New Items**. <!-- icon: check-check -->
- **Browser Extension & Hand-Over** - Synced Tsundoku's active Light/Dark theme to the extension with a **Theme** override in **Extension Options**, added a **Take / Adopt / Leave** default in **Settings → Browser & Capture** (keeping adopted downloads in the browser's list), slimmed the floating video button to a discrete icon with a popup hide switch, and ignored downloads started by other browser extensions. <!-- icon: globe -->
- **Updated Look & Controls** - Adopted the shared title bar, color picker popover, Whisper scrollbars, redesigned **Notification History** bell flyout, sunken typing fields, single-line sticky group breadcrumbs, two-step danger confirms for destructive batch actions, denser **Compact** torrent rows, and Pending content-row drag-and-drop. <!-- icon: palette -->
- **Double-Click Executables & Data Switching** - Double-clicking a downloaded program launches it directly by default (configurable in **Settings → General → Interface & Behavior**), and **Settings → Info → About** adds portable/installed switching. <!-- icon: play -->
- **Quiet Background Hand-Offs** - Opening a magnet link or `.torrent` file and handing off a site check while in the background notify you instead of stealing window focus, and adopted `.torrent` files wait briefly before moving to the Recycle Bin. <!-- icon: shield-check -->

### Fixed

- **Automatic Updates While Idle** - Automatic updates now install reliably while Tsundoku is idle, including copies started in the tray. <!-- icon: refresh-cw -->
- **Masonry Tab Switching** - Pictures in **Masonry** no longer flash or rearrange when switching between tabs. <!-- icon: layout-dashboard -->
- **Redirected Links as Mirrors** - Direct links that redirect (such as GitHub releases) no longer list their temporary redirect URL as an extra mirror. <!-- icon: link -->
- **Measured Title-Bar Speeds** - The title-bar bandwidth meter only reports real measured speeds and counts torrent file data separately from network overhead. <!-- icon: gauge -->
- **Window Visibility, Notifications & Torrents** - Fixed windows staying hidden on normal launch, desktop notification freezes, cut-off letter descenders (`g`, `j`, `p`, `y`) in menus and lists, duplicate type labels on unstarted **Rings** torrent rows, and probing loopback when choosing a free torrent port. <!-- icon: wrench -->

## 0.3.0 - 2026-12-20

Everything since 0.2.0. Tsundoku gains built-in torrents, full browser extension hand-over and popup monitoring, Download Options with live clip trimming, in-app previews, named packages, Pixiv/Fanbox/Patreon support, mirror folding, remote `.zip` peeking, adaptive Feeds scheduling, tabbed Settings, and the new shared What's New dialog.

### Added

- **Torrents** - Download and seed torrents via built-in libtorrent with **Slots**, **Rings**, and **Compact** views, piece maps, health colors, file picking, watch folder, magnet/`.torrent` handling, SOCKS5 proxy, and ratio/time seeding limits.
- **Browser Extension & Hand-Over** - Intercept browser downloads (`Take` / `Adopt`), `.torrent` files, and `magnet:` links in Zen and Firefox, download detected videos via a floating button, bulk-scan page images, monitor live downloads from the toolbar popup, and mark downloaded/queued links across tabs.
- **Download Options & Clip Trimmer** - Pick video **Resolution** pills, **Codec & Format** cards, dedicated multi-language **Audio Track** selection, and the **Ask Every Time** preset, or trim a clip's start and end with live video/storyboard preview.
- **Built-In File Previewer & Image Gallery** - Double-click completed downloads and torrent files to preview images, videos, audio, documents, and code in-app, or browse multi-image posts in a borderless lightbox gallery.
- **Named Download Packages** - Group related Pending links and downloads into shared-folder packages with quick reuse, drag-and-drop onto headers, and batch actions.
- **Pixiv, Fanbox & Patreon** - Sign in directly to Pixiv and Fanbox, download Pixiv novels as EPUB 3 books, grab Fanbox and Patreon supporter posts and embedded links, or import `cookies.txt` and sign in to any site in-app.
- **Mirror Folding & Remote ZIP Peeking** - Automatically fold matching mirrors across hosts with failure fallback and History aliases, and peek inside remote HTTP `.zip` archives to download only selected files.
- **Batch URL Patterns & Rule Diagnostics** - Expand `[1-100]` and `{mp4,mkv}` URL patterns into Pending, inspect why rules matched via **Explain Rule Match**, and add conditional **Save In** branches, manual rules, and built-in **Skip from Clipboard** / **Leave to Browser** rules.
- **What's New & Update Dialog** - Centered modal for post-update highlights, searchable and filterable changelog history, and update offers with live progress, plus a **Show What's New After Updating** toggle in Settings → Info → About.
- **Custom Stacking Notifications & Debug Log Export** - Opt into sleek bottom-right stacking toast notifications, enable **Windows Long Paths** in one click, and export privacy-redacted debug logs as `.log` or `.zip`.

### Improved

- **Feeds & Adaptive Scheduling** - Renamed Watched to **Feeds** with **Cards** and **Compact** layouts, pinned sources, **Only With New** filtering, X Bookmarks/Likes, Instagram Saved, Pixiv Bookmarks, and per-source **Auto** / **Manual** / **Off** check schedules with global caps.
- **Title Bar & Quick Controls** - Moved views into the frameless title bar with a **Bandwidth** quick-limits popover, split **Pause Transfers** vs **Pause Everything**, theme switcher, collapsible sidebar chapters, and **Window Backdrop** (`Off`, `Mica`, `Translucent`).
- **Tabbed Settings & Search** - Reorganized Settings into 7 horizontal tabs with cross-tab search, middle-click filter clearing across views, border-hugging progress bars with configurable height, and virtualized lists for large queues.
- **History & Multi-Select** - Added History origin tabs, collapsible filters, storage insights, export, **Locate Files…**, marquee and Shift-click selection across views, checkbox-free Torrents selection, and **Remember Removed Links**.
- **Paused Progress & Direct Links** - Preserved progress bars and `.tsundoku.part` files across paused downloads, added mid-download URL **Relink**, and supported direct HTTP file downloads from unknown sites.

### Fixed

- **Browser Hand-Over & Extension Sync** - Fixed slow-connection hand-over races, ignored extension-initiated downloads, deduplicated torrent notifications, and unified extension toast stacking.
- **Downloads, Archives & Rules** - Fixed concurrent torrent unpacking, nested archive folder naming, rule filename matching, Fanbox recovery, and UI freezes when changing settings mid-download.
- **Visual Polish & Tray Progress** - Excluded paused downloads and torrents from taskbar/tray progress, improved site icon contrast in Light and Dark modes, and fixed vertically centered torrent rows and edge-aware menus.

## 0.2.0 · 2026-11-18

Everything since 0.1.0. Tsundoku now downloads posts of images and shared files as well as videos, lists channels, playlists and accounts to pick from, watches them for what's new, and takes links in many more ways.

### Added

- **Posts of images**: Instagram, X, Bluesky, Pixiv, Tumblr and other image posts preview and download, through gallery-dl, which is set up at the first start with the other tools and updates itself once a day, as yt-dlp does. Pick which of a post's files to download; a post downloaded in part marks what's left, so Download Again gets just the rest. Files are named after the account, the post's date, its ID and their place in it, which Settings → Posts of Images changes.
- **Shared files and folders**: MEGA, MediaFire, Google Drive, Dropbox, OneDrive, pCloud, Box, Icedrive, Yandex Disk, WeTransfer, SwissTransfer, TransferNow, Filemail, Files.fm, upload.ee, 1fichier and Internet Archive items download with no tool or account to set up. A folder keeps its subfolders, files already there are skipped, Stop and Retry continue where they stopped, and each file is checked once it arrives where the site allows it. A folder lists its files as a tree to tick, and downloading it again takes only the files not downloaded before. Folders on Gofile, Pixeldrain, Bunkr and Cyberdrop list their files too. OneDrive and Files.fm folders with folders inside them can't be read yet.
- **Mirror pages and short links**: MultiUp and Mirrored.to pages open their first working mirror, and short links (Bitly, TinyURL, is.gd, t.co and others) read as the link they lead to.
- **Checks only a person can pass**: a download behind a "check you're a person" page (Cloudflare's, on MediaFire and other sites) waits in the queue with Open Check, which shows the site's page in a small Tsundoku window. Once you click Download there, Tsundoku downloads the file, or the window does when the site gives it only to the browser that passed. Workupload and Buzzheavier download this way.
- **Passwords**: a video that needs a password (Vimeo's, and the other sites yt-dlp opens with one) asks for it on the preview card, in Pending and in the queue, and keeps it with the link, so Retry and Download Again never ask twice. It's never written in a log. File hosts' password-protected links can't be opened yet, and say so.
- **Unpacking archives**: zip, 7z and rar archives, in one file or split into parts, are unpacked once downloaded, trying the passwords in Settings → Archives. Where they're unpacked (Smart, In Place or Folder) and what happens to the archive afterwards are set there, or for the downloads a rule matches. An archive that can't be unpacked says why, and Retry only unpacks it.
- **Channels, playlists and accounts**: a YouTube channel or playlist, an Instagram or X account, or another site's playlist lists what it holds in the preview card, to tick and Download Selected. The list shows as a List, Masonry or Gallery, with Load More, Load 50 New and Load All, Hide Downloaded, and a choice of one type (Images, Videos, Mixed or Files). Instagram and X need a browser signed in to them.
- **Watched**: a new view for the channels, playlists and accounts you want to follow, each with its own folder and preset. Check Now, Check All or a site's own check lists what's new since; All New Items shows every source's new items in one list, and opens by itself when a check finds something. A source folds to one line with its latest downloads, and Show Downloads in History opens the history at what came from it. Checks are by hand for now.
- **Pending**: several links pasted or dropped at once wait in a new Pending view, each read in the background, with Start All, and each link's own preset, folder, rule and picked files. Removing has Undo.
- **More ways to add links**: Watch Clipboard, with Download Right Away; a Clipboard Shortcut that works in any app; a Send from Your Browser bookmark; Send to Tsundoku buttons on Instagram, X and YouTube, through a userscript; dropping a text file, a bookmarks export or an Internet shortcut; Click'n'Load buttons (FileCrypt's, off until you turn it on); and Ctrl+V anywhere in the window. The empty Queue and Pending list them all.
- **Rules**: a new Rules view decides where downloads go, and if you want their preset, their file names, how their archives are unpacked and whether copied links download right away. Conditions check the site, uploader, title, link, kind or preset, joined by AND or OR, with Match Case and regular expressions. Folders and file names take placeholders such as `{site}`, `{uploader}`, `{account}`, `{playlist}`, `{title}` and `{date}`, and what a pattern captured. Rules have names, can be dragged into place, duplicated and tested against a link, and one can be applied to a single link in Pending. The last rule that matches wins.
- **The queue**: Pause All, Resume All, Retry Failed and Download Next; grouping by status, site, folder or rule, and sorting, as in Pending; the downloads picked from one channel or account together under its heading, as rows or pictures; a folder picked for one download; each download's log shown under its row; Copy Details for a bug report; Remove from Queue with Undo; and a double-click to open a finished download.
- **Downloads that wait instead of failing**: a dropped connection is tried again by itself, a site that asks to slow down or a used-up download limit waits and then continues (with Try Now), and a download that won't fit on its drive waits for room.
- **Pacing**: Settings → Pacing sets the pause between files and how many downloads run at once for Instagram, X, Pixiv and Tumblr, and an hourly limit for Instagram.
- **History**: filters by kind, date, whether the file is still there and watched source; ticked rows for Forget Selected, Show Selected in Folder and Move Selected…; Move Files…, which the history follows; each file of a post or a shared folder; thumbnails kept so rows don't go blank; and how much what it lists takes on disk, beside Tsundoku's own data.
- **Cookies set to Automatic**: Tsundoku finds your browsers' profiles (Firefox, Zen, LibreWolf, Floorp, Waterfox, Chrome, Edge, Brave, Opera, Vivaldi, Chromium) and reads cookies from the one signed in to each link's site. When a site needs you signed in, the card says what to do about it, and Settings → Supported Sites lists every site, with where you're signed in.
- **Running in the background**: Keep Running in the Tray, Start with Windows, notifications for links added and for failed or finished downloads, and the queue's progress on the taskbar button and in the tray's tooltip.
- **Appearance**: Light, Dark or Auto, and an accent color: one of six, or any color you pick.
- **Portable copy**: with a `.portable.txt` file beside `Tsundoku.exe`, that copy keeps everything in a `data` folder beside it. It doesn't check for updates yet.
- **Where things go, asked at the first start**: the tools, their caches and the downloads, before the tools are set up. Installs already set up aren't asked.
- **Back up and restore**: Settings → About saves your settings, presets, rules and history in one file, and restores it on another PC or after a reinstall.
- **What's New**: shown after an update, and from the update banner before you install one.
- **Presets and tools**: Add Preset, Move Up and Move Down, and Update All in Settings → Tools.
- **Keyboard shortcuts**: Ctrl+L for the add bar, Ctrl+1 to Ctrl+7 for the views, and Delete in Pending. Settings → Keyboard Shortcuts lists them.

### Changed

- **One download folder**: everything goes to a Tsundoku folder in Downloads by default, each site's downloads in a folder of their own there (YouTube, Instagram…), instead of Videos and Music. Settings → Downloads picks another folder, and Everything Else, the first rule in Rules, can be changed or turned off. A preset with a folder of its own still saves there.
- **A new look**: a new dark mode and a clearer light mode, icons with tooltips for the actions on each row, and Settings' sections listed in the sidebar while it's open.
- **Presets save as you edit**. The default preset sits first, and any preset but the default can be deleted; the built-in ones can be put back.
- **A history that stays quick** at thousands of downloads: it reads them a page at a time and draws only the rows on screen. It counts items rather than videos.
- **Tool updates**: yt-dlp and gallery-dl are updated once a day even while Tsundoku stays open, and an update waits until no download is using the tool.
- **Folders open in your folder app**: Show in Folder and every Open Folder button use the app Windows opens folders with, and File Explorer when that app is gone.
- **Words that fit everything you download**: messages no longer name the tools or call every download a video.

### Fixed

- **Dropdowns in dark mode** were white with faint light text.
- **Right-clicking the window** showed the browser's own menu (Back, Reload, Print). It now opens nothing, apart from Cut, Copy and Paste in a text field and Copy over selected text.
- **Show in Folder froze Tsundoku** on a PC where Windows' setting for opening folders points to an app that's gone.
- **The setup's options** show all their text: a long path wraps instead of being cut off.

## 0.1.0 · 2026-11-05

The first release.

### New

- **Install and update**: a per-user installer, so no administrator rights are needed. Tsundoku checks GitHub for a newer version at startup and offers to install it, and Settings → About checks on demand.
- **Tools**: the first start finds yt-dlp, ffmpeg and Deno on this PC and offers to use them, or downloads the official builds, checked against their published SHA-256. Settings → Tools shows each one's version and source, uses any copy you pick, and updates Tsundoku's own: yt-dlp at most once a day at startup or with Update Now, on the Stable or Nightly channel; ffmpeg and Deno when you check.
- **Preview**: paste a link, or drop one on the window, to see the video's thumbnail, title, uploader, site, length, upload date and best quality. Playlists, channels, live streams and premieres are refused with a plain message, as are unsupported sites, unavailable videos and videos needing a sign-in, with yt-dlp's error underneath.
- **Duplicate warning**: a video downloaded before shows when, with which preset and where the file is, with Open File and Show in Folder, whatever the link (`youtu.be`, Shorts, a timestamp, a playlist it's in). Download Again with the same preset asks before replacing the file.
- **Downloads**: pick a preset and Download. The queue runs two at a time, with each one's stage, size, speed and time left, and Stop, Resume, Cancel, Retry, Open File, Show in Folder and Open Log. It comes back after a restart, and closing while downloading asks first.
- **Presets**: Best Video, 1080p MP4, Best Audio and Audio MP3 to start with, and an editor for the quality, container or audio format, file name, folder, embedding, SponsorBlock and extra yt-dlp arguments, showing the arguments it gives.
- **History**: every download in a searchable list, with site and preset filters, sorting, each video's downloads when it has several, Open Source Page, Download Again and Forget. yt-dlp's `archive.txt` is kept in sync.
- **Settings**: downloads at once, a speed limit, the default preset, and a browser to read cookies from for videos that need a signed-in account.
- **Fixes on failures**: Update yt-dlp or Try Nightly when a site's page couldn't be read, Set Up Cookies when a video needs a signed-in account.
- **Window**: Windows 11's Mica backdrop, light and dark themes following Windows, its last size and position remembered, and a second start bringing the open window to the front.
