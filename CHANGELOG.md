# Changelog

All notable changes to Tsundoku. Versions follow [Semantic Versioning](https://semver.org/): every change bumps the patch number, and a release bumps the minor or major number, folding in the patch entries since the previous release.

## 0.2.239 · 2026-12-20

### Improved

- **Separate Pause Transfers From Automation Monitors** - Left-clicking the title bar Pause button now pauses or resumes only transfers (**Downloads**, **Torrent Downloads**, and **Seeding**), leaving **Watching the Clipboard** and **Scheduled Checks** running. Its icon reflects what a click will do (**Play** when any transfer is paused, **Pause** otherwise) while staying amber whenever anything—including a background monitor—is paused. Its right-click menu now groups quick actions (**Pause Transfers** / **Resume Transfers**, plus **Pause Everything** / **Resume Everything** when automation monitors are active or paused) above separate **Transfers** and **Automation** sections, and the system tray menu now offers both **Pause Transfers** / **Resume Transfers** and **Pause Everything** / **Resume Everything**.

## 0.2.238 · 2026-12-20

### Improved

- **Audio Track Picker** - On multi-language videos, **Download Options** now shows a dedicated **Audio Track** selector on both **Video + Audio** and **Audio Only**, grouping dubbed formats by language so you only see the formats for the selected track (preserving your chosen codec and bitrate when switching languages, and re-pairing the **Video + Audio** stream expression, container, and size estimate). The selector stays hidden when a video has only one audio language.

### Fixed

- **Original Audio Track Priority** - Original or default audio tracks are now pinned first and marked **Best** even when a dubbed track has a slightly higher bitrate, and **Video + Audio** pairs video streams with original-language audio by default (falling back to the video's own language when stream markers are missing).

## 0.2.237 · 2026-12-20

### Improved

- **Auto-Collapse Open Rule Editor** - Clicking **Edit**, **Duplicate**, **Add Rule**, **Add Manual Rule**, or **Add Rule from Link…** while another rule (or built-in **Skip from Clipboard** / **Leave to Browser** rule) is open now automatically saves and collapses the previous editor before opening the new one, asking to confirm only when the open rule has unsavable edits.

## 0.2.236 · 2026-12-20

### Fixed

- **Download Options Default Tab** - **Download Options** now always opens on **Video + Audio** whenever video formats exist, even if the matched preset is audio-only (while still keeping that preset's **Convert To** format when you switch to **Audio Only**). Audio-only items still default to **Audio Only**.

## 0.2.235 · 2026-12-20

### Improved

- **Download Options** - Renamed **Choose Quality** to **Download Options** across the preview card, Pending, Feeds, Listing Picker, and Presets guidance to reflect that the dialog covers more than video quality.

## 0.2.234 · 2026-12-20

### Improved

- **Quality Picker Layout & Clip Preview** - Redesigned **Choose Quality** into a wider two-column dialog: the left side replaces the flat format list with compact **Resolution** pills and **Codec & Format** cards (keeping your preferred codec when switching resolutions), while the right side keeps **Trim Clip**, **Embed Subtitles** (for video) or **Convert To** (for audio), and **Advanced Format Selector** visible without scrolling, with a live summary pill beside **Download**. The shared **Trim Clip** trimmer in both **Choose Quality** and the preview card now adds a live preview with **Play** / **Pause**, playhead scrubbing, and **Set Start Here** / **Set End Here**, playing a proxied low-resolution stream when available and falling back to scrubbed storyboard sprite sheets or the video thumbnail.

## 0.2.233 · 2026-12-20

### Added

- **Explain Rule Match** - Right-click any item in Pending, Downloads, History, Torrents, or Settings → Browser → Seen in the Browser and choose **More → Explain Rule Match** (or open it from the row's **…** menu) to see why your rules matched without re-fetching URLs. Shows every decision outcome (including conditional **Save In** branches and built-in **Leave to Browser** / **Skip from Clipboard** rules), per-condition traces highlighting the exact matched or blocking value (marking matches **via Extra Link** or **via Page**), a compact copyable **What Rules Saw** table, warnings for missing legacy History details, and one-click **Edit Rule** and **Open in Test a Link** shortcuts.

## 0.2.232 · 2026-12-20

### Improved

- **Live Instant Link and Image Marking Across Tabs (TSUN-151, Extension 0.5.14)**: Tsundoku now pushes a trailing-debounced (`250 ms`) `urlStatusesChanged` signal over the native bridge whenever **Pending**, **Downloads**, **Torrents**, **History** (`Forget`), or **Restore Backup** changes (never launching a closed app). The browser extension fans optimistic `tsundokuUrlStatus` updates across all eligible open tabs (including `sendStream` sends), immediately re-checks visible active tabs against canonical `checkUrls` matching while marking hidden tabs dirty to refresh the instant you switch to them, and performs live **unmarking** when items are removed from Tsundoku (clearing stamps, tooltips, and Shadow DOM overlays without unmarking while offline).

## 0.2.231 · 2026-12-20

### Improved

- **Feeds Compact Sources Layout, Display Toggles, and Only With New Filter (TSUN-150)**: added a persisted **Cards | Compact** layout switcher on **Feeds → Sources** (Compact renders single-line expandable rows with 28 px avatars / 48×28 px playlist thumbnails, prominent new-items pills, concise status/error badges, and inline expansion underneath), a **Display** popover with **Everyday** and **Inspect** quick presets plus three independent persisted toggles (**Latest Downloads Strip**, **Details & Schedule**, and **Extra Row Actions**; source pictures, new-items counts, errors, `Check Now`, and `⋯` always stay visible, and hidden `Show Downloads in History` / `Edit` buttons move into `⋯`), and a standalone **Only With New** toolbar filter that retains sources with new items, active checks, or errors while keeping **Check All** acting on every enabled source.

## 0.2.230 · 2026-12-20

### Added

- **Per-Source Adaptive (Auto), Manual, and Off Feed Check Timers With Global Cap (TSUN-144)**: unified **Settings → Downloads → Feeds → Check Automatically** into **Off | Auto | Manual** (defaulting to **Off**; legacy `Every`/`Daily` settings migrate seamlessly into **Manual**). **Auto** mode inspects up to 10 recent posts (preferring `upload_date` / `approximate_date` and falling back to distinct `first_seen_at` timestamps ignoring initial bulk-follow batches), computes the median inter-post gap with hiatus slowdown (`max(median, elapsed since last post)`) and instant snap-back when a new post arrives, divides by 3, snaps to clean steps (`1h` to `30d`), and clamps within the global **Minimum Interval** floor and **Maximum Cap** (or **No Cap**). **Manual** supports intervals from **Every Hour** up to **Every 30 Days** plus **Daily at a Time**. Added SQLite migration 58 (`watched_sources.schedule`) for independent per-source overrides (**Follow Global | Auto** with optional Cap override | **Manual | Off**) via **Edit** and a one-click **Check Schedule** card submenu, subtle per-card timer hints (`Auto · next in …`, `Every 3d · next in …`, `Manual only`) with explanatory cadence tooltips, and preserved manual **Check All** checking all enabled sources immediately regardless of per-source timers.

## 0.2.229 · 2026-12-20

### Improved

- **Checkbox-Free Torrents Selection & Subtle Card Highlighting (TSUN-147)**: removed all visible checkboxes from the **Torrents** view (per-row checkboxes across **Slots**, **Rings**, and **Compact**, group-heading checkboxes, and the top-bar Select All checkbox). Selected torrent cards now use a calm accent wash and subtle accent border (`bg-accent/10 border-accent/45`, replacing the heavy `ring-2` details halo) with `aria-selected`. Added Explorer/qBittorrent-style interactions: plain click selects/opens Details (clicking the sole selected row again deselects and closes Details, or reopens if closed via `×`), `Ctrl+click` toggles, `Shift+click` selects contiguous ranges (sharing the anchor with marquee drag), `Ctrl+A` selects all visible torrents (prioritizing Windows `VK_A` for split layouts), `Escape` or clicking empty background clears selection, the top bar shows `N selected` with ghost **Select All** / **Clear** buttons, and group headings offer one-click **Select Group** / **Deselect Group**. Compact columns and sub-row spans shifted cleanly to drop the leading checkbox column.

## 0.2.228 · 2026-12-20

### Added

- **Debug Log Export Modal With Privacy Toggles, Range Picker, and Multiple Formats (TSUN-142)**: added **Export Log…** in **Settings → Advanced → Data & Maintenance → Debug Log** (beside **Open Log** and **Show in Folder**). The modal supports four time ranges (**Last Hour**, **Last 24 Hours**, **Current Log**, **All Kept Logs**) keeping multiline entries grouped with their parent timestamp, unconditionally strips secrets (passwords, cookies, `Authorization` headers, Bearer/JWT/API tokens, URL credentials/sensitive query values, and tracker passkeys), and provides five toggleable privacy redactions (**Hide Windows Username & Local Paths** on, **Redact URLs to Domain Only** on, **Hide Titles, Filenames & Creator Names** off, **Hide Browser Profile & Container Names** off, **Redact IP Addresses & Proxy Hosts** on), plus an **Include App & Tools Summary** header toggle (on by default), a live sanitized monospace preview with line count and byte-size readout, **Copy to Clipboard**, **Save to File…** (`.log`/`.txt`), and **Save as .zip…** (Deflate `.zip`).

## 0.2.227 · 2026-12-20

### Added

- **Unified Border-Hugging Progress Bars & Configurable Height (TSUN-143)**: converted `ProgressBar` to hug the bottom border of its host container across **Downloads** rows/tiles/source groups/packages, **Feeds** source cards, **Preview Card**, **Listing Picker**, **Update Banner**, **Tools**, and **First-Run Setup** (matching **Torrents** so progress bars take zero extra vertical space), and reused it inside `TorrentEdgeBar`. Added a live **Progress Bar Height** setting (**Normal** `4px`, **Medium** `6px`, **Tall** `8px`) under **Settings → General → Appearance** powered by `--progress-bar-height`, with dynamic bottom-padding compensation on torrent rows and picker banners.

## 0.2.226 · 2026-12-20

### Fixed

- **Unified Browser Extension Toast Stacking & Single Torrent Notification (TSUN-145)**: updated Tsundoku's browser extension (`0.5.13`) and native messaging bridge so torrents added from the browser (`.torrent` taken/adopted, intercepted `magnet:` links, and **Send Link** / **Send Page** resolving to **Torrents**) silence the extension's duplicate success toast and rely on Tsundoku's own desktop notification (including announcing already-present browser torrents cleanly). When **Use Custom Stacking Notifications** is enabled and Tsundoku is connected, remaining extension confirmations (`Taken by Tsundoku`, `Adopted by Tsundoku`, `Sent to Pending`, warnings/notices) now route over native messaging (`showToast`, non-launching) into Tsundoku's shared stacking toast overlay so app and extension notices stack cleanly without overlapping, skipping app-owned duplicate warnings (`AlreadyDownloaded`). Falls back to the extension's in-page toast stack and toolbar badge when Custom Notifications is off or Tsundoku is unreachable.

## 0.2.225 · 2026-12-20

### Fixed

- **Size-Aware Site Icon Contrast (TSUN-125)**: updated `SiteIcon` and `siteIconContrast.ts` so small icons (`<= 14px`, such as `12px` tracker favicons in **Torrents**) keep their full glyph size with a tight semantic halo and subtle luminance adjustment (`--color-icon-halo`) instead of a padded backing circle that crushed the glyph. Standard and larger icons (`>= 16px`) now place the circular backing disk (`--color-icon-backing`) on an outer wrapper with negative margin compensation so the icon glyph stays unshrunk with zero layout shift across Dark, Light, and Auto themes.

## 0.2.224 · 2026-12-20

### Fixed

- **Vertically Centered Torrent Rows Across Layouts (TSUN-146)**: updated `TorrentRow` in **Slots** and **Rings** to vertically center the checkbox, tile/ring, primary text stack (including `DestinationLine`), and right-side action buttons while placing warnings/errors cleanly below the row so multi-line banners never pull controls down. Added shared `torrentHasEdgeBar` bottom-padding compensation (`pb-4` in **Slots**/**Rings**, `pb-2` in **Compact**) whenever the 4 px `TorrentEdgeBar` is visible so active rows stay visually balanced.

## 0.2.223 · 2026-12-20

### Fixed

- **Distinct Rename Icon in Feeds (TSUN-149)**: changed the **Rename** action icon in **Feeds** card context and `⋯` menus from `Pencil` to `TextCursorInput` so it is visually distinct from **Edit** (`Pencil`).

## 0.2.222 · 2026-12-19

### Added

- **Live Downloads Tab & Toolbar Progress Indicator (TSUN-135)**: updated Tsundoku's browser extension (`0.5.12`) to complete the shared 4-tab popup shell (**Overview | Downloads | Images | Streams**). The **Downloads** tab shows both active/recent queue **Downloads** and started **Torrents** with live progress bars, speed, size, search filtering, status chips (`All`, `Active`, `Finished`), a **Pause All / Resume All** toggle synced with Tsundoku's Pause Everything, and per-row **Pause**/**Resume**, **Retry**, two-step **Cancel** → **Confirm**, **Show in Folder**, and **Open in Tsundoku** controls. Opening the popup strictly uses non-launching native-messaging probes (`downloadsSnapshot`, `subscribeDownloads`, `unsubscribeDownloads`, `noLaunch: true`) so a closed Tsundoku is never launched unexpectedly, pushes live snapshot diffs every 800 ms only while a popup port is open, and draws a connected-only bottom progress bar onto the toolbar icon (`browser.action.setIcon` via `OffscreenCanvas`, matching the active accent and turning red on failure, restoring `icon.svg` when idle or disconnected) without changing badge text priority (`Extension Update > Flash Toast > Per-Tab Stream Count`).

## 0.2.221 · 2026-12-19

### Added

- **Bulk Page Image Scanner Tab & Popup Tab Shell (TSUN-134)**: updated Tsundoku's browser extension (`0.5.11`) with a shared `400px` tabbed popup shell (`max-height: 560px`, sticky header + tab bar) hosting **Overview | Images | Streams** (live count badge on **Streams** and **Images** once scanned). Opening the **Images** tab scans the active non-private tab on demand via `imageScan.js` (zero background scanning), collecting `<img>` (highest-res `srcset`, lazy-load attributes, and full-res parent `<a href>` image links), `<picture><source>`, and CSS `background-image` URLs while skipping inline `data:` icons and deduplicating by normalized URL. Includes search/host filtering, format chips (`All`, `JPG`, `PNG`, `WebP`, `GIF`, `AVIF`), min-dimension presets (`>= 150px` default, `All Sizes`, `>= 500px`, `>= 1000px`), `Select All` / `Invert` / `Clear`, a 3-column preview grid, an opt-in **Group into Package** checkbox (unchecked by default) with editable **Package Name** pre-filled from the tab title, and a new `sendImages` native-messaging batch route into **Pending** (`Ready`) keeping `Referer`, `Origin`, and container cookies strictly in memory.

## 0.2.220 · 2026-12-19

### Added

- **Floating Video Download Button With Passive Stream Attribution (TSUN-133)**: updated Tsundoku's browser extension (`0.5.10`) with a compact, draggable Shadow DOM **Tsundoku** pill that appears over hovered `<video>` elements (`>= 120×80 px`) and fades after 3 seconds idle. Adds a passive `MAIN`-world `mediaProbe.js` observer (`MediaSource` / `ManagedMediaSource` / `SourceBuffer.appendBuffer` + header-only `fetch`/`XHR` URL tracking without reading or cloning bodies) to correlate `blob:` videos with captured HLS/DASH/progressive streams, while sending canonical video/page links on supported sites (`YouTube`, `X`, `Twitch`, etc.). Positions snap to the nearest corner and persist per domain (capped at 200), private windows stay completely disabled, inline states confirm **Sent**, **Already Here**, **DRM**, **Play Video**, **Offline**, or **Failed**, and **Show Floating Video Button**, **Hidden Video Button Sites**, **Show**, and **Reset Button Positions** live in the extension popup and options page.

## 0.2.219 · 2026-12-19

### Added

- **Remote `.zip` Peeking and Selective HTTP Range Download (TSUN-130)**: direct HTTP(S) `.zip` links whose servers advertise `Accept-Ranges: bytes` can now be inspected before downloading by reading only the archive tail (EOCD / ZIP64) and Central Directory (capped at 4 MiB). Adds an opt-in **Inspect Remote ZIP Contents** setting in **Settings → Downloads → Archives** (default **Off**), a per-rule tri-state override (**Use Setting** / **Inspect Contents** / **Download Whole Archive**) in **Rules** and **Test a Link**, and manual **Inspect Contents** actions on the **Preview Card** and **Pending** rows. Entries reuse `SharedFilesList` with History partial-pick memory: leaving every file ticked downloads the whole `.zip` normally (preserving true HTTP `Content-Length`), while picking a subset fetches only those entries' byte spans via resumable `Range` requests and extracts them directly into the destination folder using `zip`. Non-Range servers, encrypted archives, unsupported compression, unsafe (`..`) paths, empty archives, and Central Directories over 4 MiB fall back cleanly to downloading the whole `.zip`.

## 0.2.218 · 2026-12-19

### Added

- **Video Clip / Time-Range Trimmer (TSUN-131)**: added a shared collapsed **Trim Clip** control on the **Preview Card** and inside **Choose Quality** (`QualityPickerModal`) for `yt-dlp` videos with a known duration. Expanding it reveals a dual-handle range slider, editable `HH:MM:SS` **Start**/**End** inputs, live clip length, and an opt-in **Exact Cut (Re-encode)** checkbox (`--force-keyframes-at-cuts`) over default lossless stream-copy cuts (`yt-dlp --download-sections`). Bounds carry over from the Preview Card to the Quality Picker, append a Windows-safe time-range suffix to output filenames to avoid colliding with full downloads, omit `--download-sections` when reset to the full duration, persist on `QueueItem` across restarts (SQLite migration 57), and display a `Clip M:SS–M:SS` badge in **Downloads**.

## 0.2.217 · 2026-12-19

### Added

- **Mid-Download URL Refresh / Relink (TSUN-129)**: added **Update Download Link…** for paused or failed direct HTTP and single-file host downloads (in the **Downloads** row/tile right-click menu, row `⋯` menu, and inline in `FailureFixes` on expired/`403`/`410` errors). Opens a modal to paste a replacement URL (with optional **Cookie**, **Referer**, and **Additional Headers** kept strictly in memory and never persisted to SQLite, settings, backups, or logs). Probes the replacement URL for HTTP `Range` support and an exact byte-size match before swapping — rejecting mismatches, HTML pages, or non-Range servers without touching partial files on disk — then resumes from the existing bytes and records the old URL in History `download_aliases` on completion.

## 0.2.216 · 2026-12-19

### Fixed

- **Exclude Paused Downloads and Torrents From Taskbar and Tray Progress (TSUN-141)**: removed paused (`Stopped`) downloads and torrents from `QueueRun`'s active members so they no longer dilute taskbar or tray `%` progress, block `RunEvent::Ended` for completed work, or leave the taskbar stuck yellow (it now hides when nothing is actively downloading or waiting). Tracked paused downloads and paused torrents separately so the tray tooltip still reports `"N paused"` with `%` omitted while idle, and removed the unused `TaskbarProgress::Paused` variant. Resuming a paused item rejoins a run cleanly without emitting a spurious `Downloads Finished` notice when pausing the last active item.

## 0.2.215 · 2026-12-19

### Added

- **Batch URL Pattern Expansion Dialog (TSUN-132)**: added a **Batch Pattern…** button to `AddBar` opening a modal that expands numeric ranges (`[1-100]`), zero-padded ranges (`[001-050]`), stepped ranges (`[1-10:2]`), single-letter ranges (`[a-z]`, `[A-Z]`, optional `:step`), and comma enumerations (`{mp4,mkv,avi}`) with Cartesian product support, inline **Pattern Syntax** help, a live debounced preview (first 10 URLs, `…`, last URL, and total count), confirmation above 300 links, a 5,000-link fast-fail safety cap, and optional **Package Name** assignment directly into **Pending**.

## 0.2.214 · 2026-12-19

### Fixed

- **Ignore Extension-Initiated Downloads in Browser Extension (TSUN-128)**: updated Tsundoku's browser extension (`0.5.9`) to ignore and cleanly pass through downloads whose `downloadItem.byExtensionId` is set (such as Pixiv or manga downloaders) in `downloads.onCreated`, `downloads.onChanged`, and `classifyBrowserDownload`, without cancelling them, stripping suggested filenames, or showing failure toasts.

## 0.2.213 · 2026-12-19

### Added

- **Default Double-Click to In-App Preview With Per-Family Overrides & Executable Confirmation (TSUN-127)**: replaced the single boolean toggle with **`Double-Click Action`** in **Settings → General → Interface & Behavior**, defaulting **Global** to **`In-App`** (`In-App | System | Folder`) with safe fallback to **Show in Folder** for non-previewable files (`.iso`, `.exe`, `.blend`, etc.). Added per-family overrides for **Images**, **Videos**, **Audio**, **Documents**, **Text & Code**, **Archives**, and **Executables** (`Global | System | Folder`, inheriting `In-App` as **Folder**), a one-click **Reset Overrides** button, and **`Confirm Before Launching Executables`** (default on) which arms a 5-second inline amber warning naming the exact executable and requires a second double-click before launching in Windows. Updated **Downloads** rows/tiles, **History** rows/tiles/expanded files, **Torrents** rows & files picker, and **Feeds** latest downloads while leaving **Preview**, **Open File**, **Show in Folder**, `Space`, and middle-click preview unchanged.

## 0.2.212 · 2026-12-19

### Added

- **Middle-Click to Clear or Reset Filter Controls (TSUN-126)**: added a shared `middleClickClearProps` helper (suppressing Windows WebView2's 4-way autoscroll wheel) across **History** (active filter chips, **Site**/**Preset**/**Kind**/**Source** selects, **Date Range** trigger, **File State** & **Origin** segmented controls, **Filters [N]** button clearing active secondary filters without toggling the panel, and search input), **Torrents** (active sidebar filter chapter resetting to **All**, and search input), **Pickers & Feeds** (**Item Type** filters and **Hide Already Downloaded** toggle), **Shared Files** filter input, **Rules** filter tabs & search input, and **Settings** search & **Supported Sites** filter inputs while preserving existing middle-click item previews.

## 0.2.211 · 2026-12-19

### Fixed

- **Site Icon Legibility in Dark and Light Modes (TSUN-125)**: analyzed loaded site icons once per URL against the active resolved theme (updating live when switching Light, Dark, or Auto) so low-contrast monochrome transparent glyphs like GitHub and X invert cleanly without a circle, low-contrast colored logos get a soft contrasting backing disk (`--color-icon-backing`) without shifting layout, and already-legible or opaque icons stay untouched. Added `Access-Control-Allow-Origin: *` to the `siteicon` protocol handler with a `?cors=1` cache-buster and `crossOrigin="anonymous"` on `SiteIcon`.

## 0.2.210 · 2026-12-19

### Added

- **Mirror Detection, Folding, Failure Fallback, and History Aliases (TSUN-121)**:
  - **Three-Layer Automatic Detection & Folding**: MultiUp and Mirrored.to keep all listed mirrors, the aggregator page URL, and any resolved short link as aliases; separate links across **Pending**, **Downloads**, and **History** fold automatically via cross-host exact non-generic filename + exact non-zero byte size, identical host checksum (`MD5`/`SHA-1` on MediaFire, OneDrive, and Filemail), or matching multi-file shared folder lists (never folding links with different known non-zero byte sizes); same-batch pastes/drops/Click'n'Load/post links also fold distinct-host siblings sharing a non-generic filename slug when one fails before returning a byte size. Folding an incoming duplicate link into an existing item shows a toast (`Added as mirror to <title>.`).
  - **Zero-Bloat Mirror Controls**: cards with no alternate mirrors stay unchanged; cards with alternates show a compact **`+N Mirrors`** pill opening a portaled popover of active primary, alternates (with `Ready`, `Untried`, `Needs Account`, `Dead`, or `Failed` statuses), and reference aliases (`Mirror Page`, `Short Link`), each with **Use This Mirror** and **Open Link**, plus a right-click **`Switch Mirror…`** submenu across **Pending** and **Downloads** List rows and Masonry/Gallery tiles.
  - **Failure Fallback**: initial aggregator reads automatically step through ranked alive mirrors on host/access failures while keeping all statuses; later **Pending** and **Downloads** failures never swap silently mid-download and instead offer inline **Try Another Mirror** and **Switch Mirror (N Available)** inside `FailureFixes`, deleting partial files cleanly and requeuing when switching an active download.
  - **Durable History Aliases**: added SQLite migration 56 (`pending_links.mirrors`, `queue_items.mirrors`, and `download_aliases` with backup/restore and forget-cascade support), extended duplicate detection across Preview, Pending, Downloads, and Browser Hand-Over (preserving same-host non-duplicate safety and stripping credentials/sensitive query secrets), and added a subtle **`N Known Mirrors`** toggle plus right-click **`Download Again From…`** submenu in **History** so dead original links can be redownloaded from any saved mirror.

## 0.2.209 · 2026-12-19

### Improved

- **Protect Built-In 'Ask Every Time' Preset From Deletion (TSUN-123)**: refused deleting `ask-every-time` (or any `PresetOutput::Ask` preset) in `PresetManager::delete` with `PresetError::AskCannotBeDeleted`, self-healed `ask-every-time` unconditionally on settings load if an older build had removed it, and hid the **Delete** button for **Ask Every Time** in `PresetEditor` while keeping **Reset**, **Set as Default**, and name/folder editing intact.

## 0.2.208 · 2026-12-19

### Improved

- **Centered Settings Layout & Tab Bar (TSUN-122)**: centered both the horizontal Settings tab bar (`General` through `Info`) and the `max-w-3xl` Settings content pane horizontally within the Settings view while keeping the top `Settings` heading and `Search Settings` box anchored to the header edges.

## 0.2.207 · 2026-12-19

### Fixed

- **Cookie Source Dropdown Closing on Internal Scroll (TSUN-124)**: ignored capture-phase scroll events originating inside the open `CookieSourceSwitcher` listbox popover (matching `ContextMenu`), while keeping outside page scrolls and window resizes closing the popover cleanly.

## 0.2.206 · 2026-12-19

### Added

- **General-Purpose Built-In Site Sign-In & `cookies.txt` Import (TSUN-115)**: added an encrypted multi-site credential store (`site_accounts.rs`, backed by Windows DPAPI under `accounts/sites/<id>.json`, never persisted in `settings.json`, backups, or debug logs) that captures full cookies—including `HttpOnly`—from isolated WebView2 sign-in windows (`ICoreWebView2CookieManager::GetCookies`, with inline URL navigation and close-time buffering) or imports standard Netscape `cookies.txt` files (`#HttpOnly_` supported), exporting ephemeral Netscape jars (`--cookies`) cleaned up immediately on drop; integrated saved **Tsundoku Sign-In** (`CookiesBrowser::Tsundoku`) entries into **Cookie Source** selectors and **Supported Sites**, wired precedence (**Explicit Override > Matching Rule > Per-Site Default > Built-In Site Sign-In > Automatic Browser**, working even when global browser cookies are `Off`), built the **Site Sign-Ins** management card (`Sign In to a Site…`, `Import cookies.txt…`, `Refresh…`, `Replace…`, `Rename`, `Remove`) in **Settings → Accounts → Sign-Ins**, and added 1-click **`Sign In to <site>`** triggers with inline `Save Sign-In` directly on **Needs an Account** errors across **Pending**, **Downloads**, **Feeds**, and the **Preview Card**.

## 0.2.205 · 2026-12-19

### Added

- **Debug Log Subsystem Timings, Diagnostic Summaries & Verbose Toggle (TSUN-119)**: added a persistent **Verbose Logging** setting (`debug_log_verbose`, exposed as a dedicated checkbox in **Settings → Advanced → Data & Maintenance** when **Debug Log** is `On` or `Advanced`) backed by atomic core gating (`debug_log::verbose()`, `write_verbose`) and sanitized frontend IPC/error reporting under `Area::Ui` (`ErrorBoundary`, global window error/unhandled rejection hooks, and verbose slow-IPC tracing above `500 ms` with sensitive URL tokens redacted); instrumented subsystem timings and structured diagnostic summaries across startup phases, cookie profile resolution (never logging cookie names or values), **Feeds** per-source check durations and multi-source wave totals (`scanned`, `new`, `known`, rate-limited flags), link previews, **Pending** batch processing, folder rule routing decisions, downloads (duration, transferred bytes, throughput rate, slow-down/disk holds, and multi-archive unpacking summaries), and libtorrent metadata/missing/move/relocate operations.

## 0.2.204 · 2026-12-19

### Added

- **Show and Persist Progress State for Paused Downloads (TSUN-120)**: added a nullable `progress` JSON column on `queue_items` (SQLite migration 55) plus `filesDone`/`filesTotal` counts for multi-file posts and shared folders, retaining sanitized snapshots (with live speed and ETA stripped) whenever an in-progress download is paused by hand, via Pause Everything, or on app shutdown and clearing them when finished, failed, or moved to another folder; rendered paused downloads that transferred data with a static muted progress bar (`tone="muted"`, `bg-fg-muted/50`), static transferred bytes/percentage/file counts, and tile corner percentages across **Downloads** rows and **Masonry/Gallery** tiles while keeping never-started `0%`/countdown items as plain `Paused` with no empty progress bar and preserving saved progress across resumes until new ticks arrive.

## 0.2.203 · 2026-12-19

### Improved

- **Distinct Icons & Styling for Clear vs Cancel in Downloads (TSUN-118)**: replaced the trash-can icon on non-destructive **Remove from Downloads** and **Clear Finished** actions across download rows (`QueueRow`), Masonry/Gallery context menus (`QueueTiles`), group headings (`queueBatches`), source headings (`QueueSourceHeader`), and package headings (`QueuePackageHeader`) with a neutral `X` icon (removing red danger styling from **Remove from Downloads** and **Clear** menu items), while keeping `Trash2` and danger-red menu styling exclusively for destructive **Cancel** / **Cancel All** actions.

## 0.2.202 · 2026-12-19

### Added

- **On-the-Fly Quality Picker Modal & Built-In 'Ask Every Time' Preset (TSUN-113)**: added the built-in **Ask Every Time** (`ask-every-time`) preset selectable globally, per link, or via **Folder Rules** and **Feeds** (leaving **Download Right Away** links waiting as `Ready` in **Pending** rather than silently auto-starting); added real `yt-dlp` format probing (`formats.rs`, cached in memory alongside metadata previews and refreshable on demand) exposed via **Choose Quality…** on the **Preview Card** (for videos) and across eligible video items and context menus in **Pending**, **Feeds**, and **Listing Pickers** (stepping cleanly through selected `Ask Every Time` items with `Download`, `Skip`, or batch queue support); built `QualityPickerModal` with human-readable **Video + Audio** and **Audio Only** (`Original`, `MP3`, `M4A`, `Opus`, `FLAC`) quality cards showing resolution, frame rate, codec, container, and estimated size, an **Embed Subtitles** toggle with clickable language chips and `--sub-langs` editor, an expandable **Advanced** custom stream mixer with live `-f` selector preview, and footer **`Save as Preset…`** and **`Create Rule…`** shortcuts pre-filling site, uploader, and preset directly into **Presets** and **Rules**.

## 0.2.201 · 2026-12-19

### Added

- **Pending Drag-and-Drop onto Rule, Folder, Package, and Sidebar Headers (TSUN-101)**: added pointer-based internal drag-and-drop across Pending **List**, **Masonry**, and **Gallery** layouts without interfering with marquee box selection on padding, interactive controls, or external WebView2 link/file drops; drag any eligible single card/tile—or all eligible multi-selected links together with an `"N links"` badge pill—onto **Rule** group headings (assigning that rule and clearing custom folder/package overrides, or **Download Folder** to clear explicit rule/folder/package overrides), **Folder** / **Picked Folder** group headings, **Package** group headings and collapsible package cards, or matching **Sidebar** chapters, with dashed valid-target outlines, solid accent hover highlights, live cursor pill action labels, edge auto-scrolling in both the list and sidebar, and `Escape`/blur cancellation.

## 0.2.200 · 2026-12-19

### Improved

- **Unified Multi-Browser, Profile, and Container Cookie Selection (TSUN-088)**: replaced container-only overrides with a unified `CookieSource` (`{ browser, profile, container }`) selector grouped by browser across the **Preview Card**, **Listing Picker**, **Pending**, **Feeds**, **Rules** (**Cookies From** on the Advanced tab), and **Settings → Accounts → Cookies** (**Per-Site Cookie Sources**, migrated automatically from legacy `siteContainers`); fixed Zen/Firefox custom container discovery (such as `R-18`) across all installed profiles with a `moz_cookies` `userContextId` fallback without dropping containers on global `store_id` collisions; added SQLite migration 54 (`cookie_browser`, `cookie_profile`, and `resolved_cookies` plus multi-source Feed uniqueness across `(url, browser, profile, container)`) so the same URL can be followed simultaneously from different browsers, profiles, or containers; enforced strict 4-tier cookie precedence (**Explicit > Folder Rule > Per-Site Default > Automatic**); and added clickable 1-click cookie attribution switcher pills (`Browser · Profile · Container` with container dot and `Auto` badge) directly on **Feeds** cards (outside the accordion toggle), **Listing Picker** headers (with immediate reload), and **Pending** rows/context menus.

## 0.2.199 · 2026-12-19

### Improved

- **History Origin Tabs, Collapsible Filter Bar, and Reworked Date/File Filters (TSUN-086)**: added persisted `downloads.origin` (`tsundoku` | `browser` | `torrent`) in SQLite migration 53 (backfilling existing entries from `kind`, `rule_details.fromBrowser`, and `queue_items`, recording origin live on new queue and torrent finishes, and exporting `Origin` in CSV); promoted **Origin** to a first-class segmented control (`All` | `Tsundoku` | `Browser` | `Torrents`) beside the search input; moved secondary filters (**Site**, **Preset**, **Kind**, **Followed Source**, **Date Range**, and **File State**) into a collapsible **Filters** drawer with an active-filter badge count; replaced the file existence dropdown with a 3-way **File State** segmented control (`All` | `On Disk` | `Missing`); replaced the date preset selector and inline custom inputs with a portaled calendar-style **Date Range** popover (`Any Time`, `Today`, `Last 7 Days`, `Last 30 Days`, `This Year`, plus `From`/`To` date inputs and interactive month calendar); and added removable inline active filter chips alongside 1-click **Clear Filters** inline and on empty search/filter results.

## 0.2.198 · 2026-12-18

### Improved

- **Browser Extension UI Redesign & Live Theme Sync (`browser-extension` 0.5.8, TSUN-090)**: unified the extension toolbar popup (`popup.html`), options page (`options.html`), and in-page Shadow DOM confirmation toasts (`page.js`) under shared `DESIGN.md` tokens (`tokens.css` & `theme.js`) featuring neutral layered surfaces, Tsundoku icon headers, status pill, `On` / `Off` segmented control, toggle switches, accent radio preset tiles, monospace Custom CSS editor, Paused Sites chips, left semantic toast accent bars, and `prefers-reduced-motion` support; extended the core native-messaging bridge (`ExtensionAppearance` in `hello` replies and `config` broadcasts cached in `browser.storage.local`) so switching Theme (`Light` / `Dark` / `Auto`) or Accent Color (all presets + custom `#rrggbb`) in **Settings → General → Appearance** updates all extension surfaces live and persists when Tsundoku is closed.

## 0.2.197 · 2026-12-18

### Improved

- **Non-Invasive Overlay Page Restyling (`browser-extension` 0.5.7, TSUN-089)**: replaced host-DOM layout overrides (`data-tsundoku-pos`, `data-tsundoku-inline-media`, and card `::after` pseudo-elements) with a `pointer-events: none` floating Shadow DOM overlay (`restyleOverlay.js`) positioned against each visible media element's rendered bounding box (`getBoundingClientRect()`), tight wrapper `border-radius` / overflow crop, and scroll container `clip-path` via `IntersectionObserver`, `ResizeObserver`, and rAF-throttled scroll/resize tracking—fixing collapsing Instagram Saved/Bookmark cards, hugging rounded thumbnail corners cleanly on YouTube, X, and Pixiv, restricting **Dimmed + Badge** dimming strictly to `opacity` (with hover restore and `prefers-reduced-motion`), skipping `< 48px` icons/avatars, keeping inline text-link badges non-layout-breaking, updating `options.html`'s live preview, and tearing down overlays immediately off-screen, under modals, on DOM removal, or when paused.

## 0.2.196 · 2026-12-18

### Added

- **Remember Removed Pending Links Under 'Removed Before' (TSUN-114)**: persisted links removed from **Pending** (by normalized URL and resolved `site` + `video_id`, automatically clearing entries on **Undo**, explicit **Start**, or clearing a **Download Again**/**Start** row) in SQLite `removed_links` (migration 52), sorting manually/extension/shortcut/Click'n'Load re-additions into a **Removed Before** status category collapsed by default via `foldedHeaders.pending`, excluding them from the **Pending** badge, **Start All**, **Download Right Away**, and group **Start**, while keeping **Watch Clipboard** and dropped link-file re-reads quiet (with single-link manual Paste/Drop/Send promotion clearing the remembered flag so `paste` or batch paste promotes without prompting), plus **Removed Links** count and **Clear Removed Links** under **Settings → Advanced → Data & Maintenance**.

## 0.2.195 · 2026-12-18

### Added

- **1-Click Enable Windows Long Paths & Application Manifest (TSUN-107)**: embedded an explicit Windows application manifest (`windows/app.manifest`) declaring `<longPathAware>true</longPathAware>` alongside Common Controls v6, added a live **Windows Long Paths** status badge (`Enabled` / `Disabled`), Explorer 260-character caveat, **Manual Command** toggle, and 1-click **Enable Long Paths** UAC elevation (`reg.exe add HKLM\SYSTEM\CurrentControlSet\Control\FileSystem /v LongPathsEnabled /t REG_DWORD /d 1 /f`) under **Settings → Downloads → Posts of Images**, surfaced a contextual dismissible banner (`Later` / `Don't Ask Again` persisted via `dismissedLongPathsOffer`) when tag truncation or a path-too-long failure occurs while disabled plus an optional **First-Run Setup** prompt, and displayed a copyable elevated PowerShell command whenever UAC is declined or fails.

## 0.2.194 · 2026-12-18

### Improved

- **History Dual Size Totals & Storage Insights (TSUN-093)**: extended `HistorySize` with deduplicated `totalBytes` (combining real on-disk bytes for present files with recorded SQLite `file_size` values for missing/deleted files), updated the History summary line to display `"X on disk · Y total"` (or `"No files on disk · Y total"`) whenever missing files exist along with a present-vs-missing hover breakdown, and added a clickable readout + **Insights** button beside Select All that opens a **Storage Insights** modal scoped to active filters with **By Site** (using sanitized canonical sites) and **By Folder** tabs, item counts, On Disk / Total Downloaded totals, two-tone relative bars, and click-through filtering (including a removable active folder filter chip via `HistoryQuery.folder`).

## 0.2.193 · 2026-12-18

### Improved

- **Borderless Floating Multi-Image Gallery & Click-Outside Dismissal (TSUN-009, TSUN-008)**: replaced the solid edge-to-edge header/footer lightbox in **Multi-Images Preview** with a borderless floating overlay over a translucent scrim (`--color-scrim`), featuring a floating top-right pill (counter, zoom controls, **All Images** contact-sheet grid toggle, local/source actions, and `×`), floating prev/next arrows, and a compact centered floating thumbnail strip; fixed `ImagePreview` and `Lightbox` so clicking empty space outside an image (without closing on zoomed pan-drag releases) dismisses immediately in both Multi-Images Preview and the single-file Lightbox (`Esc`, `Space`, and `×` also close).

## 0.2.192 · 2026-12-18

### Improved

- **Sanitized History Site Grouping, Sorting & Filtering (TSUN-091)**: History now normalizes subdomains (respecting multi-part public suffixes like `.co.uk`, `.co.jp`, `.com.au`) and known CDN/short-domain aliases (`pixiv` / `i.pximg.net` / `pximg.net` → `pixiv.net`, `youtube` / `youtu.be` → `youtube.com`, `twitter` / `twitter.com` / `pbs.twimg.com` / `video.twimg.com` → `x.com`) into an indexed `canonical_site` + `site_stem` (backfilled automatically for existing History entries), showing bare site names (`pixiv`, `youtube`, `x`) unless multiple distinct TLDs collide on the same stem (falling back to `foo.com` / `foo.org`), while keeping raw `videos.site` and `videos.video_id` deduplication and `archive.txt` keys untouched.

## 0.2.191 · 2026-12-18

### Improved

- **Block Starting Torrents Until a Root Folder Is Chosen (TSUN-095)**: while **Settings → Torrents → Torrent Folder** is unset (`NotChosen`), manual **Start** / **Start All** / **Start When Read** and all automatic torrent starts (clipboard watcher, shortcut, watch folder, Windows file/magnet open, and browser hand-over) are blocked—even when a rule or per-torrent folder is set—while magnets and `.torrent` files still add and read their file lists into **Ready**, held auto-start torrents start automatically as soon as you pick a folder or **Use Download Folder**, and UI **Start** controls disable with tooltips pointing to the sticky setup banner.

## 0.2.190 · 2026-12-18

### Improved

- **Smart Primary File Selection on Open File (TSUN-097)**: clicking **Open File** (or double-clicking) on an unpacked multi-file archive or multi-file download/torrent across **Downloads**, **History**, and **Torrents** now ranks candidate files (`PrimaryExecutable` > `Media` > `Document` > `Image` > `Other` > `HelperExecutable` > `Support`, deprioritizing `.ico`, `.dll`, `.nfo`, `README*`, `unins*`, `crash*`, `updater`, and redistributables, breaking ties by shallower depth, download-title match, and size, and opening the extracted/common folder when multiple top-level executables or support-only files are ambiguous), leaving **Show in Folder** and explicit per-file actions unchanged.

## 0.2.189 · 2026-12-18

### Added

- **Add to Skip Rule… from Pending Context Menu (TSUN-069)**: right-clicking any card in **Pending** (across List, Details Dock, Masonry, and Gallery, including failed and `Needs Attention` items) now opens an **Add to Skip Rule** modal with smart defaults (**Skip from Clipboard** for web/clipboard links, **Leave to Browser** for direct browser downloads), 1-click **Host** / **Root Domain** / **Host + Path** / **Exact Link** chips, editable pattern and `Contains` / `Is` / `Matches` operator with live match count, deduplicated merging into existing trailing OR `Link` conditions, and optional **Remove All N Matching Links from Pending** with **Undo**.

## 0.2.188 · 2026-12-18

### Fixed

- **Two-Phase Browser Hand-Over on Slow Connections (TSUN-117, Extension `0.5.6`)**: `onHeadersReceived` still caps blocking header holds at `3 s` direct / `6 s` redirected, but instead of aborting the probe at `3 s` it now stays quiet while Phase 2 waits up to `30 s` (`look::ANSWER_WAIT` raised to `25 s` with blocking per-operation `read`/header timeouts, dropping late `PendingTake` streams immediately when abandoned/disconnected) to cancel and take over the in-progress browser download (including `onCreated` timing races and `isPickedFolder` checks) or adopt it cleanly once finished—fixing premature `"Left to the browser (no answer in time)"` toasts, un-suppressing delayed `"Adopted by Tsundoku"` toasts after warnings, and updating popup records in place.

## 0.2.187 · 2026-12-18

### Improved

- **Pixiv Artist Total Works Count (TSUN-099)**: artist profile listings on **Pixiv** now query `/v1/user/detail` with Tsundoku's Pixiv OAuth sign-in (respecting warning gates and degrading silently if signed out or rate-limited) to display the artist's total works count in **Listing Picker** (`Newest 50 of N posts` and `Load All (N)`).

## 0.2.186 · 2026-12-18

### Added

- **History Export (TSUN-094)**: added **Export** (and **Export Selected (N)** while items are ticked) in the **History** header to **Copy Links**, **Export URLs (.txt)…**, or **Export CSV (.csv)…** (UTF-8 BOM RFC 4180 CSV with Title, Uploader, Site, Origin, Kind, Preset, URL, Downloaded At, File Size, On Disk, and File Path) across all matching SQLite results or selected items in query order.

## 0.2.185 · 2026-12-18

### Added

- **Double-Confirmed Unfollow in Feeds → All New Items (TSUN-102)**: right-clicking any item in **Feeds → All New Items** (across List, Masonry, Gallery, and Requires Subscription) now offers a separated danger **Unfollow `<Source>`** action that arms red (`Click again to unfollow <Source>`) on the first click and opens the **Unfollow?** confirmation dialog on the second.

## 0.2.184 · 2026-12-18

### Improved

- **Broader History Search (TSUN-092)**: **History** search now matches whitespace-separated terms across item URLs, site names, saved filenames, folder paths, and multi-file download entries (`download_files`) alongside titles and uploaders.

## 0.2.183 · 2026-12-18

### Improved

- **Relative Next-Check Time in Feeds (TSUN-112)**: the **Feeds** header and **Settings → Downloads → Feeds** scheduled check label now display a compact relative countdown when the next check is within 24 hours (e.g. `Next check in 2h 15m`, `Next check in 45m`, or `Next check in 24h`) with the exact local clock time in its hover tooltip.

## 0.2.182 · 2026-12-18

### Added

- **Open Link Button in Listing Picker (TSUN-105)**: added a direct **Open Link** icon button to the `ListingPicker` header (opening the listing's own page) and to each picker List-view item row alongside its right-click menu.

## 0.2.181 · 2026-12-18

### Improved

- **Top-Bar Pending Badge Count (TSUN-100)**: the top-bar **Pending** tab badge now excludes failed links (**Needs an Account**, **Can't Read**, and **Nothing to Download**), while keeping those links visible inside the **Pending** view.

## 0.2.180 · 2026-12-18

### Changed

- **Borderless Compact Torrent Actions (TSUN-096)**: primary row action buttons (**Pause**, **Resume**, **Start**, **Stop Seeding**, **Try Again**, **Locate Files…**) in **Torrents** **Compact** view now render without bordered boxes to match **Remove** and **More Actions** cleanly inside 40 px rows, while **Slots** and **Rings** keep their bordered primary icons.

## 0.2.179 · 2026-12-18

### Fixed

- **Dedicated `.tsundoku.part` Extension for In-Flight and Paused Downloads (TSUN-111)**: all download runners (yt-dlp, gallery-dl, direct HTTP hand-overs, file hosts, Pixiv EPUB novels, and check-window downloads) now keep incomplete and paused files under `.tsundoku.part` inside each download's temp folder until completion (shielding any leftover non-`.tsundoku.part` temp files on pause, failure, cancel, or app restart and migrating legacy `.part` files cleanly), so recursive watchers like Hydrus or media servers never import unfinished downloads.

## 0.2.178 · 2026-12-18

### Fixed

- **Multi-Select Right-Click Menu in Pending and History (TSUN-109)**: right-clicking a selected item while two or more are ticked in **Pending** or **History** (across List, Masonry, and Gallery) now opens a batch context menu acting on the whole selection (matching **Torrents**), while right-clicking an unselected item still acts on that item alone.

## 0.2.177 · 2026-12-18

### Fixed

- **Concurrent Torrent Unpacking (TSUN-085)**: two archive torrents finishing at once into the same folder no longer share one `.tsundoku-unpacking` temporary folder or race on colliding file names when placing unpacked files, so each torrent keeps and places only its own contents.

## 0.2.176 · 2026-12-17

### Added

- **Test a Link, Improved (TSUN-110)**:
  - **Paste and Test** tests the link on the clipboard at once, and pasting into the empty field tests it without pressing **Test**.
  - **Saves As** gives the file name the download would get, with its full path on hover and what names it: a rule, **Settings → Posts**, the preset (an estimate for a video, since yt-dlp settles the extension as it downloads) or the file's own name.
  - **Read As** lists the values each condition compares (the site by each of its names, the uploader and handle, the title, link, kind, source, preset, tags, trackers and size), so a rule can be written without guessing.
  - **Matching Rules** lists every automatic rule that matches, with what each decides (Folder, Name, Preset…), a rule overridden by one below dimmed; clicking one scrolls to it.
  - **Add Rule from Link…** opens a new rule for the link's site and uploader, **Download…** hands the link to the preview card, and **Recent Tests** tests one of the last eight links again.

## 0.2.175 · 2026-12-17

### Fixed

- **Archive Names in Folders**: `{title}` of a torrent, a file host's file or a direct link no longer keeps the file's extension, so a rule saving to `Import\{title}` puts "PoppaChan - Shiori.zip" in "Import\PoppaChan - Shiori" rather than "Import\PoppaChan - Shiori.zip". Only extensions **Settings → File Types** knows go (split parts too, such as ".7z.001" and ".part2.rar"), so a title such as "Vol. 2.5" stays whole.
- **Archive Folder Inside Its Own Folder**: unpacking in **Smart** or **Archive Folder** mode no longer makes a second folder named after the archive inside a folder that already has its name, and an archive holding just one folder of that name is emptied into it.

## 0.2.174 · 2026-12-17

### Fixed

- **Rule File Names Ignored**: since 0.2.173, a rule's **File Name** without `{post}` (such as `{tagsEn} {numberIfMany}` with `{id}` in **Save In**) was replaced by **Settings → Posts of Images**' name when downloading, while **Examples From History** showed the rule's.

### Changed

- **Longer Tag Lists in File Names**: a post file's name no longer cuts its tags at 80 characters, mid-word. It keeps every tag that fits the path Windows allows (under 260 characters, or 255 per name when Windows' long paths are on) and drops the last ones whole when they don't. Folders still keep the tags that fit in 80 characters, now also without cutting one.

## 0.2.173 · 2026-12-16

### Changed

- **History Keeps What Rules Check (TSUN-104)**: each download now keeps the values rules match on that History didn't save before (its size, the page and browser it came from, a torrent's trackers, its tags), so **Examples From History** works for rules that check Size, Tracker, Page, Tags or the Browser source (**Small Browser Downloads**, **Ex Hentai**). Older downloads get only what's certain (a post has no size, a video no trackers, a torrent still in **Torrents** its trackers and size); one missing a value a rule needs is skipped rather than guessed, and the examples say how many couldn't be checked.

### Fixed

- **Examples for the Browser Source**: a rule checking **Source Is Browser** never matched a download in its examples, as History didn't keep where a file came from.
- **Post ID Added to a Rule's File Names**: a rule's **File Name** without `{post}` got the post's ID added at the end, so `{tagsEn} {numberIfMany}` gave "Genshin Impact 1 141256712.jpg". It's no longer added when the rule's **Save In** has `{id}`, which already gives each post a folder of its own; otherwise it still is, so two posts' files can't overwrite each other, and the **For example** line now shows it. In **Examples From History**, a post downloaded from now on also shows its real tags.
- **Repeated Tags**: `{tags}`, `{tagsEn}` and `{tagsBoth}` list each name once, so Pixiv's several tags translated as "Arknights" no longer give "arknights, Arknights, Arknights".

## 0.2.172 · 2026-12-16

### Added

- **Examples From History in the Rule Editor (TSUN-103)**: under **Save In** and **File Name**, a rule now shows up to five of your newest downloads it matches, updated as you edit it, each with the folder and file name the rule would give it, so placeholders show with real values. Conditional folders and **When a Placeholder Has No Value** apply. A rule that checks Tags, Tracker, Page or Size, which History doesn't keep, says so instead of guessing.

## 0.2.171 · 2026-12-16

### Fixed

- **Freeze When Changing a Setting While Downloads Run**: changing **Downloads → Pacing → Simultaneous** for X (or any download setting) while downloads ran could freeze the window for good. With the tray icon on, the tray menu's Pause All item was updated from a download's thread while holding a lock, waiting for the main thread, as the main thread, saving the setting, waited for that lock. The tray menu is now only ever changed on the main thread, saving download settings runs off it, and a starting download reads the browser's cookies in its own thread rather than while holding the queue (that read copies the browser's cookie database and can take seconds).

## 0.2.170 · 2026-12-15

### Changed

- **Finished Torrents Whose Files Are Gone Leave for History (TSUN-084)**:
  - A finished or seeding torrent whose files are no longer all there now quietly leaves **Torrents** (and the engine, if it seeded), as a cleared finished download does; its **History** entry stays and says **File Missing**. The **Files Missing** group and filter, and **Locate Files…** on finished rows, are gone; torrents left in Files Missing by an earlier version leave for History at launch. A paused or waiting torrent whose files went still needs attention, with **Locate Files…** and **Try Again**.
  - An archive-only torrent whose archives were removed after unpacking (TSUN-044) is now judged by what it unpacked: it stays in **Finished** while those files are there, and leaves for History once they're gone (imported elsewhere, say).

### Added

- **Locate Files… in History**: an item whose files were moved outside Tsundoku offers **Locate Files…** in its ⋯ and right-click menus; pick the folder they're in now, or the one holding it, and History records where they are.

### Fixed

- **Open File** and **Show in Folder** on a finished torrent whose files are gone no longer show a red "Locate Files… or Restart" message on a row that has neither: the torrent leaves for History at once. Where its files can't be said to be gone (a drive that isn't there, or a removed archive's own file), they say plainly "Its files aren't there anymore."

## 0.2.169 · 2026-12-15

### Added

- **Torrent Folder, Global and per Rule (TSUN-083)**:
  - Added **Settings → Torrents → Folders & Open With → Torrent Folder** (`TorrentSettings.root`: **Not Chosen**, **Use Download Folder**, which follows the download folder if it changes, or a chosen full path). Torrents now use it instead of the main Download Folder: a torrent no rule or pick places goes there, a rule's or picked folder that isn't a full path is inside it, **Unfinished Torrents** defaults to a folder inside it (when on the destination's drive), and archive-only torrents (TSUN-044) download and seed their archives there while their contents still unpack into the rule's or chosen folder.
  - Added a **Torrent Folder** field to the rule editor's Advanced tab (`FolderRule.torrentFolder`, picked rule first, else the last matching rule that sets one, as **Seed Torrents** is decided) that overrides the global one for matching torrents; the rule's own folder still decides where a non-archive torrent's files end up. Rules list it among their actions and the **Torrents** filter chip includes them.
  - Added a sticky banner at the top of **Torrents** while no Torrent Folder is chosen, with **Choose Folder…** and **Use Download Folder** and no other way to dismiss it.
  - Torrents already started keep their folders; only those started afterwards use a new Torrent Folder.

## 0.2.168 · 2026-12-14

### Added

- **Pin Sources to Top Section in Feeds (TSUN-081)**:
  - Added persisted `pinned` state to followed sources (`watched_sources.pinned` via SQLite migration #49, `WatchedSources::set_pinned`, and `set_watched_source_pinned`) with **Pin** / **Unpin** actions in both each card's **More Actions** (`⋮`) and right-click menus, plus a subtle accent `Pin` indicator beside pinned source names.
  - Added a top collapsible **Pinned** section across both **Group By: Site** and **Group By: None** (sitting cleanly below **Needs Attention**, inheriting the active **Sort By** and **Check All Under Pinned**, and listing in sidebar chapters and persisted collapse state), while leaving **All New Items** purely chronological and letting **Disabled** override **Pinned** without losing `pinned` state on re-enable.

## 0.2.167 · 2026-12-14

### Added

- **Running Check Indicator in Top Bar and Feeds Header (TSUN-077)**:
  - Replaced the top-bar **Feeds** tab's `Rss` icon in-place with a spinning `Loader2` indicator while any followed source check runs (keeping the accent new-items count badge and tab layout stable), and updated its tooltip to `"Feeds — Checking <Name>…"` or `"Feeds — Checking X of Y…"`.
  - Added a live inline `Loader2` spinner and wave status indicator (`Checking <Name>…` or `Checking X of Y…` with remaining sources listed on hover) beside **Check All** in the **Feeds** header across both **Sources** and **All New Items**, tracked app-wide across view switches via `watchedCheckWave.ts`.

## 0.2.166 · 2026-12-14

### Added

- **Persist Collapsed/Expanded Group Headers Across Launches (TSUN-079)**:
  - Persisted folded header keys (`FoldedHeaders` in `settings.json`) across all five grouped views (**Pending**, **Downloads**, **Feeds**, **Torrents**, and **History**) covering top-level group headers, nested subgroup headers, and package/source bundle headers, hydrating at startup before the first paint without resetting collapsed keys when a group temporarily becomes empty.
  - Updated **Feeds** so disabled-site groups (`disabled-site:*`) auto-fold once only when newly disabled rather than overriding manually expanded groups on every launch.

## 0.2.165 · 2026-12-14

### Changed

- **Feeds All New Items Tab Default (TSUN-078)**:
  - Stopped automatically switching **Feeds → All New Items** to the **Requires Subscription** tab when there are no new items (or right after clearing/downloading the last batch of new items); it now stays on **Selected** showing the toolbar and `"Nothing new on any source. Check All looks for more."` while **Requires Subscription (N)** remains clickable whenever locked items exist.

## 0.2.164 · 2026-12-14

### Added

- **Prominent Browser Extension Update Indicators (TSUN-075, extension `0.5.5`)**:
  - Added a dismissible top-level **`ExtensionUpdateBanner`** (`Browser extension X is available.`) when a previously connected browser extension is older than the shipped `.xpi`, offering **Show Extension File**, **Browser Settings**, and **Later**.
  - Added subtle amber indicator dots on the top-bar **Settings** tab (with `"Browser extension update available"` tooltip) and the **Browser & Capture** tab inside **Settings**, persisting even after dismissing the banner until the updated extension connects.
  - Updated the browser extension (`0.5.5`, `handover.js`, `popup.html`, `popup.js`) with a persistent amber **`↑`** idle toolbar badge (yielding cleanly to active tab stream counts and confirmation flashes and restoring once they clear) and a prominent top warning callout in the popup.

## 0.2.163 · 2026-12-14

### Fixed

- **Profile Picker Thumbnail Caching Cancellation (TSUN-074)**:
  - Ensured opening a saved Pending picker (`cancel_prefetch`), starting a manual re-fetch (`prefetch(..., true)`), or changing a Pending link's cookie container immediately cancels any remaining queued low-priority listing thumbnail fetches for that Pending ID without waiting for the next save or needing an active listing job.

## 0.2.162 · 2026-12-14

### Changed

- **Feeds View & Follow Vocabulary (TSUN-080)**:
  - Renamed the user-facing **Watched** tab, **Settings → Downloads → Watched**, notification targets, and native notification title to **Feeds** with an `Rss` icon on the navigation tab and empty state (keeping `Eye` / `EyeOff` for source Enable/Disable controls and built-in Preview).
  - Updated action and filter labels to **Follow**, **Follow & Keep Picking**, **Following**, **Follow This Source**, **Unfollow**, **Date Followed**, **All Followed Sources**, **No Followed Sources**, and `"Added to Feeds"` (**Go There**), while keeping **Sources** / **All New Items** and **Watch Clipboard** unchanged.

## 0.2.161 · 2026-12-14

### Changed

- Tightened the **Watch & Keep Picking** confirmation toast copy from `"Watching it now. It's in Watched."` / **Open Watched** to `"Added to Watched"` with a **Go There** action.

## 0.2.160 · 2026-12-14

### Added

- **Watch & Keep Picking in Pending Picker (TSUN-076)**:
  - Added **Watch & Keep Picking** beside **Watch** and **Cancel** in `WatchForm` so you can pin a channel, playlist, or account to **Watched** without removing the Pending link or losing loaded pages, active tab, scroll position, ticks, or Undo history; all **Tsundoku will download…** choices (`New Content Only`, `Latest`, `Selected`, `Everything Listed`) work cleanly and immediately mark any newly queued items **In Downloads** under `Discarded`.
  - Detected already-watched `(url, cookieContainer)` sources (including immediately after **Watch & Keep Picking**) to swap the footer's **Watch** button for **Watched** with a checkmark, jumping straight to **Watched** while keeping the Pending picker mounted across views; confirmation toasts also float visibly above full-page pickers.
  - Inherited a matching watched source's **Save In** folder template and **Videos Start As** preset default (beating rules unless overridden in the picker's dropdown) on subsequent `Download Selected` / `Download & Load More` picks in Rust core (`WatchedChoices` / `SourceChoices`).

## 0.2.159 · 2026-12-14

### Added

- **Listing Picker Incremental Streaming & Live Load Progress (TSUN-073)**:
  - Streamed **Load More**, **Load 50 New**, and **Load All** incrementally page-by-page across Fanbox (`fanbox::read_more` 1 page at a time), YouTube channels (`channel_stream` 20 entries per batch via `yt-dlp`), Instagram (24-item / 2-page steps), X Media / Bookmarks / Likes, and Pixiv, deduplicating overlaps by `(site, video_id)` and persisting each arrived batch + latest pagination cursor to `PendingListings` so stopping mid-load keeps arrived posts and resumes cleanly.
  - Added `MoreEvent::Progress` (`ListingProgress`) forwarding `YtDlpTracker`, `GalleryTracker::with_offset`, `x_media`, Fanbox page tracking, and inter-page sleep countdowns into `LoadRow` (`ListingPicker.tsx`), showing a spinner, live progress text, a thin progress bar, and a **Stop** button across Load More, Load 50 New, and Load All.

## 0.2.158 · 2026-12-14

### Fixed

- **Virtualized Masonry Column Seams in Picker and Views (TSUN-072)**:
  - Replaced 4-row block-chunked Masonry virtualization (`LINES_PER_BLOCK = 4`) with a continuous shortest-column virtualized layout (`VirtualMasonry` + `masonryLayout.ts`) shared across **Listing Picker**, **Watched**, **Post Files**, **Pending**, **Downloads**, and **History**, eliminating horizontal alignment seams and blank vertical column gaps while keeping smooth scrolling, `ResizeObserver` height tracking, marquee selection, `+`/`−` resizing, and `scrollToKeyRef` jumps.
  - Updated History infinite scroll lookahead (`distanceToBottom`) so continuous ungrouped Masonry loads pages progressively on scroll rather than eagerly fetching every page.

## 0.2.157 · 2026-12-14

### Fixed

- **Bandwidth in Use Showing 0 for X & Instagram Downloads (TSUN-071)**:
  - Measured live transferred bytes and smoothed transfer speeds every 500 ms across `gallery-dl` post runs (`post_runner.rs` + `process::run_events`) by sampling `job.temp_folder` partial files together with completed output files without double-counting resumed `.part` files, moved files, or already-downloaded `#` skips, settling back to `0 B/s` when idle during pacing sleeps.
  - Updated **Downloads** row size details (`sizeDetails` in `queueItems.ts`) to show transferred bytes and speed even when total size is unknown.

## 0.2.156 · 2026-12-14

### Fixed

- **Custom Notification Overlay Actually Hiding on Windows (TSUN-070)**:
  - Fixed `toast-overlay` staying visible and blocking clicks after dismissal in `toast_overlay.rs`: `ensure_window` starts `.visible(false)` and `position_and_show` shows the native HWND via Win32 `SetWindowPos(..., SWP_SHOWWINDOW)`, leaving `tao`'s cached `WindowFlags::VISIBLE` false so `window.hide()` short-circuited as a no-op. `sync_window` now hides the native HWND directly via `SetWindowPos(..., SWP_HIDEWINDOW | ...)` and `ShowWindow(hwnd, SW_HIDE)`, clearing `WS_VISIBLE` immediately while preserving `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST`.

## 0.2.155 · 2026-12-14

### Added

- **Watched Save In Placeholder Buttons & Live Real-Item Preview**:
  - Added a shared `WatchedFolderField` component across both **Watch This Source** (`WatchForm`) and **Watched → Edit** (`SourceEditor`) featuring clickable **Insert** placeholder buttons under **Save In**, filtered automatically for the watched source's site (general folder placeholders excluding torrent-only `{tracker}`, plus Pixiv-specific placeholders on Pixiv sources).
  - Added a live **For example:** destination preview resolved through the Rust core (`preview_watched_folder`, `WatchedSources::preview_folder`, and `WatchedStore::sample_item`) using a real item from the source (including already-seen items and preferring unlocked items first), showing what matching **Rules** pick while **Save In** is empty, updating live as you type or switch presets, showing full path + sample author/title in its tooltip, and offering a compact **Next Sample Item** button to cycle through other items.

## 0.2.154 · 2026-12-14

### Added

- **Hybrid Firefox/Zen Container Support & X Likes/Bookmarks (`/i/history/*`)**:
  - Added listing extraction support for X's `/i/history/likes`, `/i/history`, and `/i/history/bookmarks` (including bookmark folders `/i/history/bookmarks/<folder_id>`) alongside `/<handle>/likes`.
  - Added Firefox-family container discovery (`containers.json` + `originAttributes` `userContextId`), container-aware **Automatic** cookie selection across `(profile, container)` pairs, **Per-Site Containers** overrides under **Settings → Accounts → Cookies** (with domain/subdomain matching and `x.com`/`twitter.com` equivalence), and ephemeral Netscape cookie-jar export supporting both named containers and Zen's built-in containers as well as **No Container** (`::none`) isolation.
  - Persisted optional `cookie_container` across `pending_links`, `queue_items`, and `watched_sources` via SQLite migration #48, allowing the same listing URL (such as `x.com/i/history/likes`) to be watched independently in multiple containers and keeping Pending links deduplicated per `(link, cookie_container)`.
  - Updated Tsundoku's browser extension to `0.5.4` so **Send Link**, **Send Media**, **Send Page**, and **Send This Page** capture and forward the active tab's `cookieStoreId` container, and added **Container** selectors and badges across the Preview Card, Listing Picker, Pending, Watch Form, and Watched.
- **Pending Profile Picker Thumbnail Disk Caching & History Reuse (TSUN-074)**:
  - Added background disk caching (`preview-thumbnails\`) for profile avatars and up to the first 60 item thumbnails when pre-fetching Pending profiles (pausing with **Pause Everything** and cleaning up on removal), lazy caching on further pages and multi-image previews, and reuse for Downloads and History thumbnails.

### Fixed

- **Full-Page Picker Bottom-Right Clicks Blocked After Custom Notifications (TSUN-070)**:
  - Fixed `toast-overlay` (`ToastOverlay.tsx` + `toast_overlay.rs`) re-showing invisibly at `384 × 64` in the bottom-right corner after all custom notification toasts dismissed (`p-3` padding kept the empty container at `24 px` so `resize_toast_overlay` passed `SWP_SHOWWINDOW` again), which had silently swallowed clicks over **Download (N)**, **Download (N) and Load More**, and **Watch**/**Cancel** in the full-page picker.
  - Unified overlay visibility/height state under `OverlayState` with main-thread reconciliation (`sync_window`) and immediate hide on empty stack in `dismiss_toast_notification`, `open_toast_notification`, and `resize_toast_overlay`, while skipping empty measurements and padding in `ToastOverlay.tsx`.

## 0.2.153 · 2026-12-14

### Fixed

- **Skip from Clipboard / Leave to Browser Rule Saving**:
  - Fixed the `save_skip_rules` IPC payload key mismatch in `api.ts` (`{ rules: skipRules }` instead of `{ skipRules }`), resolving `"invalid args 'rules' for command 'save_skip_rules': command save_skip_rules missing required key rules"` when editing built-in skip rules in the desktop app.
  - Added `ipcContract.test.ts` in Vitest to verify every `invoke(...)` command name and parameter key in `api.ts` against `src-tauri/src/**/*.rs` `#[tauri::command]` signatures and `tauri::generate_handler!` registrations.

## 0.2.152 · 2026-12-13

### Added

- **JDownloader-Style Named Download Packages (TSUN-068)**:
  - Added persistent named download packages (`packages` SQLite table and nullable `package_id` FKs on `pending_links` and `queue_items` via migration #47) with an Active + Recent history lifecycle: packages stay active while referenced by Pending or Downloads, automatically archive into Recent Packages once empty without deleting downloaded files, and resurrect case-insensitively via a one-click **Reuse Destination** banner in **New Package** or via **Add to Package… → Recent Packages** (up to 8).
  - Added `<Base Folder>\<Sanitized Name>` destination resolution controlled by **Create Subfolder Named After Package** (checked by default), taking folder precedence between Automatic Rules and one-off **Change Folder…** picks while still inheriting presets, file names, and archive unpacking from matching rules (and detaching from the package when a one-off custom folder is picked).
  - Rendered collapsible **Package Header Cards** (`QueuePackageHeader` and `PendingPackageHeader`) across **Pending** and **Downloads** in List, Masonry, Gallery, animated, and virtualized views—even for 1-item packages and when **Group By = None**, taking bundling precedence over `QueueSourceGroup` in Downloads—with combined progress, batch controls, **Open Folder**, **Edit Package…**, and **Dissolve Package**.
  - Added an explicit 3-choice **Move Finished Files?** prompt (**Back**, **Leave Files in Place**, **Move Finished Files**) in `PackageDialog` when changing the destination of a package with completed downloads, moving files safely via `History::move_download_files` and updating Queue and History paths without interrupting running downloads.
  - Added package creation and assignment across **PendingBatchPanel**, `DestinationLine`, `PreviewCard`, `ListingPicker`, group headings, and item/tile context menus.

## 0.2.151 · 2026-12-13

### Added

- **Browser Extension Video Stream Detection — Try This Video (TSUN-060, extension `0.5.3`)**:
  - Added an automatic video stream detector (`streams.js`, `handover.js`) monitoring HLS (`.m3u8`), DASH (`.mpd`), and progressive videos (`video/mp4`, `video/webm`, `video/x-matroska`, including HTTP `206` `Content-Range` ranges) while ignoring `< 512 KB` clips, `.ts`/`.m4s`/init chunks, subtitles, and ad domains, deduplicating HLS master and variant playlists regardless of arrival order, inspecting manifests for resolution/DRM (`SAMPLE-AES`/Widevine/FairPlay/PlayReady + `page.js` `encrypted` listener), and showing a per-tab toolbar badge count.
  - Suppressed raw stream clutter on supported sites (`YouTube`, `Twitch`, `X`, `Instagram`, `Pixiv`, etc.) in favor of **Send This Page**, with an on-demand **Show Raw Streams** reveal button, plus an independent **Detect Video Streams** toggle in both `popup.html` and `options.html` and a **`blob:` `<video>`** right-click fallback on **Send Media to Tsundoku**.
  - Added `BrowserStream` / `sendStream` native messaging, `PendingLinks::add_browser_stream`, `video_for_stream` (page host/title/ID identity for Folder Rules `Page`/`Site`/`Title`/`Link`/`Source: Browser` and History duplicate detection across rotating tokens), and `yt-dlp` / `direct_runner` playback header (`--add-header`), live container cookie (`BrowserCookies`), and clean tab-title `-o` forwarding with sensitive headers kept strictly in memory and redacted from logs.

## 0.2.150 · 2026-12-13

### Added

- **Built-In Skip from Clipboard & Leave to Browser Rules (TSUN-059)**:
  - Added two undeletable, unmovable, conditions-only built-in rules (`SkipRules`: `skipClipboard` and `leaveBrowser`) stored in `settings.json`, starting inactive (`enabled: true`, `conditions: []` matching nothing) and preserving conditions when turned Off/On.
  - **Skip from Clipboard**: filters matching URLs and magnet links synchronously during automatic `Watch Clipboard` polling using zero network probes (`Site`, `Link`, and `Tracker` fields), logging skipped links to `Area::Adding` while keeping manual Paste, the clipboard shortcut, and browser Send unaffected.
  - **Leave to Browser**: acts as a hard override ahead of global Take settings and Automatic rules in `QueueTakeSink` (`Site`, `Link`, `Page`, `Title`, `Kind`, `Source`, and `Size` fields), leaving matching direct browser file downloads in the browser cleanly (`Leave to Browser` reason in **Seen in the Browser**) while never affecting `.torrent` files, `magnet:` interception, or manual browser Send.
  - Added **Skip from Clipboard** and **Leave to Browser** sections below Manual Rules in **Rules** (with `Built-In` badges, sidebar chapters, filter/search integration, restricted field dropdowns, `OR`-defaulted conditions after the first, debounced autosave/Undo/Close) and **Test a Link** reporting (`Skipped from clipboard · Skip from Clipboard` and `Leave to browser · Leave to Browser`).

## 0.2.149 · 2026-12-13

### Added

- **Adopt Mode for Take Browser Downloads Rules (TSUN-067)**:
  - Upgraded Automatic rules' **Take Browser Downloads** action from boolean to `TakeBrowserAction` (`Leave as Is` | `Take` | `Adopt` | `Leave`) with backward-compatible boolean/string deserialization and 4-way editor toggle in `RuleEditor`, `RuleRow`, `RuleTester`, and `ruleFilters`.
  - Defaulted the disabled **Small Browser Downloads** starter rule (`browser-small-files`, `Source is Browser AND Size is under 5 MB`) to **Adopt** for new installs and migrated untouched disabled legacy starter copies automatically (`migrate_small_browser_starter`).
  - Added a zero-probe **Adopt** path in `browser::bridge` that catches local History duplicates upfront (`< 1 ms`, zero HTTP probe) into **Pending → Downloaded Before**, otherwise skips probing and lets the browser download uninterrupted (falling back to size-probe `Adopt` switching when `Size` is checked and missing from `Content-Length`), then adopts finished files regardless of the global Take toggle.
  - Bumped the shipped browser extension to `0.5.2`, sending `adopted` messages over native messaging so `handover.js` updates Page Restyling statuses (`downloaded`) and shows an `"Adopted by Tsundoku"` in-page confirmation toast (`confirmations.js`, deduplicated against race-time cancellations).

## 0.2.148 · 2026-12-13

### Added

- **X Bookmarks & Likes, Instagram Saved & Pixiv Bookmarks Listings & Watched (TSUN-066)**:
  - Added canonical listing URL support across Preview, Pending (`Needs Attention`), Picker pagination (`Load More` / `Load New` / `Load All`), and **Watched** for **X Bookmarks** (`x.com/i/bookmarks` and bookmark folders `x.com/i/bookmarks/<folder_id>`), **X Likes** (`x.com/<handle>/likes`), **Instagram Saved** (`instagram.com/<user>/saved/`, `/saved/all-posts/`, and named collections `/saved/<collection>/<id>/`), and **Pixiv Artworks Bookmarks** (`pixiv.net/users/<id>/bookmarks/artworks[/<tag>][?rest=hide]` and `pixiv.net/bookmark.php[?id=...][&rest=hide][&tag=...]`), normalizing domains/prefixes and keeping novels and Instagram Liked out of scope.
  - Split `is_x_media_tab` from `is_on_x` so X Bookmarks and X Likes bypass `x_media` `?filter=photos`/`videos` splitting and run through single-stream `gallery-dl` with cursor pagination, `STOP_AT_LIMIT`, rate-limit wait forwarding, and animated GIF support.
  - Preserved native collection order (most recently bookmarked/liked/saved first instead of re-sorting by original `upload_date`) across initial reads, `read_more`, `SavedListings`, `PendingListings`, `merge_refresh`, and `with_saved`, and kept collection titles/canonical URLs separate from each post's original author (`uploader`/`account`), URL, and `playlist` tag.

## 0.2.147 · 2026-12-13

### Fixed

- **Windows Notification Shortcut Test Failure on CI (8.3 Short Paths)**:
  - Canonicalized the temporary test directory in `notifications::tests::TempDirGuard::new` (and stripped any `\\?\` prefix via `clean_windows_path`) so GitHub Actions release runners—whose `%TEMP%` uses an 8.3 short path like `RUNNER~1`—no longer fail shortcut target assertions against the long path returned by `IShellLinkW::GetPath`, and fixed the `PKEY_APP_USER_MODEL_ID` doc-comment GUID typo.

## 0.2.146 · 2026-12-13

### Added

- **Conditional Save In Overrides on Folder Rules (TSUN-055)**:
  - Added optional `folder_overrides` branches (`FolderOverride`) to `FolderRule` on Automatic, Manual, and Catch-All rules (`rules::FolderRule`), evaluated bottom-up so the last matching condition wins before falling back to the rule's base **Save In** folder (`Else`), with backward-compatible serialization (`Destination.folder_override` and `RuleError.emptyOverrideFolder`).
  - Relative branch paths resolve inside the rule's base **Save In** folder (or the Download Folder when base **Save In** is empty), while full paths override the base completely; branches support `{placeholder}` expansion, `{tag}` and `{1}`–`{9}` capture groups (falling back to parent rule captures/tags), and enforce the circular `Start As` preset guard when checking `Kind`, `Preset`, or `Size`.
  - Updated `RuleEditor` with collapsed-until-used **Conditional Save In Overrides** cards (up/down/remove, condition builder, **Choose Folder…**, and placeholder buttons), rendered `<condition> → <folder>` branch summaries on `RulesView` rows, included overrides in rule search/filter matching, and showed `· Condition N` / `· Base Save In` beside **Saves In** in **Test a Link**.

## 0.2.145 · 2026-12-13

### Changed

- **Reorganize Settings into Horizontal Tabs with Search (TSUN-035)**:
  - Reorganized **Settings** under seven pinned horizontal category tabs (**General**, **Browser & Capture**, **Accounts**, **Downloads**, **Torrents**, **Advanced**, **Info**) with synced left-sidebar quick-jump chapters showing only the active tab's sections and in-session active-tab memory.
  - Promoted **Browser Extension** to the top of **Browser & Capture**, consolidated all five notification toggles under **General → Notifications**, grouped **Double-Click Opens Built-In Previewer**, **Pick in Full Page**, and **Pre-Fetch Profiles Automatically** under **General → Interface & Behavior**, moved **Virtualize Lists Above** to **Advanced → Performance**, moved **Data Folder**, **Debug Log**, and **Back Up and Restore** to **Advanced → Data & Maintenance**, and split **Torrents** into **Seeding & Archives**, **Speed & Queue**, **Folders & Open With**, and collapsed-by-default **Advanced** disclosures (**Health Colors**, **Connection**, **SOCKS5 Proxy**).
  - Added a cross-tab **Search Settings** box in the top-right Settings header and tab-aware deep links from other views (automatically switching tabs, expanding Torrents Advanced disclosures, scrolling, and focusing the target control).

## 0.2.144 · 2026-12-13

### Added

- **Pre-Fetch Needs Attention Profiles in Pending (TSUN-011)**:
  - Added manual **Pre-Fetch**, **Re-Fetch** (merging newer items onto existing saved items), and **Cancel Pre-Fetch** actions across individual `Needs Attention` row/tile context menus, the **Needs Attention** group heading menu, and the multi-selection details panel (`PendingBatchPanel`), reusing SQLite `pending_listings` persistence and non-blocking error hints so saved profiles survive restarts and open instantaneously.
  - Added opt-in **Settings → Adding Links → Pre-Fetch Profiles Automatically** (off by default, forward-only) so newly added or copied playlists/channels/accounts automatically pre-fetch their initial listing page in Pending's background scheduler, respecting per-site concurrency, pacing, 429 cooldown holds, Pixiv warning holds, and **Pause Everything** (while letting manual **Pre-Fetch** bypass pause).

## 0.2.143 · 2026-12-13

### Changed

- **Send Browser-Intercepted Duplicate Downloads to Pending (TSUN-056)**:
  - Routed repeat regular browser downloads matching History (`find_browser_duplicate`, unless bypassed with `Shift+Alt+click`) to **Pending** (`Ready`, grouped under **Downloaded Before** and skipped by **Start All**, leaving `.torrent` and `magnet:` duplicates in **Torrents**).
  - Persisted `pending_links.direct` (`DirectFile` metadata via SQLite migration 46, never persisting cookies or headers) so duplicate browser links survive restarts, deduplicate on repeat clicks while preserving chosen folder/rule/custom name, and dispatch **Download Again** straight to `direct_runner` using cached in-memory headers or extension `getCookies` fallback (failing cleanly with **Open Source Page** if a signed URL expires).
  - Bumped the shipped browser extension to `0.5.1` and updated duplicate copy across the in-page toast (`Already downloaded — sent to Pending`), extension popup, **Seen in the Browser** (`Previously downloaded on … — sent to Pending.`), and Windows/custom **Already Downloaded** notifications (which now navigate to **Pending** on click).

## 0.2.142 · 2026-12-13

### Added

- **Disable Individual Watched Sources & Whole Sites (TSUN-010)**:
  - Added independent per-source **Disable** / **Enable** persistence (`watched_sources.disabled` via SQLite migration 45) alongside whole-site toggles (`WatchedSettings.disabled_sites`).
  - Excluded effectively disabled sources and sites from **Check All**, site batch checks, scheduled checks (and schedule countdowns), **All New Items**, and the Watched tab badge, while keeping individual **Check Now**, per-source item picking, and **Unpack Archives** unaffected.
  - Added a **Sites** checklist popover with an off-count badge on the Watched toolbar, **Disable `<Site>`** / **Enable `<Site>`** actions on site headings, **Disable** / **Enable** in card `⋯` and right-click menus, dimmed cards with **Disabled** / **Site Disabled** / **Disabled · Site Off** badges, and bottom **Disabled** / auto-collapsed disabled-site groups.

## 0.2.141 · 2026-12-13

### Added

- **Sticky Column & Category Headers in Torrents (TSUN-058)**:
  - Pinned Compact's `TorrentColumnsHeader` (`COMPACT_COLUMNS_HEIGHT = 32 px`) over an opaque `--color-bg` bar with a bottom border so column names stay aligned and legible while scrolling.
  - Added opt-in sticky category headings (`Status` + secondary nested group such as `Tracker`, `Folder`, `Rule`, `Type`) stacking cleanly below Compact's header across **Slots**, **Rings**, and **Compact** in both animated `GroupedList` and virtualized `VirtualGroupedListBody` (via scroll-tracked `[data-sticky-overlay]` headers with smooth push-out transitions, preserved fold/checkbox/batch controls, and offset sidebar chapter detection & jump targets), without altering **Pending**, **Downloads**, or **Watched**.

## 0.2.140 · 2026-12-13

### Changed

- **Compact Unstarted Torrent Rows & Single-Row Action Buttons (TSUN-065)**:
  - Merged read-but-unstarted torrent file counts and sizes (`3 files · 1.2 GB`, `2 of 3 files · 800 MB`, or `420 MB`) into Row 1 (`TorrentNameLine`) in **Slots** and **Rings** layouts, removing the extra standalone contents line so ready torrent cards sit cleanly on two rows (`TorrentNameLine` + folder/rule line).
  - Kept torrent row action buttons strictly on a single non-wrapping line across **Slots**, **Rings**, and **Compact** (widening Compact's trailing action column from `176 px` to `212 px`) by keeping **Resume Seeding** inline and moving **Show Details** and **Copy** (grouped under a **Copy** heading and hairline divider above destructive actions) into the **More Actions** (`⋯`) menu while keeping **Copy** as a submenu in the right-click context menu.

## 0.2.139 · 2026-12-13

### Added

- **List Virtualization & Batched Rule/Destination Lookups (TSUN-007)**:
  - **Hybrid Virtualized Lists**: added **Settings → Appearance → Virtualize Lists Above** (`virtualize_above`, `0`–`5,000`, defaulting to `300`, where `0` always virtualizes) and shared windowed rendering (`virtualGroups.ts`, `VirtualGroupedList.tsx`, extending `virtualRows.ts`) across **Pending** (removing the 200-item **Show More** slice), **Downloads** (preserving grouped `QueueSource` headings, rails, inline logs, password inputs, and chapter jumps), and **Torrents** (across **Slots**, **Rings**, and **Compact** layouts with fixed column header and sidebar status filter jumps). Below the threshold, existing enter/leave animations stay active.
  - **Always-Virtualized Secondary Views & Grids**: virtualized **MediaTiles** (across **Pending**, **Downloads**, **History**, and **Pickers** with cached image aspect shapes across mounts), **Channels/Playlists/Accounts & Watched Pickers** (preserving `Load New` scroll-to-first-new and full-page toggles), **Shared Files / Torrent Files Gallery** (row-chunked card blocks alongside existing virtualized List mode), **History** expanded post file lists (above 50 files), and **Settings → Supported Sites** (virtualized searchable multi-column grid).
  - **Batched Destination & Rule IPC**: replaced per-item `useQueries` IPC fan-outs in `useDownloadDestinations` and `useRulePresets` with single batched Tauri commands (`download_destinations` and `rule_presets`) and deduplicated query-key batching.

## 0.2.138 · 2026-12-13

### Added

- **Multi-Image Post Gallery Preview Across Views (TSUN-009)**: added clickable `<Images /> N` badges, right-click **Preview Images**, and focused-item `Space` triggers across channel/account **Pickers**, **Watched** source lists, **Pending** (tiles and rows, adding the missing count badge to `PendingTile`), **Downloads** (`QueueRow` and `QueueTiles`), and **History** (loading local downloaded images via `preview://` with **Open in Default App** and **Show in Folder**), opening a shared full-window lightbox gallery (`MultiImageGallery` inside `Lightbox`) with Prev/Next arrows, mouse-wheel navigation when fit to screen, zoom/pan, and a scrollable thumbnail strip. Populated per-image preview thumbnails for **Fanbox** and **Patreon** multi-image posts (`sharedFiles[].thumbnailUrl` cached lazily on disk and served safely through `sitepicture`/`previewthumbnail`), and added on-demand `fetch_fanbox_post_images` (`post.info` without size probes) so unlocked Fanbox listing items can be browsed before starting.

## 0.2.137 · 2026-12-13

### Added

- **Built-In Files Previewer & Completed Torrent File Actions (TSUN-008)**: added a full-window lightbox previewer (`components/Lightbox.tsx` and `preview://` HTTP `Range` streaming isolated from Tauri IPC) supporting images (`.svg` isolated in `<img>`, zoom/pan, on-demand `ffmpeg` conversion for `.heic`/`.tiff`/`.psd`/`.jxl`), video and audio (`ffprobe`/`ffmpeg` on-demand remuxing/transcoding with cancel and a 512 MiB LRU preview cache), native PDF iframes, Markdown/HTML/JSON/subtitles/CP437 `.nfo`/code text viewers with wrap and source toggles, EPUB chapters with collapsible TOC, natural-sorted `.cbz`/`.cbr` comic galleries, password-aware `.zip`/`.7z`/`.rar` archive browsing with nested ZIP entry drill-down, and metadata + **Open in Default App** / **Show in Folder** fallback for unsupported binaries. Triggerable via **Preview**, `Space`, and middle-click across **Downloads** (rows, tiles, **Already Downloaded**), **History** (rows, tiles, post files, download lists), **Watched** (**Latest Downloads**), and **Torrents** (rows, Details header, and completed picked files in **Show Files**), plus **Open File** and **Show in Folder** parity for completed torrents and per-file picker items, and an opt-in **Settings → Downloads → Double-Click Opens Built-In Previewer** toggle.

## 0.2.136 · 2026-12-13

### Added

- **Rename Files and Folders via Context & More Menus (TSUN-026)**: added **Rename File…** (for single-file items, preserving standard and compound `.tar.*` extensions in a non-editable badge) and **Rename Folder…** (for multi-file posts, shared folders, and multi-file torrents) to the right-click menu and `⋯` actions across **Pending**, **Downloads** (in both List rows and Masonry/Gallery tiles), **History**, and **Torrents**. Renaming in **Pending** sets the target filename/folder before downloading and carries into **Downloads**; renaming an active download queues the rename cleanly and applies it automatically when it finishes; renaming finished items or existing **History** entries renames files/folders safely on disk (checking Windows reserved names, collisions, case-only renames, and foreign-entry safety) and updates **History**; and renaming **Torrents** works before start, live inside `tsundoku-libtorrent` (`rename_file` with resume-data persistence and failure rollback), paused/finished on disk, and across split-seeding extracted archive folders.

## 0.2.135 · 2026-12-13

### Added

- **Browser Extension Opt-In Restyling of Downloaded & Queued Links (TSUN-048)**: updated the shipped browser extension to `0.5.0` with opt-in **Page Restyling** (off by default, configured entirely within the extension's popup and new `options.html` options page). When turned on, `page.js` batches visible and dynamically added links, thumbnail images, standalone images, and `magnet:` URLs in debounced chunks over a non-launching native-messaging `checkUrls` RPC against Tsundoku's **History** (`downloaded`, taking precedence) and **Pending / Downloads / unfinished Torrents** (`queued`) by canonical URL, extracted `(site, video_id)`, thumbnail URL, or magnet info-hash (including hybrid torrents). Supports 3 visual presets (**Dimmed + Badge** default, **Outline + Badge**, **Badge Only**), CSP-safe Custom CSS via `CSSStyleSheet` (`[data-tsundoku-status="downloaded" | "queued"]`), non-destructive tooltips, live in-place updates when links are sent or taken from the page, per-site **Pause on This Site** exclusions, strict private-window exclusion, and zero background Tsundoku launches when closed.

## 0.2.134 · 2026-12-13

### Added

- **Custom Stacking Notifications (Opt-In, TSUN-040)**: added **Settings → Adding Links → Use Custom Stacking Notifications** (off by default) to route background notifications through a non-focus-stealing, always-on-top, transparent Tauri overlay window (`"toast-overlay"`, `WS_EX_NOACTIVATE`) anchored bottom-right above the taskbar instead of Windows toasts. Uses a bounded pure-Rust `ToastStack` (up to **5 visible cards**, evicting the oldest) that coalesces identical-kind bursts within 1 second in-place with an `×N` badge, pauses auto-dismiss (~4s) on hover, follows Tsundoku's Light/Dark theme, Accent color, and `prefers-reduced-motion`, suppresses automatically over full-screen apps via Windows `SHQueryUserNotificationState`, navigates directly to **Pending**, **Downloads**, **Torrents**, or **Watched** on click, and dismisses via `×` or right-click without focusing Tsundoku.

## 0.2.133 · 2026-12-13

### Added

- **Separate Seeding Archives and Post-Seeding Cleanup (TSUN-044)**: pure-archive torrents with auto-extract enabled (every picked file belonging to complete `.zip`/`.7z`/`.rar` sets) now keep their raw archive files in Tsundoku's root Download Folder to seed (moving there from **Unfinished Torrents** if enabled) while extracting only their contents into the torrent's rule or chosen destination folder (or beside them when that folder equals the root Download Folder), with History recording the extracted paths while keeping `share_paths` for **Already Downloaded** checks and live relocation moving only the extracted files while keeping seeding uninterrupted. Added **Settings → Torrents → After Seeding Extracted Archives** (`Keep` default / `Recycle Bin` / `Delete`) to automatically clean up the seeding archive once seeding hits its limit or right after unpacking when seeding is off, while keeping archives intact on manual **Stop Seeding** and failed/cancelled unpacks, preventing false **Files Missing** flags, hiding **Resume Seeding** after cleanup, and showing seeding/cleanup folder details in `TorrentDetailsPanel`. Non-extracting and mixed torrents continue moving intact as before.

## 0.2.132 · 2026-12-13

### Added

- **Torrents Search, Multi-Select, Marquee, and Bulk Actions (TSUN-042)**: added a debounced **Search Torrents** bar matching torrent names, tracker names, destination/download folders, and inner file paths alongside sidebar status filters (automatically pruning hidden items from the active selection on search/filter changes), per-row checkboxes across Slots, Rings, and Compact layouts plus toolbar **Select All**, group heading checkboxes and batch actions, **Shift+click** range selection, and marquee drag-box selection (`useMarqueeSelection`), a **DetailsDock** bulk panel (`TorrentBatchPanel`) with `"Applies to X of Y selected"` mixed-eligibility handling, multi-select row right-click menus, `Delete` shortcut **Remove Selected** (kept files with Undo), and atomic Rust/Tauri bulk commands (`set_torrent_rules`, `set_torrent_folders`, `start_torrents`, `stop_torrents`, `resume_torrents`, `stop_seeding_torrents`, `resume_seeding_torrents`, `try_torrents_again`). Also prioritized **Manual Rules** and torrent-applicable **Torrent Rules** ahead of unrelated rules in **Torrents** **Apply a Rule…** menus.

## 0.2.131 · 2026-12-13

### Added

- **Marquee and Shift-Click Selection Across All Selectable Views (TSUN-024)**: added reusable pointer-based marquee box selection (`useMarqueeSelection` + `MarqueeOverlay`) and Shift-click range selection across both List and Masonry/Gallery tile layouts in **Pending**, **History** (virtualized), **ListingPicker**, **Watched** (cards and **All New Items**), **PostFilesStrip**, and **SharedFilesList** (virtualized rows and Gallery cards, including pre-start torrent file pickers). Features smart select/deselect locking from the first touched item, live preview highlights with atomic commit on release (suppressing synthetic clicks on tiles/labels and recording a single **Undo** step), top/bottom edge auto-scrolling across virtualized ranges, Escape-to-cancel, `draggable={false}` on item thumbnails, and `data-marquee-scope` isolation so nested file pickers never cross-trigger outer Pending rows.

## 0.2.130 · 2026-12-13

### Added

- **Watched Check Schedule (TSUN-034)**: added a global **Check Automatically** schedule under **Settings → Watched** (`Off` by default, **Every 1 / 3 / 6 / 12 / 24 Hours**, or **Daily at a Time** in `WatchedSettings`) backed by a `tsundoku-core` background scheduler with a 30s startup and sleep-wake settle delay, `last_checked_at` overdue evaluation skipping sources on site slow-down or Pixiv warning holds, quiet per-card error recording, at most one summary notification per run while the window isn't in front (**Notify When Scheduled Checks Find New Items**), subtle next-check status in **Watched** and Settings, **Pause Everything** integration (`Pause Scheduled Checks`), and `watched-scheduled-changed` handling so background runs never yank users from **Watched → Sources** to **All New Items** while browsing Sources.

## 0.2.129 · 2026-12-13

### Added

- **Granular Listing Progress Across Previews, Refresh, and Watched Checks (TSUN-032)**: added structured `ListingProgress` updates across Fanbox (`listing::fanbox`), X (`listing::x_media`), Instagram / Pixiv (`gallery-dl --verbose` `GalleryTracker`), and YouTube (`yt-dlp` `YtDlpTracker`) streamed over Tauri IPC `Channel`s on `fetch_preview` and `refresh_pending_listing` and via `watched-progress` into `liveStore` on **Watched** checks, showing live `tabular-nums` stage labels (connecting, reading profile info, page/item counts, and live wait/rate-limit countdowns) alongside a thin `ProgressBar` in **Preview Card**, **ListingPicker** Refresh, and **Watched** source cards.

## 0.2.128 · 2026-12-13

### Added

- **Disk-Cached Preview Thumbnails for Pending and Downloads (TSUN-022)**: added `preview-thumbnails\` on-disk caching (`preview_thumbnails`, scoped `previewthumbnail://` URI protocol with SSRF reference checks and live URL fallback, and `previewthumbnail: http://previewthumbnail.localhost` CSP) so primary Pending thumbnails and locked Fanbox covers save automatically once read, survive through **Downloads** across restarts without refetching or breaking on expired CDN links, and preserve original aspect ratios for Masonry tiles; extra multi-image `postFiles` thumbnails cache lazily the first time **Pick Files** is expanded, and unreferenced files prune automatically after removals/clears and on startup.

## 0.2.127 · 2026-12-13

### Added

- **Browser Extension: In-Page Confirmation Toasts (TSUN-041)**: updated the bundled browser extension (`0.4.0`) to show a compact, non-intrusive bottom-right toast pill in the active tab (inside a closed Shadow DOM built without `innerHTML`, respecting `prefers-color-scheme` and `prefers-reduced-motion`, stacking up to 4 pills for 2.6s with hover pause and click-to-dismiss) whenever Tsundoku takes a download, pauses an already-downloaded duplicate, routes a `magnet:` click/redirect to Torrents, completes a right-click **Send Link / Media / Page to Tsundoku** action (`Sent to Pending`, `Sent to Torrents`, `Already in Tsundoku`, `Nothing to download`), or fails/falls back (`Tsundoku isn't running`, `Left to the browser`). Falls back to a brief toolbar icon badge flash (`✓` / `!`) on restricted pages (`about:`, store pages), closes empty download tabs before confirming on the remaining active tab, stays silent for Look mode and `Alt+click` bypasses, and adds a **Show In-Page Confirmations** toggle (on by default) in the extension popup.

## 0.2.126 · 2026-12-13

### Improved

- **Persist Watched Picker Ticks Across Tabs and Restarts (TSUN-030)**: persisted manual picker tick and discard choices in SQLite (`watched_items.picked`, synced by item across `Sources` cards and `All New Items` for `New`, `Requires Subscription`, and `Skipped Before`), keeping picks intact across top-level tab switches, `Sources` ↔ `All New Items`, subsequent source checks (folded TSUN-047), and app restarts, and clearing overrides only for items acted upon while leaving hidden type-filtered items untouched; also preserved active `All New Items` / source sub-tabs, active `ItemTypeFilter`, expanded `Requires Subscription` / `Skipped Before` sections, seen `Unreviewed` keys, and session Undo state across tab switches.

## 0.2.125 · 2026-12-13

### Added

- **Settings → Appearance: Window Backdrop Toggle (TSUN-053)**: added a **Window Backdrop** selector (**Mica** / **Translucent** / **Off**, defaulting to **Off**) to **Settings → Appearance**, switching Windows DWM backdrops live (`window_vibrancy::apply_mica`, `apply_acrylic`, and `clear_mica` / `clear_acrylic`) and persisting across restarts without startup Mica flash, disabling unsupported modes on older Windows builds, and tuning `--color-surface` and `--color-card` opacity under **Translucent** so text stays crisp over bright or busy windows in both Light and Dark themes.

## 0.2.124 · 2026-12-13

### Fixed

- **Concurrent Pending Link Reads Across Sites (TSUN-013)**: updated **Pending**'s background reader to read links from different sites concurrently (one active read per canonical site, up to **Settings → Downloads → Downloads at Once** and capped at 10 when Unlimited), while continuing to enforce per-site pacing pauses, 429 cooldown waits, Pixiv warning holds, single-item cancellation on removal, and cross-site video deduplication.

## 0.2.123 · 2026-12-13

### Added

- **Rules Search, Source Filter Chips, and Torrent Rules Quick Access (TSUN-049)**: added a live **Search Rules** box (matching names, rule numbers, folders, file names, presets, conditions, and kind/source labels) and **All** / **Torrents** / **Browser** / **Manual** filter chips with dynamic counts to **Rules** while preserving true rule numbers and locking drag/arrow reordering during filtering (plus automatic filter clearing when jumping to a tested rule from **Test a Link**), and added a **Torrent Rules** quick-access button in the **Torrents** header that opens **Rules** pre-filtered to **Torrents**.

## 0.2.122 · 2026-12-13

### Added

- **Pending Right-Click Rule & Folder Menus for Items and Group Headers (TSUN-023)**: added **Apply a Rule…** (submenu with **Manual Rules** and **Automatic Rules**), **Use the Matching Rules**, **Change Folder…**, and **Use the Usual Folder** to right-click menus on eligible **Pending** rows in **List**, **Masonry**, and **Gallery** (including unread, password-locked, and failed links, while omitting **Needs Attention** and **In Downloads**), as well as on **Pending** group headings to apply or clear rules and folders in bulk across the whole group atomically (`HeadingSubmenuAction` in `ArrangedList`, widened `ItemTileProps.menuItems`, and shared `pendingDestinationMenuItems`).

## 0.2.121 · 2026-12-13

### Fixed

- **Fanbox Empty-Array Map Attachments & Multi-File Cloudflare Check Handling (TSUN-002)**: fixed `hosts::fanbox` stopping early when `images` or `files` is an empty array `[]` instead of falling through to `imageMap` / `fileMap` (and falling back from `originalUrl` to `url` on mapped images), preserved `BrowserCheck` responses on 403 challenge pages from Fanbox's file server, added the `windowed::share` fallback to `hosts::read_preview` for Fanbox, and added `FileSource::Fanbox` handling in `CheckPage::for_file` so multi-file Fanbox downloads behind Cloudflare checks offer **Open Check** per attachment.

## 0.2.120 · 2026-12-13

### Fixed

- **Windows Notification Icon & AUMID Registration (TSUN-038)**: fixed Windows toast notifications and Action Center entries showing a broken image placeholder by extracting the bundled `128x128` app icon to `notification-icon.png` in the data folder, registering `HKCU\Software\Classes\AppUserModelId\<identifier>` (`DisplayName`, `IconUri`, `IconBackgroundColor`), calling `SetCurrentProcessExplicitAppUserModelID` at startup, repairing any stale Start Menu `Tsundoku.lnk` sharing that AUMID when its target executable no longer exists, and cleaning up installed AUMID entries on NSIS uninstall.

## 0.2.119 · 2026-12-13

### Changed

- **Two-Step Confirmation for Bulk Remove Actions (TSUN-050)**: added two-step red confirmation (`bg-danger/15` + `text-danger`) to **Pending**'s group-heading inline **Remove** icons, group-heading right-click **Remove N Links** menu items, header **Remove Selected** button, and `Delete` shortcut (arms on first click/press with `"Click again to remove N links"`, executes on second within 3 seconds, and auto-disarms on `Escape`, outside click/blur, or selection/group change while keeping the Undo toast afterwards).

## 0.2.118 · 2026-12-13

### Changed

- **Watched Top-Level Layout Controls & Independent Saved Layout (TSUN-051)**: hoisted the **List / Masonry / Gallery** and picture-size controls for **Watched → Sources** cards into the top-level **Watched** header beside **Check All** (removing duplicated layout controls from individual source cards while keeping them inside **All New Items**), and saved Watched's picker layout independently from Pending's listing picker (`pickers.watched`).

## 0.2.117 · 2026-12-13

### Changed

- **Skip Editor Buttons When Tabbing Between Fields (TSUN-037)**: excluded inline editor helper buttons (`{placeholder}` buttons and their site filter, `TagInput` chip `×` buttons, `Choose Folder…` / `Open Folder` / `Use Default` buttons beside inputs, and rule condition row `AND`/`OR`, `Match Case`, `Remove Condition`, and `Add Condition` buttons) from keyboard `Tab` order (`tabIndex={-1}`) so `Tab` and `Shift+Tab` move directly between form fields while keeping those buttons clickable.

## 0.2.116 · 2026-12-13

### Added

- **Double-Click Needs Attention to Open Picker (TSUN-045)**: double-clicking a channel, playlist, or account entry under **Pending → Needs Attention** in **List**, **Masonry**, or **Gallery** now opens its listing picker (leaving checkboxes, buttons, and non-Needs-Attention entries unaffected).

## 0.2.115 · 2026-12-13

### Changed

- **Picker Toolbar Hide Downloaded Position (TSUN-036)**: moved **Hide Downloaded** to the left of the picker tabs (`Selected` / `Unreviewed` / `Discarded` / `Requires Subscription`) in Pending's listing picker and Watched's pickers so the tabs stay anchored when **Hide Downloaded** isn't shown.

## 0.2.114 · 2026-12-13

### Added

- **Pending Batch Details Panel & Bulk Rule, Folder, and Preset Actions (TSUN-005)**: ticking two or more links in **Pending** across **List**, **Masonry**, or **Gallery** without a single item opened now brings up a batch details panel at the bottom with atomic **Apply a Rule…** (**Use the Matching Rules**), **Change Folder…** (**Use the Usual Folder**), a **Preset** selector for selected videos (**Default**, **Mixed**, or any preset), and **Clear Selection**, skipping **Needs Attention** and **In Downloads** links while applying rules and folders to unread, password-locked, and failed links too. Opening a single tile still shows that item's own details, and closing it returns to the batch panel.

### Fixed

- **Pending Layout Switch with Needs Attention**: switching **Pending** between **List**, **Masonry**, and **Gallery** while **Needs Attention** holds links no longer drops or mis-animates those entries.

## 0.2.113 · 2026-12-13

### Added

- **Independent Fanbox Sign In Again… & Sign Out**: Settings → Sign-Ins now offers **Sign In Again…** (clearing stale Fanbox cookies first) and **Sign Out** directly on the Fanbox card, resetting only Fanbox's session and `.fanbox.cc` cookies while leaving Pixiv signed in.

### Fixed

- **Fanbox `403` Recovery into Pending → Needs an Account**: HTTP `403` responses from `api.fanbox.cc` are now classified and safely logged to the Debug Log (without response bodies or cookies), automatically clearing `.fanbox.cc` cookies on Cloudflare WAF blocks, forgetting refused sessions with a live Settings → Sign-Ins update, and falling back to an anonymous metadata read for post-specific `403`s on a still-valid session so locked posts land under Pending → **Needs an Account** with their plan fee and creator picture instead of failing under **Couldn't Be Read**. Also sends an explicit `Accept` header on Fanbox API reads and waits for `PageLoadEvent::Finished` before checking Fanbox sign-in completion.

## 0.2.112 · 2026-12-12

### Added

- **Browser Hand-Over Rules Integration & Starter Rule (TSUN-028 Steps 3–4)**: **Source: Browser** and **Page** (the referring web page) rule conditions, plus per-rule **Take Browser Downloads** / **Leave to Browser** overrides that override Settings → Browser in both directions (while the extension popup's **Off** switch remains a full pause). Ships a disabled **Small Browser Downloads** starter rule (`Source is Browser AND Size is under 5 MB → Leave to Browser`) on fresh installs and once on upgrade.
- **Downloaded Before Protection for Browser Downloads**: repeat regular browser downloads cancel the browser copy and insert a paused **Downloads** entry carrying **Already Downloaded** (**Open File**, **Show in Folder**, **Download Again**, **Cancel**), fire an **Already Downloaded** Windows notification while unfocused, record **Downloaded Before** in **Seen in the Browser**, and are skipped by **Resume All** until explicitly started with **Download Again**.
- **Click Modifiers, Extension 0.3.0 Send Link & Settings → Browser Polish**: `Alt+click` leaves a download to the browser (**Left to the Browser** — Bypassed, with Windows `AltGr` guard) and `Shift+Alt+click` skips the duplicate check to download again; extension `0.3.0` (`page.js`, replacing `magnet.js`) adds **Send Link to Tsundoku**, **Send Media to Tsundoku**, and **Send Page to Tsundoku** context menus plus a **Send This Page** button in the extension popup; and Settings → Browser adds live connection state inspection (**Other Copy** / **Missing**), **Repair Connection**, and **Clear** on **Seen in the Browser**.
- **Direct HTTP File Links from Unknown Sites**: pasting or dropping a direct HTTP(S) file link from an unsupported host (including upgrading `yt-dlp` `generic` non-media and `gallery-dl` `directlink` matches) now probes response headers, previews the file's name and size, and streams directly into Downloads with speed limits, `Range` resume, Rules routing, and archive unpacking while keeping passive clipboard watching strict.
- **App-Level Browser E2E Test Suite (`Scripts\Test-Browser.cmd`)**: replaced the standalone `browser-prototype` and `Scripts\Browser-Prototype.cmd` with a pure-Node end-to-end suite (`Scripts\browser-test\`) against the real app binary and isolated Zen profiles.

## 0.2.111 · 2026-12-12

### Added

- **Tabbed Picker, `Unreviewed` Tab, `Hide Downloaded` & `Undo` in Watched (TSUN-003)**: Watched's **All New Items** and per-source **New Items** pickers now share the preview picker's toolbar (`Selected` / `Unreviewed` / `Discarded` tabs, **Hide Downloaded**, multi-step **Undo**, type filter, and view controls). Start-unticked items live in a dedicated **Unreviewed** tab instead of mixing with purposefully deselected items in **Discarded**, opening directly on **Unreviewed** whenever **Selected** is empty, and both **Download Selected** and **Skip All** confirm before skipping unseen unreviewed items. In **All New Items**, **Requires Subscription** sits in the same unified tab bar beside **Selected**, **Unreviewed** and **Discarded** without losing unsaved ticks or Undo when switching tabs.

### Changed

- **Active-Tab `Select All` in Pickers**: **Select All** in Pending's listing picker and Watched's tabbed pickers now acts only on the active tab (`Deselect All`, `Select All Unreviewed`, or `Select All Discarded`) instead of items across all tabs.

## 0.2.110 · 2026-12-12

### Added

- **Persistent Pending Listings & Manual Ticks (TSUN-033)**: Pending channel, playlist and account listings (from page 1 and full playlists through **Load More**, **Load 50 New** and **Load All**) along with manual ticked/discarded selections are now saved in SQLite without auto-pruning while the link sits in Pending. Pending rows show their picture, title, item count and picked count immediately after restarting, and **Pick What to Download** reopens instantly from disk with refreshed **Downloaded**, **In Downloads** and **Skipped** marks.
- **Manual Refresh & Skip All in Listing Picker**: added a **Refresh** button in the picker header to fetch newer items from the site and merge them on top without losing older saved posts or manual ticks, and a **Skip All** button beside disabled **Download** when 0 items are ticked across the whole list to record unticked new items as skipped and clear the link from Pending.

### Changed

- **Download and Load More Keeps Link in Pending**: paging through a listing with **Download and Load More** now keeps the link in Pending until finished with **Download**, **Skip All**, **Watch** or **Remove** (preserving saved lists during **Remove**'s **Undo** window and pruning orphaned lists automatically).

## 0.2.109 · 2026-12-12

### Added

- **Native Browser `.torrent` & `magnet:` Interception (Extension 0.2.1, TSUN-028)**: `.torrent` downloads (`application/x-bittorrent` or `.torrent`, including chunked private tracker `download.php` responses behind cookies without `Content-Length`), `<a href="magnet:…">` page clicks (`magnet.js`), and `3xx` `Location: magnet:…` redirects are now handed directly to **Torrents** without creating an entry for the `.torrent` file in **Downloads** or **History**. Already-downloaded torrents stay `Ready` (**Downloaded Before**) without auto-starting; adopted `.torrent` files (races or refusals like `410`) are deleted from disk and erased from the browser's download list; and manual **Save Link As…** picked folders, `POST` forms, and private windows stay untouched.

### Changed

- **Take Browser Downloads On by Default**: installing/enabling the extension now defaults **Take Browser Downloads** in Settings → Browser to **On** (can still be turned off anytime for Look-only mode).
- **Torrents Tab Badge Count**: the **Torrents** tab badge now counts only non-finished torrents, matching **Downloads**.

## 0.2.108 · 2026-12-12

### Added

- **Browser Download Hand-Over — Take & Adopt (Extension 0.2.0, TSUN-028 Step 2)**: added **Take Browser Downloads** in Settings → Browser (off by default for Look-only mode, pushed live to connected extensions without restarting). When turned on, Tsundoku cancels matching browser downloads and streams them straight into Downloads with speed limits, `Range` resume, Rules routing (`{site}`), archive unpacking, and History recording. If the browser already finished first (fast `<a download>` race) or Tsundoku's probe was refused (`410`, HTML bot-check page, mismatched size), Tsundoku adopts the finished file into the right folder and erases the entry from the browser's list while keeping it in Tsundoku.
- **Direct Download Resilience & Cookie Recovery**: waiting or resumed direct downloads resolve fresh cookies live from the connected extension (`getCookies`), fall back to in-memory headers if the browser closed mid-session, and after a Tsundoku restart read Firefox-family `cookies.sqlite` (respecting containers) or wait with `"Open <Browser> to continue this download."` until the browser reconnects. Expired one-time direct links surface with an **Open Source Page** fix button.
- **Manual Save As, POST & Private Exclusions**: downloads saved into a folder picked via **Save Link As… / Save Image As…** outside the browser's default download folder (`pickedFolder`), form `POST` responses, and private browsing windows stay completely untouched in the browser.

### Changed

- **Browser Extension 0.2.0**: simplified the popup switch to **On / Off** for that browser (showing whether Tsundoku is currently Looking or Taking), extended the held wait to 6 seconds after redirects, persisted offered hosts across browser wakes, and added **Taken** / **Adopted** verdicts in Seen in the Browser.

## 0.2.107 · 2026-12-11

### Changed

- **Content-Sized Gallery & Masonry Cards Without Images**: cards without a picture of their own (site icon + title/link cards and centered creator/channel avatar cards) in Pending, Downloads and History now shrink to fit their content in Masonry and on rows without pictures in Gallery, while still matching pictured neighbors on mixed Gallery rows.

## 0.2.106 · 2026-12-11

### Added

- **Title-Bar Bandwidth & Limits Popover**: clicking the title bar's bandwidth readout (or its new quiet gauge icon while idle, tinted with the accent color when a speed limit is active) now opens a compact quick-control popover for both Downloads (Speed Limit, Downloads at Once, Downloads per Site) and Torrents (Download Speed Limit, Upload Speed Limit, Torrents Downloading at Once), with a note on when each change takes effect.

### Changed

- **Live IEC Speed Limit Readout & Torrent `K`/`M`/`G` Limits**: Downloads and Torrents speed limit fields in Settings and the title-bar popover now show a live IEC binary readout (`= 10 MiB/s`, `KiB/s`, `GiB/s`) as you type and alongside any saved limit. Downloads' hint now documents `G` alongside `K` and `M`, and Torrents' Download and Upload Speed Limits now accept `K`, `M` and `G` suffixes while keeping plain numbers as `KiB/s`.
- **Right-Aligned Bandwidth Arrows**: the title bar's down and up speed arrows now sit on the right of the numbers so changing digits never shift the icons horizontally.

## 0.2.105 · 2026-12-11

### Added

- **Requires Subscription in Watched**: locked Fanbox posts on watched sources now stay in a dedicated Requires Subscription section on each source card (folded above Skipped Before) and a Requires Subscription tab in All New Items instead of being forced into Skipped Before when confirming new items. Posts there stay selectable anytime so once you subscribe you can download them without re-checking, can be moved to Skipped Before with Skip Selected, don't count toward the Watched tab badge, and promote to New automatically if a later check sees them unlocked.

## 0.2.104 · 2026-12-11

### Added

- **Rename Watched Profiles**: give any watched channel, playlist or account a custom name when watching it or through Edit (or Rename in its ⋯ and right-click menus). The custom name survives checks, shows on its card, Downloads source headings and History's source filter, and clearing it goes back to the site's name.
- **Open Link & List-View Right-Click Menus**: Open Link is now in right-click menus across Pending, Downloads (items and source headings), History, Watched cards, and channel/account pickers (replacing Open Source Page in History), and List rows in Pending, Downloads and History now open the same right-click menu as their pictures while keeping native Cut/Copy/Paste on inputs and selected text.
- **Unlimited Concurrent Torrents**: Settings → Torrents → Torrents Downloading at Once now includes Unlimited alongside 1 to 10, matching Downloads at Once.

### Changed

- **Site in Hover Details**: picture hover tooltips in Downloads, channel/account pickers, Watched's New Items and unread Pending links now include the site (and uploader in Downloads) without repeating it when a source label already names the site.

### Fixed

- **Edge-Aware Menus in the Details Panel**: dropdown menus (including Apply a Rule… in the details panel) now open through the portaled edge-aware menu instead of stretching and making the details panel scroll, while keeping Manual Rules and Automatic Rules section headings.

## 0.2.103 · 2026-12-10

### Fixed

- **Text-Only Posts**: a post with no pictures, videos or files (a text-only post on X, Bluesky or Tumblr) is now read as having nothing to download instead of failing as "couldn't be read". Copied, it leaves Pending without a word, as an ordinary page does; added by hand, it waits under a heading of its own, Nothing to Download, without the failure's red. A deleted post, a sign-in or a site's limit still fail as before.

## 0.2.102 · 2026-12-10

### Changed

- **Tracking Parameters Dropped**: links lose the parts of their address that only track where they were shared or clicked from (`utm_…`, `fbclid`, YouTube's `si` and the like) as they're added, whatever the route, and links already in Pending lose them too. Anything else in the address is kept, so signed download links still work.
- **Shorter Unread Links**: a link not read yet is named without its `https://www.` in Pending, its full address in its hover text.

### Fixed

- **Long Links in Pictures**: a long link or name without spaces in a Masonry or Gallery picture wraps inside it instead of spilling past its edges.
- **Creators' Pictures for Older Locked Posts**: locked Patreon and Fanbox posts that failed before 0.2.100 are read again once, so they show their creator's picture.

## 0.2.101 · 2026-12-10

### Added

- **Sites' Icons for Links Without a Picture**: a link or download with no picture of its own (a MediaFire link, say) shows its site's icon instead of an empty picture in List, and above its name in Masonry and Gallery, in Pending, Downloads and the History.

### Changed

- **Rules Keep Pictures**: a creator's picture or a site's icon stays while a rule names that creator or site, even with nothing of theirs in Pending, Downloads or the History. Site icons nothing refers to are now deleted.

## 0.2.100 · 2026-12-10

### Added

- **Creators' Pictures**: Patreon and Fanbox posts that need an account now show their creator's profile picture in Pending, with the creator's name, instead of an empty picture; a locked Fanbox post shows its cover when Fanbox gives it. Once a post can be read, its own picture replaces it, and a post or History item without one shows the creator's. Each creator's picture is saved once and shared by all their links, updated when it changes, and deleted when nothing of theirs is left in Pending, Downloads or the History.

## 0.2.99 · 2026-12-10

### Added

- **File Types**: Settings → File Types lists the kinds of file Tsundoku tells apart by their extensions: Videos, Images, Audio, Archives, Disc Images, Documents, Programs, Subtitles, Mixed and Other. Rename them, add or remove extensions (an extension added to one type moves there from the type that had it), add your own types, remove or reorder them, or Reset to Defaults. Changes save as you make them, and Saved. says so.
- **Source in Rules**: a new Source condition and `{source}` placeholder say where a download comes from: Video Sites, Posts, File Hosts or Torrents.

### Changed

- **Kind Is What a Download Holds**: the rules' Kind and `{kind}` now name what a download holds, by your file types: the type of at least half of its files (by size when known), Subtitles left out, else Mixed. A post of images is Images, a torrent of videos Videos, an ISO Disc Images. Rules checking Kind post, file or torrent now check Source instead, with the same result, and `{kind}` in a folder takes its new meaning. Torrent tiles, their details and the boxes over a list of files follow your file types and their order.

## 0.2.98 · 2026-12-10

### Changed

- **Rule Editor Tabs**: the rule editor is split in two tabs, before the rule's name: Basic holds the name, the conditions, where files are saved and their names; Advanced holds everything else. The tab you pick stays picked for the next rule. When a field on the other tab keeps the rule from being saved, a red dot marks that tab.

## 0.2.97 · 2026-12-10

### Changed

- **Trash Can for Remove**: Remove, Remove from Downloads, Cancel, Clear, Forget and Remove Condition now show a trash can instead of ×, on rows, tiles, right-click menus and group headings, so they no longer look like Close. × now only closes or dismisses something.

## 0.2.96 · 2026-12-10

### Added

- **Rule Save Status**: beside Undo, the rule editor says how saving goes: Changes save as you edit, Saving…, Saved., or why it isn't saved yet, such as an empty condition.

### Changed

- **Closing a Rule**: Done is gone, since rules already save as you edit. Close the editor with its × at the top right, or Escape. If the rule can't be saved as it is, Tsundoku asks first: closing keeps its last saved version, or removes a new rule never saved.

## 0.2.95 · 2026-12-10

### Added

- **Bandwidth in Use**: left of the Pause button, the title bar shows how fast Tsundoku downloads and uploads right now, downloads and torrents together, while anything runs. Rest the pointer on it for each part's speed.

### Changed

- **Pause Button**: it now sits just before Settings. A new window starts 1500 px wide, so the tabs keep their names beside it.

## 0.2.94 · 2026-12-10

### Changed

- **Tracker Icons in Slots and Compact**: a torrent's tracker shows after its name in every layout, as in Rings: its site's icon and name in Slots, its icon in Compact, with the name when you point at it.

## 0.2.93 · 2026-12-10

### Added

- **Restart a Torrent**: in a started torrent's More Actions and right-click menu, Restart deletes what it downloaded and downloads it again from the start, after asking first.
- **Files Missing**: Tsundoku now notices when a finished, seeding or paused torrent's files are moved or deleted outside it. A finished or seeding one says Files Missing in a quiet group of its own just above Finished, and stops seeding; a paused one needs attention. Either says which files went, and a torrent shown missing isn't looked at again until it's found, so long lists stay light.
- **Locate Files…**: point a torrent whose files went missing at the folder they're in now; once they're found there, it takes that folder and goes back to seeding, Finished or paused.
- **Move a Started Torrent's Files**: Change Folder…, Apply a Rule…, Use the Usual Folder and Use the Matching Rules now work after a torrent starts, from its right-click menu or its details panel, and its files move there from the app, unpacked files included, then it goes on as it was. One still downloading into Unfinished Torrents just moves there once complete.

## 0.2.92 · 2026-12-10

### Fixed

- **A Paused Seed's Row**: a torrent whose seeding is paused now shows no upload speed while it shares nothing, and still shows its ratio target and time left after a restart.

## 0.2.91 · 2026-12-10

### Added

- **Pause Everything**: a pause button in the title bar, just before the theme button, pauses everything Tsundoku does by itself in one click: downloads, torrent downloads, seeding and watching the clipboard. Downloads and torrents that were running go back in line keeping what they downloaded, and start first when resumed; nothing new starts meanwhile, and each row says why it waits. While anything is paused the button shows a play sign in amber, and a click resumes everything. Right-click it to pause or resume each part on its own. Something you paused yourself stays paused when everything resumes, and what's paused stays paused after a restart. The tray menu has Pause Everything too.

## 0.2.90 · 2026-12-10

### Added

- **Act on a Whole Group from Its Heading**: in Pending and Downloads, grouped by status, site, folder or rule, each heading now has small icons after its count for what its items need, and right-clicking a heading lists everything it can do to them at once, each saying how many it acts on. In Pending: Start, Try Again and Remove, so the links under Couldn't Be Read are retried or cleared in one click, and those under Downloaded Before cleared; the menu adds Download Again and Copy Links. In Downloads: Pause, Resume, Retry, then Cancel or, once all are finished, Clear; the menu adds Copy Links, and a source's heading opens it too. Remove and Clear can be undone.

### Changed

- **Check All Under a Site**: in Watched, it's now a small icon right after the heading, as on the other headings, and in the heading's right-click menu.

## 0.2.89 · 2026-12-10

### Changed

- **Finished Torrents in Green**: a finished torrent's tile, ring, check, stage and dot are now green, so it reads as done rather than inactive, and in Rings a paused or waiting torrent's ring is gray rather than the accent of a running one.

## 0.2.88 · 2026-12-10

### Added

- **Settings → Browser**: a new section for the browser extension. It says which browser connected last, with its extension's version and when, and warns when the installed extension is older than the one Tsundoku ships. Show Extension File shows the file to install, with the steps for Zen beside it. Seen in the Browser lists each download the browser showed Tsundoku since it started, newest first, as it happens: Would Take, or Left to the Browser with why (the site refused Tsundoku, a web page came instead of the file, another size, an answer too late…), how long Tsundoku's answer took, and what the browser did with it.

## 0.2.87 · 2026-12-10

### Changed

- **Piece Map Along the Card's Edge**: in Slots and Compact too, a torrent's bar now runs along the bottom edge of its card, as in Rings, so rows take less room; it shows the pieces while downloading, and how far a check or a move is. In Compact, how far a torrent is moves to a pill beside its icon, and the Progress column becomes Size.

## 0.2.86 · 2026-12-10

### Added

- **Browser Extension, Look Only**: Tsundoku now comes with its own extension for Zen (and other Firefox-based browsers). With it on, each download the browser starts is shown to Tsundoku, which asks the site for the same file itself and notes whether it could have taken it over, and why not when it couldn't. The browser always keeps its download: nothing is taken or stopped yet. If Tsundoku isn't running, the extension starts it in the tray. The extension's file is in the data folder's `browser-extension` folder; Settings → Browser, with what the browser showed Tsundoku, comes next.

## 0.2.85 · 2026-12-10

### Changed

- **Torrent Files Picker**: Pick Files on a torrent now opens its files in a picker of their own instead of the details panel, over the whole Torrents view, or as a card over the list with Settings → Adding Links → Pick in Full Page off. It shows them as a list or as a card per file (Gallery, with − and + for the cards' size), with the type boxes, the filter, Start and Done. Once a torrent has started, Show Files opens it to show how far each file has downloaded, and right-clicking a file copies its path.
- **Torrent Contents at a Glance**: the details panel no longer lists a torrent's files. It sums them up instead: how many files it holds, their size and folders, then a line per type (Videos, Subtitles…) with its files and size, and how far each type has downloaded once it started.

## 0.2.84 · 2026-12-10

### Changed

- **Piece Map in Rings**: a downloading torrent's pieces now show in Rings too, as a thin bar along the bottom edge of its card, so the card stays the same size.

## 0.2.83 · 2026-12-10

### Changed

- **libtorrent Releases in Portable Copies**: a portable copy built on a PC now looks for a newer libtorrent once a day too, as dev builds do since 0.2.82, and says when one is out. Installed copies, and copies built for a release, still don't look.

## 0.2.82 · 2026-12-10

### Added

- **libtorrent Releases in Dev Builds**: a build made for development looks once a day for a newer libtorrent, the torrent engine built into Tsundoku, and says when one is out: once in a toast, and in Settings → About with its release page. Installed and portable copies don't look.

## 0.2.81 · 2026-12-10

### Added

- **Torrent Piece Map**: a downloading torrent's bar now shows its pieces, in Slots and Compact: what it has, what it still needs, and in red the pieces no connected peer has, so a torrent that can't finish with the peers it has stands out.

## 0.2.80 · 2026-12-10

### Added

- **Torrent Layouts**: a switch at the top right of Torrents picks how each torrent shows, and is kept for next time. Slots is the one from 0.2.79. Rings shows a progress ring in the health color instead of the tile and the bar, what it holds, its file count and its tracker after its name, and its stats as chips. Compact puts each torrent on one line under a header naming the columns, so long lists fit on screen.

## 0.2.79 · 2026-12-10

### Added

- **Torrent Health Colors**: a downloading torrent's tile and stage are green while it downloads at a good speed, amber (Slow) once it's been slower than 50 KB/s for a minute, and red (No Peers) once no peer has been connected for a minute, the speed or the peers taking the color too. Settings → Torrents → Health Colors sets the speed and the time. Seeding torrents are in the accent color.

### Changed

- **Torrent Rows**: a torrent's stats sit in slots at the same place on every row, each after a small icon naming it, so they read down the list like columns, instead of one line of text. Its tile shows what it holds (videos, audio, images, a disc image, mixed files…) rather than a magnet, which it keeps only while its file list is read.

## 0.2.78 · 2026-12-10

### Added

- **Tick Files by Type**: a list of files of several types (a shared folder, a torrent) has a box for each type over it: Videos, Audio, Images, Subtitles, Archives, Documents and Other, with how many files each has. One click ticks or unticks every file of that type; while filtering, the files shown.

### Changed

- **Pick a Torrent's Files in the Details Panel**: Pick Files on a torrent opens its details panel at its files, which you tick there, instead of a second list under its row. The row keeps its height, and the files are listed once.

## 0.2.77 · 2026-12-10

### Changed

- **Pause Instead of Stop**: a download's and a torrent's Stop is now Pause, with a pause icon, and what it leaves is Paused (in the Torrents filter, the groups and the tray's tooltip too), since it keeps what was downloaded and Resume goes on from there. Stop Seeding, Stop Watching and a list's Stop while it loads keep their names: they end something rather than pause it.

## 0.2.76 · 2026-12-10

### Changed

- **Rules Save as You Edit**: A change to a rule is now saved a moment after you make it, so Save is gone. A rule that isn't finished yet, such as one just added, waits without a word, and a real mistake, such as a pattern that isn't valid, says so under the rule without saving over the last good version. Discard became Undo, which takes the rule back to how it was when you opened it (a new rule is removed), and Done closes the editor.

## 0.2.75 · 2026-12-10

### Added

- **Group and Sort Torrents**: the Torrents tab has the toolbar Downloads and Pending have, over the torrents the filter picked shows. Group By has Status (Downloading, Seeding, Reading File List, Ready, Stopped, Needs Attention, Finished) and None, Tracker, Folder or Rule, with both nesting as elsewhere; the sidebar lists the groups under the filter picked, to jump to. Sort By has Date Added, Name, Size, Progress, Download Speed, Upload Speed, Ratio, Seeds, Peers, Time Left and Date Finished, either way, and the list follows the speeds and peers as they change. The choice is kept through a restart.

### Fixed

- **Active Filter and Seeding Torrents**: the Active filter now counts a seeding torrent by its upload speed as it comes, rather than by what the list last kept of it.

## 0.2.74 · 2026-12-10

### Added

- **Unfinished Torrents**: a torrent now downloads into a folder of its own and moves into its folder only once complete, so an app watching that folder, such as Hydrus's import folder, never takes half a file. By default that's Unfinished Torrents in your download folder, or at the top of the torrent's drive when it goes to another drive, so the move is instant and nothing lands on another drive meanwhile. Choose one folder for all of them, or turn it off, in Settings → Torrents → Unfinished Torrents. Closing Tsundoku while files move is safe: they move on at the next start.
- **Don't Seed in Rules**: a rule's new Seed Torrents can say Don't Seed, for a folder another app takes files from: the torrents it matches end as soon as their files are there.

## 0.2.73 · 2026-12-10

### Added

- **Several Values per Rule Condition**: Is, Is Not, Contains and Doesn't Contain now take several values as tags, such as "Site is X, Bluesky, Tumblr": Is matches when any of them does, Is Not when none does. Type each and press Enter or a comma, or pick one from the list under the field: the sites and uploaders in your history, and the names and trackers of the torrents in Torrents, so you can make a rule for a torrent before downloading it. Kind and Preset take several too. Matches and Doesn't Match still take one pattern, and existing rules keep working as they were.

## 0.2.72 · 2026-12-10

### Added

- **Copy on a Torrent**: each torrent has a Copy button on its row and beside Hide Details in its details panel, and a Copy submenu in its new right-click menu, which also has the row's other actions. Copy Magnet Link (a .torrent file's too, made from its info hashes, name and trackers), Copy Name, Copy Info Hash v1 and v2, Copy Folder Path, Copy Tracker URL and Copy Tracker Name (the tracker's host, without its port or passkey; all of them, one per line, for a torrent of several trackers). In the details panel, right-clicking a tracker copies its URL or name, a peer its address and a file its full path.

### Changed

- **Trackers Before Files in the Details Panel**: a torrent's trackers now come right after its info hashes, and its files last, so a long list of files ends the panel. The row's Copy Link button is now the Copy button.

## 0.2.71 · 2026-12-10

### Added

- **Size Rule Condition**: A rule can now check a download's size, with Is Over or Is Under and a number in KB, MB, GB or TB, such as "When the size is over 30 GB, save in E:\Torrents". It counts the files ticked of a torrent, once its file list is read, or of a shared folder, and for a video yt-dlp's estimate for the preset it starts as. A download whose size isn't known, such as a post, matches neither, so the rules above decide for it. A rule that checks the size can't pick the preset, since a video's size depends on it.

## 0.2.70 · 2026-12-10

### Added

- **A Failed Start Says Why**: When Tsundoku can't start, for example because it can't read its database or open its window, an error box titled Tsundoku Couldn't Start now gives the reason before it closes, instead of closing without a word. Ctrl+C copies the message.

## 0.2.69 · 2026-12-10

### Changed

- **New App Icon** (APPS-001, APPS-002): Replaced the placeholder book pile on a solid indigo tile with a monochrome Ai-iro Indigo (`#79b4da`) stack-and-down-arrow glyph on the shared dark rounded tile (`#111111` fill, `#404040` border).

### Fixed

- **Fresh Embedded App Icon on Rebuilds**: Watched the generated icon files explicitly in `tsundoku/src-tauri/build.rs` so Cargo always recompiles the Windows resource icon when icons change without a version or config edit.

## 0.2.68 · 2026-12-10

### Added

- **Settings → Torrents → Open with Tsundoku**: Open Magnet Links with Tsundoku and Open .torrent Files with Tsundoku, both off to start with. Turned on, Tsundoku registers itself with Windows for your account, with no administrator rights, installed or portable: a magnet link clicked in your browser, or a .torrent file opened, then comes to Tsundoku, which shows Torrents and adds it as a pasted link or a dropped file, whether it was running or not; Download Right Away decides whether it starts. Windows keeps the app you chose for them, so each switch says who opens them now (Tsundoku, another app, another copy of Tsundoku, or Windows asking which), and while another app does, Choose in Windows Settings… opens Windows' Default Apps settings at Tsundoku. Turned off, Tsundoku removes what it registered and nothing else; uninstalling does too. A portable copy moved elsewhere puts its own place back at its next start.

## 0.2.67 · 2026-12-10

### Added

- **Settings → Torrents → Add from a Folder**: Add .torrent Files Saved in This Folder, off to start with, takes each .torrent file saved in a folder, your Downloads folder unless you choose another, by your browser for example, and adds it by itself as a copied magnet link is: a notification says so while the window is hidden, and Download Right Away decides whether it starts. Files already there when it's turned on are left alone; one saved while Tsundoku was closed is taken at the next start; none is taken twice, and one whose torrent is in Torrents already or was downloaded before is left alone. A browser's download is read once it's whole and carries the .torrent name. Subfolders aren't looked in. Move Each File to the Recycle Bin Once Added, off to start with; otherwise the file stays where it is. A folder that can't be found, such as an unplugged drive's, says so, and what was saved there is added once it's back.

## 0.2.66 · 2026-12-10

### Added

- **Web links to .torrent files**: a link whose address ends in .torrent, pasted, typed, dropped, in a dropped file of links, copied while Watch Clipboard is on, or sent by the Clipboard Shortcut or the browser bookmark, is fetched by Tsundoku itself and, when it's a torrent, added to Torrents as a dropped .torrent file is, never to Pending or the preview card. Copied or sent, it's announced and starts as a copied magnet link does. "Fetching the .torrent file…" shows under Paste Link meanwhile. A link that turns out not to be a torrent goes on as any web link, with no error. A link that serves a torrent without saying so in its address, or that needs your browser's sign-in (a private tracker's), stays a web link.

## 0.2.65 · 2026-12-10

### Added

- **Settings → Torrents → Proxy**: a SOCKS5 proxy, such as a VPN's, by its host and port, with a user name and a password when it asks for them. Peers, trackers and the names they're reached by all go through it, never around it: a proxy that can't be reached means no peers. While one is set, nothing listens on the port, no router is asked to forward it, and the DHT and Local Peer Discovery are off; under the port, Settings says the torrents go through it, and whether peers are reached or why it couldn't be used. Setting one ends the connections open, which then connect again through it. The password is kept encrypted for your Windows account, apart from Tsundoku's settings, never written to the debug log, and left out of backups.

## 0.2.64 · 2026-12-10

### Added

- **Settings → Torrents → Speed Limits**: Download Speed Limit beside the upload one, in KB/s for every torrent together, and Torrents Downloading at Once, 1 to 10 (3 to start with, as before). Raising it starts those waiting in line at once; lowering it stops none, and the next ones wait. Seeding torrents don't count.
- **Most Peers per Torrent**, under Connection: empty for the engine's own, else 2 to 1000, applied to the torrents running too.

### Fixed

- Two magnet links of one torrent read at the same moment could fail keeping its file list.

## 0.2.63 · 2026-12-09

### Added

- **Settings → Torrents → Connection**: the Port peers connect in on, shown so it can be forwarded on a router by hand, and changeable (1024 to 65535). Under it, what the engine knows of it while it runs: whether it listens on that port (or on another, when it couldn't open it), what the router said of forwarding it, and whether a peer from outside your network has connected in yet. Then Forward the Port (UPnP and NAT-PMP), DHT and Local Peer Discovery, on as before, and Require Encryption, off. Every change applies at once, torrents running going on.
- **Windows' firewall prompt**: Settings → Torrents says what it's for, and that torrents still download when it's declined, with fewer peers able to connect in.

### Changed

- **No Peers Found** says when the DHT was off, so only a magnet link's trackers and peers on your network were asked; a torrent's details say so for one without trackers.

## 0.2.62 · 2026-12-09

### Added

- **Settings → Torrents**: a section of its own, in the sidebar's list too. Seeding is Until a Ratio or a Time (a ratio of 1.00 or 24 hours to start with, whichever comes first), Until Stopped, or Don't Seed, which stops a torrent as soon as its files are complete. A change applies to the torrents seeding now. Upload Speed Limit, in KB/s, for every torrent together, applies at once.

## 0.2.61 · 2026-12-09

### Added

- **Seeding**: a torrent whose files are complete goes in the history at once, with its notification and its archives unpacked, then goes on sharing its files with other peers until it reaches a ratio of 1.0 or has seeded for 24 hours, whichever comes first, and is Finished then. Its row says Seeding, with its ratio, its upload speed, its peers and when it stops ("stops at ratio 1.00 or in 23:59:12"), and the sidebar's Seeding filter lists those seeding. Seeds don't count among the 3 torrents downloading at once.
- **Stop Seeding and Resume Seeding** on a torrent's row: stopped by hand, it's Finished; resumed, it seeds until its target, or until stopped again when its target is already behind it. Torrents finished before this version stay Finished, and Resume Seeding works on them while their files are where they were.
- **Seeding across restarts**: seeding goes on while the window is hidden. Closing the window and the tray's Quit don't ask because of it, and the next start seeds again by itself, its ratio and its time seeding kept.
- **A seed's files gone**: one whose files went missing or changed stops seeding and says so under it, without downloading them again; Try Again checks them and seeds again.
- **In the tray**: the tooltip counts the torrents seeding ("2 seeding"); the taskbar's bar leaves them out.

### Changed

- **A torrent's ratio** is what it uploaded over the size of its files picked, rather than over what it downloaded, so one whose files were there already has one too.

## 0.2.60 · 2026-12-09

### Added

- **Torrents go on where they were**: a torrent stopped, or downloading when Tsundoku closes, goes on at the next Resume from exactly where it was, without checking its files again, and nothing it had is downloaded twice, the pieces it was in the middle of included. Tsundoku keeps what the engine knows of each torrent beside it when it stops, finishes or is removed (for Undo), every minute while it downloads, and as Tsundoku closes, so after a crash at most the last minute's download is fetched again.
- **Files changed meanwhile**: one whose files were moved, deleted or changed size since it last ran checks them all again instead, says so under the torrent with what changed, and goes on from what it found.

## 0.2.59 · 2026-12-09

### Fixed

- **History's Kind filter** has Torrents, the kind a torrent finished since 0.2.58 is.

## 0.2.58 · 2026-12-09

### Added

- **Rules for torrents**: Kind has Torrent, and a new Tracker condition looks at each of a torrent's trackers, by its address or its site (tracker.example.org): Is Not and Doesn't Contain mean none of them does. In a folder, `{tracker}` is its first tracker's site (No Tracker without one), and `{kind}` and `{preset}` give Torrents.
- **Start while a magnet link is read**: Start on a torrent still looking for peers says "Starts once its file list is read", and starts it as soon as it is.
- **Download Right Away for magnet links**: one copied while Watch Clipboard is on, or sent by the clipboard shortcut, starts by itself once read when Download Right Away says so (a rule's, else Settings → Adding Links'). One the history has waits instead, saying when it was downloaded.

## 0.2.57 · 2026-12-09

### Added

- **Finished torrents in the history**: a torrent that finishes goes in the history as a download does, with each of its files picked, and counts in the notification for downloads finished. Added again later, it says when it was downloaded before, its Start reads Download Again, and Pick Files marks the files downloaded then, ticking only the others.
- **A torrent's archives**: once it finishes, the archives among its files are unpacked beside them as Settings → Archives or a rule says, and always kept, whatever Settings → Archives says, since they stay shared from where they are. One that can't be unpacked says why under the torrent.

## 0.2.56 · 2026-12-09

### Added

- **Torrents' filters**: the sidebar lists All, Ready, Downloading, Active, Stalled, Stopped, Finished and Needs Attention, each with how many torrents it holds, where other tabs list their groups; a click shows only those. Active is data moving right now, Stalled a torrent running with nothing moving for a minute.
- **A torrent's details**: Show Details on its row, or a click on the row, opens a panel along the bottom, as in Downloads: the folder, the info hashes, each file with how much of it is downloaded (Left Out for one not picked), the peers connected with their program and speeds, and each tracker with its last answer, every second while it runs.
- **Torrents count as downloads** in the taskbar button's progress, the tray icon's tooltip and its notifications, and closing or quitting asks first while one downloads.

### Fixed

- **A finished torrent's files**: libtorrent says a torrent is complete once its pieces are checked, which can be a moment before the last of them is written to its files. A torrent now finishes only once they are, and what each download has in memory is written out before Tsundoku closes.

## 0.2.55 · 2026-12-09

### Added

- **Torrents download**: Start on a torrent ready downloads it straight into the folder the rules give it, three at once, the others waiting in line. Its row shows how far it is, its download and upload speeds, its peers, its ratio and the time left; one with nothing coming for a minute says Stalled and keeps waiting for peers. Stop keeps what it downloaded, and Resume goes on from there; one downloading when Tsundoku closes comes back stopped. Once every file picked is there, it stops as Finished. A torrent starts only once its drive has room for it, and says so while it waits. A tracker that refuses a torrent says why, in its own words, with Try Again. Remove keeps the files, with Undo; Remove and Delete Files, under More Actions, deletes them too, after asking.

## 0.2.54 · 2026-12-09

### Added

- **Torrents tab**: magnet links and .torrent files get a tab of their own, third, beside Downloads and Pending. Paste, type or drop a magnet link, press Ctrl+V, or drop a .torrent file: it shows there with its name, its files and size, and the folder the rules give it, with Pick Files for a torrent of several files. A magnet link shows "Looking for peers…" while its file list is asked of its peers, up to 4 at once; after 3 minutes without an answer it says no peers were found, with Try Again. v1, hybrid and v2-only torrents are all read, and a torrent added twice is kept once. With Watch Clipboard on, a copied magnet link is read by itself. Nothing downloads yet: that's the next step.

### Changed

- **Shortcuts for the tabs**: Torrents takes Ctrl+3, so Watched, History, Presets, Rules and Settings move to Ctrl+4 to Ctrl+8.
- **Wider window**: a new window starts 120 px wider (1360 px), so the tabs keep their names beside the Torrents tab.
- **Building Tsundoku** needs libtorrent, the torrent engine: `Scripts\Setup-Libtorrent.ps1` sets it up (see AGENTS.md).

## 0.2.53 · 2026-12-07

### Changed

- **Tooltips that look like the app's own**: since 0.2.49 every hover text was already drawn by the app, but in a pale box with a thin border that passed for Windows' own. Tooltips are now a dark chip in both themes, with an arrow pointing at what they name and a short slide as they appear. A picture's title stands out above its details, and a control with a keyboard shortcut shows its keys as key caps (Downloads: Ctrl, 1).

## 0.2.52 · 2026-12-07

### Changed

- **Rebuilding the portable copy**: `Scripts\Tsundoku - Build-Portable.cmd` replaces Build-Portable.cmd. It builds the release, asks the running copy to quit as Quit does (asking first while downloads run) rather than stopping it outright, swaps it for the new one, keeping its data folder, and starts it, even if it wasn't running.

## 0.2.51 · 2026-12-07

### Added

- **Theme button in the title bar**: a button before Minimize shows the theme picked (a sun for Light, a moon for Dark, half of each for Auto). A click switches between light and dark, from the one on screen; a right-click goes back to Auto, which follows Windows. Settings → Appearance shows the same choice. A new window starts 40 px wider (1240 px), so the tabs keep their names beside it.

## 0.2.50 · 2026-12-06

### Added

- **Debug Log**: Settings → About has Debug Log, Off, On or Advanced, which writes what happens to each link and download to a log, a line each with the time, to find why a link failed among many. It records each link added and where it came from, what was left out before Pending and why, each read and the tool's own answer (in Pending and on the preview card), what Pending did with each link (including the links that leave without a word, and why), each download starting, finishing, failing or waiting again, watched sources' checks, every yt-dlp, gallery-dl and ffmpeg run, and Tsundoku's own web requests. Passwords are never written. On writes one log for 7 days, then turns itself off; Advanced never turns off, starting a new log every 7 days and keeping the one before. Open Log opens the latest log, and Show in Folder shows it.

## 0.2.49 · 2026-12-06

### Changed

- **Tooltips drawn by the app**: every hover text now shows in the app's own small box, in its colors and the current theme, rather than the system's plain tooltip: a button's name or hint, a cut-short title, name or path, a picture's title and details, the tabs' shortcuts. It appears under what the pointer rests on, starting where a cut-short title starts, or by the pointer on a picture, and a title or path shows its whole text only when it's actually cut short.

## 0.2.48 · 2026-11-25

### Fixed

- **Collapse in full page opened Snap Layouts**: the full-page list now starts under the title bar, so its buttons no longer sit where Windows looks for Maximize. The tabs and the window's buttons stay in sight and in reach above it; another tab hides the list until Pending opens again.

## 0.2.47 · 2026-11-25

### Changed

- **Collapse in full page**: the list over the whole window has Collapse too, which brings it back into Pending folded to one line.
- **Waiting profiles' pictures in Gallery and Masonry**: a channel or account picked from earlier and waiting in Needs Attention shows its small round picture in the middle of its tile, as on the folded line, rather than the whole picture stretched across it.

## 0.2.46 · 2026-11-25

### Changed

- **Selected and Discarded tabs**: in a channel's, playlist's or account's list, Not Downloading is now Discarded, a tab beside Selected next to Hide Downloaded, each with how many it holds, rather than a folded section under the list. Unticking an item moves it to Discarded at once, and ticking it there moves it back.

### Added

- **Discarded items are remembered as skipped**: Download (or Download and Load More) keeps the new items you left unticked as skipped for that list, so the next time it opens they start under Discarded, marked Skipped, instead of ticked again. If the list is watched, they're also skipped there, as the Watched view's own Download does, and a watched list's Skipped Before starts under Discarded too.

## 0.2.45 · 2026-11-25

### Changed

- **Several channels, playlists and accounts can be picked from at once**: opening another one's list in Pending sends the one open back to Needs Attention, where it now shows its picture, its name, how many items are listed and how many are ticked. Opening it again shows it at once, as you left it: every item loaded, ticks and Undo included, with nothing read again. This lasts while Tsundoku runs. The one open above Pending leaves Needs Attention meanwhile.

## 0.2.44 · 2026-11-25

### Added

- **Copy Link**: every link in Pending, Downloads and History has Copy Link, as a button on its row (so in the details panel along the bottom too) and in its picture's right-click menu. A toast says it's copied. Tsundoku's clipboard watcher leaves it alone, so it doesn't land back in Pending.

## 0.2.43 · 2026-11-25

### Changed

- **Channels, playlists and accounts are picked in Pending**: one you paste, type or drop waits in Pending under Needs Attention. With Pending open, its list opens at once; on any other view, a toast says it was added, with Open in Pending, and you stay where you were. Going to another view and back finds the list as you left it.
- **The list opens over the whole window**: picking is what comes next, so it opens in full page, from a paste as from Pick What to Download. Esc brings it back into Pending. Settings → Adding Links → Pick in Full Page turns this off.
- **The list in Pending leaves room for the rest**: it takes at most 60% of the window, its items scrolling inside, and Collapse (beside its ×) folds it to one line: the channel's or account's picture, the site's icon, the name and how many are ticked, with its link and details when hovered. Click the line to open it again as it was.

### Added

- **Sites' icons**: the list shows the site's own icon before its name, read once from the site and kept.

## 0.2.42 · 2026-11-24

### Added

- **Patreon posts' pictures, files and links**: a free Patreon post of pictures or attached files, or with pictures in its text, previews as a post, with its title, creator and date, and downloads every file, or the ones you pick. Tsundoku reads it through a hidden window of its own, as for Fanbox, since Patreon answers only browsers. A post whose point is a video or an audio downloads as before. The links inside a post (in its text, a page it embeds, other Patreon posts it mentions) go to Pending once it's downloaded, or as soon as it's opened when it has nothing else to download, as a Fanbox post's do.
- **Patreon says when a post is for members**: a post for the creator's paying members says so, with its tier's price when Patreon gives it, rather than "couldn't be read", and waits under Needs an Account in Pending. A members' video or audio still opens with your browser's Patreon sign-in.

### Fixed

- **Patreon videos and audio download with your browser signed in to Patreon**: Patreon refused them ("Forbidden") whenever the browser Tsundoku takes cookies from was signed in to Patreon, as it is when you use Patreon there. They now read and download either way.

## 0.2.41 · 2026-11-24

### Changed

- **Slimmer scrollbars**: a thin rounded thumb, with no rail or arrows under it, as in Windows 11. It widens a little under the pointer to be easier to grab. The room kept for it is narrower to match, so the pictures still don't move when it shows.

## 0.2.40 · 2026-11-24

### Fixed

- **Pictures no longer shift sideways when the details panel opens**: a panel tall enough to make the list scroll, such as a post that couldn't be read, made a scrollbar appear and the pictures move over to make room for it. Every view now keeps the scrollbar's room, so nothing moves when it shows.
- **The details panel grows and shrinks smoothly**: clicking a picture whose details are taller or shorter than the ones shown, or opening a log in it, eases the panel to its new height rather than jumping. With Windows' animation effects turned off, it changes at once.

## 0.2.39 · 2026-11-24

### Changed

- **Watched uses the whole width of a wide window**: its cards sit side by side, as many as fit (two or three in a wide window, one in a narrow one), and opening one makes it taller where it is, leaving the cards beside it as they were. All New Items spreads across the whole width too, so more pictures fit on each row.
- **Rules uses the whole width of a wide window**: Test a Link and the rules stretch across it, so a rule's folder and what else it does wrap less. The sentences explaining how rules work stay narrow enough to read easily.

## 0.2.38 · 2026-11-24

### Changed

- **The tabs are the title bar**: the window no longer has Windows' title bar above the app. The row with Tsundoku's name and the views' tabs takes its place: drag its empty space to move the window (to a screen edge to snap it), double-click it to maximize or restore, and Minimize, Maximize and Close sit at its right end, drawn like Windows' own. Hovering Maximize still shows Windows 11's Snap Layouts, and the window still resizes from every edge, with Mica, its shadow and rounded corners. A new window opens a little wider, so the tabs keep their names beside the buttons.

## 0.2.37 · 2026-11-24

### Changed

- **The details panel is flush with the view's edges**: a picture's row opens in a strip along the bottom of the window from the sidebar to the window's edge, without a card's frame or rounded corners inside it. It rises from the bottom as it opens, keeping the picture you clicked in sight, and sinks back as it closes.
- **More of the window moves rather than jumps**, briefly: the line under the open tab glides to the next one and the view fades in; groups, a source's downloads in Downloads and Watched cards fold and unfold smoothly; new links fade into Pending and Downloads, and removed ones collapse away; progress bars fill steadily rather than in steps; a download's row flashes green as it finishes; and pictures lift a little under the pointer. With Windows' animation effects turned off, everything changes at once.

## 0.2.36 · 2026-11-24

### Changed

- **The sidebar slides open and shut**: Collapse Sidebar and Expand Sidebar ease its width over a fifth of a second, the view sliding aside as it opens and back as it folds, rather than jumping. With Windows' animation effects turned off, it changes at once.

## 0.2.35 · 2026-11-24

### Changed

- **The views are tabs along the top of the window**: Downloads, Pending, Watched, History, Presets and Rules, with Settings at the right end, above the view rather than in the sidebar. In a narrow window they show their icons only, with their names when hovered.
- **The sidebar holds the open view's chapters alone**, under its name, below Paste Link, so they're no longer mixed with the views. **Collapse Sidebar**, beside the app's name, folds it to a narrow strip with Paste Link and Type a Link as icons, giving the view more room; Expand Sidebar opens it again, and Tsundoku remembers which.
- **A picture's details open in a panel along the bottom of the window**, across the whole view, in Pending, Downloads and History's Masonry and Gallery, rather than under its line of pictures, so the pictures no longer jump around. Clicking the picture again, or Hide Details, closes it.

## 0.2.34 · 2026-11-23

### Changed

- **Grouped by status, a download under Downloading no longer says "Downloading Video" or "Downloading Audio"**: the heading says it already, as it does for "Waiting" and "Done". A stage that says more, such as Merging or Unpacking, still shows.

## 0.2.33 · 2026-11-22

### Added

- **Unpack Archives for a watched source**: Edit on a source's card has Unpack Archives (Default, Skip, Smart, In Place or Folder), which decides for the archives its downloads bring over every rule and Settings → Archives. Default leaves it to them. A change reaches the source's downloads still waiting, and the open card says what it does.

## 0.2.32 · 2026-11-22

### Fixed

- **Fanbox's 403 Forbidden**: a supporter's post could be refused by Fanbox's file server when Tsundoku used a sign-in from before the latest one. It now asks for the sign-in each time, and a refusal, or a locked post once Fanbox's sign-in has ended, offers Sign In to Fanbox rather than a bare error or a plan.
- Reading two Fanbox links in a row could fail with "a webview with label fanbox-reader already exists".

## 0.2.31 · 2026-11-22

### Fixed

- **Pending stayed blank** once a Fanbox post was read: Fanbox's posts and Pixiv's novels kept their date in a form the window couldn't show. They're kept as every other date now, the ones already kept are mended when Tsundoku starts, and a date the window can't read shows as it is rather than leaving a view blank.

## 0.2.30 · 2026-11-22

### Fixed

- **Fanbox while signed out**: a post for supporters said it was only for a plan's supporters when Tsundoku simply wasn't signed in to Fanbox. It now asks you to sign in to Fanbox.
- **Sign In to Pixiv and Sign In to Fanbox** open the sign-in window right away, instead of Settings, and try the link or download again once you're signed in.

### Changed

- **Needs an Account**: in Pending, links that need a sign-in or a subscription (Pixiv, Fanbox, a site that needs your browser signed in, 1fichier's subscribers) have a group of their own instead of Couldn't Be Read.

## 0.2.29 · 2026-11-22

### Added

- **Pixiv novels as EPUB books**: a Pixiv novel's link (`pixiv.net/novel/show.php?id=…`) previews with its cover, author and tags, and downloads as an EPUB book: its cover, a page for each of its pages, its chapters in the table of contents, and its ruby and links kept. Pictures inside a novel aren't in the book yet.

## 0.2.28 · 2026-11-22

### Fixed

- **Fanbox posts for supporters** download: their files are only given to your signed-in session, which Tsundoku now uses for them, and their images that don't say their size download too, without being saved twice when a download goes on after a stop.

## 0.2.27 · 2026-11-22

### Added

- **Links inside Fanbox posts**: downloading a Fanbox post sends the links inside it (a MEGA or Google Drive folder, a YouTube video it embeds, another Fanbox post) to Pending, where they're read like a dropped file's links: kept when there's something to download. A creator's profiles and other lists are left out. A post with no images or files of its own sends them as soon as it's opened, and says so.

## 0.2.26 · 2026-11-22

### Added

- **Fanbox's lists**: a Fanbox creator's page (`<creator>.fanbox.cc` or `www.fanbox.cc/@<creator>`) lists their newest 50 posts to pick from, with Load More, Load New and Load All, and so do your Fanbox Home and Supporting feeds once signed in (`www.fanbox.cc/home`, `/home/supporting`). Each can be watched. A post for a plan your account doesn't support shows its plan ("¥500 Plan") and can't be ticked.

## 0.2.25 · 2026-11-22

### Added

- **Fanbox posts**: a Fanbox post's link (`<creator>.fanbox.cc/posts/<id>` or `www.fanbox.cc/@<creator>/posts/<id>`) previews with its creator, cover and tags, and downloads its images, in the post's order, and its files. Fanbox only answers a browser, so Tsundoku reads it through its own window: Settings → Sign-Ins has a Fanbox line, whose Sign In opens Fanbox's sign-in once (continue there as your pixiv account). A post for a plan your account doesn't support says which plan. Fanbox is paced like Pixiv (Settings → Pacing): one download at a time, 1 to 2 seconds between its files and between its requests.

## 0.2.24 · 2026-11-22

### Added

- **Pixiv's warnings**: Tsundoku reads your Pixiv messages for a warning about downloading too much, when it starts using Pixiv, then every hour and every 100 files while it goes on. When Pixiv has sent one, every Pixiv download, check and read stops, a notice at the top of the window says so (with Pixiv's messages and the pacing settings a click away), and a notification too while the window isn't in front. Go On lets them continue. Settings → Sign-Ins shows when the messages were last checked, with Check Now.

## 0.2.23 · 2026-11-22

### Added

- **Downloads at Once up to 10, or Unlimited**, in Settings → Downloads, and **Downloads per Site** beside it: how many downloads from one site run at the same time (Unlimited to start with), while other sites' downloads go ahead. Instagram, X, Pixiv and Tumblr keep their own number from Settings → Pacing, which now goes up to 10 too.

### Fixed

- **Pixiv downloads that never ended**: a work picked from an artist's page, your following feed or a tag was queued with the list's link instead of its own, so its download read the whole list, saving other works under its name, and the downloads waiting behind it never started. Each work now downloads from its own page, and the works already waiting in Downloads, Pending, Watched or a kept list get their page back at the next start.

## 0.2.22 · 2026-11-22

### Changed

- **Watched: new items start unticked**: what a check finds now waits on its source's card with nothing ticked, so you tick what you want, then Download Selected. Settings → Watched → New Items Start switches every source back to Ticked, as before, where you untick what you don't want, and Edit on a source's card gives it its own choice (Default follows Settings). An item downloaded before is never ticked, either way.

## 0.2.21 · 2026-11-22

### Changed

- **Unticking moves an item at once**: in a channel's or account's list, an unticked item now goes straight under Not Downloading, without the two-second fade, which made the list jump under the pointer.

### Added

- **Undo in the picker**: after "42 of 50 selected", Undo puts back the latest change of ticks, one at a time. For a link opened from Pending, the ticks and what Undo can put back are kept while the link waits there, so picking from it again carries on where you left off; they're cleared once it leaves Pending.
- **View in Full Page**: a button at the end of the row above the items lays the list over the whole window; the same button or Escape puts it back.

## 0.2.20 · 2026-11-22

### Added

- **Pixiv's placeholders**: rules' folders and file names, and Settings' name for posts' files, can hold a Pixiv work's tags in Japanese (`{tagsJa}`), by their English names (`{tagsEn}`) or both (`{tagsBoth}`), its rating (`{rating}`: General, R-18 or R-18G), its kind (`{workType}`: Illustration, Manga or Animation), `{ai}` (AI for a work its artist marked made by AI, nothing otherwise) and its series (`{series}`). `{pages}` gives any post's number of files. The placeholder buttons start with a site filter: General shows the placeholders every site fills, Pixiv adds its own.

## 0.2.19 · 2026-11-22

### Added

- **Pixiv's lists**: a Pixiv artist's page, the works of the artists you follow (pixiv.net/bookmark_new_illust.php) and a tag's page now list their newest 50 works to pick from, with Load More, Load New and Load All, and can be watched: a check reads the newest page first and finds what's new. A list of several artists names each work's artist.

## 0.2.18 · 2026-11-22

### Added

- **Pixiv**: Settings → Sign-Ins → Sign In opens Pixiv's own login page in a window of Tsundoku's: sign in there once with your pixiv account, and Pixiv works then preview and download like other posts, with their tags. Their animations are saved as WebM videos, lossless: every frame exactly, each shown as long as Pixiv says. Tsundoku never sees your password, keeps the sign-in encrypted for your Windows account and out of backups, and Sign Out forgets it. A Pixiv link without the sign-in says so, with a Sign In to Pixiv button.

### Changed

- **Pixiv's pace**: three downloads at once with 1 to 2 seconds between files to start with, instead of one at a time with 0 to 2. A copy still on the old start takes the new one.

## 0.2.17 · 2026-11-22

### Added

- **Tags in rules**: a rule can check a download's tags, as its site gives them: a YouTube video's tags, an Instagram post's or an X post's hashtags. Tags Has and Doesn't Have take a list of tags (any one of them, or none of them); Contains and Matches look in each tag. A rule's folder and file name, and Settings' name for posts' files, can hold `{tags}`, every tag separated by commas, and a rule's can hold `{tag}`, the tag its Tags condition found: the first of its list the download has, as you wrote it, so one rule can give each franchise or topic a folder of its own. Links read before this version have no tags until they're read again.

## 0.2.16 · 2026-11-22

### Added

- **Pick a watched source's picture**: Edit → Picture → Custom picks the picture a channel, playlist or account shows in Watched, and on its heading in Downloads, from its own pictures, its posts' and videos' included, and the part of it to show: drag it in the circle to center a face, and zoom in with the wheel or the slider. The picture is kept in Tsundoku's data folder, so it stays when the site's link to it expires, and can be cropped again later. Automatic puts the site's own picture back.

## 0.2.15 · 2026-11-22

### Changed

- **A channel's or account's list shows only what will download**: unticking an item fades it slowly for two seconds, then moves it under Not Downloading, a heading under the list folded to start with; ticking it again while it fades keeps it. What was downloaded before or is in Downloads waits there too, and unfolding it and ticking one moves it back up. Items listed by Load More, Load New or Load All now always arrive ticked.
- **Download page by page**: Download Selected is now Download, with Download and Load More beside it while there's more to list: it queues what's ticked, keeps the card open, and lists the next ones to go on picking.

## 0.2.14 · 2026-11-22

### Changed

- **Watch can download what you ticked**: Watch on a channel's, playlist's or account's list now asks what Tsundoku downloads of it now: New Content Only, Latest 50 Posts (or another number), Selected Posts with how many are ticked in the list above, or Everything Listed with how many it holds. What you pick is queued with the source's Save In and Videos Start As as it starts being watched, so downloading some of it and watching it no longer takes pasting the link twice. Latest and Everything Listed leave out what was downloaded before or is in Downloads; a ticked item downloaded before is downloaded again, asking first when that replaces its file. Everything listed then counts as known, so Check Now lists only what's posted later; before, Watch's choice put items on the source's card as new, to pick from there.

## 0.2.13 · 2026-11-22

### Added

- **History is grouped and shown as pictures too**: History's toolbar groups the downloads by Site, Folder, Uploader or Month, under headings that fold away, with the groups listed in the sidebar to jump to, as in Downloads. Its header has the same List, Masonry and Gallery buttons and − / + sizes: a picture shows its row under it when clicked, and a right-click offers its actions. It still reads the history a page at a time and draws only what's on screen, so it stays quick with thousands of downloads. Its grouping and sort are now remembered.
- **Pending as pictures, with chapters**: Pending's header has the List, Masonry and Gallery buttons too, and while it's grouped, the sidebar lists its groups to jump to.
- **Back to the top**: clicking the open view in the sidebar again scrolls it back to its top.

### Changed

- **The view buttons stay in sight**: in Downloads, the List, Masonry and Gallery buttons and − / + moved into the header beside Clear Finished, so they're there however far down the list you've scrolled.

## 0.2.12 · 2026-11-22

### Changed

- **Paste Link is at the top of the sidebar**: Paste Link and Type a Link moved from above every view to the top of the sidebar, under the app's name, so the views now take the window's whole height. Type a Link, or Ctrl+L, opens its field in a panel under them, wide enough for a long link; Esc, its × or a click elsewhere closes it and keeps what you typed. "There's no link on the clipboard." shows under Paste Link for a few seconds. Ctrl+V outside a text field adds what you copied from any view, as before.

## 0.2.11 · 2026-11-22

### Added

- **A warning when a manual rule doesn't match**: a manual rule applied to a link its conditions don't match still applies, as before, but an orange warning under the folder line now says so, and that {1}, {2}… have no value when its pattern finds nothing in the link. It shows on the link's card, in Pending and in Test a Link, without asking anything.

## 0.2.10 · 2026-11-21

### Added

- **Rules' chapters in the sidebar**: while Rules is open, the sidebar lists Automatic Rules and Manual Rules under it, each with how many rules it holds, to jump straight to either list. The one at the top is marked as you scroll.

## 0.2.9 · 2026-11-21

### Changed

- **The Queue is now called Downloads**: it holds the downloads running, waiting and done until you clear them, while History keeps every download ever made. Its button in the sidebar, its title, Remove from Downloads, the In Downloads marks and the notifications say so.
- **One List, Masonry or Gallery for the whole view**: the view buttons moved from each channel's heading to the toolbar's right, and now show every download that way, posts and videos added on their own included. They start as the headings were set.
- **Pictures alone**: in Masonry and Gallery, a download is its picture, without its title and progress under it (they show when you point at it); one without a picture shows its title in its place.
- **Grouped by status, cards don't say it again**: under its status's heading, a row leaves out "Waiting", "Done" or "Downloading" (a stage such as Merging still shows), a picture its corner icon, and a channel's heading says only how many downloads it holds.

### Added

- **Chapters in the sidebar**: grouped, the Downloads view lists its groups under its button in the sidebar, the statuses with their sites, folders or rules under them, each with how many downloads it holds. A click scrolls there, unfolding a folded status, and the one at the top is marked as you scroll, as Settings' sections are.

### Fixed

- **Grouping by rule follows the rule a download was added with**: a rule added later that matches everything no longer pulls every download already there under it. Each download keeps the rule that gave its folder (a rule deleted since shows as Deleted Rule). Downloads added before this version go by the rules as they are now when those give them the same folder, else under Unknown Rule with their folder.

## 0.2.8 · 2026-11-21

### Changed

- **MEGA's own reset time**: when MEGA's transfer quota is used up, a download now waits exactly as long as MEGA says, until the quota frees up, then goes on by itself from where it stopped. Before, it guessed: 30 minutes, then an hour, two and four, so it could sit idle for hours after the quota was back, or try again too soon. The row says "MEGA's download limit is used up. Continuing at …" with MEGA's time.
- **A dropped connection that got somewhere doesn't count against the download**: a download whose connection drops is still tried again by itself after 30 seconds, 2 minutes and 8 minutes, but once more of it has arrived, the three tries start over. A big file on a shaky connection keeps going instead of failing after the third drop. The same goes for a host's download limit: once more has downloaded, the next wait starts at 30 minutes again.

## 0.2.7 · 2026-11-21

### Added

- **Manual rules**: Rules has a second list, Manual Rules, for rules that never pick downloads by themselves. Apply one to a link with Apply a Rule…, beside where it will be saved: it then decides the folder, file name, preset and unpacking it sets for that link, whatever its conditions. Its conditions are there for their patterns: what a Matches pattern captures fills {1}, {2} and so on in the folder and the file name, so a manual rule "title matches `(RJ\d+)`, save in `D:\Voice\{1}`" sorts only the links you apply it to by their code. Add Manual Rule beside the list's heading adds one, and a rule's More Actions menu moves it from one list to the other. Manual rules are always on, have no Download Right Away, and Apply a Rule… lists them first.
- **Apply a Rule… on the link's card**: the card that opens for a pasted link has Apply a Rule… beside its folder too, as Pending's links have, so one link can take a rule, a manual one included, without going through Pending.
- **Try a rule in Test a Link**: Rules' Test a Link has Apply a Rule… beside its folder, to see what a rule applied by hand gives a link, and it stays picked for the next link tested.

### Fixed

- **Test a Link's Archives follows the rules as they're edited**, as its other answers do.

## 0.2.6 · 2026-11-21

### Added

- **Passwords are tried before you're asked**: a link that needs a password is first tried with the passwords Tsundoku knows, and asks only when none of them opens it, saying how many it tried. That goes for the preview card, a link in Pending and a download in the queue, which runs again with each one before waiting for you.
- **Settings → Passwords**: Your Passwords, the list that was in Settings → Archives, is now tried on links too, in its order, before anything else. The passwords you had there are still there.
- **Save Past Passwords**: off unless you turn it on. While it's on, a password you enter on a link, a download or an archive is kept once it has opened it, apart from your list, and tried after your list the next time: on links from the same site, and on any archive. Settings says how many are kept, and Forget Past Passwords forgets them all.
- **An archive is also tried with the password that opened its link**, which is often the same one.

### Changed

- **An archive's password is no longer added to your list**: the Password field on a failed download now unpacks that download with what you type, and keeps it as a past password only while Save Past Passwords is on. It says which under the field. To have a password tried every time without that, add it to Your Passwords in Settings.
- **Links are tried with care**: with 20 passwords at most, and never with a past password from another site, since trying one sends it to the link's site. Archives are opened on your PC, so every past password is tried on them.
- **Backups** hold the past passwords, and restoring one brings its own back in place of this PC's.

## 0.2.5 · 2026-11-21

### Changed

- **Paste Link instead of the add bar's field**: the field across the top, where a link was pasted and then added, is now one button. Paste Link adds what you copied in one click: one link opens its preview, several go to Pending. With no link on the clipboard, it says so beside the button and adds nothing. Ctrl+V anywhere in the window still does the same, and so does Paste on the empty Queue and Pending.
- **Type a Link**: the small button beside it, or Ctrl+L, brings a field back to type a link, or to edit the last one shown, until it's added or closed with Esc.
- **A copied sentence isn't taken for links**: Paste Link, Ctrl+V and the Clipboard Shortcut add what the clipboard holds without anyone reading it first, so among several words they now take only links written with `http://` or `https://`. Before, a copied sentence could send words such as "notes.txt" to Pending as links. A single copied link still works without `https://` ("youtu.be/…"), and a link inside a copied sentence is now found, where it used to fail as "That isn't a link".

## 0.2.4 · 2026-11-21

### Added

- **Load All on big X accounts**: X lists an account's posts only so far at a time, about 1,000 posts, then makes the next ones wait up to 15 minutes, so Load All on an account of thousands used to hang and give up. It now waits and goes on by itself: the card says "Paused by X, resuming at 4:46 AM" with the time left, taken from what X itself says, the posts listed so far stay there to tick and download meanwhile, and the listing continues where it stopped once X answers again, as often as it takes. Load More and Load 50 New wait the same way, and Stop works during a wait.
- **How long it takes**: on an X account too big to list in one go, a line under Load All says how X paces it and how long the whole listing takes at most, by X's count of the account's photos and videos ("up to 7 hours"). It often ends sooner: X's lists don't always reach an old account's first posts.
- **A listing remembers what it loaded**: what Load More, Load 50 New and Load All listed is kept for 30 days, for channels and accounts on every site. Opening the same channel or account again shows its newest items together with everything listed before, and the buttons go on from where they stopped, even after Tsundoku was closed. One listed whole opens whole.

### Changed

- **X accounts continue instead of starting over**: each read of an X account now starts on the page where the last one stopped, rather than reading the account from its newest post again, so Load More takes the same few seconds however far down the list is. Its first list and Load More show 50 posts or more, the next 50 of its photos or of its videos with the other kind's posts among them, rather than exactly 50.
- **Another X account while X makes one wait**: reading an X account when X's allowance is used up now says so at once ("X lists only so many posts every 15 minutes…") instead of waiting 5 minutes and failing.

## 0.2.3 · 2026-11-21

### Added

- **What's New whenever you want**: Settings → About has a What's New button beside the version. It opens the What's New card again, on this version's changes, with a list of every earlier version to pick from, so what an update brought can be read again after its card was closed.

## 0.2.2 · 2026-11-20

### Fixed

- **X videos' pictures**: a video or GIF posted on X now shows its cover wherever its picture goes: an account's list in List, Masonry and Gallery, the preview card and its strip of a post's files, Pending, Watched and the Queue. Before, they showed an empty tile. Watched items listed earlier without a picture get theirs the next time a check reads them, which covers an account's newest posts; downloads already in the queue keep the empty tile.

## 0.2.1 · 2026-11-20

### Added

- **X's count on Load All**: an X account's Load All now says how many photos and videos the site counts on it, as its Media tab does ("Load All (372 Photos & Videos)"). X counts files there, not posts, so the button's hint says how many of them the posts listed so far hold, and the line shown while listing counts up against it ("Listing… 150 posts · 212 of 372 photos & videos · 12 new"). The site's count runs a little ahead of what can be listed: it includes GIFs and videos posted in replies, which its lists leave out.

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
