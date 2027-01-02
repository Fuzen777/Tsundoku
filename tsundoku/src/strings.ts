/**
 * Every piece of UI text, in English, kept here so translations can come later. Never write UI text in a component.
 * Labels are Title Case; sentences (descriptions, messages) are sentence case. See DESIGN.md → Labels and Casing.
 */
/** "a", "a and b", "a, b and c". */
function listOf(items: string[]): string {
  return items.length < 2 ? items.join("") : `${items.slice(0, -1).join(", ")} and ${items[items.length - 1]}`
}

/** An X account's photos and videos, as the site counts them: "372 Photos & Videos" on a button (`label`), "372 photos
 * & videos" in a line of details, or "372 photos and videos" in a sentence. */
function photosAndVideos(count: number, style: "label" | "details" | "sentence"): string {
  if (count === 1) return style === "label" ? "1 Photo or Video" : "1 photo or video"
  const words = { label: "Photos & Videos", details: "photos & videos", sentence: "photos and videos" }[style]
  return `${count.toLocaleString()} ${words}`
}

/** How many of a thing, for a label: "1 Link", "1,204 Links". */
function counted(count: number, one: string, many: string): string {
  return `${count.toLocaleString()} ${count === 1 ? one : many}`
}

export const strings = {
  appName: "Tsundoku",
  devAppName: "Tsundoku Dev",
  appNameJapanese: "積ん読",
  version: (version: string) => `Version ${version}`,
  versionPortable: (version: string) => `Version ${version} · Portable`,
  units: {
    bytes: ["B", "KB", "MB", "GB", "TB"],
    iecBytes: ["B", "KiB", "MiB", "GiB", "TiB"],
    perSecond: (amount: string) => `${amount}/s`,
  },
  speedLimit: {
    equals: (speed: string) => `= ${speed}`,
  },
  /** Between the parts of a line of details: "jawed · youtube.com". */
  separator: " · ",
  /** The size of a list's items together, after a heading's count (Settings → Interface & Behavior). */
  sizeTotals: {
    partial: (size: string) => `${size}+`,
    breakdown: (size: string, known: number, total: number) =>
      `${size} across ${known} of ${total} items · ${total - known} unknown`,
  },
  errors: {
    cancelled: "Cancelled.",
    unexpected: "Something went wrong.",
  },
  dialogs: {
    cancel: "Cancel",
    close: "Close",
  },
  rename: {
    renameFile: "Rename File…",
    renameFolder: "Rename Folder…",
    fileTitle: "Rename File",
    folderTitle: "Rename Folder",
    fieldLabel: "New Name",
    save: "Rename",
    willApplyOnFinish: "File will be renamed automatically once this download finishes.",
    /** The rename dialog's offer to move an item that followed the defaults to the folder its new name's rule gives. */
    followRule: (rule: string) => `Follow Rule \u201c${rule}\u201d`,
    validation: {
      empty: "Enter a name.",
      dots: "Name can't be '.' or '..'.",
      trailingDot: "Windows doesn't allow a trailing '.' in a name.",
      tooLong: (max: number) => `Name must be ${max} characters or fewer.`,
      forbidden: 'Name can\'t contain <>:"/\\|?* or control characters.',
      reserved: (name: string) => `${name} is a reserved Windows device name.`,
    },
  },
  /** Built-in full-window file previewer (`Lightbox` + `FilePreviewLightbox`). */
  filePreview: {
    preview: "Preview",
    openInDefaultApp: "Open in Default App",
    showInFolder: "Show in Folder",
    backToArchive: "Back to Archive",
    previous: "Previous",
    next: "Next",
    close: "Close",
    counter: (index: number, total: number) => `${index.toLocaleString()} / ${total.toLocaleString()}`,
    zoomOut: "Zoom Out",
    zoomIn: "Zoom In",
    fitToScreen: "Fit to Screen",
    actualSize: "Actual Size",
    wrapLines: "Wrap Lines",
    viewSource: "View Source",
    renderedView: "Rendered View",
    tableOfContents: "Table of Contents",
    previousChapter: "Previous Chapter",
    nextChapter: "Next Chapter",
    noChapters: "No chapters were found in this EPUB book.",
    fitHeight: "Fit Height",
    fitWidth: "Fit Width",
    comicPage: (current: number, total: number) => `Page ${current.toLocaleString()} of ${total.toLocaleString()}`,
    noComicPages: "No image pages were found in this comic archive.",
    preparingMedia: "Preparing Preview…",
    preparingDetail: "Converting or remuxing with ffmpeg for built-in playback.",
    mediaFallback: "Couldn't play this file inside Tsundoku.",
    confirmLaunchExecutable: (fileName: string) => `Double-click again to launch ${fileName}.`,
    confirmClickLaunchExecutable: (fileName: string) => `Click again to launch ${fileName}.`,
    readOnlyArchiveHint: "Previewing files inside 7z and RAR archives requires unpacking them first.",
    previewEntryHint: "Double-click, press Space, or right-click a file to preview it.",
    emptyArchive: "This archive has no files.",
    archivePasswordTitle: "Archive Password",
    archivePasswordPrompt: "This archive needs a password to list its contents.",
    archivePasswordWrong: "That password didn't open the archive. Check it and try again.",
    archivePasswordPlaceholder: "Password",
    unlock: "Unlock",
    truncatedNotice: "Showing the first 2 MB of this file.",
    modified: "Modified",
    size: "Size",
    typeLabel: "File Type",
    unsupportedTitle: "No Built-In Preview",
    loading: "Loading Preview…",
    errors: {
      fileMissing: "The file isn't where it was saved anymore.",
      notFound: "That file or entry couldn't be found.",
      wrongState: "Finish downloading this file before previewing it.",
      archivePasswordNeeded: (wrong: boolean) =>
        wrong ? "That password didn't open the archive." : "This archive needs a password.",
      damagedArchive: "The archive appears damaged and couldn't be read.",
      ffmpegUnavailable: "ffmpeg isn't installed yet. Install Tools → ffmpeg or open the file in your default app.",
      transcodeFailed: "ffmpeg couldn't convert this file for built-in preview.",
      cancelled: "Preview preparation was cancelled.",
      unsupportedFormat: "Built-in preview isn't available for this format.",
      io: "Couldn't read this file for preview.",
    },
  },
  imageGallery: {
    previewImages: "Preview Images",
    loading: "Loading Images…",
    noImages: "This post has no images to preview.",
    videoBadge: "Video",
    imageLabel: (index: number, total: number) => `Image ${index.toLocaleString()} of ${total.toLocaleString()}`,
    countHint: (count: number) => `Preview ${count.toLocaleString()} Images`,
    fanboxHint: "Preview Images",
    allImagesGrid: "All Images",
    singleView: "Single Image",
    gridCount: (count: number) => `${count.toLocaleString()} ${count === 1 ? "image" : "images"}`,
  },
  /** The buttons that put a placeholder in a field (PlaceholderButtons.tsx). */
  placeholders: {
    insert: "Insert",
    /** The site filter's first choice: the placeholders every site fills. */
    general: "General",
    siteFilter: "Show a Site's Placeholders Too",
  },
  /** A post's files, picked in a strip (PostFilesStrip.tsx) on the preview card and in Pending, or in a list
   * (PostFilesPicker.tsx) for a post of files that aren't all pictures. */
  postFiles: {
    count: (picked: number, total: number) => `${picked} of ${total} Files`,
    summary: (picked: number, total: number) => `${picked} of ${total} files`,
    selectAll: "Select All Files",
    file: (number: number, video: boolean) => `${video ? "Video" : "Image"} ${number}`,
    /** A file of a post of files (a folder on Gofile or Pixeldrain) when the site gives no name. */
    namelessFile: (number: number) => `File ${number}`,
    downloaded: "Downloaded",
    downloadedHint: "Downloaded before",
    notPicked: "Not Picked",
    notPickedHint: "Not picked last time",
    leftOut: (count: number) =>
      count === 1
        ? "1 file wasn't picked last time. It's the one ticked, so downloading again gets just that one."
        : `${count} files weren't picked last time. They're the ones ticked, so downloading again gets just those.`,
    leftOutCount: (count: number) =>
      count === 1 ? "1 file wasn't picked last time." : `${count} files weren't picked last time.`,
    pickFiles: "Pick Files",
    hideFiles: "Hide Files",
  },
  /** A shared folder's files, picked in a list (SharedFilesList.tsx) on the preview card and in Pending. */
  /** Look for Files on This Page (`PageFilesPicker.tsx`). */
  pageFiles: {
    look: "Look for Files on This Page",
    title: "Files on This Page",
    looking: "Looking at the page…",
    summary: (site: string, count: number) =>
      `${site} · ${count === 1 ? "1 found on this page" : `${count.toLocaleString()} found on this page`}`,
    supportedLinks: "Supported Links",
    dimensions: (width: number, height: number) => `${width} × ${height}`,
    noneTitle: "Nothing Found",
    none: "This page has no files or supported links.",
    noneSignedOut:
      "Tsundoku read this page signed out, without what it loads later. Try Send This Page from the browser extension.",
    package: "Package",
    packageHint: "What you pick is kept together under this name.",
    cancel: "Cancel",
    tryAgain: "Try Again",
    add: (count: number) => (count === 0 ? "Add to Pending" : `Add ${count.toLocaleString()} to Pending`),
    added: (pending: number, torrents: number, here: number) =>
      [
        pending > 0 && `${pending.toLocaleString()} added to Pending`,
        torrents > 0 && `${torrents.toLocaleString()} added to Torrents`,
        here > 0 && `${here.toLocaleString()} already there`,
      ]
        .filter(Boolean)
        .join(", ") + ".",
  },
  sharedFiles: {
    groupByType: "Group by Type",
    groupByTypeHint: "Shows files under their types instead of their folders",
    count: (picked: number, total: number, size: string) => `${picked} of ${total} Files · ${size}`,
    previewCount: (total: number, size: string) => `${total} ${total === 1 ? "File" : "Files"} · ${size}`,
    previewCountUnsized: (total: number) => `${total} ${total === 1 ? "File" : "Files"}`,
    summary: (picked: number, total: number, size: string) => `${picked} of ${total} files, ${size}`,
    selectAll: "Select All Files",
    selectShown: "Select the Files Shown",
    filter: "Filter Files",
    noMatches: "No files match.",
    /** The boxes over a list holding several types of file (Settings → File Types, named by each type's name), each
     * ticking or unticking every file of its type: those shown, while filtering. */
    types: {
      label: "File Types",
    },
    folderContents: (count: number, size: string) => `${count} ${count === 1 ? "file" : "files"} · ${size}`,
    expand: (folder: string) => `Expand ${folder}`,
    collapse: (folder: string) => `Collapse ${folder}`,
    downloaded: "Downloaded",
    downloadedHint: "Downloaded before",
    notDownloaded: "Not Downloaded",
    notDownloadedHint: "Not downloaded before: left out, or added to the folder since",
    leftOut: (count: number) =>
      count === 1
        ? "1 file of this folder wasn't downloaded before. It's the one ticked, so downloading again gets just that one."
        : `${count} files of this folder weren't downloaded before. They're the ones ticked, so downloading again gets just those.`,
    leftOutCount: (count: number) =>
      count === 1
        ? "1 file of this folder wasn't downloaded before."
        : `${count} files of this folder weren't downloaded before.`,
  },
  /** The toast that offers to undo a removal, or another action (UndoToast.tsx). */
  undoToast: {
    undo: "Undo",
    dismiss: "Dismiss",
  },
  /** Open Link, on rows, tiles and source headings across the app (`openWebPage`). */
  openLink: "Open Link",
  /** Copy Link, on a row of Pending, Downloads and History (also in the details panel) and in a picture's right-click
   * menu (copyLink.ts); the toast says how it went. */
  copyLink: {
    label: "Copy Link",
    copied: "Link copied",
    failed: "Couldn't copy the link",
  },
  /** Copy Links, in a group heading's right-click menu (Pending, Downloads): its links, one per line. */
  copyLinks: (count: number) => ({
    copied: count === 1 ? "Link copied" : `${count.toLocaleString()} links copied`,
    failed: count === 1 ? "Couldn't copy the link" : "Couldn't copy the links",
  }),
  nav: {
    /** The downloads added and not cleared yet, running or done (`QueueView`), apart from History's, which keeps every
     * download ever made. */
    queue: "Downloads",
    pending: "Pending",
    /** Magnet links and .torrent files, from the moment they're added until they're removed (`TorrentsView`). */
    torrents: "Torrents",
    watched: "Feeds",
    /** The Feeds tab's hover text while no check runs: right-clicking it checks every source. */
    watchedTooltip: "Feeds\nRight-Click to Check All",
    history: "History",
    presets: "Presets",
    rules: "Rules",
    settings: "Settings",
    /** The views' tabs along the top of the window, as screen readers name them. */
    views: "Views",
    /** The list of the open view's chapters in the sidebar. */
    chapters: (view: string) => `Jump Within ${view}`,
    /** The sidebar's button that folds it to a narrow strip, hiding the chapters, and the one that opens it again. */
    collapseSidebar: "Collapse Sidebar",
    expandSidebar: "Expand Sidebar",
  },
  /** The title bar's Pause button (`PauseButton`, pause.ts): a click pauses or resumes transfers (downloads, torrent
   * downloads, and seeding) leaving automation monitors untouched; its right-click menu offers quick actions plus
   * grouped Transfers and Automation sections. */
  pauseButton: {
    pauseTransfers: "Pause Transfers",
    resumeTransfers: "Resume Transfers",
    pauseEverything: "Pause Everything",
    resumeEverything: "Resume Everything",
    groups: {
      transfers: "Transfers",
      automation: "Automation",
    },
    /** What's paused, under what a click does. */
    paused: (parts: string[]) => `Paused: ${listOf(parts)}`,
    rightClickToChoose: "Right-Click to Choose What",
    menuLabel: "Pause or Resume",
    /** Each part, as the tooltip lists it and its menu item names it. */
    parts: {
      downloads: "Downloads",
      torrents: "Torrent Downloads",
      seeding: "Seeding",
      clipboard: "Watching the Clipboard",
      watched: "Scheduled Checks",
    },
    pause: (part: string) => `Pause ${part}`,
    resume: (part: string) => `Resume ${part}`,
  },
  /** The title bar's speeds and quick-control trigger, left of the Pause button (`BandwidthMeter`). */
  bandwidth: {
    title: "Bandwidth in Use",
    idleTitle: "Speed and Concurrency",
    /** Read out before each speed, which the arrows show. */
    down: "Down",
    up: "Up",
    downloads: (speed: string) => `Downloads: ${speed}`,
    torrents: (down: string, up: string) => `Torrents: ${down} Down, ${up} Up`,
    /** While Exact Bandwidth is on: what the title bar shows, downloads and torrents included. */
    everything: (down: string, up: string) => `Everything: ${down} Down, ${up} Up`,
    activeLimits: (parts: string[]) => `Limits: ${parts.join(", ")}`,
    downloadsLimit: (speed: string) => `Downloads ${speed}`,
    torrentsDownLimit: (speed: string) => `Torrents Down ${speed}`,
    torrentsUpLimit: (speed: string) => `Torrents Up ${speed}`,
    clickToAdjust: "Click to Adjust Limits",
    popover: {
      label: "Speed and Concurrency",
      downloads: "Downloads",
      torrents: "Torrents",
      timingHint:
        "Torrent speed limits and concurrency counts apply right away. Downloads' speed limit applies to the next downloads started.",
    },
  },
  /** The window's keyboard shortcuts (shortcuts.ts), as tooltips (key caps) and Settings → Keyboard Shortcuts show
   * them. */
  shortcuts: {
    /** A control's name with its shortcut, for screen readers: "Type a Link (Ctrl+L)". Its tooltip shows the keys as key
     * caps instead. */
    withKeys: (label: string, keys: string) => `${label} (${keys})`,
    paste: "Ctrl+V",
    pasteAnywhere: "Ctrl+V Anywhere",
    typeLink: "Ctrl+L",
    closeField: "Esc",
    view: (number: number) => `Ctrl+${number}`,
    views: (last: number) => `Ctrl+1 to Ctrl+${last}`,
    delete: "Delete",
    rename: "F2",
  },
  /** The ways to add links, as the empty Queue and Pending list them (WaysToAdd). */
  waysToAdd: {
    paste: "Paste a Link",
    pasteState: "Ctrl+V anywhere, or Paste Link in the sidebar.",
    pasteAction: "Paste",
    drop: "Drop Links or Files",
    dropState: "From a browser, or a text file, bookmarks export or shortcut.",
    dropAction: "Choose File…",
    watch: "Watch Clipboard",
    watchOn: (rightAway: boolean) =>
      rightAway ? "Links you copy in any app start downloading once they're read." : "Links you copy in any app come here.",
    watchOff: "Catches links you copy in any app.",
    watchAction: "Turn On",
    on: "On",
    shortcut: "Clipboard Shortcut",
    shortcutState: (keys: string) => `${keys} adds the links you copied, from any app.`,
    shortcutNone: "Keys that add the links you copied, from any app.",
    bookmark: "Send from Your Browser",
    bookmarkState: "A bookmark that sends the page you're on.",
    sendButtons: "Send Buttons on Instagram, X and YouTube",
    sendButtonsState: "A button on each post and video that sends it here.",
    setUp: "Set Up",
    change: "Change",
  },
  addBar: {
    /** The button at the top of the sidebar, which adds the links the clipboard holds. */
    paste: "Paste Link",
    pasteHint: "Paste One Link or Several",
    /** Under Paste Link when the clipboard holds no link, or nothing that's text. */
    noLinkCopied: "There's no link on the clipboard.",
    /** The toast for a channel, playlist or account added on another view than Pending, where its picker opens. */
    toPick: {
      channel: "Channel added to Pending",
      playlist: "Playlist added to Pending",
      account: "Account added to Pending",
      /** Reading it said it lists several items, but its address doesn't say what it is. */
      other: "List added to Pending",
    },
    openInPending: "Open in Pending",
    /** The toast for magnet links or .torrent files added on another view than Torrents, where they show. */
    toTorrents: (count: number) => (count === 1 ? "Torrent added to Torrents" : `${count} torrents added to Torrents`),
    /** The same, when every one of them was there already. */
    inTorrentsAlready: (count: number) =>
      count === 1 ? "That torrent is in Torrents already" : "Those torrents are in Torrents already",
    /** Under Paste Link while web links to .torrent files are fetched, before they're added. */
    fetchingTorrentFiles: (count: number) =>
      count === 1 ? "Fetching the .torrent file…" : `Fetching ${count} .torrent files…`,
    openTorrents: "Open Torrents",
    /** Beside Paste Link: opens a field under it to type or edit a link. */
    typeLink: "Type a Link",
    placeholder: "Type or Paste a Link",
    add: "Add",
    close: "Close",
    batchPattern: {
      button: "Batch Pattern…",
      title: "Batch URL Pattern",
      urlLabel: "URL Pattern",
      urlPlaceholder: "https://example.com/ep-[001-024].{mp4,mkv}",
      syntaxHelp: "Pattern Syntax",
      syntaxExamples: [
        "[1-100] — Numeric range",
        "[001-050] — Zero-padded numeric range",
        "[1-10:2] — Stepped range",
        "[a-z] / [A-Z] — Single-letter range (optional :step)",
        "{mp4,mkv,avi} — Comma-separated list",
      ],
      previewTitle: "Preview",
      linkCount: (count: number) => (count === 1 ? "1 link" : `${count.toLocaleString()} links`),
      largeBatchHint: (count: number, confirmOver: number) =>
        `Over ${confirmOver.toLocaleString()} links (${count.toLocaleString()}). Tsundoku will ask to confirm before adding.`,
      packageLabel: "Package Name (Optional)",
      packagePlaceholder: "Group Expanded Links in a Package",
      packageHint: "Leave empty to add links individually, or enter an existing or new package name.",
      addButton: (count: number) =>
        count === 1 ? "Add 1 Link to Pending" : `Add ${count.toLocaleString()} Links to Pending`,
      addEmpty: "Add Links to Pending",
      manyTitle: (count: number) => `Add ${count.toLocaleString()} Links to Pending?`,
      manyMessage: (count: number, time: string) =>
        `This pattern expands to ${count.toLocaleString()} links. Checking them all in Pending can take ${time}.`,
      errors: {
        unclosedBracket: (char: string) => `Unclosed "${char}" in pattern.`,
        invalidRange: (token: string) => `Invalid range ${token}. Use [1-100], [001-050], [a-z], or [A-Z].`,
        invalidStep: (token: string) => `Invalid step in ${token}. Use a positive whole number after ":".`,
        emptyBrace: (token: string) => `Empty choice in ${token}. Provide values separated by commas.`,
        invalidUrl: "Expanded links must start with http:// or https:// and be valid URLs.",
        tooMany: (count: number, max: number) =>
          `This pattern expands to ${count.toLocaleString()} links, above the ${max.toLocaleString()}-link safety limit.`,
      },
    },
    errors: {
      dismiss: "Dismiss",
    },
    /** A file of links dropped on the window. */
    files: {
      unsupportedType: "Tsundoku reads links from .txt, .html and .url files, and adds .torrent files.",
      tooLarge: (name: string, size: string) => `${name} is too large to read links from: the most is ${size}.`,
      noLinks: (name: string) => `No links found in ${name}.`,
      unreadable: (name: string) => `Couldn't read ${name}.`,
      chooseTitle: "Choose Files of Links",
      chooseFilter: "Text Files, Bookmarks and Shortcuts",
      manyTitle: (count: number) => `Add ${count.toLocaleString()} Links?`,
      /** `files`: the names of the files the links came from. */
      manyMessage: (files: string[], count: number, duration: string) =>
        `${files.length === 1 ? `${files[0]} holds` : `These ${files.length} files hold`} ${count.toLocaleString()} links. Tsundoku checks each one, which takes ${duration} for this many, and the ones with nothing to download leave on their own.`,
      addThem: "Add Them",
      aboutMinutes: (minutes: number) => (minutes === 1 ? "about a minute" : `about ${minutes} minutes`),
      aboutHours: (hours: number) => (hours === 1 ? "about an hour" : `about ${hours.toLocaleString()} hours`),
    },
  },
  torrents: {
    torrentRules: "Torrent Rules",
    /** The sticky banner while Settings → Torrents → Torrent Folder isn't chosen (TorrentRoot notChosen). */
    rootBanner: {
      title: "Choose a Torrent Folder",
      body: "Torrents won't start until you choose where they and the archives they seed go. Pick a drive with room for them.",
      chooseFolder: "Choose Folder…",
      useDownloadFolder: "Use Download Folder",
      chooseTitle: "Choose the Torrent Folder",
    },
    emptyTitle: "No Torrents",
    emptyBody: "Paste a magnet link or a link to a .torrent file, or drop a .torrent file, and its files show here.",
    /** A magnet link without a name of its own, by the start of its info hash. */
    magnetLink: (hashStart: string) => `Magnet Link ${hashStart}`,
    /** A magnet link waiting for a turn to have its file list read (4 are read at once). */
    waiting: "Waiting to be read",
    /** While a magnet link's peers are asked for its file list, with how long that has taken so far. */
    lookingForPeers: (elapsed: string) => `Looking for peers… ${elapsed}`,
    remove: "Remove",
    /** Remove, for a torrent that downloaded something: its files stay where they are. */
    removeKeepingFiles: "Remove and Keep Files",
    removeWithFiles: "Remove and Delete Files",
    /** Both, for several torrents of which only some are unfinished: each follows where it stands. */
    removeWithUnfinishedFiles: "Remove and Delete Unfinished Files",
    removeWithFilesTitle: "Delete This Torrent's Files?",
    removeWithFilesMessage: (name: string, folder: string) =>
      `${name} leaves the list, and what it downloaded into ${folder} is deleted. This can't be undone.`,
    deleteFiles: "Delete Files",
    removed: (count: number) => `Removed ${count} ${count === 1 ? "torrent" : "torrents"}`,
    tryAgain: "Try Again",
    start: "Start",
    /** Start, for a torrent the history has: its files not downloaded then are ticked. */
    downloadAgain: "Download Again",
    /** Pause: what it downloaded is kept, and Resume goes on from there. */
    pause: "Pause",
    resume: "Resume",
    /** Stop Seeding ends its sharing (it's Finished, as when its target is reached); Resume Seeding seeds it again. */
    stopSeeding: "Stop Seeding",
    resumeSeeding: "Resume Seeding",
    moreActions: "More Actions",
    /** Restart: what it downloaded is deleted, and it downloads again from the start, after a two-step confirm. */
    restart: "Restart",
    confirmRestart: "Click again to restart",
    /** Locate Files…: the folder its missing files are in now, picked in Windows' dialog. */
    locateFiles: "Locate Files…",
    locateFilesTitle: "Where Are This Torrent's Files Now?",
    /** Moving a started torrent's files: Choose Folder… and Apply a Rule… as before it starts, its files following. */
    moveTitle: "Move This Torrent's Files To",
    /** While it downloads apart (Settings → Torrents → Unfinished Torrents), where its files go once complete. */
    movesOnceComplete: (folder: string) => `Moves to ${folder} once complete`,
    /** Pure-archive torrent whose extracted files go to its destination while the archive seeds from the Download Folder. */
    archiveSeedsFrom: (folder: string) => `Archive seeds from ${folder}`,
    archiveMovesOnceComplete: (folder: string) => `Archive moves to ${folder} once complete to seed`,
    archiveCleanedAfterSeeding: "Archive removed after seeding.",
    /** Copy: a torrent's Copy submenu in its right-click menu, and the Copy button on its row and in the details panel,
     * which opens the same list; a file's, a tracker's and a peer's right-click menus in the details panel. Each with
     * what the toast says once copied, or once copying failed (copyLink.ts). */
    copy: {
      label: "Copy",
      magnetLink: {
        label: "Copy Magnet Link",
        copied: "Magnet link copied",
        failed: "Couldn't copy the magnet link",
      },
      name: { label: "Copy Name", copied: "Name copied", failed: "Couldn't copy the name" },
      v1Hash: { label: "Copy Info Hash v1", copied: "Info hash v1 copied", failed: "Couldn't copy the info hash" },
      v2Hash: { label: "Copy Info Hash v2", copied: "Info hash v2 copied", failed: "Couldn't copy the info hash" },
      folderPath: { label: "Copy Folder Path", copied: "Folder path copied", failed: "Couldn't copy the folder path" },
      /** Its trackers' addresses, one per line; a tracker's own on its line in the details panel. */
      trackerUrls: (count: number) => ({
        label: count === 1 ? "Copy Tracker URL" : "Copy Tracker URLs",
        copied: count === 1 ? "Tracker URL copied" : `${count} tracker URLs copied`,
        failed: count === 1 ? "Couldn't copy the tracker URL" : "Couldn't copy the tracker URLs",
      }),
      /** A tracker's name is its address's host, as a rule's {tracker} gives it; several, each once, one per line. */
      trackerNames: (count: number) => ({
        label: count === 1 ? "Copy Tracker Name" : "Copy Tracker Names",
        copied: count === 1 ? "Tracker name copied" : `${count} tracker names copied`,
        failed: count === 1 ? "Couldn't copy the tracker name" : "Couldn't copy the tracker names",
      }),
      /** A file's full path: the folder's, then its path in the torrent. */
      filePath: { label: "Copy File Path", copied: "File path copied", failed: "Couldn't copy the file path" },
      peerAddress: {
        label: "Copy Peer Address",
        copied: "Peer address copied",
        failed: "Couldn't copy the peer address",
      },
    },
    /** The sidebar's filters (`TorrentFilter`). Active: data moving now; Stalled: running, nothing moved for a minute. */
    filters: {
      all: "All",
      ready: "Ready",
      downloading: "Downloading",
      seeding: "Seeding",
      active: "Active",
      stalled: "Stalled",
      stopped: "Paused",
      finished: "Finished",
      needsAttention: "Needs Attention",
    },
    /** A filter that holds no torrent. */
    noneInFilter: "No torrent fits this filter.",
    /** How many torrents the filter picked shows, before the toolbar's grouping and sorting. */
    count: (count: number) => `${count} ${count === 1 ? "torrent" : "torrents"}`,
    searchPlaceholder: "Search Torrents",
    noneInSearch: "No torrents match this search.",
    clearSearch: "Clear Search",
    selectAll: "Select All",
    clearSelection: "Clear",
    selectedCount: (count: number) => `${count.toLocaleString()} selected`,
    removeSelected: "Remove Selected",
    confirmRemove: (count: number) =>
      `Click again to remove ${count.toLocaleString()} ${count === 1 ? "torrent" : "torrents"}`,
    /** The second click that removes unfinished torrents with their files. */
    confirmRemoveWithFiles: (count: number) =>
      count === 1
        ? "Click again to remove and delete files"
        : `Click again to remove ${count.toLocaleString()} torrents and delete their files`,
    /** As many torrents, of which only some are unfinished: those alone lose their files. */
    confirmRemoveWithUnfinishedFiles: (count: number, unfinished: number) =>
      `Click again to remove ${count.toLocaleString()} torrents and delete the files of ${unfinished.toLocaleString()} unfinished`,
    removeManyWithFilesTitle: (count: number) =>
      `Delete Files for ${count.toLocaleString()} ${count === 1 ? "Torrent" : "Torrents"}?`,
    removeManyWithFilesMessage: (count: number, started: number) =>
      `${count.toLocaleString()} ${count === 1 ? "torrent leaves" : "torrents leave"} the list, and what the ${started.toLocaleString()} started ${started === 1 ? "torrent downloaded is" : "torrents downloaded are"} deleted. This can't be undone.`,
    batches: {
      selectGroup: "Select Group",
      deselectGroup: "Deselect Group",
      start: (count: number) => `Start ${counted(count, "Torrent", "Torrents")}`,
      pause: (count: number) => `Pause ${counted(count, "Torrent", "Torrents")}`,
      resume: (count: number) => `Resume ${counted(count, "Torrent", "Torrents")}`,
      stopSeeding: (count: number) => `Stop Seeding ${counted(count, "Torrent", "Torrents")}`,
      resumeSeeding: (count: number) => `Resume Seeding ${counted(count, "Torrent", "Torrents")}`,
      tryAgain: (count: number) => `Try ${counted(count, "Torrent", "Torrents")} Again`,
      applyRule: (count: number) => `Apply a Rule to ${counted(count, "Torrent", "Torrents")}…`,
      matchingRules: (count: number) => `Use the Matching Rules for ${counted(count, "Torrent", "Torrents")}`,
      chooseFolder: (count: number) => `Change Folder for ${counted(count, "Torrent", "Torrents")}…`,
      usualFolder: (count: number) => `Use the Usual Folder for ${counted(count, "Torrent", "Torrents")}`,
      remove: (count: number) => `Remove ${counted(count, "Torrent", "Torrents")}`,
      removeKeepingFiles: (count: number) => `Remove ${counted(count, "Torrent", "Torrents")} and Keep Files`,
      removeWithUnfinishedFiles: (count: number) =>
        `Remove ${counted(count, "Torrent", "Torrents")} and Delete Unfinished Files`,
      removeWithFiles: (count: number) => `Remove ${counted(count, "Torrent", "Torrents")} and Delete Files`,
    },
    batch: {
      selected: (count: number) => `${count.toLocaleString()} ${count === 1 ? "Torrent" : "Torrents"} Selected`,
      appliesTo: (eligible: number, total: number) =>
        `Applies to ${eligible.toLocaleString()} of ${total.toLocaleString()} selected`,
      noneEligible: "Rules and folders don't apply to these torrents right now.",
      chooseFolderTitle: (count: number) =>
        `Choose Where ${count.toLocaleString()} ${count === 1 ? "Torrent Goes" : "Torrents Go"}`,
      mixedRules: (withRule: number, eligible: number) =>
        `${withRule.toLocaleString()} of ${eligible.toLocaleString()} with a picked rule`,
      mixedFolders: (withFolder: number, eligible: number) =>
        `${withFolder.toLocaleString()} of ${eligible.toLocaleString()} with a custom folder`,
      menu: (count: number) => `Actions for ${counted(count, "Torrent", "Torrents")}`,
      partialAction: (action: string, count: number) => `${action} (${count.toLocaleString()})`,
      clearSelection: "Clear Selection",
    },
    /** The groups of where torrents stand, grouped by Status (torrentList.ts). Downloading holds those waiting in line
     * and checking their files too, as the filter does. */
    statusGroups: {
      downloading: "Downloading",
      seeding: "Seeding",
      reading: "Reading File List",
      ready: "Ready",
      stopped: "Paused",
      needsAttention: "Needs Attention",
      finished: "Finished",
    },
    /** The toolbar's sorts (`TorrentSort`). */
    sorts: {
      added: "Date Added",
      name: "Name",
      size: "Size",
      progress: "Progress",
      downloadSpeed: "Download Speed",
      uploadSpeed: "Upload Speed",
      ratio: "Ratio",
      seeds: "Seeds",
      peers: "Peers",
      timeLeft: "Time Left",
      finished: "Date Finished",
    },
    showDetails: "Show Details",
    /** Opens the files picker on a torrent that started, showing how much of each file is downloaded (Pick Files ticks
     * them, before it starts). */
    showFiles: "Show Files",
    preview: "Preview",
    openFile: "Open File",
    showInFolder: "Show in Folder",
    /** The files picker (TorrentFilesPicker.tsx): a torrent's files to tick before it starts, in full page or a card over
     * the list. */
    filesPicker: {
      /** Closes it: the ticks are saved as they change. */
      done: "Done",
      /** − and + in Gallery, which make the files' cards smaller or larger (a listing's picker says Pictures). */
      sizes: { size: "Card Size", smaller: "Smaller Cards", larger: "Larger Cards" },
    },
    /** The details panel. */
    details: {
      /** Its summary of what the torrent holds, which Pick Files or Show Files opens in full. */
      contents: "Contents",
      /** "24 files", or "12 of 24 files" while some are left out. */
      contentsFiles: (picked: number, total: number) =>
        picked === total
          ? `${total.toLocaleString()} ${total === 1 ? "file" : "files"}`
          : `${picked.toLocaleString()} of ${total.toLocaleString()} files`,
      /** The size of the files picked, then of all of them while some are left out: once when both read the same, as
       * when only a small file is left out ("66.0 MB", not "66.0 MB of 66.0 MB"). */
      contentsSize: (picked: string, total: string | null) =>
        total === null || total === picked ? picked : `${picked} of ${total}`,
      folders: (count: number) => `${count.toLocaleString()} ${count === 1 ? "folder" : "folders"}`,
      folder: "Folder",
      hashes: "Info Hashes",
      v1Hash: "v1",
      v2Hash: "v2",
      peers: "Peers",
      trackers: "Trackers",
      noPeers: "No peer connected.",
      noTrackers: "No trackers: peers come from the DHT alone.",
      /** No trackers while Settings → Torrents has the DHT off. */
      noTrackersWithoutDht: "No trackers, and the DHT is off: only peers on your network can be found.",
      /** A file's progress: "45%", or why there's none. */
      percent: (percent: number) => `${percent}%`,
      notPicked: "Left Out",
      notKnown: "—",
      /** A peer: its program, its speeds and how much of the torrent it has. */
      peerProgress: (percent: number) => `has ${percent}%`,
      /** A tracker's last answer. */
      trackerNotYet: "Not asked yet",
      trackerWorking: (peers: number) => `Working, ${peers.toLocaleString()} ${peers === 1 ? "peer" : "peers"}`,
      trackerRefused: (message: string) => `Refused: ${message}`,
      trackerUnreachable: (message: string) => `Unreachable: ${message}`,
    },
    /** Start pressed while its file list is read. */
    startsWhenRead: "Starts once its file list is read",
    /** Auto-start torrent held because Settings → Torrents → Torrent Folder isn't chosen yet. */
    startsWhenRootChosen: "Starts automatically once you choose a Torrent Folder above.",
    /** Tooltip on disabled Start / Start All controls while Torrent Folder isn't chosen yet. */
    startNeedsRoot: "Choose a Torrent Folder above to start",
    /** Its files changed since it last ran (a file gone, or of another size): the engine's words are the detail. */
    filesChanged: "Its files changed since it last ran, so they were checked again.",
    /** Held back by the title bar's Pause button, by state. */
    paused: {
      waiting: "Torrent downloads are paused. This one goes on once you resume them with the Pause button at the top.",
      gettingFileList:
        "Torrent downloads are paused. Its file list is read once you resume them with the Pause button at the top.",
      seeding: "Seeding is paused. It seeds again once you resume seeding with the Pause button at the top.",
    },
    /** What a started torrent is doing, first on its line. */
    stages: {
      waiting: "Waiting",
      checking: "Checking Files",
      unpacking: "Unpacking",
      downloading: "Downloading",
      /** Downloading slower than Settings → Torrents → Health Colors' speed, for as long as it says. */
      slow: "Slow",
      stalled: "Stalled",
      /** No peer connected, for as long as Health Colors says. */
      noPeers: "No Peers",
      stopped: "Paused",
      seeding: "Seeding",
      /** Seeding, held back by the title bar's Pause button. */
      seedingPaused: "Seeding Paused",
      finished: "Finished",
      /** Its files moving into its folder: complete in Unfinished Torrents, or its folder changed. */
      moving: "Moving",
    },
    /** A started torrent's stats, each in its own slot on its row; the names are the slots' hover text. */
    slots: {
      progress: "Progress",
      size: "Size",
      downloadSpeed: "Download Speed",
      uploadSpeed: "Upload Speed",
      /** The peers with the whole torrent, of those connected. */
      seedsOfPeers: (seeds: number, peers: number) => `${seeds.toLocaleString()} / ${peers.toLocaleString()}`,
      seedsOfPeersName: "Seeds / Peers",
      peerCount: (count: number) => `${count.toLocaleString()} ${count === 1 ? "peer" : "peers"}`,
      peersName: "Peers",
      ratio: "Ratio",
      /** While it seeds toward a ratio: "0.62 of 1.00". */
      ofGoal: (ratio: string, goal: string) => `${ratio} of ${goal}`,
      timeLeft: "Time Left",
      /** While nothing comes. */
      noTimeLeft: "∞",
      percent: (percent: number) => `${percent}%`,
    },
    /** The switch at the view's top right: how each torrent shows (`TorrentLayout`), with what each is as its hover
     * text. */
    layouts: {
      label: "Layout",
      slots: "Slots",
      rings: "Rings",
      compact: "Compact",
      slotsHint: "A tile in its health's color, and each stat in a slot of its own under its name.",
      ringsHint: "A progress ring in its health's color, and its stats as chips.",
      compactHint: "One line per torrent, under the columns' names.",
    },
    /** Compact's columns. */
    columns: {
      name: "Name",
      status: "Status",
      size: "Size",
      down: "Down",
      up: "Up",
      peers: "Seeds / Peers",
      ratio: "Ratio",
      timeLeft: "Time Left",
    },
    /** Rings, after its name: how many files it holds. */
    fileCount: (count: number) => `${count.toLocaleString()} ${count === 1 ? "file" : "files"}`,
    /** Unstarted multi-file torrent with some files left out: how many are picked. */
    pickedFileCount: (picked: number, total: number) =>
      `${picked.toLocaleString()} of ${total.toLocaleString()} files`,
    /** A downloading torrent's bar, drawn from its pieces: its hover text. */
    pieces: "Its pieces: downloaded, missing, and in red those no peer connected has",
    /** Rings, as a chip: the time left. */
    timeLeftChip: (time: string) => `${time} left`,
    /** While its files move into its folder: where. */
    movingTo: (folder: string) => `to ${folder}`,
    /** Hover destination line 2 while downloading apart before moving into the final folder. */
    movesTo: (folder: string) => `Moves to ${folder}`,
    /** How far a torrent's files picked are downloaded: "1.2 GB of 2.9 GB". */
    progress: (done: string, wanted: string) => `${done} of ${wanted}`,
    /** Compact row downloading progress: "3.1 / 5.0 GB" or "512.0 MB / 5.0 GB". */
    compactProgress: (done: string, wanted: string) => `${done} / ${wanted}`,
    downloadSpeed: (speed: string) => `↓ ${speed}`,
    uploadSpeed: (speed: string) => `↑ ${speed}`,
    /** While it seeds until it's stopped, after its stats. */
    untilStopped: "until stopped",
    /** Why a torrent needs attention (`TorrentError`). */
    problems: {
      noPeers: (minutes: number) =>
        `No peers found. Nobody sharing this torrent answered within ${minutes} minutes: try again later.`,
      /** After `noPeers`, when the DHT was off (Settings → Torrents). */
      withoutDht: "The DHT is off, so only its trackers and peers on your network were asked.",
      notATorrentFile: "This file isn't a torrent.",
      notAMagnet: "This isn't a magnet link.",
      engine: "Couldn't read this torrent's file list. Try again.",
      cancelled: "Reading its file list stopped.",
      /** A tracker refused the torrent, by its address; its own words are the detail. */
      trackerRefused: (tracker: string) => `${tracker} refuses this torrent for now, and no peer comes from anywhere else. Tsundoku keeps trying.`,
      download: "Its download stopped on an error. Try again once it's dealt with.",
      filesNotDeleted: "Some of its files couldn't be deleted. Close any app using them, then delete them yourself.",
      /** Some of a finished torrent's files went, or changed size (one kept by a version before 0.2.170, which leaves for
       * History at launch); which are the detail. */
      filesMissing: "Some of its files are missing or changed since it finished.",
      /** Some of what it downloaded went before it was complete; which files are the detail. */
      filesGone: (folder: string) =>
        `Some of what it downloaded is no longer in ${folder}. Locate Files… if it moved, or Try Again to download what's missing.`,
      /** Open File or Show in Folder found none of its files, for one that isn't Files Missing for it; where they were is the detail. */
      filesNotThere: "Its files aren't there anymore.",
      /** Its files were gone, so it left Torrents; the action that found them gone says nothing more. */
      leftForHistory: "Its files are gone, so it's in History now.",
      /** Locate Files… didn't find them in the folder picked; the first file missing is the detail. */
      notLocated: (folder: string) => `Its files aren't in ${folder}.`,
      nameTaken: (path: string) => `${path} is there already, so its files didn't move.`,
      invalidName: (detail: string) => `Invalid name: ${detail}.`,
      renameFailed: "Couldn't rename the torrent's files.",
      insideItself: (folder: string) => `${folder} is inside its own folder, so its files can't move there.`,
      /** Its files are complete, but couldn't all move into its folder; what failed is the detail. */
      moveFailed: (folder: string) =>
        `Its files are complete, but couldn't all move to ${folder}. Close any app using them, or make room, then try again.`,
    },
  },
  queue: {
    emptyTitle: "Nothing in Downloads",
    emptyBody: "Add a link to a video, a post of images or a shared file, and it downloads here.",
    clearFinished: "Clear Finished",
    pauseAll: "Pause All",
    resumeAll: "Resume All",
    retryFailed: "Retry Failed",
    moreActions: "More Actions",
    downloadNext: "Download Next",
    changeFolder: "Change Folder…",
    usualFolder: "Use the Usual Folder",
    changeFolderTitle: "Choose Where This Download Goes",
    changeFolderStoppedTitle: "Start Over in Another Folder?",
    changeFolderStoppedMessage: "What's downloaded so far is in the current folder, so the download starts over.",
    changeFolderConfirm: "Start Over",
    stages: {
      waiting: "Waiting",
      starting: "Starting",
      downloadingVideo: "Downloading Video",
      downloadingAudio: "Downloading Audio",
      downloading: "Downloading",
      merging: "Merging",
      converting: "Converting",
      embedding: "Embedding",
      processing: "Processing",
      finishing: "Finishing",
      countdown: "Counting Down",
      unpacking: "Unpacking",
      done: "Done",
      stopped: "Paused",
      failed: "Failed",
    },
    /** Pause: a running download keeps its partial files, and Resume goes on from there; a waiting one is held. */
    pause: "Pause",
    resume: "Resume",
    downloadAgain: "Download Again",
    cancel: "Cancel",
    retry: "Retry",
    tryNow: "Try Now",
    openCheck: "Open Check",
    enterPassword: "Enter Password",
    openLog: "Open Log",
    showLog: "Show Log",
    hideLog: "Hide Log",
    log: {
      loading: "Reading the log…",
      empty: "Nothing written yet.",
      cut: "The log is long: this is its end.",
      copy: "Copy Log",
      openInEditor: "Open in Editor",
    },
    copyDetails: "Copy Details",
    detailsCopied: "Copied",
    openFile: "Open File",
    showInFolder: "Show in Folder",
    progress: (downloaded: string, total: string) => `${downloaded} of ${total}`,
    filesProgress: (done: number, total: number) => `${done} of ${total} files`,
    timeLeft: (time: string) => `${time} left`,
    count: (count: number) => `${count} ${count === 1 ? "download" : "downloads"}`,
    cleared: (count: number) => `Cleared ${count} finished ${count === 1 ? "download" : "downloads"}`,
    removeFinished: "Remove from Downloads",
    removed: (title: string) => `Removed “${title}” from Downloads`,
    groups: {
      running: "Downloading",
      waiting: "Waiting",
      stopped: "Paused",
      failed: "Failed",
      done: "Done",
    },
    /** Downloads as pictures, in Masonry or Gallery (QueueTiles). */
    /** The heading over the downloads picked together from one channel, playlist or account (QueueSourceGroup). */
    source: {
      done: (done: number, total: number) => `${done} of ${total} done`,
      allDone: (count: number) => `${count} done`,
      states: {
        running: (count: number) => `${count} downloading`,
        waiting: (count: number) => `${count} waiting`,
        stopped: (count: number) => `${count} paused`,
        failed: (count: number) => `${count} failed`,
      },
      progress: (name: string) => `Downloading from ${name}`,
      pauseAll: (name: string) => `Pause All from ${name}`,
      resumeAll: (name: string) => `Resume All from ${name}`,
      retryFailed: (name: string) => `Retry Failed from ${name}`,
      cancelAll: (name: string) => `Cancel All from ${name}`,
      clearFinished: (name: string) => `Clear Finished from ${name}`,
    },
    /** A group heading's actions, and a source heading's right-click menu, on the downloads each fits
     * (queueBatches.ts): the menu's items, and the tooltips of the obvious ones' icons after a group's heading. */
    batches: {
      pause: (count: number) => `Pause ${counted(count, "Download", "Downloads")}`,
      resume: (count: number) => `Resume ${counted(count, "Download", "Downloads")}`,
      retry: (count: number) => `Retry ${counted(count, "Download", "Downloads")}`,
      copyLinks: (count: number) => `Copy ${counted(count, "Link", "Links")}`,
      clear: (count: number) => `Clear ${counted(count, "Finished Download", "Finished Downloads")}`,
      cancel: (count: number) => `Cancel ${counted(count, "Download", "Downloads")}`,
      confirmCancel: (count: number) =>
        `Click again to cancel ${count.toLocaleString()} ${count === 1 ? "download" : "downloads"}`,
    },
    /** Why a waiting download, or a link waiting in Pending, doesn't start yet. */
    holds: {
      slowDown: (site: string, time: string) => `${site} asked to slow down. Continuing at ${time}.`,
      hourlyLimit: (site: string, limit: number, time: string) =>
        `${limit} ${site} ${limit === 1 ? "file" : "files"} in the past hour, the limit set in Settings. Continuing at ${time}.`,
      retry: (attempt: number, attempts: number, time: string) =>
        `The connection dropped. Trying again at ${time} (${attempt} of ${attempts}).`,
      limitReached: (site: string, time: string) => `${site}'s download limit is used up. Continuing at ${time}.`,
      notEnoughRoom: (drive: string, free: string, needed: string) =>
        `${drive} has ${free} free, and this needs ${needed}. It starts by itself once there's room.`,
      notEnoughRoomBeside: (drive: string, free: string, needed: string, others: string) =>
        `${drive} has ${free} free, and this needs ${needed} besides the ${others} the downloads running there still need. It starts by itself once there's room.`,
      browserCheck: (site: string, files: number) =>
        files > 1
          ? `${site} wants to check you're a person before ${files} of these files. They wait here until you open the check and start each one's download on ${site}'s page.`
          : `${site} wants to check you're a person before this download. It waits here until you open the check and start the download on ${site}'s page.`,
      windowDownload: (site: string) =>
        `Downloading in ${site}'s check window, which saves the file itself. Pausing stops that download, so Resume starts it over.`,
      pixivWarning:
        "Pixiv warned your account about downloading too much. This download waits until you go on, from the notice at the top.",
      paused: "Downloads are paused. This one starts once you resume them with the Pause button at the top.",
      needsPassword: (wrong: boolean, tried: number) =>
        wrong
          ? "The password didn't open this download. It waits here until you enter the right one."
          : tried === 0
            ? "This download needs a password. It waits here until you enter it."
            : `This download needs a password, and ${
                tried === 1 ? "the one Tsundoku tried didn't open it" : `none of the ${tried} Tsundoku tried opened it`
              }. It waits here until you enter it.`,
    },
    closeTitle: "Downloads Are Running",
    closeMessage: (count: number) =>
      `${count === 1 ? "A download is" : `${count} downloads are`} still running. Close Tsundoku anyway? Next time, ${
        count === 1 ? "it" : "they"
      } can continue where ${count === 1 ? "it" : "they"} left off.`,
    closeConfirm: "Close",
    errors: {
      folder: "Couldn't create the download folder.",
      noFile: "The download finished without saying which file it made.",
      alreadyQueued: "This is already in Downloads.",
      notFound: "This download isn't in Downloads anymore.",
      wrongState: "That can't be done to this download right now.",
      damaged: (file: string) => `${file} arrived damaged and was deleted. Retry to download it again.`,
      windowDownloadStopped: (site: string) =>
        `The download in ${site}'s check window stopped before the file arrived. Retry to open the check again.`,
      storage: "Couldn't save Downloads or the history.",
      logMissing: "This download has no log yet.",
      invalidRateLimit:
        "Use a number of bytes per second, with K, M or G after it if you like, such as 500K, 2M or 1G.",
      invalidTorrentSetting: "Settings → Torrents can't take that value.",
      torrentRootNotChosen: "Choose a Torrent Folder above (or in Settings → Torrents) before starting a torrent.",
      nothingPicked: "Tick at least one file to download it.",
      pickedFilesGone:
        "The files picked are no longer in the shared folder: they were moved, renamed or deleted. Paste the link again to pick from what it holds now.",
      directLinkExpired: (site: string) =>
        `${site}'s download link expired before Tsundoku could start it. Open the page you got it from to start a fresh download.`,
      relinkInvalidUrl: "The replacement link must start with http:// or https://.",
      relinkInvalidHeader: (detail: string) => `Invalid request header: ${detail}.`,
      relinkUnsupported: "This download doesn't support updating its link while keeping partial progress.",
      relinkSizeUnknown:
        "Couldn't verify the file's exact size, so your partial file was left untouched.",
      relinkSizeMismatch: (expected: string, actual: string) =>
        `File size doesn't match (${actual} instead of ${expected}). Your partial file was left untouched.`,
      relinkRangeUnsupported:
        "That server doesn't support resuming from partial files. Your partial file was left untouched.",
      relinkNotSingleFile:
        "The replacement link doesn't point to a single file. Your partial file was left untouched.",
      relinkNotAFile:
        "That link returned a web page instead of the file. Your partial file was left untouched.",
      relinkHttpStatus: (status: number) =>
        `The replacement link refused the request (HTTP ${status}). Your partial file was left untouched.`,
      shortcutTaken: (keys: string) => `Another app already uses ${keys}. Pick another shortcut.`,
      invalidName: (detail: string) => `Invalid name: ${detail}.`,
      nameTaken: (path: string) => `${path} already exists.`,
      unpack: {
        needsPassword: (archive: string) =>
          `${archive} has a password. Enter it here: it's unpacked without downloading again.`,
        wrongPassword: (archive: string, tried: number) =>
          `${
            tried === 1 ? "The password Tsundoku tried doesn't open" : `None of the ${tried} passwords Tsundoku tried opens`
          } ${archive}. Enter the right one here: it's unpacked without downloading again.`,
        missingPart: (archive: string, part: string) =>
          `${archive} goes on in ${part}, which isn't in its folder. Once it is, Retry unpacks it without downloading again.`,
        damaged: (archive: string) => `${archive} is damaged, so it can't be unpacked. It's kept as it is.`,
        unsupported: (archive: string) => `Tsundoku can't unpack ${archive}. It's kept as it is.`,
        noRoom: (archive: string, drive: string, needed: string, free: string) =>
          `${archive} holds ${needed}, and ${drive} has ${free} free. Make room, then Retry: it's unpacked without downloading again.`,
        write: (archive: string) => `Couldn't write what ${archive} holds. Retry unpacks it without downloading again.`,
      },
    },
    relink: {
      menuLabel: "Update Download Link…",
      action: "Update Download Link…",
      title: "Update Download Link",
      urlLabel: "New Download Link",
      urlPlaceholder: "https://…",
      paste: "Paste",
      headersToggle: "Request Headers & Cookies (Optional)",
      headersNote: "Kept in memory only — never saved to disk or written to logs.",
      cookieLabel: "Cookie",
      cookiePlaceholder: "session=…",
      refererLabel: "Referer",
      refererPlaceholder: "https://…",
      extraHeadersLabel: "Additional Headers",
      extraHeadersPlaceholder: "Authorization: Bearer …\nUser-Agent: …",
      extraHeadersHint: "One Header-Name: value per line.",
      submit: "Verify & Resume",
      submitting: "Verifying & Resuming…",
      resumeFrom: (downloaded: string, total: string) =>
        `Resumes from ${downloaded} of ${total} already on disk.`,
      expectedSize: (total: string) =>
        `Replacement link must support resuming and match ${total} exactly.`,
      sizeUnknownHint: "Replacement link must support resuming and match the file's exact size.",
      validation: {
        emptyUrl: "Paste or enter the replacement download link.",
        invalidUrl: "The replacement link must start with http:// or https://.",
        invalidHeader: (line: number) => `Line ${line} must use Header-Name: value format.`,
        reservedHeader: (line: number, name: string) => `Line ${line} uses reserved header (${name}).`,
      },
    },
    fixes: {
      updateYtDlp: "Update yt-dlp",
      updateGalleryDl: "Update gallery-dl",
      setUpImages: "Set Up Image Downloads",
      installed: "Done. Try again.",
      tryNightly: "Try Nightly",
      setUpCookies: "Set Up Cookies",
      tryAgain: "Try Again",
      cookieSettings: "Cookie Settings",
      signInToPixiv: "Sign In to Pixiv",
      openSourcePage: "Open Source Page",
      signInToFanbox: "Sign In to Fanbox",
      signInToSite: (site: string) => `Sign In to ${site}`,
      saveSignIn: "Save Sign-In",
      cancelSignIn: "Cancel",
      siteSignInWaiting: (site: string) => `Finish signing in inside ${site}'s window, then click Save Sign-In.`,
      siteSignInCaptured: (count: number) =>
        `Window closed (${count.toLocaleString()} cookies captured). Click Save Sign-In to keep them.`,
      siteSignInShowWindow: "Show Window",
      siteSignInSettings: "Sign-In Settings",
      signInSettings: "Sign-In Settings",
      signInFailed: "The sign-in didn't work. Try again, or look at Settings → Sign-Ins.",
      updated: (version: string | null) =>
        version === null ? "yt-dlp is updated. Try again." : `yt-dlp is now version ${version}. Try again.`,
      passwordSettings: "Password Settings",
      /** Under an archive's password field: what becomes of the password typed, by Save Past Passwords. */
      archivePasswordKept: "Once it opens the archive, it's kept for the next ones: Save Past Passwords is on.",
      archivePasswordNotKept:
        "It's used for this download only. To have it tried on the next archives too, add it to your passwords in Settings, or turn on Save Past Passwords there.",
    },
  },
  history: {
    emptyTitle: "No Downloads Yet",
    emptyBody: "Everything you download is listed here, so you never download the same thing twice.",
    noMatchesTitle: "No Matches",
    noMatchesBody: "No download matches this search and these filters.",
    searchPlaceholder: "Search Titles, Uploaders, Links, Files, or Sites",
    allSites: "All Sites",
    allPresets: "All Presets",
    /** The filter of a watched source's items, which Show Downloads in History on its card picks. */
    allSources: "All Followed Sources",
    sortBy: "Sort By",
    sorts: {
      downloaded: "Date Downloaded",
      title: "Title",
      uploader: "Uploader",
      site: "Site",
      duration: "Length",
      size: "Size",
      preset: "Preset",
    },
    ascending: "Ascending",
    descending: "Descending",
    itemCount: (count: number) => (count === 1 ? "1 item" : `${count} items`),
    /** What the items listed take on the disk, after their count. */
    sizeOnDisk: (size: string) => `${size} on disk`,
    sizeOnDiskAndTotal: (onDisk: string, total: string) => `${onDisk} on disk · ${total} total`,
    noFilesOnDisk: "no files left on disk",
    noFilesOnDiskAndTotal: (total: string) => `No files on disk · ${total} total`,
    insights: "Insights",
    openStorageInsights: "Open Storage Insights",
    storageInsightsTitle: "Storage Insights",
    storageInsightsAllScope: "Across all downloads in History. Click a row to filter.",
    storageInsightsFilteredScope: "Scoped to the active History filters. Click a row to filter.",
    bySite: "By Site",
    byFolder: "By Folder",
    onDiskLabel: "On Disk",
    totalDownloadedLabel: "Total Downloaded",
    insightsLoading: "Calculating storage breakdown…",
    insightsEmpty: "No downloads match the active filters.",
    insightsMissingCount: (count: number, size: string) =>
      `${count === 1 ? "1 missing file" : `${count} missing files`} (${size})`,
    clearFolderFilter: "Clear Folder Filter",
    /** What Tsundoku keeps for the whole history in its data folder. */
    ownData: (size: string) => `Tsundoku's own data: ${size}`,
    ownDataHint: (parts: {
      database: string
      thumbnails: string
      thumbnailCount: number
      logs: string
      logCount: number
      archive: string
    }) =>
      `For the whole history: its database (${parts.database}), ` +
      `${parts.thumbnailCount === 1 ? "1 kept thumbnail" : `${parts.thumbnailCount} kept thumbnails`} (${parts.thumbnails}), ` +
      `${parts.logCount === 1 ? "1 download log" : `${parts.logCount} download logs`}, kept 30 days (${parts.logs}), ` +
      `and yt-dlp's archive (${parts.archive}). The tools and settings aren't counted.`,
    sizeOnDiskHint: ({
      files,
      missing,
      onDisk,
      missingSize,
      total,
    }: {
      files: number
      missing: number
      onDisk: string
      missingSize: string
      total: string
    }) => {
      if (missing === 0) {
        return files === 0
          ? "None of the files their downloads made is where it was saved anymore."
          : `${files === 1 ? "1 file" : `${files} files`} (${onDisk}) from every download of these items, still where they were saved. Click to open Storage Insights.`
      }
      if (files === 0) {
        return `0 files on disk · ${missing} ${missing === 1 ? "missing file" : "missing files"} (${missingSize} recorded, ${total} total downloaded). Click to open Storage Insights.`
      }
      return `${files === 1 ? "1 file" : `${files} files`} on disk (${onDisk}) · ${missing} ${missing === 1 ? "missing file" : "missing files"} (${missingSize} recorded) · ${total} total downloaded. Click to open Storage Insights.`
    },
    downloadCount: (count: number) => `${count} Downloads`,
    fileCount: (count: number) => `${count} Files`,
    fileMissing: "File Missing",
    openFile: "Open File",
    showInFolder: "Show in Folder",
    moreActions: "More Actions",
    downloadAgain: "Download Again",
    forget: "Forget",
    confirmForgetOne: "Click again to forget",
    allKinds: "All Kinds",
    kinds: {
      video: "Videos",
      audio: "Audio",
      post: "Posts",
      file: "Shared Files",
      torrent: "Torrents",
    },
    origins: {
      label: "Origin",
      all: "All",
      tsundoku: "Tsundoku",
      browser: "Browser",
      torrent: "Torrents",
    },
    filtersButton: "Filters",
    clearFilters: "Clear Filters",
    removeFilter: (label: string) => `Remove ${label} Filter`,
    filterLabels: {
      site: "Site",
      preset: "Preset",
      kind: "Kind",
      source: "Source",
      downloaded: "Downloaded",
      files: "Files",
      folder: "Folder",
    },
    dateRanges: {
      any: "Any Time",
      today: "Today",
      week: "Last 7 Days",
      month: "Last 30 Days",
      thisYear: "This Year",
      year: "Past Year",
      custom: "Custom Range",
    },
    datePicker: {
      label: "Date Range",
      presets: "Quick Ranges",
      custom: "Custom Range",
      from: "From",
      to: "To",
      previousMonth: "Previous Month",
      nextMonth: "Next Month",
      reset: "Reset",
      fromDate: (d: string) => `From ${d}`,
      untilDate: (d: string) => `Until ${d}`,
      weekdays: ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"] as const,
    },
    dateRange: "Downloaded",
    dateFrom: "From",
    dateTo: "To",
    fileStates: {
      label: "File State",
      any: "All",
      present: "On Disk",
      missing: "Missing",
    },
    selectAll: "Select All",
    select: "Select",
    selectedCount: (count: number) => `${count} selected`,
    forgetSelected: "Forget Selected",
    moveFiles: "Move Files…",
    /** Locate Files…: the folder an item's missing files are in now, picked in Windows' dialog; History follows them. */
    locateFiles: "Locate Files…",
    locateFilesTitle: "Where Are Its Files Now?",
    locatedFiles: "Found its files. History now points to where they are.",
    moveSelected: "Move Selected…",
    moveFilesTitle: (count: number) => (count === 1 ? "Move the Files To" : `Move the Files of ${count} Items To`),
    movedFiles: (moved: number, missing: number) =>
      (moved === 0 ? "No file was left to move." : `Moved ${moved} ${moved === 1 ? "file" : "files"}.`) +
      (missing === 0 ? "" : ` ${missing} ${missing === 1 ? "was" : "were"} missing already.`),
    moveFailed: (count: number) => `${count} ${count === 1 ? "file" : "files"} couldn't be moved.`,
    moveFailure: (path: string, reason: string) => `${path}: ${reason}`,
    showSelectedInFolder: "Show Selected in Folder",
    export: {
      label: "Export",
      selectedLabel: (count: number) => `Export Selected (${count.toLocaleString()})`,
      copyLinks: "Copy Links",
      exportTxt: "Export URLs (.txt)…",
      exportCsv: "Export CSV (.csv)…",
      saveTxtTitle: "Export History URLs",
      saveCsvTitle: "Export History CSV",
      txtFilter: "Text File",
      csvFilter: "CSV File",
      exportedItems: (count: number) => (count === 1 ? "Exported 1 item" : `Exported ${count.toLocaleString()} items`),
      nothingToExport: "No links to export.",
    },
    batch: {
      menu: (count: number) => `Actions for ${counted(count, "Item", "Items")}`,
      showInFolder: (count: number) => `Show ${counted(count, "Item", "Items")} in Folder`,
      copyLinks: (count: number) => `Copy ${counted(count, "Link", "Links")}`,
      moveFiles: (count: number) => `Move Files for ${counted(count, "Item", "Items")}…`,
      forget: (count: number) => `Forget ${counted(count, "Item", "Items")}`,
    },
    confirmForgetMany: (count: number) =>
      `Click again to forget ${count.toLocaleString()} ${count === 1 ? "item" : "items"}`,
    openFoldersTitle: (count: number) => `Open ${count} Folders?`,
    openFoldersMessage: (count: number) =>
      `The selected downloads are in ${count} folders, and each opens in a File Explorer window of its own.`,
    openFolders: "Open Folders",
    noFilesLeft: "None of the selected downloads' files is where it was saved anymore.",
    errors: {
      database: "Couldn't read the history.",
      newerVersion: "The history was saved by a newer version of Tsundoku. Update Tsundoku to open it.",
      notFound: "This download isn't in the history anymore.",
      fileMissing: "The file isn't where it was saved anymore.",
      archive: "Couldn't update yt-dlp's download archive.",
      openFailed: "Windows couldn't open it.",
      invalidName: (detail: string) => `Invalid name: ${detail}.`,
      nameTaken: (path: string) => `${path} already exists.`,
      renameFailed: "Couldn't rename the file or folder on disk.",
      /** Locate Files… didn't find them in the folder picked. */
      notLocated: (folder: string) => `Its files aren't in ${folder}.`,
      exportFailed: "Couldn't write the export file.",
    },
  },
  /** The Pending, Downloads and History views' items as pictures (Masonry and Gallery: `ItemTiles`). */
  tiles: {
    hint: "Right-click for its actions, or click for its details.",
    openHint: "Double-click to open it.",
    menu: (title: string) => `Actions for ${title}`,
    /** In the menu of several ticked items, the submenu with the right-clicked one's own actions. */
    thisItem: "This Item",
    showDetails: "Show Details",
    hideDetails: "Hide Details",
    /** The panel along the bottom of the view that shows a clicked picture's row, as screen readers name it. */
    details: "Details",
  },
  /** The Pending, Downloads and History views' grouping and sorting. */
  lists: {
    groupBy: "Group By",
    groups: {
      none: "None",
      site: "Site",
      destination: "Folder",
      rule: "Rule",
      uploader: "Uploader",
      month: "Month",
      tracker: "Tracker",
    },
    /** The history's videos without an uploader, grouped by uploader. */
    noUploader: "No Uploader",
    /** The torrents found through the DHT alone, grouped by tracker. */
    noTracker: "No Tracker",
    byStatus: "Status",
    byStatusHint: "Group by where each one stands first",
    ruleGroup: (rule: string, folder: string) => `${rule} · ${folder}`,
    presetFolderGroup: (folder: string) => `Preset's Folder · ${folder}`,
    downloadFolderGroup: (folder: string) => `Download Folder · ${folder}`,
    /** The download folder's group in the sidebar, without its path. */
    downloadFolderChapter: "Download Folder",
    chosenFolderGroup: (folder: string) => `Picked Folder · ${folder}`,
    packageGroup: (name: string, folder: string) => `Package: ${name} · ${folder}`,
    /** Downloads added by a rule deleted since. */
    deletedRuleGroup: "Deleted Rule",
    /** Downloads added before Tsundoku kept which rule gave their folder, when the rules give them another now. */
    unknownRuleGroup: (folder: string) => `Unknown Rule · ${folder}`,
    collapse: (group: string) => `Collapse ${group}`,
    expand: (group: string) => `Expand ${group}`,
    selectGroup: (group: string) => `Select Everything in ${group}`,
    /** A heading's right-click menu, as screen readers name it. */
    groupActions: (group: string) => `Actions for ${group}`,
    sortBy: "Sort By",
    sorts: {
      added: "Date Added",
      title: "Title",
      uploader: "Uploader",
      site: "Site",
    },
    ascending: "Ascending",
    descending: "Descending",
  },
  pixivWarning: {
    title: "Pixiv Warned Your Account",
    body: (sent: string) =>
      `Pixiv sent your account a warning about downloading too much (${sent}). Pixiv may lock or delete an account it has to warn again, so Tsundoku paused every Pixiv download and check, and asks Pixiv nothing until you go on. Read the warning first, and consider slowing Pixiv down.`,
    openMessages: "Open Pixiv's Messages",
    pacing: "Pacing Settings",
    goOn: "Go On",
    goOnFailed: "Couldn't go on.",
  },
  appUpdate: {
    available: (version: string) => `Tsundoku ${version} is available.`,
    viewUpdate: "View Update",
    install: "Install and Restart",
    later: "Later",
    downloading: (received: string, total: string | null) =>
      total === null ? `Downloading the update… ${received}` : `Downloading the update… ${received} of ${total}`,
    failed: "Couldn't install the update.",
    check: "Check for Updates",
    upToDate: "Tsundoku is up to date.",
    checkFailed: "Couldn't check for updates.",
    restartWhileRunningTitle: "Downloads Are Running",
    restartWhileRunningMessage: (count: number) =>
      count === 1
        ? "A download is still running. Install the update and restart Tsundoku anyway? Next time, it can continue where it left off."
        : `${count} downloads are still running. Install the update and restart Tsundoku anyway? Next time, they can continue where they left off.`,
    whatsNew: "What's New",
    releaseNotes: "Release Notes",
    sourceLabel: "GitHub Releases",
  },
  /** What waits for a browser to be open, whose sign-in only it can give. */
  waitingForBrowser: {
    badge: (browser: string) => `Waiting for ${browser}`,
    open: {
      download: (browser: string) => `Open ${browser} to continue this download: it uses your sign-in there.`,
      link: (browser: string) => `Open ${browser} to read this link: it uses your sign-in there.`,
      check: (browser: string) => `Open ${browser} to check this source: it uses your sign-in there.`,
    },
    setUp: {
      download: (browser: string) =>
        `Set up Tsundoku's extension in ${browser} to continue this download: it uses your sign-in there.`,
      link: (browser: string) =>
        `Set up Tsundoku's extension in ${browser} to read this link: it uses your sign-in there.`,
      check: (browser: string) =>
        `Set up Tsundoku's extension in ${browser} to check this source: it uses your sign-in there.`,
    },
    anyBrowser: "Open the browser this download came from to continue it: it uses your sign-in there.",
    openAction: (browser: string) => `Open ${browser}`,
    setUpAction: (browser: string) => `Set Up ${browser}`,
    openFailed: (browser: string) => `Couldn't open ${browser}. Open it yourself.`,
  },
  extensionUpdate: {
    available: (shipped: string) => `Browser extension ${shipped} is available.`,
    detail: (installed: string, shipped: string) =>
      `Installed ${installed} → ${shipped}. Install the updated file in your browser.`,
    showFile: "Show Extension File",
    browserSettings: "Browser Settings",
    later: "Later",
    tabTooltip: "Browser extension update available",
  },
  /** The What's New dialog (post-update, changelog history, and Settings → Info → About controls). */
  whatsNew: {
    open: "What's New",
    autoOpen: "Show What's New After Updating",
    autoOpenHint: "When off, shows a quiet toast instead of opening the modal.",
    unseenTooltip: "New release notes available",
    fallbackToast: (version: string, previous: string | null) =>
      previous
        ? `Updated to v${version} — see what changed since v${previous}.`
        : `Updated to v${version} — see what changed.`,
  },
  /** libtorrent's releases, which only dev builds and portable copies built on a PC look for: Settings → About, and a
   * toast once for each newer one. */
  libtorrentRelease: {
    title: "libtorrent",
    hint: "The torrent engine built into Tsundoku. This copy looks for a newer release once a day.",
    newer: (version: string, linked: string) => `libtorrent ${version} is out. This build has ${linked}.`,
    releasePage: "Release Page",
  },
  pending: {
    emptyTitle: "Nothing Pending",
    emptyBody: "Links you send from your browser, copy, or paste or drop several at once wait here until you start them.",
    watchClipboard: "Watch Clipboard",
    watchClipboardHint: "Catch links you copy in any app",
    checkingCopied: (count: number) => (count === 1 ? "Checking a copied link…" : `Checking ${count} copied links…`),
    checkingFiles: (count: number) =>
      count === 1 ? "Checking a link from a file…" : `Checking ${count.toLocaleString()} links from files…`,
    /** Links a page's Click'n'Load button sent, while they're read. */
    checkingPages: (count: number) =>
      count === 1 ? "Checking a link a page sent…" : `Checking ${count.toLocaleString()} links pages sent…`,
    showMore: (count: number) => `Show ${count.toLocaleString()} More`,
    count: (count: number) => `${count} ${count === 1 ? "link" : "links"}`,
    selectAll: "Select All",
    select: "Select",
    videosStartAs: "Videos Start As",
    videosStartAsHint: "For videos no rule picks a preset for, and that have none of their own.",
    defaultPreset: "Default",
    defaultPresetHint: (preset: string) => `Follows Videos Start As: ${preset}.`,
    startAll: "Start All",
    startSelected: "Start Selected",
    removeSelected: "Remove Selected",
    /** Two-step confirmation prompt for bulk remove actions (header button, group heading icon, context menu). */
    confirmRemove: (count: number) =>
      `Click again to remove ${count.toLocaleString()} ${count === 1 ? "link" : "links"}`,
    removed: (count: number) => `Removed ${count} ${count === 1 ? "link" : "links"}`,
    start: "Start",
    downloadAgain: "Download Again",
    remove: "Remove",
    tryAgain: "Try Again",
    preset: "Preset",
    waiting: "Waiting to be read",
    reading: "Reading…",
    startsWhenRead: "Starts once it's read",
    startsWhenUnlocked: "Starts once it's unlocked",
    /** A link that lists several items, under Needs Attention: what it is, by its address, and what to do. */
    toPick: {
      channel: "This is a channel. Pick which of its videos to download.",
      playlist: "This is a playlist. Pick which of its videos to download.",
      account: "This is an account. Pick which of its posts to download.",
      /** Reading it said it lists several items, but its address doesn't say what it is. */
      other: "This link lists several items. Pick which to download.",
    },
    pick: "Pick What to Download",
    pickHint: "Double-click to pick what to download.",
    prefetch: "Pre-Fetch",
    refetch: "Re-Fetch",
    cancelPrefetch: "Cancel Pre-Fetch",
    prefetchQueued: "Queued to pre-fetch.",
    prefetching: "Pre-fetching…",
    prefetchFailed: (message: string) => `Pre-fetch failed: ${message}`,
    loadMoreQueued: "Queued to load more.",
    loadingMore: "Loading more…",
    loadMoreFailed: (message: string) => `Loading more failed: ${message}`,
    cancelLoadingMore: "Cancel Loading",
    inQueue: "Already in Downloads.",
    overwriteTitle: "Download Again?",
    overwriteMessage: (count: number) =>
      count === 1
        ? "One of these was already downloaded with the same preset, so its new file will replace the one made before."
        : `${count} of these were already downloaded with the same preset, so their new files will replace the ones made before.`,
    overwriteConfirm: "Replace",
    groups: {
      /** Channels, playlists and accounts to pick from, above the rest whatever the grouping. */
      needsAttention: "Needs Attention",
      ready: "Ready to Start",
      downloadedBefore: "Downloaded Before",
      notRead: "Not Read Yet",
      needsPassword: "Needs a Password",
      needsAccount: "Needs an Account",
      failed: "Couldn't Be Read",
      /** Read, with nothing in it to download: a post of text only. */
      nothingToDownload: "Nothing to Download",
      inQueue: "In Downloads",
      removedBefore: "Removed Before",
    },
    removedBeforeLabel: "Removed Before",
    /** The heading over the links that don't need attention, while some do and the list isn't grouped. */
    otherLinks: "Other Links",
    /** A group heading's actions, on the links of the group each fits (pendingLinks.ts's `pendingBatches`): the
     * items of its right-click menu, and the tooltips of the obvious ones' icons after it. */
    batches: {
      start: (count: number) => `Start ${counted(count, "Link", "Links")}`,
      downloadAgain: (count: number) => `Download ${counted(count, "Link", "Links")} Again`,
      tryAgain: (count: number) => `Try ${counted(count, "Link", "Links")} Again`,
      prefetch: (count: number) => `Pre-Fetch ${counted(count, "Profile", "Profiles")}`,
      refetch: (count: number) => `Re-Fetch ${counted(count, "Profile", "Profiles")}`,
      cancelPrefetch: (count: number) => `Cancel Pre-Fetch for ${counted(count, "Profile", "Profiles")}`,
      applyRule: (count: number) => `Apply a Rule to ${counted(count, "Link", "Links")}…`,
      matchingRules: (count: number) => `Use the Matching Rules for ${counted(count, "Link", "Links")}`,
      chooseFolder: (count: number) => `Change Folder for ${counted(count, "Link", "Links")}…`,
      usualFolder: (count: number) => `Use the Usual Folder for ${counted(count, "Link", "Links")}`,
      copyLinks: (count: number) => `Copy ${counted(count, "Link", "Links")}`,
      remove: (count: number) => `Remove ${counted(count, "Link", "Links")}`,
    },
    /** The bottom details panel when multiple links are ticked and no single item is opened. */
    batch: {
      selected: (count: number) => `${count.toLocaleString()} ${count === 1 ? "Link" : "Links"} Selected`,
      appliesTo: (eligible: number, total: number) =>
        `Applies to ${eligible.toLocaleString()} of ${total.toLocaleString()} selected`,
      noneEligible: "Rules, folders and presets don't apply to these links.",
      chooseFolderTitle: (count: number) =>
        `Choose Where ${count.toLocaleString()} ${count === 1 ? "Link Goes" : "Links Go"}`,
      presetForVideos: (count: number) =>
        `Preset (${count.toLocaleString()} ${count === 1 ? "Video" : "Videos"})`,
      presetHint: "For the selected videos. Default follows matching rules or Videos Start As.",
      mixedPreset: "Mixed",
      mixedRules: (withRule: number, eligible: number) =>
        `${withRule.toLocaleString()} of ${eligible.toLocaleString()} with a picked rule`,
      mixedFolders: (withFolder: number, eligible: number) =>
        `${withFolder.toLocaleString()} of ${eligible.toLocaleString()} with a custom folder`,
      prefetch: "Pre-Fetch",
      refetch: "Re-Fetch",
      cancelPrefetch: "Cancel Pre-Fetch",
      clearSelection: "Clear Selection",
      menu: (count: number) => `Actions for ${counted(count, "Link", "Links")}`,
    },
    skipRule: {
      menuLabel: "Add to Skip Rule…",
      title: "Add to Skip Rule",
      targetsLabel: "Add To",
      skipClipboard: "Skip from Clipboard",
      leaveBrowser: "Leave to Browser",
      noTargetSelected: "Choose at least one skip rule.",
      patternLabel: "Match Link",
      operatorLabel: "Match Operator",
      valueLabel: "Link Pattern",
      valuePlaceholder: "Part of the link or pattern",
      emptyValue: "Enter a link part or pattern.",
      invalidRegex: "That regular expression isn't valid.",
      chips: {
        host: "Host",
        rootDomain: "Root Domain",
        hostPath: "Host + Path",
        exact: "Exact Link",
      },
      previewMatchesThis: (otherCount: number) =>
        otherCount > 0
          ? `Matches this link and ${otherCount} ${otherCount === 1 ? "other link" : "other links"} in Pending.`
          : "Matches this link.",
      previewDoesNotMatchThis: (otherCount: number) =>
        otherCount > 0
          ? `Doesn't match this link (matches ${otherCount} ${otherCount === 1 ? "other link" : "other links"} in Pending).`
          : "Doesn't match this link.",
      removeThis: "Remove from Pending",
      removeMatching: (count: number) => `Remove All ${count} Matching Links from Pending`,
      save: "Add to Skip Rule",
    },
    drag: {
      links: (count: number) => `${count.toLocaleString()} ${count === 1 ? "link" : "links"}`,
      assignRule: (rule: string) => `Assign Rule: ${rule}`,
      clearRule: "Use Matching Rules",
      assignFolder: (folder: string) => `Move to Folder: ${folder}`,
      assignPackage: (name: string) => `Add to Package: ${name}`,
    },
  },
  /** The preview card's list of a channel's, playlist's or account's items. */
  picker: {
    kinds: { channel: "Channel", playlist: "Playlist", account: "Account" },
    /** What a listing's items are called: posts on an account, videos on YouTube, items elsewhere. */
    nouns: {
      post: ["post", "posts"],
      video: ["video", "videos"],
      item: ["item", "items"],
    },
    /** How many it lists: "Newest 50 videos", "Newest 50 of 8,634 posts", "95 videos". */
    listed: (count: number, noun: readonly [string, string], newestOnly: boolean, total: number | null) => {
      if (!newestOnly) return `${count.toLocaleString()} ${count === 1 ? noun[0] : noun[1]}`
      const all = total !== null && total > count ? ` of ${total.toLocaleString()}` : ""
      return `Newest ${count.toLocaleString()}${all} ${(total ?? count) === 1 ? noun[0] : noun[1]}`
    },
    empty: "There's nothing to download here yet.",
    selectAll: "Select All",
    select: "Select",
    /** Beside Select All: how many items are shown. */
    shownCount: (count: number, noun: readonly [string, string]) =>
      `${count.toLocaleString()} ${count === 1 ? noun[0] : noun[1]}`,
    /** After the count, while Hide Downloaded or the type leaves some out. */
    hidden: (count: number) => `${count.toLocaleString()} hidden`,
    /** The type filter (ItemTypeFilter.tsx), offered while the items are of several types. */
    type: "Type",
    types: { all: "All", images: "Images", videos: "Videos", mixed: "Mixed", files: "Files" },
    /** A type with how many items are of it: "Images (32)". */
    typeCount: (type: string, count: number) => `${type} (${count.toLocaleString()})`,
    typeHints: {
      all: "Shows every type.",
      images: "Shows only posts of images.",
      videos: "Shows only videos, and posts of videos only.",
      mixed: "Shows only posts holding several kinds of files, such as images and videos.",
      files: "Shows only other files, such as archives.",
    },
    hideDownloaded: "Hide Downloaded",
    hideDownloadedHint: "Hides what's downloaded or already in Downloads.",
    allHidden: "Everything listed so far is downloaded or in Downloads.",
    allHiddenHere: "Everything here is downloaded or in Downloads.",
    loadMore: "Load More",
    loadMoreHint: (noun: readonly [string, string]) => `Lists the next ${noun[1]}, older than these.`,
    /** Lists on past what's downloaded until this many new ones are listed. */
    loadNew: (count: number) => `Load ${count} New`,
    loadNewHint: (count: number, noun: readonly [string, string]) =>
      `Lists on past the ${noun[1]} downloaded or in Downloads until ${count} that aren't are listed, or the last one is. Stop keeps what's listed by then.`,
    /** "Load All (8,634)", with how many the site says it holds, when it says. An X account says how many photos and
     * videos it holds (`media`), never how many posts: "Load All (372 Photos & Videos)". */
    loadAll: (total: number | null, media: number | null = null) => {
      if (total !== null) return `Load All (${total.toLocaleString()})`
      return media === null ? "Load All" : `Load All (${photosAndVideos(media, "label")})`
    },
    /** Without a total: whether it's being counted (a YouTube channel's videos), the count couldn't be read, or the
     * site doesn't say. On an X account (`media`), what the site counts instead: its photos and videos, `total` of
     * them, of which the posts listed so far hold `listed`. */
    loadAllHint: (
      count: number,
      total: number | null,
      noun: readonly [string, string],
      counted: "counting" | "failed" | null,
      media: { total: number; listed: number } | null = null,
    ) => {
      const keeps = "Stop keeps what's listed by then."
      if (total !== null) {
        return `Lists the other ${Math.max(total - count, 0).toLocaleString()} ${noun[1]}, a page at a time. ${keeps}`
      }
      if (media !== null) {
        // Posts listed that hold as many as the site counts, or more, say nothing about how far along the list is.
        const held =
          media.listed < media.total
            ? `: the ${count.toLocaleString()} ${count === 1 ? noun[0] : noun[1]} listed ${count === 1 ? "holds" : "hold"} ${media.listed.toLocaleString()} of them`
            : ""
        return `Lists everything, a page at a time. The site counts ${photosAndVideos(media.total, "sentence")} here, not ${noun[1]}${held}. Its count includes some it doesn't list, GIFs for one. ${keeps}`
      }
      const unknown = {
        counting: `Counting how many ${noun[1]} there are…`,
        failed: `How many ${noun[1]} there are couldn't be read.`,
        none: `The site doesn't say how many ${noun[1]} there are.`,
      }[counted ?? "none"]
      return `Lists everything, a page at a time. ${unknown} ${keeps}`
    },
    /** Fallback while Load More streams pages incrementally before the first page status arrives. */
    loadingMore: (noun: readonly [string, string]) => `Loading more ${noun[1]}…`,
    /** Shown in the picker when a background Load More job is queued behind another listing on the same site. */
    queuedToLoadMore: "Queued to load more…",
    /** While Load New or Load All reads: "Listing… 150 of 8,634 posts · 12 new". On an X account (`media`), whose count
     * is of photos and videos: "Listing… 150 posts · 212 of 372 photos & videos · 12 new", without "of 372" once the
     * posts listed hold as many or more. */
    loadingAll: (
      count: number,
      total: number | null,
      noun: readonly [string, string],
      fresh: number,
      media: { total: number; listed: number } | null = null,
    ) => {
      const listing =
        total !== null && total > count
          ? `Listing… ${count.toLocaleString()} of ${total.toLocaleString()} ${noun[1]}`
          : `Listing… ${count.toLocaleString()} ${count === 1 ? noun[0] : noun[1]}`
      const held =
        total !== null || media === null
          ? []
          : [
              media.listed < media.total
                ? `${media.listed.toLocaleString()} of ${photosAndVideos(media.total, "details")}`
                : photosAndVideos(media.listed, "details"),
            ]
      return [listing, ...held, `${fresh.toLocaleString()} new`].join(" · ")
    },
    /** Under Load All's count on Instagram, which asks to slow down when read quickly. */
    loadingSlowly: "Instagram is read a page of 12 at a time, about 10 seconds apart, so it doesn't ask to slow down.",
    /** In place of the count while the site makes the read wait (X's limit): "Paused by X, resuming at 1:42 AM (12:31
     * left)". */
    pausedBySite: (site: string, time: string, left: string | null) =>
      `Paused by ${site}, resuming at ${time}${left ? ` (${left})` : ""}`,
    /** Under it: nothing to do, and how long the rest takes at most (`rest`, from `roughTime`) when the site's count
     * says. "At most", since X's lists may end long before its count: an old account's lists don't reach its oldest
     * posts. */
    pausedNote: (noun: readonly [string, string], rest: string | null) =>
      `It goes on by itself, and the ${noun[1]} listed can be picked meanwhile.${rest ? ` By X's count, the rest takes up to ${rest}.` : ""}`,
    /** Under Load All on an X account too big to list in one go: how X paces it, and how long it all takes at most. */
    paceBefore: (items: number, minutes: number, noun: readonly [string, string], time: string) =>
      `X lists about ${items.toLocaleString()} ${noun[1]}, then makes the next ones wait up to ${minutes} minutes. By its count, Load All takes up to ${time} here, going on by itself after each wait; it ends sooner when X lists fewer ${noun[1]} than it counts. What's listed is kept, so it can be stopped and picked up again later.`,
    /** Under the count while Load All lists such an account. */
    paceWhile: (items: number, minutes: number, noun: readonly [string, string], time: string) =>
      `X lists about ${items.toLocaleString()} ${noun[1]}, then makes the next ones wait up to ${minutes} minutes: up to ${time} left by its count.`,
    /** A stretch of time to the quarter of an hour, or to the hour from 4 hours: "45 minutes", "1 hour 15 minutes",
     * "7 hours". */
    roughTime: (minutes: number) => {
      const quarters = Math.max(Math.round(minutes / 15), 1)
      const hours = quarters >= 16 ? Math.round(quarters / 4) : Math.floor(quarters / 4)
      const rest = quarters >= 16 ? 0 : (quarters % 4) * 15
      const parts = [
        hours > 0 ? `${hours.toLocaleString()} ${hours === 1 ? "hour" : "hours"}` : "",
        rest > 0 ? `${rest} minutes` : "",
      ]
      return parts.filter(Boolean).join(" ")
    },
    stopLoading: "Stop",
    downloaded: "Downloaded",
    inQueue: "In Downloads",
    inQueueHint: "Already in Downloads.",
    locked: (fee: number) => (fee > 0 ? `¥${fee.toLocaleString()} Plan` : "Locked"),
    lockedHint: (fee: number) =>
      fee > 0
        ? `For supporters of a plan of ¥${fee.toLocaleString()} a month or more, which your account doesn't support.`
        : "For supporters of a plan your account doesn't support.",
    videosStartAs: "Videos Start As",
    videosStartAsHint: "For videos no rule picks a preset for.",
    videosStartAsWatchedHint: "From this followed source. Change it here to override for this download.",
    /** The buttons side by side under the list: what's ticked into Downloads, then the next ones listed, or alone. */
    download: (count: number) => (count === 0 ? "Download" : `Download (${count.toLocaleString()})`),
    downloadAndLoadMore: (count: number) =>
      count === 0 ? "Download and Load More" : `Download (${count.toLocaleString()}) and Load More`,
    downloadAndLoadMoreHint: (noun: readonly [string, string]) =>
      `Puts what's ticked in Downloads, then lists the next ${noun[1]}, older than these, to go on picking.`,
    skipAll: "Skip All",
    skipAllHint: (discarded: number, noun: readonly [string, string]) =>
      discarded > 0
        ? `Marks the ${discarded.toLocaleString()} unticked ${discarded === 1 ? noun[0] : noun[1]} as skipped and removes this link from Pending.`
        : "Removes this link from Pending.",
    refresh: "Refresh",
    refreshing: "Refreshing…",
    /** The tabs beside Hide Downloaded: what will download, what hasn't been reviewed, and what won't. */
    tab: "Show",
    tabs: { selected: "Selected", unreviewed: "Unreviewed", discarded: "Discarded" },
    tabHints: {
      selected: "What's ticked: Download takes it.",
      unreviewed:
        "New items from sources that start unticked. Tick what you want to download; anything left here is skipped when you confirm.",
      discarded:
        "What won't download: unticked, skipped before, downloaded before or in Downloads. Tick one to download it after all.",
    },
    emptyTabs: {
      selected: "Nothing is ticked. Everything listed is under Discarded.",
      selectedWithUnreviewed: "Nothing is ticked. Tick items under Unreviewed or Discarded to download them.",
      unreviewed: "Nothing left unreviewed.",
      discarded: "Nothing is discarded.",
    },
    selectAllTab: {
      selected: "Deselect All",
      unreviewed: "Select All Unreviewed",
      discarded: "Select All Discarded",
    },
    /** An item unticked when Download last took others from the listing, which starts unticked since. */
    skipped: "Skipped",
    skippedHint: "Unticked when you last downloaded from this list, so it starts unticked.",
    /** A Pixiv item matching Settings → Downloads → Posts of Images → Pixiv Banned Tags. */
    bannedTag: "Banned Tag",
    bannedTagHint: (tags: readonly string[]) =>
      tags.length === 1
        ? `Filtered by banned Pixiv tag: ${tags[0]}. Tick it manually if you still want to download it.`
        : `Filtered by banned Pixiv tags: ${tags.join(", ")}. Tick it manually if you still want to download it.`,
    /** After the count of what's ticked: puts the latest change of ticks back. */
    undo: "Undo",
    /** Undo's hint, naming the change it puts back: one item by its title, else how many. */
    undoHint: (ticked: string | number, unticked: string | number) => {
      const named = (what: string | number, verb: string) =>
        typeof what === "string" ? `${verb} “${what}”` : `${verb} ${what.toLocaleString()} items`
      const parts = [ticked !== 0 && named(ticked, "ticking"), unticked !== 0 && named(unticked, "unticking")]
      return `Undo ${parts.filter(Boolean).join(" and ")}`
    },
    nothingToUndo: "Nothing to undo yet.",
    fullPage: "View in Full Page",
    exitFullPage: "Exit Full Page (Esc)",
    /** Folds the picker to one line, which Expand opens again; what's ticked stays. */
    collapse: "Collapse",
    expand: "Expand",
    /** On the folded line, after the listing's name. */
    picked: (count: number) => `${count.toLocaleString()} picked`,
    /** The folded line's hover text: the listing's page, then what it is and how many it lists. */
    foldedHint: (url: string, details: string) => `${url}\n${details}`,
  },
  /** How a picker lays out what it offers: a listing's items, a post's files (PickerViewControls.tsx). */
  pickerView: {
    view: "View",
    views: { list: "List", masonry: "Masonry", gallery: "Gallery" },
    size: "Picture Size",
    smaller: "Smaller Pictures",
    larger: "Larger Pictures",
  },
  /** The Watched view: channels, playlists and accounts checked for what's new, and Watch on the picker. */
  watched: {
    watch: "Follow",
    watchAndKeepPicking: "Follow & Keep Picking",
    watched: "Following",
    watchTitle: "Follow This Source",
    watchHint: "Keeps it in Feeds, where Check Now lists what's new on it, and can download some of it now.",
    watchedHint: "Already following. Open in Feeds to check for new items or edit its settings.",
    firstItems: "Tsundoku will download…",
    /** What a source lists, in the choices of what to download now. */
    firstNouns: { post: "Posts", video: "Videos", item: "Items" },
    fromNow: "New Content Only",
    latest: "Latest",
    /** After the number: "Latest [50] Posts". */
    latestItems: (noun: string) => noun,
    /** Under Latest, when its number is more than the picker lists. */
    latestPastListed: (listed: number, noun: string) =>
      `Only ${listed.toLocaleString()} ${noun} are listed, so it takes those. Load More lists more.`,
    picked: (count: number, noun: string) => `Selected ${noun} (${count.toLocaleString()})`,
    all: (count: number) => `Everything Listed (${count.toLocaleString()})`,
    firstItemsHint:
      "Latest and Everything Listed leave out what was downloaded before or is in Downloads. What's listed now never shows as new: Check Now lists only what's posted later.",
    saveIn: "Save In",
    conditionalFolders: "Conditional Save In Overrides",
    addConditionalFolder: "Add Conditional Folder",
    conditionalFoldersHint:
      "Last matching condition wins. Relative paths save inside Save In above; full paths override it.",
    conditionalFolderWhen: (index: number) => `Condition ${index}`,
    conditionalFolderSaveIn: "Save In",
    conditionalFolderPlaceholder: "Subfolder or Full Path",
    conditionalFolderMoveUp: "Move Condition Up",
    conditionalFolderMoveDown: "Move Condition Down",
    conditionalFolderRemove: "Remove Conditional Folder",
    conditionalBranchSummary: (condition: string, folder: string) => `${condition} → ${folder}`,
    saveInHint: "Beats every rule. Leave empty to let the rules decide.",
    previewExample: "For example:",
    previewFrom: (sample: string) => `From ${sample}`,
    previewNextItem: (current: number, total: number) => `Next Sample Item (${current} of ${total})`,
    rulesDecide: "The Rules Decide",
    chooseFolder: "Choose Folder…",
    chooseFolderTitle: "Choose Where This Source's Downloads Go",
    clearFolder: "Let the Rules Decide",
    videosStartAs: "Videos Start As",
    rulesPreset: "As the Rules Say, Else the Default",
    /** Whether what a check finds starts ticked on the source's card: in Edit, and Settings → Watched for every
     * source that has no choice of its own. */
    newItemsStart: "New Items Start",
    newItemsStarts: { unticked: "Unticked", ticked: "Ticked" },
    /** Edit's choice that takes Settings → Watched's. */
    newItemsStartDefault: "Default",
    newItemsStartDefaultHint: (current: string) => `Default is Settings → Feeds' choice: ${current}.`,
    /** On an open card, when the source has a choice of its own. */
    newItemsStartLine: { unticked: "New items start unticked", ticked: "New items start ticked" },
    /** Whether the archives its downloads bring are unpacked, and where (Default, Skip, then the places). */
    unpackArchives: "Unpack Archives",
    inspectRemoteZip: "Inspect Remote Archives",
    inspectRemoteZipHint:
      "Overrides Settings → Archives → Inspect Remote Archives for matching direct HTTP .zip, .7z, and .rar links.",
    inspectRemoteZipChoices: {
      unset: "Use Setting",
      inspect: "Inspect Contents",
      whole: "Download Whole Archive",
    },
    unpackArchivesHint: "Beats every rule and Settings → Archives. Default leaves it to them.",
    newItemsHelp: {
      label: "How New Items Start",
      paragraphs: [
        "Unticked: what a check finds waits on its source's card with nothing ticked. Tick what you want, then Download Selected.",
        "Ticked: everything a check finds starts ticked. Untick what you don't want, then Download Selected.",
        "Either way, what was downloaded before starts unticked, and Download Selected skips the items shown that are left unticked: they go under Skipped Before, where they can still be downloaded.",
      ],
    },
    cancel: "Cancel",
    added: "Added to Feeds",
    open: "Go There",
    emptyTitle: "No Followed Sources",
    emptyBody:
      "Paste a channel, playlist or account link, then Follow on its list. Followed sources stay here, and Check Now lists what's new on them.",
    checkAll: "Check All",
    checkAllHint: "Checks every source, one after the other",
    checkGroup: (group: string) => `Check All Under ${group}`,
    show: "Show",
    shows: {
      sources: "Sources",
      allNew: (count: number) => (count === 0 ? "All New Items" : `All New Items (${count})`),
    },
    groupBy: "Group By",
    groups: {
      none: "None",
      site: "Site",
    },
    layout: "Layout",
    layouts: {
      cards: "Cards",
      compact: "Compact",
    },
    layoutHints: {
      cards: "Multi-column cards with full source details.",
      compact: "Single-line expandable rows for scanning many sources.",
    },
    onlyWithNew: "Only With New",
    onlyWithNewHint: "Show only sources with new items, active checks, or check errors.",
    onlyWithNewEmptyTitle: "No Sources With New Items",
    onlyWithNewEmptyBody: "Every followed source is caught up. Check All looks for new items, or show every source.",
    showAllSources: "Show All Sources",
    displayMenu: "Display",
    displayMenuHint: "Choose quick presets or which source elements stay visible.",
    displayPresets: {
      everyday: "Everyday",
      inspect: "Inspect",
    },
    displayPresetHints: {
      everyday: "Hide download strips, timestamps, and extra row actions for quick daily triage.",
      inspect: "Show download strips, timestamps, schedule details, and all row actions.",
    },
    displayShowHeading: "Show on Sources",
    displayToggles: {
      latestDownloads: "Latest Downloads Strip",
      latestDownloadsHint: "Thumbnail strip on collapsed cards.",
      details: "Details & Schedule",
      detailsHint: "Kind, site, check times, and adaptive schedule.",
      extraActions: "Extra Row Actions",
      extraActionsHint: "Cookie selector, History, and Edit buttons on each row.",
    },
    displayHiddenCount: (count: number) => `${count} hidden`,
    checkFailedBadge: "Failed",
    sortBy: "Sort By",
    sorts: {
      mostNew: "Most New",
      name: "Name",
      lastChecked: "Last Checked",
      latestPost: "Latest Post",
      added: "Date Followed",
    },
    ascending: "Ascending",
    descending: "Descending",
    expandAll: "Expand All",
    collapseAll: "Collapse All",
    expand: (name: string) => `Expand ${name}`,
    collapse: (name: string) => `Collapse ${name}`,
    /** The group of the sources whose last check failed, above the rest. */
    needsAttention: "Needs Attention",
    /** Collapsible group at the top of Feeds (below Needs Attention) holding pinned sources across sites. */
    pinnedGroup: "Pinned",
    pin: "Pin",
    unpin: "Unpin",
    pinnedBadge: "Pinned",
    /** The heading over the other sources, while some need attention and the list isn't grouped. */
    otherSources: "Other Sources",
    /** Header over active ungrouped sources when disabled sources sit below in `Disabled`. */
    activeSources: "Sources",
    /** Collapsible group at the bottom of Watched holding disabled sources (and sites when ungrouped). */
    disabledGroup: "Disabled",
    dormantGroup: "Dormant",
    checkAllDormant: "Check All Dormant",
    checkAllDormantHint: "Checks these sources once. One that finds something new goes back among the others.",
    wakeUp: "Wake Up",
    wakeUpHint: "Puts it back among the others, checked automatically again",
    nothingNewFor: (span: string) => `Nothing new for ${span}`,
    disable: "Disable",
    enable: "Enable",
    disableSite: (site: string) => `Disable ${site}`,
    enableSite: (site: string) => `Enable ${site}`,
    sitesMenu: "Sites",
    sitesOff: (count: number) => `${count} off`,
    sitesMenuHint: "Enable or disable whole sites independently of individual sources.",
    disabledBadge: "Disabled",
    siteDisabledBadge: "Site Disabled",
    bothDisabledBadge: "Disabled · Site Off",
    checkAllDisabledHint: "Every followed source is disabled.",
    groupNew: (count: number) => `${count} new`,
    downloadedCount: (count: number) => `${count} downloaded`,
    skippedCount: (count: number) => `${count} skipped`,
    latestPost: (ago: string) => `Last post ${ago}`,
    showInHistory: "Show Downloads in History",
    latestDownloads: "Latest Downloads",
    openDownload: (title: string) => `Open ${title}`,
    downloadedOn: (day: string) => `Downloaded ${day}`,
    allNewNone: "Nothing new on any source. Check All looks for more.",
    /** A source in All New Items when another watched source has its name: "NASA on x.com". */
    sourceOnSite: (name: string, site: string) => `${name} on ${site}`,
    checkNow: "Check Now",
    checking: "Checking…",
    /** While a check's finds wait for its end (Show New Items Once Checks Finish). */
    heldCheck: {
      title: "Check in Progress",
      body: (done: number, total: number) =>
        `${done.toLocaleString()} of ${total.toLocaleString()} sources done. New items show here once every source is checked.`,
      bodySingle: (checking: string) => `${checking} New items show here once it's done.`,
      showSoFar: "Show What's Found So Far",
      joinLater: "New items join this list once the check ends.",
      noneYet: "Nothing new so far. The check is still running.",
      sourceWaits: "new items once the check ends",
    },
    checkFinishedTooltip: (tab: string) => `${tab} — Check finished`,
    checkingWave: {
      single: (name: string) => `Checking ${name}…`,
      many: (current: number, total: number) => `Checking ${current.toLocaleString()} of ${total.toLocaleString()}…`,
      tabTooltip: (tab: string, status: string) => `${tab} — ${status}`,
      tooltipHeader: (count: number) => `Checking ${count.toLocaleString()} sources:`,
      andMore: (count: number) => `and ${count.toLocaleString()} more`,
    },
    edit: "Edit",
    rename: "Rename",
    name: "Name",
    nameHint: "Shown instead of the site's name. Leave it empty to use the site's.",
    remove: "Unfollow",
    confirmUnfollow: "Click again to unfollow",
    unfollowSource: (name: string) => `Unfollow ${name}`,
    confirmUnfollowSource: (name: string) => `Click again to unfollow ${name}`,
    moreActions: "More Actions",
    checked: (ago: string) => `Checked ${ago}`,
    neverChecked: "Not checked yet",
    newCount: (count: number) => (count === 0 ? "Nothing new" : `${count} new`),
    lockedCount: (count: number) =>
      count === 1 ? "1 requires subscription" : `${count.toLocaleString()} require subscription`,
    savesIn: (folder: string) => `Saves in ${folder}`,
    savesByRules: "Saves where the rules say",
    startsAs: (preset: string) => `Videos start as ${preset}`,
    noneNew: "Nothing new since the last check.",
    selectAll: "Select All",
    selected: (selected: number, count: number) => `${selected} of ${count} selected`,
    downloadSelected: (count: number) => (count === 0 ? "Download Selected" : `Download Selected (${count.toLocaleString()})`),
    downloadSelectedHint:
      "Queues what's under Selected and skips what's left under Unreviewed and Discarded. Items another type hides stay new.",
    downloadLockedHint: "Queues the selected items. Unticked items stay under Requires Subscription.",
    skipAll: "Skip All",
    skipAllHint: "Skips every item shown across all tabs. Items another type hides stay new.",
    skipSelected: (count: number) => (count === 0 ? "Skip Selected" : `Skip Selected (${count.toLocaleString()})`),
    skipSelectedHint: "Moves the selected items to Skipped Before.",
    requiresSubscription: (count: number) => `Requires Subscription (${count.toLocaleString()})`,
    allNewTab: "Show",
    allNewTabs: {
      new: (count: number) => `New (${count.toLocaleString()})`,
      locked: (count: number) => `Requires Subscription (${count.toLocaleString()})`,
    },
    allNewTabHints: {
      new: "New items found since the last check.",
      locked:
        "Posts behind a plan your account didn't support when checked. Tick and download them once you subscribe, or skip the ones you don't want.",
    },
    unreviewedConfirm: {
      title: (count: number) =>
        count === 1 ? "Skip 1 Unreviewed Item?" : `Skip ${count.toLocaleString()} Unreviewed Items?`,
      downloadMessage: (count: number, noun: readonly [string, string]) =>
        `You haven't checked the Unreviewed tab yet. Downloading now will skip ${
          count === 1 ? `the 1 unreviewed ${noun[0]}` : `all ${count.toLocaleString()} unreviewed ${noun[1]}`
        } there. You can still find ${count === 1 ? "it" : "them"} later under Skipped Before.`,
      skipAllMessage: (count: number, noun: readonly [string, string]) =>
        `You haven't checked the Unreviewed tab yet. Skip All will skip ${
          count === 1 ? `the 1 unreviewed ${noun[0]}` : `all ${count.toLocaleString()} unreviewed ${noun[1]}`
        } there too. You can still find ${count === 1 ? "it" : "them"} later under Skipped Before.`,
      downloadConfirm: "Download and Skip",
      skipAllConfirm: "Skip All",
    },
    skipped: (count: number) => `Skipped Before (${count})`,
    download: "Download",
    save: "Save",
    discard: "Discard",
    /** Edit → Picture: the listing's own picture, or one of the source's picked by hand and cropped. */
    picture: "Picture",
    pictures: {
      automatic: "Automatic",
      custom: "Custom",
      automaticHint: {
        channel: "The channel's own picture, kept current by each check.",
        account: "The account's own picture, kept current by each check.",
        playlist: "The playlist's own picture, its first video's, kept current by each check.",
      },
      customHint: "One of its pictures: drag it to show the part you want in the frame, and zoom in with the wheel.",
      area: "Picture",
      areaHint: "Drag to move it. The wheel, + and − zoom, and the arrow keys move it too.",
      zoom: "Zoom",
      notLoaded: "This picture doesn't load. Pick another one.",
      pickOne: "Pick one of its pictures.",
      choices: (count: number) => `Its Pictures (${count})`,
      choice: (number: number) => `Picture ${number}`,
      loading: "Reading its pictures…",
      none: "It has no pictures yet. A check may find some.",
    },
    errors: {
      notFound: "This source isn't followed anymore.",
      alreadyWatched: "This source is followed already.",
      storage: "Couldn't save the followed sources.",
      pictureUnavailable: "Couldn't get this picture from its site. Pick another one, or try again.",
      unknownPicture: "This picture isn't one of the source's anymore. Pick another one.",
    },
    schedule: {
      nextCheck: (time: string) => `Next check: ${time}`,
      nextCheckIn: (countdown: string) => `Next check in ${countdown}`,
      countdownDaysHours: (days: number, hours: number) => `${days}d ${hours}h`,
      countdownDays: (days: number) => `${days}d`,
      countdownHoursMinutes: (hours: number, minutes: number) => `${hours}h ${minutes}m`,
      countdownHours: (hours: number) => `${hours}h`,
      countdownMinutes: (minutes: number) => `${minutes}m`,
      nextCheckSoon: "Next check soon",
      paused: "Scheduled checks paused",
      pausedHint: "Scheduled checks are paused. Resume them from the Pause button in the title bar.",
      noSources: "Starts once you follow a source.",
      autoShort: (next: string) => `Auto · ${next}`,
      manualShort: (cadence: string, next: string) => `${cadence} · ${next}`,
      manualOnly: "Manual only",
      manualOnlyTooltip: "Automatic checks are turned off for this source. Use Check Now or Check All to check it.",
      nextIn: (countdown: string) => `next in ${countdown}`,
      dueSoon: "due soon",
      pausedShort: "paused",
      autoTooltip: (postGap: string, interval: string, nextClock: string) =>
        `Posts ~every ${postGap} → checking every ${interval} · Next check ${nextClock}`,
      autoLearningTooltip: (interval: string, nextClock: string) =>
        `Checking every ${interval} (learning post pace) · Next check ${nextClock}`,
      manualTooltip: (cadence: string, nextClock: string) => `Checking ${cadence} · Next check ${nextClock}`,
    },
  },
  /** Granular progress messages while reading channels, playlists, accounts, and watched sources. */
  listingProgress: {
    connecting: "Connecting to site…",
    readingProfile: "Reading profile info…",
    readingPage: ({
      noun,
      page,
      totalPages,
      approximate,
      items,
      totalItems,
    }: {
      noun: string
      page: number
      totalPages: number | null
      approximate: boolean
      items: number | null
      totalItems: number | null
    }) => {
      const approx = approximate ? "~" : ""
      if (items !== null && totalItems !== null && totalPages !== null) {
        return `Listing ${noun} (${items} / ${totalItems}) · Page ${page} of ${approx}${totalPages}…`
      }
      if (items !== null && totalItems !== null) {
        return `Listing ${noun} (${items} / ${totalItems})…`
      }
      if (totalPages !== null) {
        return `Reading page ${page} of ${approx}${totalPages}…`
      }
      return `Reading page ${page}…`
    },
    readingItems: (noun: string, items: number, total: number | null) =>
      total !== null ? `Listing ${noun} (${items} / ${total})…` : `Listed ${items} ${noun} so far…`,
    waitingRateLimit: (site: string | null, timeLeft: string) =>
      site ? `Waiting for ${site} (${timeLeft})…` : `Waiting (${timeLeft})…`,
    waitingSeconds: (site: string | null, seconds: number) =>
      site ? `Waiting ${seconds}s between ${site} pages…` : `Waiting ${seconds}s between pages…`,
    waitingGeneric: (site: string | null) =>
      site ? `Waiting for ${site}…` : "Waiting between pages…",
  },
  /** The field that opens a link that needs a password, on the preview card, a pending link and a download. */
  password: {
    field: "Password",
    unlock: "Unlock",
  },
  preview: {
    fetching: "Fetching the details…",
    /** While a channel, playlist or account is listed, instead of `fetching`. */
    listing: {
      channel: "Listing the channel's newest videos…",
      playlist: "Listing the playlist's videos…",
      account: "Listing the account's newest posts… This can take a minute.",
    },
    cancel: "Cancel",
    dismiss: "Dismiss",
    close: "Close",
    download: "Download",
    downloadAgain: "Download Again",
    quality: (height: number) => `${height}p`,
    audioOnly: "Audio Only",
    postContents: (images: number, videos: number, others: number) => {
      const parts = [
        images > 0 && `${images} ${images === 1 ? "image" : "images"}`,
        videos > 0 && `${videos} ${videos === 1 ? "video" : "videos"}`,
        others > 0 && `${others} ${others === 1 ? "file" : "files"}`,
      ].filter(Boolean)
      return parts.join(", ")
    },
    /** A file whose page only tells its name to a person, named after its link until then. */
    nameAfterCheck: "Name and size known after its check",
    /** A file host's link: one file's size, or a shared folder's file count and size. */
    fileContents: (count: number, size: string | null) =>
      size === null ? (count === 1 ? "Size unknown" : `${count} files`) : count === 1 ? size : `${count} files, ${size}`,
    alreadyDownloaded: (date: string, preset: string) =>
      preset ? `Already downloaded on ${date} with ${preset}.` : `Already downloaded on ${date}.`,
    openFile: "Open File",
    showInFolder: "Show in Folder",
    preset: "Preset",
    savesIn: (folder: string) => `Saves in ${folder}`,
    destinationFrom: (source: string) => `· ${source}`,
    destinationSources: {
      /** A rule's name, or "Rule 3" (`ruleLabel`). */
      rule: (rule: string) => rule,
      preset: "Preset's Folder",
      downloadFolder: "Download Folder",
      chosen: "Picked for This One",
      /** A rule picked for this one download (`ruleLabel`), which decides what it sets whatever its conditions. Short,
       * so the folder before it keeps its room. */
      pickedRule: (rule: string) => `Picked: ${rule}`,
      package: (name: string) => `Package: ${name}`,
    },
    pickedRuleHint: (rule: string) => `${rule} applies to this one, whatever its conditions`,
    chooseFolder: "Change Folder…",
    chooseFolderTitle: "Choose Where This Download Goes",
    usualFolder: "Use the Usual Folder",
    /** Picks a rule for this one download: its folder, preset and file name win over every other rule's. */
    applyRule: "Apply a Rule…",
    /** In Apply a Rule's list, a rule that's off, which still applies when picked. */
    ruleOff: (rule: string) => `${rule} (Off)`,
    matchingRules: "Use the Matching Rules",
    /** Under where a download goes, when the manual rule picked for it doesn't match it (it still applies). */
    pickedMismatch: {
      nothingCaptured: (rule: string) =>
        `${rule}'s conditions don't match this link. It still applies, but its pattern finds nothing here, so {1}, {2}… have no value.`,
      conditions: (rule: string) =>
        `${rule}'s conditions don't match this link. It still applies, since it was picked for it.`,
    },
    /** Beside the preset picker when a rule picked the preset, opening the rules. */
    presetByRule: (rule: string) => rule,
    presetByRuleHint: (rule: string) => `${rule} picks this preset`,
    inQueue: "This is already in Downloads.",
    overwriteTitle: "Download Again?",
    overwriteMessage: (preset: string) =>
      `It was already downloaded with ${preset}, so the new file will replace the one made before.`,
    overwriteConfirm: "Replace",
    missingDeno: "Deno isn't set up, so some YouTube formats may be missing.",
    setUpDeno: "Set Up Deno",
    errors: {
      invalidLink: "That isn't a link. Paste a link that starts with https://.",
      playlist: "This link lists several items. Paste it on its own to pick which to download.",
      notListable: (site: string) =>
        `This ${site || "site's"} page holds several items, which Tsundoku can't list yet. Paste a link to a single one instead.`,
      liveStream: "This is a live stream, which can't be downloaded yet.",
      upcoming: "This video hasn't started yet. Try again once it has.",
      unsupportedSite: "This site isn't supported.",
      noVideo: "There's nothing to download here.",
      imagesNotSetUp:
        "This looks like a post of images. Downloading images takes one more free tool, which Tsundoku can set up.",
      unavailable: "This isn't available. It may be private, removed or blocked in your country.",
      signInRequired: "This needs a signed-in account or an age check.",
      browserClosed: (browser: string) => `Open ${browser}: your sign-in there is used here.`,
      signInOff: (site: string | null) =>
        `${site ?? "This site"} needs you signed in. Turn on cookies so Tsundoku can use your browser's sign-in.`,
      signInNeeded: (site: string) => `${site} needs you signed in. Sign in to ${site} in your browser, then try again.`,
      pixivSignIn: "Pixiv needs Tsundoku signed in to it.",
      pixivSignInRefused: "Pixiv didn't accept Tsundoku's sign-in, as after a password change. Sign in again.",
      pixivWarned:
        "Pixiv warned your account about downloading too much, so Tsundoku asks Pixiv nothing until you go on, from the notice at the top.",
      fanboxSignIn: "Fanbox needs Tsundoku signed in to it, to see what the creators you support post for supporters.",
      fanboxSignInRefused: "Fanbox no longer counts Tsundoku as signed in. Sign in again.",
      fanboxLocked: (fee: number) =>
        fee > 0
          ? `This post is for supporters of a plan of ¥${fee.toLocaleString()} a month or more, which your account doesn't support.`
          : "This post is for supporters of a plan your account doesn't support.",
      patreonLocked: (amount: string | null) =>
        amount === null
          ? "This post is for the creator's paying members."
          : `This post is for the creator's members of a tier of ${amount} a month or more.`,
      signInRefused: (site: string) =>
        `${site} didn't accept your browser's sign-in. Signing in to ${site} again in your browser often fixes this.`,
      limitReached: (site: string) =>
        `${site}'s download limit is used up for now. Try again in a few hours.`,
      waitBetweenDownloads: (site: string, time: string) =>
        `${site} makes free downloads wait between each other. Try again after ${time}.`,
      noSupportedMirror: (site: string, mirrors: string[]) =>
        mirrors.length === 0
          ? `This ${site} page lists no mirrors.`
          : `None of this ${site} page's mirrors is on a site Tsundoku downloads from: ${mirrors.join(", ")}.`,
      shortLinkPage: (site: string) =>
        `This ${site} link shows a page before leading anywhere, so Tsundoku can't follow it. Open it in your browser, then copy the link it ends on and add that instead.`,
      shortLinkToUnsupportedSite: (site: string, target: string) =>
        `This ${site} link leads to ${target}, which Tsundoku can't download from.`,
      subscribersOnly: (site: string) => `The owner of this ${site} file keeps it for ${site}'s subscribers.`,
      passwordProtected: (site: string) =>
        `This ${site} link needs a password. Tsundoku can't enter passwords for ${site} links yet.`,
      passwordNeeded: (wrong: boolean, tried: number) =>
        wrong
          ? "That password didn't open this link. Check it and try again."
          : tried === 0
            ? "This link needs a password."
            : tried === 1
              ? "This link needs a password. The one Tsundoku tried didn't open it."
              : `This link needs a password. None of the ${tried} Tsundoku tried opened it.`,
      linkIncomplete: (site: string) =>
        `This ${site} link is missing its key, or it's cut off. Copy the whole link again.`,
      browserCheck: (site: string) =>
        `${site} wants a browser check before this download. Open the link in your browser, click Download, then copy the link of the download it starts and add that instead.`,
      nestedFolders: (site: string) =>
        `This ${site} folder has folders inside it, which Tsundoku can't read yet. Download it from your browser instead.`,
      linkNotRecognized: (site: string) =>
        `This ${site} link isn't one Tsundoku recognizes. Try the link to the file or folder itself.`,
      network: "Couldn't reach the site. Check your connection, then try again.",
      tooManyRequests: (site: string | null, time: string | null) =>
        `${site ?? "The site"} asked to slow down. ${time ? `Try again after ${time}.` : "Try again in a few minutes."}`,
      listingPaused: (site: string) =>
        `${site} lists only so many posts every 15 minutes, and that's used up for now. Try again in a few minutes.`,
      siteError: "Couldn't read this site's page. An update often fixes this.",
      failed: "Couldn't read this link.",
    },
  },
  cookieSources: {
    label: "Cookie Source",
    automatic: "Automatic",
    useSetting: "Automatic",
    leaveAsIs: "Leave as Is",
    autoTag: "Auto",
    noContainer: "No Container",
    fallbackContainer: (id: number) => `Container ${id}`,
    switchHint: "Click to switch which browser, profile, or container provides cookies.",
    resolvedHint: (label: string, automatic: boolean) =>
      automatic
        ? `Automatic (currently using ${label}). Click to switch.`
        : `Uses ${label}. Click to switch.`,
    automaticUnresolvedHint: "Automatic (picks the most recently active signed-in browser/container). Click to switch.",
    badgeHint: (label: string) => `Uses ${label} cookies`,
    menuLabel: "Cookies From",
    perSiteHeading: "Per-Site Cookie Sources",
    perSiteHint:
      "Always use a specific browser, profile, or container for links on these sites unless a link, Feed, or rule overrides it.",
    sitePlaceholder: "Site Domain (e.g. x.com)",
    addSite: "Add",
    removeSite: "Remove Site Cookie Source",
    alreadyAdded: "That site already has a cookie source rule above — change it directly in the list.",
    invalidSite: "Enter a site domain, such as x.com or bsky.app.",
    noSourcesFound: "No browser profiles found.",
  },
  presets: {
    defaultBadge: "Default",
    builtIn: "Built-In",
    setAsDefault: "Set as Default",
    duplicate: "Duplicate",
    delete: "Delete",
    reset: "Reset",
    copyName: (name: string) => `${name} (Copy)`,
    add: "Add Preset",
    newName: "New Preset",
    restoreBuiltIn: "Put Back a Built-In Preset",
    restoreItem: (name: string) => `Put Back ${name}`,
    moveUp: "Move Up",
    moveDown: "Move Down",
    saving: "Saving…",
    saved: "Saved.",
    summary: {
      video: (quality: string, container: string) => `Video · ${quality} · ${container}`,
      audio: (format: string) => `Audio · ${format}`,
      ask: "Ask every time",
    },
    askIntro:
      "Ask Every Time lets you pick video quality, audio format, subtitles, or exact streams before each download starts. The settings below act as defaults when opening Download Options.",
    askArgumentsNote: "Format arguments are chosen in Download Options when each download starts.",
    fields: {
      name: "Name",
      type: "Type",
      video: "Video",
      audio: "Audio",
      quality: "Quality",
      best: "Best",
      upTo: (height: number) => `Up to ${height}p`,
      container: "Container",
      containers: { mkv: "MKV", mp4: "MP4", original: "Original" },
      audioFormat: "Format",
      audioFormats: { original: "Original", mp3: "MP3", m4a: "M4A", opus: "Opus", flac: "FLAC" },
      fileName: "File Name",
      folder: "Folder",
      chooseFolder: "Choose Folder…",
      chooseFolderTitle: "Choose Where Downloads Go",
      useDefaultFolder: "Use Default",
      embed: "Embed",
      metadata: "Metadata",
      thumbnail: "Thumbnail",
      chapters: "Chapters",
      subtitles: "Subtitles",
      subtitleLanguages: "Subtitle Languages",
      sponsorBlock: "SponsorBlock",
      sponsorBlockModes: { off: "Off", mark: "Mark as Chapters", remove: "Remove Sponsors" },
      extraArguments: "Extra Arguments",
      arguments: "yt-dlp Arguments",
    },
    hints: {
      containers: {
        mkv: "Holds any codec, so nothing is re-encoded.",
        mp4: "Plays everywhere. H.264 and AAC formats are preferred, so it's rarely re-encoded.",
        original: "Whatever yt-dlp merges into.",
      },
      audioFormats: {
        original: "The best audio as it is, usually Opus or M4A.",
        mp3: "Converted to MP3 at the best quality.",
        m4a: "M4A, converted only when the site has none.",
        opus: "Opus, converted only when the site has none.",
        flac: "Converted to FLAC.",
      },
      fileName: "yt-dlp's output template. The ID in the name lets Tsundoku recognize the file later.",
      defaultFolder: (path: string) => `The download folder, set in Settings: ${path}`,
      subtitleLanguages: "yt-dlp's language codes, separated by commas, such as en.*,ja.",
      extraArguments: "Added after Tsundoku's own, so they can change them.",
      arguments: "What Tsundoku passes to yt-dlp for this preset, besides its own progress and folder options.",
    },
    confirmDelete: "Click again to delete",
    discardTitle: "Discard Changes?",
    discardMessage: (name: string) => `${name} has changes that couldn't be saved. Discard them?`,
    discardConfirm: "Discard",
    errors: {
      emptyName: "Give the preset a name.",
      emptyFileName: "The file name can't be empty.",
      refusedArgument: (argument: string) =>
        `${argument} can't be used in a preset: Tsundoku relies on what it changes.`,
      unclosedQuote: "A quote in the extra arguments isn't closed.",
      notFound: "This preset doesn't exist anymore.",
      isDefault: "The default preset can't be deleted. Make another one the default first.",
      askCannotBeDeleted: "Ask Every Time is built in and can't be deleted.",
      needsQualityChoice: "Choose a quality before starting this download.",
      storage: "Couldn't save the presets.",
    },
  },
  clip: {
    toggle: "Trim Clip",
    start: "Start",
    end: "End",
    startAria: "Clip Start",
    endAria: "Clip End",
    reset: "Reset",
    exactCut: "Exact Cut (Re-encode)",
    exactCutHint: "Fast lossless cut by default; enable to re-encode for frame-accurate boundaries.",
    clipLength: (length: string) => `Clip length: ${length}`,
    fullVideo: (length: string) => `Full video (${length})`,
    summary: (start: string, end: string) => `${start}–${end}`,
    exactSuffix: "Exact",
    queueBadge: (start: string, end: string, exact: boolean) =>
      exact ? `Clip ${start}–${end} · Exact` : `Clip ${start}–${end}`,
    play: "Play",
    pause: "Pause",
    mute: "Mute",
    unmute: "Unmute",
    setStartHere: "Set Start Here",
    setEndHere: "Set End Here",
    playheadAria: "Preview Playhead",
    loadingPreview: "Loading preview…",
    videoOnlyBadge: "Video Only",
    storyboardBadge: "Storyboard Preview",
    staticThumbnailBadge: "Thumbnail Preview",
  },
  qualityPicker: {
    chooseQuality: "Download Options…",
    title: "Download Options",
    batchProgress: (current: number, total: number) => `${current} of ${total}`,
    tabs: {
      video: "Video + Audio",
      audio: "Audio Only",
    },
    refresh: "Refresh Formats",
    loading: "Loading available formats…",
    noFormatsTitle: "No Separate Formats Available",
    noFormatsBody: "This site did not list separate quality options. You can still download the video with your default settings.",
    downloadDefault: "Download with Best Video",
    bestBadge: "Best",
    audioConvert: "Convert Audio To",
    subtitles: "Embed Subtitles",
    subtitleLanguages: "Subtitle Languages",
    subtitleLanguagesHint: "Comma-separated yt-dlp language codes, such as en.*,ja.",
    noSubtitlesListed: "No subtitle tracks were listed for this video.",
    autoCaption: (code: string) => `${code} (Auto)`,
    advancedToggle: "Advanced",
    advancedHint: "Pick exact yt-dlp stream IDs directly.",
    useRawStreams: "Use Custom Stream Mix",
    videoStream: "Video Stream",
    audioStream: "Audio Stream",
    noVideoStream: "None (Audio Only)",
    noAudioStream: "None (Included in Video)",
    container: "Container",
    formatExpression: "Format Expression",
    saveAsPreset: "Save as Preset…",
    savePresetName: "Preset Name",
    savePresetAction: "Save Preset",
    presetSaved: (name: string) => `Saved preset "${name}".`,
    openPresets: "Open Presets",
    createRule: "Create Rule…",
    ruleCreatedPreset: (presetName: string) => `Created preset "${presetName}" for this rule.`,
    ruleFromSite: (site: string) => `${site} Quality`,
    ruleFromUploader: (site: string, uploader: string) => `${site} · ${uploader}`,
    skip: "Skip",
    download: "Download",
    downloadAgain: "Download Again",
    sizeEstimate: (size: string) => `~${size}`,
    resolutionFps: (height: number, fps: number | null) =>
      fps !== null && fps >= 48 ? `${height}p ${fps}fps` : `${height}p`,
    unknownQuality: "Original Quality",
    customQuality: "Custom Quality",
    audioLabel: (codec: string | null, abrKbps: number | null, ext: string) => {
      const parts = [codec ?? ext.toUpperCase()]
      if (abrKbps !== null && abrKbps > 0) parts.push(`${abrKbps} kbps`)
      parts.push(ext.toUpperCase())
      return parts.join(" · ")
    },
    streamVideoOption: (id: string, height: number | null, fps: number | null, codec: string | null, ext: string, hasAudio: boolean) => {
      const res = height ? (fps && fps >= 48 ? `${height}p ${Math.round(fps)}fps` : `${height}p`) : "Video"
      const parts = [id, res, codec, ext.toUpperCase(), hasAudio ? "Video+Audio" : "Video Only"].filter(Boolean)
      return parts.join(" · ")
    },
    streamAudioOption: (id: string, codec: string | null, abrKbps: number | null, ext: string, language: string | null, note: string | null) => {
      const parts = [
        id,
        codec ?? ext.toUpperCase(),
        abrKbps ? `${Math.round(abrKbps)} kbps` : null,
        ext.toUpperCase(),
        language,
        note,
      ].filter(Boolean)
      return parts.join(" · ")
    },
    resolutionLabel: "Resolution",
    codecFormatFor: (resolution: string) => `Codec & Format for ${resolution}`,
    resolutionsSummary: (resolutions: number, formats: number) =>
      `${resolutions} ${resolutions === 1 ? "resolution" : "resolutions"} · ${formats} ${formats === 1 ? "format" : "formats"}`,
    audioOptionsCount: (count: number) => `${count} audio ${count === 1 ? "option" : "options"}`,
    audioTrack: "Audio Track",
    audioTrackOriginal: (label: string) => `${label} (Original)`,
    audioTrackDefault: "Default",
    audioFormatsForLanguage: (count: number, languages: number) =>
      `${count} ${count === 1 ? "format" : "formats"} · ${languages} languages`,
    convertTo: "Convert To",
    advancedTitle: "Advanced Format Selector",
    advancedShow: "Show",
    advancedHide: "Hide",
    advancedRawActive: "Using custom raw streams from Advanced Format Selector.",
    formatExpressionHint: "Live yt-dlp expression for your current selection:",
    bestStar: "★",
  },
  /** Settings → File Types (FileTypesSection.tsx): the kinds of file told apart by their extensions. */
  fileTypes: {
    intro:
      "Each type lists the extensions of its files. They name what a download holds: {kind} in a rule's folder, the rules' Kind condition, a torrent's tile and the boxes over a list of files. An extension belongs to one type.",
    name: "Name",
    extensions: "Extensions",
    extensionsPlaceholder: "Add an Extension",
    removeExtension: (extension: string) => `Remove ${extension}`,
    /** Shown when an extension added to a type was another's. */
    moved: (extension: string, from: string, to: string) => `${extension} moved from ${from} to ${to}.`,
    decidesKind: "Decides the Kind",
    decidesKindHint: "Off for files that come with others, such as subtitles with a video: they don't make a download Mixed.",
    splitParts: "Split archives' parts, such as .001 and .r00, count too.",
    mixedHint: "A download of several files, none of whose types holds at least half of them.",
    otherHint: "A file whose extension no type lists.",
    addType: "Add Type",
    newTypeName: "New Type",
    removeType: (name: string) => `Remove ${name}`,
    moveUp: (name: string) => `Move ${name} Up`,
    moveDown: (name: string) => `Move ${name} Down`,
    resetToDefaults: "Reset to Defaults",
    confirmReset: "Click again to reset",
    saved: "Saved.",
    savedHint: "Changes save as you make them.",
    removed: (name: string) => `${name} was removed.`,
    undo: "Undo",
    errors: {
      emptyName: (number: number) => `File type ${number} needs a name.`,
      storage: "Couldn't save the file types.",
    },
  },
  rules: {
    intro:
      "Rules pick where downloads go, the preset videos start with, whether copied links download right away, and how archives are unpacked. For each, the last rule that matches and picks it decides, so a rule overrides those above it. A preset with a folder of its own comes before the first rule, which takes everything else.",
    /** The (?) at the top of the view: what each of the editor's fields means, under the field's own label. */
    help: {
      label: "How Rules Work",
      name: "Shown instead of the rule's number, such as “Rule 3”, wherever the rule is named, such as beside a download's folder. Leave it empty to use its number.",
      when: [
        "Conditions joined by OR are alternatives, of which one must match; AND joins those, and each must. So “site is X OR site is Bluesky AND title contains cat” takes a cat from either site. A rule without conditions matches every download.",
        "Is, Is Not, Contains and Doesn't Contain take several values: type each, then Enter or a comma, or pick one of those offered, from your history and the torrents in Torrents. Is matches when any of them does, Is Not when none does; Contains when the text holds any of them, Doesn't Contain when it holds none.",
        "Text is compared ignoring case and the spaces around it, unless Match Case is on. Matches takes one regular expression, found anywhere in the text; what it captures in parentheses can go in the folder and the file name as {1}, {2} and so on.",
        "Kind is what a download holds, by Settings → File Types: the type holding at least half of its files picked (by size when it's known, else by count), Subtitles left out, or Mixed when none does. A video's is its preset's file, such as Videos for MKV and Audio for MP3. Source is where it comes from: a video site, a post, a file host, a browser download or a torrent.",
        "Size is what a download takes, counted as Windows counts it (1 GB is 1024 MB): the files ticked of a torrent, once its file list is read, or of a shared folder; for a video, yt-dlp's estimate for the preset it starts as. A download whose size isn't known, such as a post, a video whose site gives none or one read before Tsundoku last started, matches neither Is Over nor Is Under, so the rules above decide for it.",
      ],
      saveIn: (downloadFolder: string) => [
        "Placeholders such as {site} become the download's own: click one to put it where the cursor is, and hover over it to see what it becomes.",
        `A folder that isn't a full path goes inside the download folder, ${downloadFolder}. Leave it empty to let a rule above pick the folder.`,
        "Add conditional Save In overrides below it to route sub-cases of a rule to different folders (last matching condition wins; relative folders resolve inside Save In above, or the download folder when it's empty).",
      ],
      fileName: [
        "How the files of matching posts are named, as in Settings → Posts of Images, and a matching shared file (from MEGA, Google Drive or another file host) when it's a single file. Videos and audio keep their preset's name.",
        "{1}, {2}… are what the rule's Matches pattern captured in parentheses. A post's name gets {post} and {number} added when it lacks them, so no two files share a name; the extension is added, or kept for a shared file. Leave it empty to let a rule above name them, else Settings or the file's own name.",
      ],
      missingValues: [
        "What a placeholder becomes when the download has no value for it, such as {account} on MediaFire, which has no accounts.",
        "Write Unknown puts Unknown in its place in the folder (No Playlist for {playlist}, No Tracker for {tracker}, Posts or Files for {preset}), and the site in a file name's {account}.",
        "Leave Out drops it with the separator before it, and a folder whose placeholders all have none, so {site}\\{account} saves in MediaFire. In a file name, {account} goes too. An unknown date or {1} is left out of a file name either way.",
      ],
      startAs: [
        "The preset matching videos start with, unless you pick another. Posts and shared files have none.",
        "A rule that checks the kind, the preset or the size can't pick the preset, since all three depend on it.",
      ],
      downloadRightAway:
        "Whether matching links you copy, or that the clipboard shortcut or your browser send, start downloading once they're read. Leave as Is follows Settings.",
      takeBrowserDownloads:
        "Whether matching downloads started in the browser are taken immediately into Tsundoku, downloaded in the browser and adopted once finished (with no probe delay), or left to the browser. Leave as Is follows Settings → Browser & Capture → Take Browser Downloads.",
      manual: [
        "Manual rules never take a download by themselves. Apply one to a link with Apply a Rule…, the rules button beside where it will be saved, on its card, in Pending or in Test a Link: it then decides the folder, file name, preset and unpacking it sets for that link, before every other rule and whatever its conditions.",
        "Their conditions are there for their patterns: what a Matches pattern captures in parentheses fills {1}, {2} and so on in the folder and the file name. On a link the pattern doesn't match, those have no value, as When a Placeholder Has No Value says.",
        "They're always on, and have no Download Right Away, since copied links are decided before a rule is applied. A rule's More Actions menu moves it to the other list.",
      ],
      unpackArchives: [
        "Whether the zip, 7z and rar archives that matching downloads bring are unpacked, and where. Default follows Settings → Archives. Skip leaves them as they're downloaded, even while Settings unpacks.",
        "Smart puts an archive's one file or folder beside it as it is, and several in a folder named after the archive. In Place puts everything beside the archive as it is, with no folder made for it. Folder puts everything in a folder named after the archive, even a single file.",
        "The passwords, and what becomes of the archive once unpacked, are Settings'. A followed source's own Unpack Archives, in its Edit, beats every rule for its downloads.",
      ],
      skipClipboard:
        "Links matching Skip from Clipboard are ignored when Watch Clipboard reads copied text automatically. Manual Paste, the clipboard shortcut and browser Send still add them. Without conditions, it matches nothing.",
      leaveBrowser:
        "Browser downloads matching Leave to Browser always stay in the browser, even when Settings or another rule would take or adopt them. Never affects .torrent files, magnet links or browser Send. Without conditions, it matches nothing.",
    },
    addRule: "Add Rule",
    searchPlaceholder: "Search Rules",
    filters: {
      label: "Filter Rules",
      all: "All",
      torrents: "Torrents",
      browser: "Browser",
      manual: "Manual",
      count: (label: string, count: number) => `${label} (${count.toLocaleString()})`,
      hints: {
        all: "Shows every rule.",
        torrents: "Shows rules for torrents, trackers or seeding.",
        browser: "Shows rules for browser downloads or referring pages.",
        manual: "Shows manual rules only.",
      },
    },
    showingCount: (shown: number, total: number) =>
      `Showing ${shown.toLocaleString()} of ${total.toLocaleString()} ${total === 1 ? "rule" : "rules"}`,
    reorderDisabledHint: "Clear the search or filter to reorder rules.",
    clearFilter: "Clear Filter",
    noMatchesTitle: "No Matching Rules",
    noMatchesBody: "No rule matches this search and filter.",
    noMatchesForFilter: {
      torrents: "No rule targets torrents yet.",
      browser: "No rule targets browser downloads yet.",
      manual: "No manual rules yet.",
    },
    /** The lists of rules: those that take the downloads they match, and those only applied by hand. */
    sections: {
      automatic: "Automatic Rules",
      manual: "Manual Rules",
      skipClipboard: "Skip from Clipboard",
      leaveBrowser: "Leave to Browser",
      torrent: "Torrent Rules",
      otherAutomatic: "Other Rules",
    },
    skipRules: {
      builtIn: "Built-In",
      builtInHint: "Built-in rules stay in their own section and can't be deleted or moved.",
      matchAnyHint: "Additional conditions default to OR (match any listed condition).",
      noConditionsSaveHint: "No conditions — leave empty to match nothing, or add one.",
      skipClipboard: {
        title: "Skip from Clipboard",
        description:
          "Links matching these conditions are ignored by automatic clipboard watching. Manual Paste, the clipboard shortcut and browser Send still add them.",
        inactive: "No conditions set — nothing is skipped from the clipboard.",
      },
      leaveBrowser: {
        title: "Leave to Browser",
        description:
          "Browser file downloads matching these conditions stay in the browser, overriding global Take settings and other rules. Doesn't affect .torrent files, magnet links or Send.",
        inactive: "No conditions set — nothing is forced to stay in the browser.",
      },
    },
    manualIntro:
      "Manual rules never pick downloads by themselves: apply one to a link with Apply a Rule…, beside where it will be saved. It then decides what it sets for that link, whatever its conditions, and what its patterns capture fills {1}, {2} and so on.",
    addManualRule: "Add Manual Rule",
    noManualRules: "No manual rules yet.",
    moveToManual: "Move to Manual Rules",
    moveToAutomatic: "Move to Automatic Rules",
    emptyTitle: "No Rules",
    emptyBody:
      "Add a rule to pick the folder, the preset, Download Right Away or unpacking for downloads by site, uploader, title, link, tags, tracker, size, kind, source or preset.",
    otherwise: (folder: string) => `The download folder is ${folder}.`,
    changeDownloadFolder: "Change Download Folder",
    tester: {
      title: "Test a Link",
      placeholder: "Paste a Link to See Where It Goes",
      test: "Test",
      pasteAndTest: "Paste and Test",
      noLinkCopied: "The clipboard holds no link.",
      recentTests: "Recent Tests",
      addRule: "Add Rule from Link…",
      download: "Download…",
      reading: "Reading the link…",
      savesIn: "Saves In",
      savesAs: "Saves As",
      /** What gives the file its name, after it as "· …", each opening where it's set. */
      nameFrom: { postsSetting: "Settings → Posts", preset: "The preset", ownName: "Its own name" },
      ownNames: "Each file keeps its own name",
      /** The Saves As name's hover text when yt-dlp settles part of it only as it downloads. */
      nameEstimate: (path: string) => `${path}\nEstimated: yt-dlp settles the extension once it downloads.`,
      matchingRules: "Matching Rules",
      noMatchingRules: "No automatic rule matches",
      /** A matching rule's hover text when a later rule decides everything it sets. */
      overridden: "Matches, but a rule below decides what it sets.",
      applied: "Applied",
      /** What a matching rule decides, after its name: "· Folder, Preset". */
      decides: (parts: readonly string[]) => `· ${parts.join(", ")}`,
      aspects: {
        folder: "Folder",
        name: "Name",
        preset: "Preset",
        rightAway: "Right Away",
        browser: "Browser",
        archives: "Archives",
        remoteZip: "Remote Archives",
        cookies: "Cookies",
      },
      readAs: "Read As",
      readAsHint: "What each condition compares: a condition matches when any of a field's values fits.",
      startsAs: "Starts As",
      copiedLinks: "Copied Links",
      skippedClipboard: "Skipped from clipboard",
      skipClipboardRule: "Skip from Clipboard",
      byRule: (rule: string) => rule,
      baseSaveIn: "Base Save In",
      conditionalBranch: (index: number) => `Condition ${index}`,
      defaultPreset: "The default preset",
      noPreset: "No preset: a post or shared files are kept as they are.",
      rightAway: "Download right away",
      waitInPending: "Wait in Pending",
      asSettingsSay: "As Settings → Adding Links says",
      browserDownloads: "Browser Downloads",
      takeInBrowser: "Take into Tsundoku",
      adoptInBrowser: "Adopt once finished",
      leaveInBrowser: "Leave to browser",
      leaveBrowserRule: "Leave to Browser",
      asBrowserSettingsSay: "As Settings → Browser & Capture says",
      archives: "Archives",
      leftPacked: "Left as they are",
      unpackedTo: (place: string) => `Unpacked: ${place}`,
      asArchiveSettingsSay: "As Settings → Archives says",
      remoteZip: "Remote Archives",
      inspectsRemoteZip: "Inspects contents via HTTP Range",
      downloadsWholeRemoteZip: "Downloads whole archive",
      cookies: "Cookies",
      asCookieSettingsSay: "As Settings → Cookies says",
      listing: "This is a channel, playlist or account. Each item picked from it is matched on its own, so test one of its links instead.",
      nothingDownloaded: "Nothing is downloaded.",
    },
    explain: {
      moreMenu: "More",
      menuItem: "Explain Rule Match",
      title: "Explain Rule Match",
      loading: "Checking rules…",
      loadFailed: "Couldn't explain this item's rules.",
      openInTester: "Open in Test a Link",
      editRule: "Edit Rule",
      outcomesTitle: "Result",
      matchingRulesTitle: "Matching Rules",
      noMatchingRules: "No rules matched this item. Default settings apply.",
      whatRulesSaw: "What Rules Saw",
      extraLinks: "Extra Links",
      sizeLabel: "Size",
      conditionalFolders: "Conditional Save In",
      baseFolderApplied: "Base folder applied (no conditional branch matched).",
      wonBranch: "Won",
      branchMatched: "Matched",
      branchNotMatched: "Did Not Match",
      matchedValue: "Matched:",
      blockedByValue: "Blocked by:",
      viaExtraLink: "via Extra Link",
      viaPage: "via Page",
      viaSize: "Size",
      pickedRuleBadge: "Picked",
      manualRuleBadge: "Manual",
      catchAllBadge: "Catch-All",
      builtInBadge: "Built-In",
      overriddenNote: "Matched, but overridden by a later rule.",
      pickedMismatchNote: "Picked by hand — its conditions did not match.",
      missingDataTag: "Not Saved",
      missingFieldsWarning: (fields: string) =>
        `Some older history metadata wasn't saved (${fields}), so conditions on those fields may differ from when it downloaded.`,
      copiedUrl: "Copied link.",
      copyUrlTooltip: "Click to Copy",
      aspects: {
        folder: "Folder",
        fileName: "File Name",
        preset: "Preset",
        rightAway: "Download Right Away",
        takeBrowser: "Browser Downloads",
        cookies: "Cookies",
        unpack: "Archives",
        inspectRemoteZip: "Remote Archives",
        seed: "Seeding",
        torrentFolder: "Torrent Folder",
        skipClipboard: "Clipboard Watching",
      },
      sources: {
        rule: (label: string) => label,
        ruleOverride: (label: string, branch: number) => `${label} · Condition ${branch}`,
        pickedSuffix: "(Picked)",
        leaveBrowser: "Leave to Browser",
        skipClipboard: "Skip from Clipboard",
        chosen: "Chosen Folder",
        package: (name: string) => `Package: ${name}`,
        preset: (name: string) => (name ? `Preset: ${name}` : "Preset"),
        setting: "Settings",
        ownName: "Original Name",
        notApplicable: "—",
      },
    },
    number: (number: number) => `Rule ${number}`,
    name: "Name",
    off: "Off",
    edit: "Edit",
    duplicate: "Duplicate",
    dragToMove: "Drag to Move",
    moveUp: "Move Up",
    moveDown: "Move Down",
    moreActions: "More Actions",
    turnOn: "Turn On",
    turnOff: "Turn Off",
    delete: "Delete",
    /** The editor's buttons: rules save as they're edited. Undo goes back to how the rule was when opened; Close (its
     * × at the top right, or Escape) closes the editor once what's left is saved. */
    undo: "Undo",
    close: "Close",
    /** The editor's tabs, left of its heading: Basic holds the name, the conditions, Save In and File Name, Advanced
     * the rest. `marked` is the hover text of the other tab while a field there keeps the rule from being saved. */
    tabs: {
      label: "Rule Settings",
      basic: "Basic",
      advanced: "Advanced",
      marked: "A field here keeps the rule from being saved.",
    },
    /** The editor's save status, beside Undo (`ruleSaveStatus`). */
    saveStatus: {
      idle: "Changes save as you edit.",
      saving: "Saving…",
      saved: "Saved.",
      unfinished: {
        emptyValue: "Not saved yet: a condition is empty.",
        emptyOverrideFolder: "Not saved yet: a conditional folder is empty.",
        noAction: "Not saved yet: pick what the rule does.",
      },
      refused: "Not saved.",
    },
    /** Closing the editor while the rule can't be saved as it is. */
    closeUnsaved: {
      title: "Close Without Saving?",
      message: "This rule can't be saved as it is. Closing keeps its last saved version.",
      newMessage: "This new rule can't be saved as it is, so closing removes it.",
      confirm: "Close Without Saving",
      cancel: "Keep Editing",
    },
    when: "When",
    /** A manual rule's conditions, which only fill its placeholders, in place of When. */
    conditions: "Conditions",
    /** Between two conditions, in capitals as in the rules' sentences; a click switches it. */
    join: { all: "AND", any: "OR" },
    joinHint: {
      all: "Both sides must match. Click for OR.",
      any: "Either side is enough. Click for AND.",
    },
    addCondition: "Add Condition",
    removeCondition: "Remove Condition",
    /** The letter-case switch on a condition, named by what a click does. */
    matchCase: "Match Case",
    ignoreCase: "Ignore Case",
    field: "What to Check",
    operator: "Comparison",
    value: "Value",
    saveIn: "Save In",
    conditionalFolders: "Conditional Save In Overrides",
    addConditionalFolder: "Add Conditional Folder",
    conditionalFoldersHint:
      "Last matching condition wins. Relative paths save inside Save In above; full paths override it.",
    conditionalFolderWhen: (index: number) => `Condition ${index}`,
    conditionalFolderSaveIn: "Save In",
    conditionalFolderPlaceholder: "Subfolder or Full Path",
    conditionalFolderMoveUp: "Move Condition Up",
    conditionalFolderMoveDown: "Move Condition Down",
    conditionalFolderRemove: "Remove Conditional Folder",
    conditionalBranchSummary: (condition: string, folder: string) => `${condition} → ${folder}`,
    placeholderHints: {
      site: "The download's site, such as Instagram or YouTube.",
      uploader: "The uploader's name, such as National Geographic, or Unknown when there's none.",
      account: "The uploader's handle, such as natgeo, or their name on a site without handles.",
      playlist: "The playlist, channel or account you picked it from, or No Playlist.",
      title: "The download's title, or a shared file or folder's name (a file's without its extension), cut to 80 characters.",
      id: "The ID its site gives it, such as jNQXAC9IVRw.",
      kind: "What it holds, by Settings → File Types: Videos, Images, Archives, Mixed and so on.",
      source: "Where it comes from: Video Sites, Posts, File Hosts or Torrents.",
      preset: "The preset's name. Posts, shared files and torrents have none, so they get Posts, Files or Torrents.",
      year: "The year it was uploaded, such as 2026, or Unknown.",
      month: "The month it was uploaded, from 01 to 12, or Unknown.",
      date: "The day it was uploaded, as 2026-11-06, or Unknown.",
      added: "The day you added it, as 2026-11-06.",
      tags: "The download's tags as its site writes them, separated by commas, or No Tags. A folder keeps the tags that fit in 80 characters; a file name drops its last tags only when its path would be too long for Windows. With Windows' long paths on, that's 255 characters per name, though Explorer and some apps struggle with paths past 260.",
      tag: "The tag your Tags condition found: the first of its list the download has, as you wrote it, else the download's own tag it found, or Unknown.",
      pages: "How many files a post or a shared folder holds (those it downloads), or Unknown for a video.",
      tracker: "A torrent's first tracker's site, such as tracker.example.org, or No Tracker.",
      tagsJa: "A Pixiv work's tags as Pixiv writes them, in Japanese, separated by commas, or No Tags.",
      tagsEn: "A Pixiv work's tags by their English names where Pixiv gives them, in Japanese otherwise, or No Tags.",
      tagsBoth: "A Pixiv work's tags in Japanese, each with its English name in brackets where Pixiv gives one: 原神 (Genshin Impact).",
      rating: "A Pixiv work's rating: General, R-18 or R-18G.",
      workType: "A Pixiv work's kind: Illustration, Manga or Animation.",
      ai: "AI when the artist marked the Pixiv work made by AI; nothing otherwise, with the space or dash before it.",
      series: "The Pixiv series the work is part of, or No Series.",
    },
    capturedHint: (group: string) =>
      `The text the pattern captured in its parentheses number ${group}, counting from the left, or Unknown.`,
    alwaysFirst: "Always First",
    alwaysFirstHint:
      "Takes every download no rule below it takes, unless its preset has a folder of its own. Every other rule overrides it, and new rules go at the bottom.",
    catchAllWhen: "Every download no rule below takes, unless its preset has a folder of its own.",
    chooseFolder: "Choose Folder…",
    chooseFolderTitle: "Choose Where Matching Downloads Go",
    fileName: "File Name",
    usingDefault: "Using Default",
    /** Under Save In and File Name: the history's newest downloads the rule matches, with where they'd go (TSUN-103). */
    examples: {
      title: "Examples From History",
      matched: (matched: number, lookedAt: number) =>
        `${matched.toLocaleString()} of your last ${lookedAt.toLocaleString()} ${lookedAt === 1 ? "download matches" : "downloads match"}`,
      /** When some downloads couldn't be checked: counts only those that could. */
      matchedChecked: (matched: number, checked: number) =>
        `${matched.toLocaleString()} of the ${checked.toLocaleString()} ${checked === 1 ? "download" : "downloads"} History could check ${matched === 1 ? "matches" : "match"}`,
      noneMatch: (lookedAt: number) =>
        `None of your last ${lookedAt.toLocaleString()} ${lookedAt === 1 ? "download matches" : "downloads match"} this rule.`,
      noneMatchChecked: (checked: number) =>
        `None of the ${checked.toLocaleString()} ${checked === 1 ? "download" : "downloads"} History could check ${checked === 1 ? "matches" : "match"} this rule.`,
      emptyHistory: "History has no downloads to show as examples yet.",
      /** None of the downloads looked at has what the rule's conditions check (TSUN-104). */
      noneChecked: (fields: string[], lookedAt: number) =>
        `History didn't keep what ${listOf(fields)} ${fields.length === 1 ? "checks" : "check"} for any of your last ${lookedAt.toLocaleString()} ${lookedAt === 1 ? "download" : "downloads"}, so it can't show examples yet. Downloads from now on keep it.`,
      unchecked: (count: number, fields: string[]) =>
        `History couldn't check ${count.toLocaleString()} older ${count === 1 ? "download" : "downloads"}: it didn't keep what ${listOf(fields)} ${fields.length === 1 ? "checks" : "check"} for ${count === 1 ? "it" : "them"}.`,
      unknownPlaceholders: (placeholders: string[]) =>
        `History doesn't keep the ${placeholders.length === 1 ? "value" : "values"} of ${listOf(placeholders)}, so the examples show ${placeholders.length === 1 ? "it" : "them"} as if missing.`,
      loading: "Looking Through History…",
      failed: "Couldn't read History for examples.",
    },
    missingValues: "When a Placeholder Has No Value",
    missingValueChoices: { standIn: "Write Unknown", leaveOut: "Leave Out" },
    startAs: "Start As",
    startAsUnavailable: "A rule that checks the kind, the preset or the size can't pick the preset, since all three depend on it.",
    leaveAsIs: "Leave as Is",
    deletedPreset: "Deleted Preset",
    downloadRightAway: "Download Right Away",
    on: "On",
    unpackArchives: "Unpack Archives",
    inspectRemoteZip: "Inspect Remote Archives",
    inspectRemoteZipHint:
      "Overrides Settings → Archives → Inspect Remote Archives for matching direct HTTP .zip, .7z, and .rar links.",
    inspectRemoteZipChoices: {
      unset: "Use Setting",
      inspect: "Inspect Contents",
      whole: "Download Whole Archive",
    },
    /** Whether matching torrents seed once their files are complete (FolderRule.seed). */
    seedTorrents: "Seed Torrents",
    seed: "Seed",
    dontSeed: "Don't Seed",
    /** The torrents' root folder for matching torrents (FolderRule.torrentFolder). */
    torrentFolder: "Torrent Folder",
    torrentFolderHint:
      "Over Settings → Torrents → Torrent Folder for matching torrents: where archive-only torrents seed from, where Unfinished Torrents is by default, and what a folder that isn't a full path is inside. Empty follows Settings.",
    torrentFolderPlaceholder: "Settings → Torrents",
    chooseTorrentFolderTitle: "Choose the Torrent Folder for Matching Torrents",
    seedTorrentsHint:
      "For a folder another app takes files from, such as Hydrus's import folder: the torrent ends once its files are there, rather than seed files about to go. Seed follows Settings → Torrents.",
    takeBrowserDownloads: "Take Browser Downloads",
    takeBrowserChoices: { take: "Take", adopt: "Adopt", leave: "Leave" },
    takeBrowserHints: {
      unset: (choice: string) => `Follows the rules above, then Settings, now on ${choice}.`,
      take: "Tsundoku downloads the file itself, whatever Settings says.",
      adopt: "The browser downloads the file, then Tsundoku moves and records it, whatever Settings says.",
      leave: "The browser keeps the download, whatever Settings says.",
    },
    openBrowserSettings: "Change in Settings",
    cookiesFrom: "Cookies From",
    cookiesFromHint:
      "Overrides Settings → Cookies per-site defaults and Automatic when reading or downloading matching links.",
    /** What a rule does besides picking a folder, under its folder in the list. */
    actions: {
      namesFiles: (name: string) => `Names files “${name}”`,
      leavesOut: "Leaves out placeholders without a value",
      startsAs: (preset: string) => `Starts as ${preset}`,
      presetDeleted: "Starts with the default preset, since the one it picked was deleted",
      rightAway: "Downloads right away",
      notRightAway: "Waits to be started",
      seeds: "Seeds torrents",
      doesntSeed: "Doesn't seed torrents",
      torrentFolder: (folder: string) => `Keeps torrents in “${folder}”`,
      takeBrowser: "Takes browser downloads",
      adoptBrowser: "Adopts browser downloads once finished",
      leaveBrowser: "Leaves browser downloads to the browser",
      cookiesFrom: (source: string) => `Cookies from ${source}`,
      inspectRemoteZip: "Inspects remote archive contents",
      downloadWholeRemoteZip: "Downloads remote archive whole",
    },
    fields: {
      site: "Site",
      uploader: "Uploader",
      title: "Title",
      link: "Link",
      page: "Page",
      kind: "Kind",
      source: "Source",
      preset: "Preset",
      tags: "Tags",
      tracker: "Tracker",
      size: "Size",
    },
    /** A Size condition's number and unit, side by side in place of one value. */
    sizeAmount: "Size",
    sizeUnit: "Unit",
    placeholders: {
      site: "Site Name",
      uploader: "Account or Channel",
      title: "Words in the Title",
      link: "Part of the Link",
      page: "Part of the Referring Page",
      tags: "Part of a Tag",
      tracker: "Tracker's Site or Address",
      tagList: "Tags, Enter After Each",
      kind: "Add a Kind",
      source: "Add a Source",
      preset: "Add a Preset",
      pattern: String.raw`Pattern, such as ^\[(.+?)\]`,
    },
    /** Is and Is Not, as a Tags condition says them: it looks for one of a list of tags. */
    tagOperators: { is: "Has", isNot: "Doesn't Have" },
    removeTag: (tag: string) => `Remove ${tag}`,
    operators: {
      is: "Is",
      isNot: "Is Not",
      contains: "Contains",
      doesNotContain: "Doesn't Contain",
      matches: "Matches",
      doesNotMatch: "Doesn't Match",
      over: "Is Over",
      under: "Is Under",
    },
    /** A Source condition's values, by where a download comes from (`DownloadSource`). */
    sources: {
      media: "Video Site",
      post: "Post",
      fileHost: "File Host",
      browser: "Browser",
      torrent: "Torrent",
    },
    /** A Kind condition's file type that was removed from Settings → File Types since: it matches nothing. */
    removedType: "Removed Type",
    sentence: {
      every: "Every download",
      matchingCase: "(matching case)",
      everythingElse: "Everything else",
      when: (conditions: string) => `When ${conditions}`,
      /** A manual rule's conditions, which don't decide when it applies. */
      manual: (conditions: string) => `Conditions: ${conditions}`,
      fields: {
        site: "the site",
        uploader: "the uploader",
        title: "the title",
        link: "the link",
        page: "the page",
        preset: "the preset",
        size: "the size",
      },
      operators: {
        is: "is",
        isNot: "isn't",
        contains: "contains",
        doesNotContain: "doesn't contain",
        matches: "matches",
        doesNotMatch: "doesn't match",
        over: "is over",
        under: "is under",
      },
      kind: (isNot: boolean, kind: string) => (isNot ? `it isn't ${kind}` : `it's ${kind}`),
      source: (isNot: boolean, source: string) =>
        isNot ? `it doesn't come from ${source}` : `it comes from ${source}`,
      /** A Tags condition: "it has the tag “cats”", "it has one of the tags “cats”, “dogs”". */
      hasTags: (tags: readonly string[], none: boolean) =>
        tags.length === 1
          ? `${none ? "it doesn't have" : "it has"} the tag ${tags[0]}`
          : `it has ${none ? "none" : "one"} of the tags ${tags.join(", ")}`,
      tagOperators: {
        contains: "a tag contains",
        doesNotContain: "no tag contains",
        matches: "a tag matches",
        doesNotMatch: "no tag matches",
      },
      /** A Tracker condition, which looks at each of a torrent's trackers. */
      trackerOperators: {
        is: "a tracker is",
        isNot: "no tracker is",
        contains: "a tracker contains",
        doesNotContain: "no tracker contains",
        matches: "a tracker matches",
        doesNotMatch: "no tracker matches",
      },
      sources: {
        media: "a video site",
        post: "a post",
        fileHost: "a file host",
        browser: "the browser",
        torrent: "a torrent",
      },
      quoted: (value: string) => `“${value}”`,
      /** A condition's values as alternatives: "X", "X or Bluesky", "X, Bluesky or Tumblr". */
      anyOf: (values: readonly string[]) =>
        values.length < 2 ? (values[0] ?? "") : `${values.slice(0, -1).join(", ")} or ${values[values.length - 1]}`,
    },
    confirmDelete: "Click again to delete",
    errors: {
      emptyFolder: (rule: number) => `Rule ${rule} needs a folder.`,
      emptyOverrideFolder: (rule: number) =>
        `A conditional folder of rule ${rule} is empty. Fill it in or remove it.`,
      noAction: (rule: number) =>
        `Rule ${rule} doesn't do anything yet. Pick a folder, a file name, a preset to start with, Download Right Away or how to unpack archives.`,
      circularPreset: (rule: number) =>
        `Rule ${rule} checks the kind, the preset or the size, so it can't pick the preset too. Remove that condition, or set Start As to Leave as Is.`,
      emptyValue: (rule: number) =>
        rule === 0 ? "A condition is empty. Fill it in or remove it." : `A condition of rule ${rule} is empty. Fill it in or remove it.`,
      invalidPattern: (rule: number) =>
        rule === 0 ? "A pattern isn't a valid regular expression." : `A pattern in rule ${rule} isn't a valid regular expression.`,
      invalidSize: (rule: number) =>
        rule === 0
          ? "A size isn't a number. Type one such as 30 or 1.5."
          : `A size in rule ${rule} isn't a number. Type one such as 30 or 1.5.`,
      fileName: (rule: number, problem: string) => `Rule ${rule}'s file name can't be used: ${problem}`,
      storage: "Couldn't save the rules.",
    },
  },
  tools: {
    names: {
      ytDlp: "yt-dlp",
      ffmpeg: "ffmpeg",
      deno: "Deno",
      galleryDl: "gallery-dl",
    },
    descriptions: {
      ytDlp: "Downloads videos and audio.",
      ffmpeg: "Merges video and audio, and converts formats. Comes with ffprobe.",
      deno: "Runs YouTube's player code for yt-dlp. Without it, some YouTube formats may be missing.",
      galleryDl: "Downloads posts of images, such as Instagram's and X's, and files on sites such as Gofile and Pixeldrain.",
    },
    /** Where each tool's official builds come from (the core's `catalog`). */
    hosts: {
      ytDlp: "GitHub",
      ffmpeg: "GitHub",
      deno: "GitHub",
      galleryDl: "Codeberg",
    },
    managed: "Tsundoku's Copy",
    external: "Your Copy",
    notSetUp: "Not set up.",
    stages: {
      connecting: "Looking for the latest release…",
      downloading: (received: string, total: string | null) =>
        total === null ? `Downloading… ${received}` : `Downloading… ${received} of ${total}`,
      verifying: "Checking the download…",
      installing: "Installing…",
      checking: "Making sure it runs…",
      updating: "Updating…",
      waiting: "Waiting for the downloads using it to finish…",
    },
    errors: {
      network: (host: string) => `Couldn't reach ${host}. Check your connection, then try again.`,
      notAnswering: (host: string) => `${host} isn't answering right now. Try again in a few minutes.`,
      /** After either when the copy in use still works, with whether Tsundoku tries again by itself. */
      copyKept: (name: string, triesAgain: boolean) =>
        triesAgain
          ? `Your current ${name} still works, and Tsundoku tries again in about an hour.`
          : `Your current ${name} still works.`,
      rateLimited: (host: string) => `${host} is limiting requests from this network. Try again in an hour.`,
      missingFromRelease: (file: string) => `The latest release is missing ${file}. Try again later.`,
      checksumMissing: (file: string) =>
        `The latest release lists no checksum for ${file}, so it can't be checked. Try again later.`,
      checksumMismatch: "The download doesn't match its checksum, so it wasn't installed. Try again.",
      blocked: (name: string) =>
        `Windows Security or your antivirus blocked or removed ${name}. Allow it there, then try again.`,
      fileMissing: "The file isn't there anymore.",
      ffprobeMissing: "ffprobe.exe must be in the same folder as ffmpeg.exe.",
      notThisTool: (name: string) => `This file isn't ${name}.`,
      wontRun: (name: string) => `${name} won't run.`,
      updateFailed: (name: string) => `${name} couldn't update.`,
      busy: (name: string) => `${name} is already being set up or updated.`,
      inUse: (name: string) => `${name} stayed in use by downloads, so it wasn't replaced. Try again once they finish.`,
      notManaged: (name: string) => `Only Tsundoku's own copy of ${name} can be updated.`,
      storage: "Couldn't write the tool's files.",
    },
  },
  setup: {
    /** The progress' name for screen readers, and its steps. */
    stepsLabel: "Setup Steps",
    steps: { folders: "Folders", tools: "Tools", extras: "Extras", ready: "Ready" },
    choicesTitle: "Where Things Go",
    choicesBody:
      "Before setting up its tools, Tsundoku asks where they and your downloads go, so nothing appears anywhere you didn't choose.",
    toolsFolder: "Tools",
    toolsFolderHint: "The programs Tsundoku downloads with, about 370 MB once set up.",
    toolsInDataFolder: "In Tsundoku's Data Folder",
    toolsFolderTitle: "Choose Where the Tools Go",
    toolsInAppData: "In AppData",
    toolsInAppDataDetail: (path: string, found: boolean) =>
      found
        ? `${path}, where an installed Tsundoku's tools already are: they're used as they are.`
        : `${path}, shared with an installed Tsundoku and kept on this PC.`,
    caches: "Tool Caches",
    cachesHint: "Sign-ins and site data the tools keep between downloads. You can change this later in Settings.",
    cachesInDataFolder: "In Tsundoku's Data Folder",
    cachesInUsualFolders: "In the Tools' Usual Folders",
    cachesUsualDetail: "Your user folder, where yt-dlp, gallery-dl and Deno keep them on their own.",
    downloadFolder: "Download Folder",
    downloadFolderHint:
      "Where downloads go, unless a rule or a preset picks another folder. You can change it later in Settings.",
    besideApp: "Next to Tsundoku",
    besideAppDetail: (path: string) => `${path}, which moves with Tsundoku to another drive.`,
    inDownloads: "In Your Downloads Folder",
    downloadFolderTitle: "Choose Where Downloads Go",
    chooseFolder: "Choose a Folder…",
    noFolderChosen: "Pick any folder.",
    back: "Back",
    title: "Set Up Your Tools",
    body: "Tsundoku downloads videos and image posts with four free tools. Use copies you already have, or let Tsundoku download its own and keep them up to date.",
    lookingForTools: "Looking for tools on this PC…",
    useThisCopy: "Use This Copy",
    foundDetail: (version: string, path: string) => `Version ${version} · ${path}`,
    downloadFresh: "Download Fresh",
    downloadDetail: (size: string | null, host: string) =>
      size === null
        ? `From ${host}. Tsundoku keeps it up to date.`
        : `${size} from ${host}. Tsundoku keeps it up to date.`,
    notFound: (size: string | null) =>
      size === null
        ? "Not found on this PC, so Tsundoku will download it."
        : `Not found on this PC, so Tsundoku will download it (${size}).`,
    toolReady: (version: string | null) => (version === null ? "Ready." : `Ready: version ${version}.`),
    continue: "Continue",
    downloadAndContinue: "Download and Continue",
    tryAgain: "Try Again",
    cancel: "Cancel",
    continueWithout: (name: string) => `Continue Without ${name}`,
    continueWithoutThem: "Continue Without Them",
    extras: {
      title: "Extras",
      body: "All optional, and off unless you turn them on. You can change them later in Settings.",
      skip: "Skip",
      addingLinks: "Adding Links",
      addingLinksHint: "Other ways to send links and downloads to Tsundoku.",
      watchClipboardHint: "Links you copy in any app go to Pending.",
      extensionHint: "Shows the file to install in Zen. The steps are in Settings.",
      torrents: "Torrents",
      torrentsHint: "Tsundoku downloads torrents too.",
      permission: "With Windows' Permission",
      permissionHint: "Windows asks you to confirm each of these once.",
      torrentFolderHint: "Not chosen yet. Tsundoku asks before your first torrent.",
    },
    ready: {
      title: "Tsundoku Is Ready",
      body: "Everything is set up.",
      addTitle: "Add Your First Link",
      addBody: "Copy a link, then use Paste Link at the top left.",
      settingsTitle: "Change Your Mind Anytime",
      settingsBody: "The folders, the tools and the extras are all in Settings.",
      start: "Start Using Tsundoku",
    },
  },
  settings: {
    tabsLabel: "Settings Categories",
    tabs: {
      general: "General",
      browserCapture: "Browser & Capture",
      accounts: "Accounts",
      downloads: "Downloads",
      torrents: "Torrents",
      advanced: "Advanced",
      info: "Info",
    },
    searchPlaceholder: "Search Settings",
    searchLabel: "Search Settings",
    searchClear: "Clear Search",
    searchNoResults: "No matching settings.",
    searchResultsLabel: "Matching Settings",
    notifications: "Notifications",
    interfaceBehavior: "Interface & Behavior",
    performance: "Performance",
    dataMaintenance: "Data & Maintenance",
    torrentsSeeding: "Seeding & Archives",
    torrentsSpeed: "Speed & Queue",
    torrentsFolders: "Folders & Open With",
    torrentsAdvanced: "Advanced",
    torrentsAdvancedHint:
      "Health color thresholds, listening port, DHT, encryption, peer limits and SOCKS5 proxy.",
    socks5Proxy: "SOCKS5 Proxy",
    proxyOff: "Off",
    portSummary: (port: number) => `Port ${port}`,
    tools: "Tools",
    loadingTools: "Checking the tools…",
    updateNow: "Update Now",
    updatesDaily: "Tsundoku updates it once a day.",
    checkForUpdates: "Check for Updates",
    update: "Update",
    download: "Download",
    useOwnCopy: "Use Tsundoku's Copy",
    chooseFile: "Choose File…",
    chooseFileTitle: (name: string) => `Choose ${name}`,
    programsFilter: "Programs",
    cancel: "Cancel",
    upToDate: "Up to date.",
    updatedTo: (version: string | null) => (version === null ? "Updated." : `Updated to version ${version}.`),
    installed: (version: string | null) => (version === null ? "Installed." : `Installed version ${version}.`),
    updateAvailable: (latest: string) => `Update available: ${latest}.`,
    updateAll: "Update All",
    updateAllHint: "Brings every tool Tsundoku keeps its own copy of up to its latest version. Copies you chose yourself are left as they are.",
    updatingAll: "Updating the tools…",
    nothingToUpdate: "None of the tools is Tsundoku's own copy, so there's nothing to update.",
    allUpToDate: "Every tool is up to date.",
    updatedTools: (names: string[], upToDate: number) =>
      `Updated ${listOf(names)}.` + (upToDate === 0 ? "" : upToDate === 1 ? " The other one is up to date." : " The others are up to date."),
    channel: "Update Channel",
    channels: {
      stable: "Stable",
      nightly: "Nightly",
    },
    channelHint: "Nightly gets fixes for sites sooner, but is tested less.",
    caches: "Caches",
    cachesHint: "Where the tools keep sign-ins and site data between downloads, from their next run on.",
    cacheLocations: {
      dataFolder: "Data Folder",
      usualFolders: "Usual Folders",
    },
    usualCacheFolders: "Each tool's own folder in your user folder.",
    downloads: "Downloads",
    adding: "Adding Links",
    watchClipboard: "Watch Clipboard",
    watchClipboardHint:
      "Links you copy in any app go to Pending while Tsundoku is open, even minimized or in the tray. Copies holding anything besides links are left alone, and so are links to sites Tsundoku can't download from and links already downloaded or in Downloads.",
    clipboardShortcut: "Clipboard Shortcut",
    clipboardShortcutHint:
      "Press it in any app to add the links you copied to Pending, as if you'd pasted them there. Works without Watch Clipboard.",
    noShortcut: "None",
    /** The keys of each clipboard shortcut, as the core's ClipboardShortcut::keys names them. */
    shortcutKeys: {
      ctrlAltD: "Ctrl+Alt+D",
      ctrlShiftD: "Ctrl+Shift+D",
      ctrlAltV: "Ctrl+Alt+V",
      altShiftD: "Alt+Shift+D",
    },
    downloadRightAway: "Download Right Away",
    downloadRightAwayHint:
      "Links the clipboard watcher, the shortcut or your browser adds start downloading once they're read, with the default preset or the one a rule picks, instead of waiting in Pending. A rule can turn this on or off for the links it matches. A link that needs something from you first, such as signing in, still waits there, and so does one downloaded before. Magnet links do the same in Torrents.",
    browserBookmark: "Send from Your Browser",
    browserBookmarkHint:
      "A bookmark that sends the page you're on to Pending in one click. Copy its address, add a new bookmark to your browser's toolbar (name it Send to Tsundoku, say) and paste the address as its URL. The first time, your browser asks whether to open Tsundoku.",
    copyBookmark: "Copy Bookmark Address",
    bookmarkCopied: "Copied. Paste it as the new bookmark's URL.",
    sendButtons: "Send Buttons on Instagram, X and YouTube",
    sendButtonsHint:
      "A Send to Tsundoku button on each Instagram and X post, each YouTube video and Short, and YouTube's thumbnails, that sends it to Pending in one click. It needs the Tampermonkey or Violentmonkey add-on in your browser.",
    copyUserscript: "Copy Userscript",
    userscriptHowTo:
      "Open Tampermonkey or Violentmonkey, create a new script, paste the userscript over everything in it, then save.",
    userscriptCopied: "Copied. Paste it into a new script.",
    clickNLoad: "Take Links from Click'n'Load Buttons",
    clickNLoadHint: (sites: string[]) =>
      `Pages on ${listOf(sites)} can send a folder's links here with their Click'n'Load button, once you've passed their check in your browser. Tsundoku listens on this PC only, and the links wait in Pending to be started. JDownloader uses the same port, so only one of them can take the links at a time.`,
    clickNLoadPortTaken: (port: number) =>
      `Another app is already listening on port ${port}, where Click'n'Load buttons send their links. Close it (JDownloader, say), then try again.`,
    clickNLoadFailed: "Tsundoku couldn't start listening for Click'n'Load buttons.",
    startPage: {
      title: "Start Page",
      choices: { lastVisited: "Last Visited", fixed: "Fixed Tab", smart: "Smart" },
      hints: {
        lastVisited: "Opens the tab you left it on: Downloads, Pending, Torrents, Feeds or History.",
        fixed: "Always opens the tab picked.",
        smart: "Opens the first tab with items waiting on you: Downloads (paused or failed), Torrents (ready, paused, or needing attention), Pending, then Feeds.",
      },
      fixedView: "Tab",
      switchWhenItemsArrive: "Switch to Relevant Tab When Items Arrive",
      switchWhenItemsArriveHint:
        "While Tsundoku's window isn't focused: a new download opens Downloads, a new link Pending, a new torrent Torrents.",
      switchToFeedsWhenFound: "Switch to Feeds When a Check Finds New Items",
    },
    showSizeTotals: "Show Size Totals",
    showSizeTotalsHint:
      "After the counts of Downloads, Pending and Torrents, and of their groups and bundles. A + means some sizes aren't known yet.",
    pickInFullPage: "Pick in Full Page",
    pickInFullPageHint:
      "A channel, playlist or account you add, or pick from in Pending, opens its list over the whole window. Esc brings it back into Pending.",
    prefetchProfiles: "Pre-Fetch Profiles Automatically",
    prefetchProfilesHint:
      "Pre-fetch the first page of new channels, playlists and accounts added to Pending so they open immediately when you're ready to pick.",
    tryAgain: "Try Again",
    desktopNotificationMode: "Desktop Notification Style",
    desktopNotificationModeHint:
      "Custom Stacking shows multiple alerts together without stealing focus; fullscreen and quiet hours are always respected.",
    notificationModes: {
      custom: "Custom Stacking",
      native: "Windows Native",
      off: "Off",
    },
    notificationCorner: "Screen Corner",
    notificationCorners: {
      br: "Bottom-Right",
      tr: "Top-Right",
      bl: "Bottom-Left",
      tl: "Top-Left",
    },
    notificationShowCountdown: "Show Countdown Bar",
    notificationSound: "Play Subtle Sound Cue",
    testNotificationSound: "Test Sound",
    notificationKeepHistory: "Keep Missed Alerts History",
    notificationKeepHistoryHint:
      "Shows the Notifications bell in the title bar and logs alerts suppressed during fullscreen or Do Not Disturb.",
    sendTestNotification: "Send Test Notification",
    notify: "Show Notifications",
    notifyHint:
      "While Tsundoku's window isn't in front: when a copied link is added or starts downloading, and when the shortcut or your browser adds links. Clicking one opens Tsundoku.",
    notifyFailures: "Notify When a Download Fails",
    notifyFailuresHint:
      "While Tsundoku's window isn't in front, with the download's title. Downloads that fail together are one notification.",
    notifyFinished: "Notify When Downloads Finish",
    notifyFinishedHint:
      "While Tsundoku's window isn't in front: once every download started has ended, with how many finished and how many failed.",
    customNotifications: "Use Custom Stacking Notifications",
    customNotificationsHint:
      "Show Tsundoku's own stacking toast cards above the taskbar instead of Windows notifications, so bursts stack and group together without stealing focus. Stays hidden over full-screen apps.",
    /** Settings → Feeds: what every followed source does unless it has its own choice (Edit). */
    watched: "Feeds",
    showNewOnceChecked: "Show New Items Once Checks Finish",
    showNewOnceCheckedHint:
      "Items found while a check runs wait until every source is checked. Items already in the list stay usable.",
    dormantAfter: "Sources Go Dormant After",
    dormantAfterHint:
      "A source without anything new for this long moves to Dormant in Feeds, where only you check it. A new item or Wake Up brings it back. Sources with their own schedule never move.",
    dormantNever: "Never",
    dormantDays: (days: number) => `${days} Days`,
    dormantYears: (years: number) => (years === 1 ? "1 Year" : `${years} Years`),
    newItemsStartHint: "For what checks find on every followed source. A source can pick its own under Edit.",
    watchedSchedule: {
      label: "Check Automatically",
      hint: "Checks followed sources on a schedule while Tsundoku runs, including in the tray. Failed checks wait for the next cycle.",
      modes: {
        off: "Off",
        auto: "Auto",
        manual: "Manual",
      },
      off: "Off",
      followGlobal: "Follow Global",
      manualOnly: "Manual Only",
      minInterval: "Minimum Interval",
      maxCap: "Maximum Cap",
      followGlobalCap: "Follow Global Cap",
      noCap: "No Cap",
      interval: "Interval",
      every: (hours: number) =>
        hours === 1
          ? "Every Hour"
          : hours === 24
            ? "Every 24 Hours"
            : hours > 24 && hours % 24 === 0
              ? `Every ${hours / 24} Days`
              : `Every ${hours} Hours`,
      daily: "Daily at a Time",
      timeLabel: "Check Time",
      sourceScheduleLabel: "Check Schedule",
      sourceScheduleHint: (globalSummary: string) =>
        `Follow Global uses Settings → Downloads → Feeds (${globalSummary}).`,
      menuLabel: "Check Schedule",
      editSchedule: "Edit Schedule…",
      autoRangeSummary: (min: string, max: string | null) =>
        max === null ? `Auto · ${min}+ (No Cap)` : `Auto · ${min}–${max}`,
      dailyAtSummary: (time: string) => `Daily at ${time}`,
      notifyNew: "Notify When Scheduled Checks Find New Items",
      notifyNewHint: "Shows one summary notification per scheduled run while Tsundoku's window isn't in front.",
      notifyNewNeedsSchedule:
        "Turn on Check Automatically under Downloads → Feeds, or enable a schedule on a source, to enable this.",
    },
    background: "Running in the Background",
    /** Its name in the sidebar's list of sections, where the full one doesn't fit. */
    backgroundShort: "In the Background",
    keepInTray: "Keep Running in the Tray",
    keepInTrayHint:
      "Closing the window leaves Tsundoku in the notification area, still downloading and watching the clipboard. Click its icon to open it, or right-click for Watch Clipboard, Start All Pending and Quit.",
    startWithWindows: "Start with Windows",
    startWithWindowsDevHint: "Tsundoku Dev never starts with Windows.",
    startWithWindowsHint:
      "Opens Tsundoku when you sign in to Windows. With Keep Running in the Tray on, it starts there, without its window.",
    appearance: "Appearance",
    theme: "Theme",
    themes: {
      auto: "Auto",
      light: "Light",
      dark: "Dark",
    },
    themeHint: "Auto follows Windows' light or dark mode.",
    backdrop: "Window Transparency",
    accent: "Accent Color",
    accentHint: "For main buttons, selections, progress bars and links.",
    accents: {
      indigo: "Indigo",
      teal: "Teal",
      green: "Green",
      amber: "Amber",
      rose: "Rose",
      purple: "Purple",
      custom: "Pick a Color",
    },
    customPicker: {
      dialog: "Custom Accent Color",
      saturationBrightness: "Saturation and Brightness",
      hue: "Hue",
      formatGroup: "Color Format",
      hex: "Hex Color",
      red: "Red",
      green: "Green",
      blue: "Blue",
      hslHue: "Hue",
      hslSaturation: "Saturation",
      hslLightness: "Lightness",
      copyHex: "Copy Hex",
      copyRgb: "Copy RGB",
      copyHsl: "Copy HSL",
      copied: "Copied",
      paste: "Paste Color",
      pasted: (hex: string) => `Pasted ${hex.toUpperCase()}`,
      pasteInvalid: "No Color in Clipboard",
      pasteUnavailable: "Clipboard Unavailable — Use Ctrl+V",
      swatchPicked: (hex: string) => `Picked · ${hex.toUpperCase()}`,
      swatchCurrent: (hex: string) => `Current · ${hex.toUpperCase()}`,
      swatchNormalized: "Normalized for Text Contrast",
      presetsGroup: "Preset Colors",
      noColor: "No Color",
      resetPrefix: "Default",
      reset: "Reset",
    },
    progressBarHeight: "Progress Bar Height",
    progressBarHeightHint:
      "Height of the border-hugging progress bars across Downloads, Torrents, Feeds and tool updates.",
    progressBarHeights: {
      normal: "Normal",
      medium: "Medium",
      tall: "Tall",
    },
    progressBarHeightHints: {
      normal: "4 px — compact default.",
      medium: "6 px — slightly easier to spot at a glance.",
      tall: "8 px — bold progress bar.",
    },
    virtualizeAbove: "Virtualize Lists Above",
    virtualizeAboveUnit: "items",
    virtualizeAboveHint:
      "Pending, Downloads and Torrents switch from animated groups to virtual scrolling above this many items. Set to 0 to always virtualize.",
    virtualizeAboveInvalid: "Enter a whole number from 0 to 5,000.",
    keyboardShortcuts: "Keyboard Shortcuts",
    shortcutActions: {
      paste:
        "Adds the links you copied, as Paste Link does, from anywhere but a text field: one shows its preview, several go to Pending.",
      typeLink: "Opens the field to type or edit a link, with its text selected.",
      views: (names: string[]) => `Open ${names.slice(0, -1).join(", ")} or ${names.at(-1)}, in the sidebar's order.`,
      delete: "Removes the ticked items in Pending or Torrents.",
      rename: "Renames the item whose details are open, the focused one, or the only one ticked.",
      clipboardShortcut: "Adds the links you copied to Pending from any app (Adding Links).",
    },
    folder: "Download Folder",
    folderHint: "Where downloads go, unless a rule or their preset picks another folder.",
    folderTitle: "Choose Where Downloads Go",
    cleanUpEmptyFolders: "Clean Up Empty Folders",
    cleanUpEmptyFoldersHint:
      "Automatically removes completely empty subfolders inside your download folder. Never touches the download folder itself, folders with any file (including desktop.ini), hidden dot-folders, links, or folders in use.",
    preferredHosts: {
      label: "Preferred Hosts",
      hint: "When a file is on several hosts, it's taken from the first of these that has it. Other hosts come after them, in Tsundoku's own order. Links already added stay on their host.",
      add: "Add Host…",
      moveUp: (name: string) => `Move ${name} Up`,
      moveDown: (name: string) => `Move ${name} Down`,
      remove: (name: string) => `Remove ${name}`,
    },
    atOnce: "Downloads at Once",
    atOnceHint: "How many downloads run at the same time.",
    perSite: "Downloads per Site",
    perSiteHint: "How many from one site run at the same time. The sites in Pacing have their own.",
    /** Downloads at Once and Downloads per Site without a limit. */
    unlimited: "Unlimited",
    rateLimit: "Speed Limit",
    rateLimitPlaceholder: "No Limit",
    rateLimitHint:
      "For each download, in bytes per second, with K, M or G after it, such as 500K, 2M or 1G. Leave it empty for no limit.",
    doubleClick: {
      title: "Double-Click Action",
      hint: "Choose what happens when you double-click a finished download or file. Space and middle-click always open the built-in previewer, and non-previewable files under In-App open their folder.",
      global: "Global",
      perFamily: "Per File Family",
      resetOverrides: "Reset Overrides",
      actions: {
        global: "Global",
        inApp: "In-App",
        system: "System",
        folder: "Folder",
      },
      families: {
        images: "Images",
        videos: "Videos",
        audio: "Audio",
        documents: "Documents",
        textAndCode: "Text & Code",
        archives: "Archives",
        executables: "Executables",
      },
      familyHints: {
        images: "JPG, PNG, GIF, WebP, SVG, TIFF, PSD",
        videos: "MP4, MKV, WebM, MOV, AVI",
        audio: "MP3, FLAC, WAV, OGG, Opus, M4A",
        documents: "PDF, EPUB, CBZ, CBR",
        textAndCode: "TXT, Markdown, HTML, JSON, subtitles, code",
        archives: "ZIP, 7Z, RAR",
        executables: "EXE, MSI, MSIX, BAT, CMD, PS1, VBS, REG",
      },
      confirmLaunchExecutables: "Confirm Before Launching Executables",
      confirmLaunchExecutablesHint:
        "When a double-click would launch an executable in Windows, show an inline warning and require a second double-click.",
    },
    invalidDownloadRateLimit:
      "Use a number above 0, with K, M or G after it if you like, such as 500K, 2M or 1G.",
    defaultPreset: "Default Preset",
    defaultPresetHint: "Picked on the preview card unless you choose another.",
    posts: "Posts of Images",
    postFileName: "File Name",
    postFileNameHint:
      "How each file of a post is named, before its extension. It needs {post} and {number} (or {numberIfMany}, the number only when there are several files), so every file gets a name of its own. Files downloaded before keep their names.",
    postFileNameExample: "For example:",
    useDefaultName: "Use Default",
    pixivBannedTags: "Pixiv Banned Tags",
    pixivBannedTagsHint:
      "Pixiv artworks and novels with any of these tags are dropped from Feeds and Watch Clipboard and auto-discarded in the Picker. Manual adds and Send Page always bypass this list. Matches Japanese or English tags (case-insensitive); use * for wildcards.",
    pixivBannedTagsPlaceholder: "Add a tag (e.g. R-18G, AI*)",
    removePixivBannedTag: (tag: string) => `Remove ${tag}`,
    pixivBannedTagsSaved: (count: number) =>
      count === 0 ? "Banned tags cleared." : count === 1 ? "1 banned tag saved." : `${count} banned tags saved.`,
    postNamePlaceholderHints: {
      account: "The account that posted, such as natgeo.",
      date: "The day it was posted, such as 2026-11-04.",
      /** A rule's file name shows it too, for a shared file's ID. */
      post: "The ID its site gives it, such as DfPQchkG1tg.",
      number: "The file's place in the post: 1 for the first.",
      numberIfMany:
        "The file's place in the post, only when several of its files are downloaded: a post of one file, or one file picked from it, gets none.",
      site: "The site, such as Instagram or X.",
      tags: "The post's tags as its site writes them, separated by commas, or nothing when it has none.",
      pages: "How many files the post holds (those it downloads).",
      tagsJa: "A Pixiv work's tags as Pixiv writes them, in Japanese.",
      tagsEn: "A Pixiv work's tags by their English names where Pixiv gives them.",
      tagsBoth: "A Pixiv work's tags in Japanese, each with its English name in brackets.",
      rating: "A Pixiv work's rating: General, R-18 or R-18G.",
      workType: "A Pixiv work's kind: Illustration, Manga or Animation.",
      ai: "AI when the artist marked the Pixiv work made by AI; nothing otherwise.",
      series: "The Pixiv series the work is part of; nothing otherwise.",
    },
    /** The optional service that measures everything Tsundoku sends and receives: its banner, then its settings row. */
    exactBandwidth: {
      title: "Exact Bandwidth",
      on: "On",
      off: "Off",
      offerTitle: "Turn On Exact Bandwidth",
      explanation:
        "Enable the Tsundoku service to make the bandwidth meter more accurate. Without it, small traffic outside downloads and torrents isn't counted. Windows will ask for permission once.",
      onExplanation:
        "The bandwidth meter counts everything Tsundoku sends and receives. Turning it off removes the Tsundoku service, which Windows asks permission for.",
      /** Under its name in the first-run setup. */
      setupDetail: "Adds the Tsundoku service, so the bandwidth meter counts all of Tsundoku's traffic.",
      turnOn: "Turn On\u2026",
      turnOff: "Turn Off\u2026",
      dismiss: "Dismiss",
      declined: "Windows' permission was declined, so nothing changed.",
      turnOnFailed: "Couldn't install the Tsundoku service. Try again.",
      turnOffFailed: "Couldn't remove the Tsundoku service. Try again.",
      notAnswering: "The Tsundoku service isn't answering, so the bandwidth meter shows its usual figures.",
    },
    longPaths: {
      title: "Windows Long Paths",
      enabled: "Enabled",
      disabled: "Disabled",
      enable: "Enable Long Paths",
      enableShort: "Enable\u2026",
      dontAskAgain: "Don't Ask Again",
      later: "Later",
      manualCommand: "Manual Command",
      copyCommand: "Copy Command",
      copied: "Copied",
      fallbackHeading: "Run Manually in Elevated PowerShell",
      fallbackNote: "Open PowerShell as Administrator, paste and run this command, then try your action again.",
      settingsDescription:
        "Allow longer folder and file names (especially for posts with many tags) without hitting Windows' 260-character limit. Windows Explorer and some other apps may still struggle with paths past 260 characters.",
      enabledConfirmation:
        "Windows Long Paths is enabled. Longer file names take effect from the next download.",
      cancelledMessage:
        "Administrator permission was declined. You can try again or run this command manually in an elevated PowerShell window.",
      failedMessage:
        "Couldn't update the Windows registry automatically. You can run this command manually in an elevated PowerShell window.",
      truncatedHeading: (title: string) =>
        `Windows Long Paths is disabled — tags were shortened for ${title}`,
      truncatedDetail:
        "Enable Windows Long Paths so future posts in deep folders keep more of their tags. Windows Explorer and some apps may still struggle past 260 characters.",
      errorHeading: (title: string) =>
        `Windows Long Paths is disabled — ${title} hit Windows' path length limit`,
      errorDetail:
        "Enable Windows Long Paths so downloads in deep folders aren't blocked by Windows' 260-character limit.",
      firstRunDetail:
        "Keeps long folder and file names from being cut short or failing at 260 characters.",
    },
    /** What the example under the field fills the placeholders with, and the extension it adds. */
    postNameSamples: {
      account: "natgeo",
      date: "2026-11-04",
      post: "DfPQchkG1tg",
      number: "1",
      numberIfMany: "1",
      site: "Instagram",
      tags: "space, mars",
      pages: "3",
      tagsJa: "原神",
      tagsEn: "Genshin Impact",
      tagsBoth: "原神 (Genshin Impact)",
      rating: "General",
      workType: "Illustration",
      ai: "AI",
      series: "Season 1",
    },
    postNameSampleExtension: "jpg",
    postNameErrors: {
      missingPlaceholder: (placeholder: string) =>
        `The name needs {${placeholder}}, so no two files get the same name.`,
      unknownPlaceholder: (name: string) =>
        `{${name}} isn't a placeholder. The buttons under the field insert the ones there are.`,
      forbiddenCharacter: (character: string) => `A file name can't contain ${character}.`,
    },
    chooseFolder: "Choose Folder…",
    useDefaultFolder: "Use Default",
    defaultFolder: (path: string) => `The default: ${path}`,
    torrents: "Torrents",
    seeding: "Seeding",
    /** When a torrent whose files are complete stops sharing them (`SeedUntil`). */
    seedUntilChoices: {
      ratioOrTime: { label: "Until a Ratio or a Time", detail: "It stops at whichever comes first." },
      stopped: { label: "Until Stopped", detail: "It seeds until you stop it on its row." },
      notAtAll: {
        label: "Don't Seed",
        detail:
          "It stops as soon as its files are complete. While it downloads, a torrent still shares the pieces it has, as every torrent does.",
      },
    },
    seedRatio: "Ratio",
    seedHours: "Hours",
    seedingHint: "The ratio is what a torrent uploaded over the size of its files. A change applies to the torrents seeding now.",
    afterSeedingArchives: "After Seeding Extracted Archives",
    afterSeedingArchivesHint:
      "What happens to a pure-archive torrent's archive files once seeding reaches its limit (or right after unpacking if seeding is off). Stopping seeding by hand, or an archive that couldn't be unpacked, always keeps them.",
    speedLimits: "Speed Limits",
    downloadLimit: "Download Speed Limit",
    uploadLimit: "Upload Speed Limit",
    speedLimitPlaceholder: "No Limit",
    torrentsAtOnce: "Torrents Downloading at Once",
    speedLimitsHint:
      "Speed limits are for every torrent together, in KiB/s by default, or with K, M or G after a number, such as 500, 10M or 1G. Leave one empty for no limit. Past the torrents downloading at once, the others wait in line; seeding ones don't count.",
    invalidTorrentSpeedLimit:
      "Use a number above 0 (in KiB/s by default), with K, M or G after it if you like, such as 500, 10M or 1G.",
    healthColors: "Health Colors",
    slowBelow: "Slow Below",
    slowFor: "For at Least",
    /** One of For at Least's choices. */
    slowForChoice: (seconds: number) =>
      seconds < 60 ? `${seconds} Seconds` : `${seconds / 60} ${seconds === 60 ? "Minute" : "Minutes"}`,
    healthColorsHint:
      "A downloading torrent is green at this speed or faster, amber once slower for this long, and red once without peers for as long.",
    peersPerTorrent: "Most Peers per Torrent",
    peersPerTorrentPlaceholder: "The Engine's Own",
    peersPerTorrentHint:
      "Leave it empty for the engine's own: as many as it can, within its limit for all torrents together. A change applies to the torrents running too.",
    notAPeerCount: "Enter a whole number from 2 to 1000.",
    proxy: "Proxy",
    proxyHint:
      "A SOCKS5 proxy, such as a VPN's. Peers, trackers and the names they're reached by all go through it, never around it: a proxy that can't be reached means no peers. While one is set, nothing listens on the port, no router is asked to forward it, and the DHT and Local Peer Discovery are off.",
    proxyHost: "Host",
    proxyHostPlaceholder: "No Proxy",
    proxyPort: "Port",
    proxyUser: "User Name",
    proxyUserPlaceholder: "None",
    proxyPassword: "Password",
    proxyPasswordKept: "Kept",
    proxyPasswordHint:
      "Kept encrypted for your Windows account, and left out of backups. Leave it empty to keep the one kept.",
    forgetProxyPassword: "Forget Password",
    notAProxyHost: "Enter the proxy's name or address, without spaces.",
    notAProxyPort: "Enter a port from 1 to 65535.",
    proxyOverrides: "While a proxy is set, Forward the Port, DHT and Local Peer Discovery are off, whatever they say here.",
    /** Settings → Torrents' group for the torrents' root folder (TorrentRoot, TSUN-083). */
    torrentRoot: "Torrent Folder",
    torrentRootHint:
      "Where torrents go when no rule places them, where archive-only torrents seed from while their contents unpack, and where Unfinished Torrents is by default. A rule can pick its own. Torrents already started stay where they are.",
    torrentRootNotChosen: "Not chosen yet. Torrents won't start until you choose a folder.",
    torrentRootFollows: "Your download folder, following it if it changes.",
    torrentRootTitle: "Choose the Torrent Folder",
    useDownloadFolder: "Use Download Folder",
    /** Settings → Torrents' group for where torrents download until finished (TorrentUnfinishedSettings). */
    unfinished: "Unfinished Torrents",
    unfinishedOn: "Download to a Separate Folder Until Finished",
    unfinishedOnHint:
      "A torrent's files move into its folder only once complete, so an app watching that folder, such as Hydrus or a media server, never takes half a file. Off, torrents download straight into their folders.",
    unfinishedFolder: "Folder",
    unfinishedFolderHint:
      "By default, Unfinished Torrents in the torrent folder, or at the top of the drive a torrent goes to when that's another drive, so its files move in an instant. A folder chosen on another drive means copying each torrent once it finishes, which takes a while for a large one.",
    unfinishedTitle: "Choose Where Torrents Download Until Finished",
    /** Settings → Torrents' group for .torrent files saved in a folder, apart from the Watched tab's sources. */
    fromFolder: "Add from a Folder",
    fromFolderOn: "Add .torrent Files Saved in This Folder",
    fromFolderOnHint:
      "A .torrent file saved there, by your browser for example, is added by itself, as a copied magnet link is, also one saved while Tsundoku was closed. Files already there when this is turned on are left alone, and so are subfolders.",
    fromFolderFolder: "Folder",
    fromFolderFolderHint: "Your Downloads folder, unless you choose another.",
    fromFolderTitle: "Choose the Folder .torrent Files Are Taken From",
    fromFolderMissing: "This folder can't be found. Tsundoku looks for it again every few seconds, and adds what was saved there once it's back.",
    fromFolderRecycle: "Move Each File to the Recycle Bin Once Added",
    /** Settings → Torrents' switches for what Windows opens with Tsundoku. */
    openWith: "Open with Tsundoku",
    openMagnets: "Open Magnet Links with Tsundoku",
    openTorrentFiles: "Open .torrent Files with Tsundoku",
    openWithDevHint: "Tsundoku Dev never opens these from Windows. They stay with Tsundoku.",
    openWithHint:
      "What you open from your browser, File Explorer or another app is added to Torrents. Ticking .torrent Files takes them from the app that has them now, unless Windows wants you to confirm it, and unticking gives them back.",
    reapplyFailed: "Couldn't register Tsundoku with Windows.",
    defaultAppsFailed: "Couldn't open Windows' Default Apps settings.",
    fromFolderRecycleHint:
      "Otherwise it stays where it is. A file whose torrent is in Torrents already or was downloaded before is left where it is.",
    connection: "Connection",
    torrentPort: "Port",
    torrentPortHint: "Peers connect in on this port. A change moves it at once, the torrents running going on.",
    notAPort: "Enter a port from 1024 to 65535.",
    portForwarding: "Forward the Port",
    portForwardingHint: "Asks your router to open the port by itself (UPnP and NAT-PMP), when it allows that.",
    dht: "DHT",
    dhtHint:
      "Finds peers without a tracker, and reads magnet links that name none. A private torrent never uses it. Off, a magnet link needs a tracker to be read.",
    localDiscovery: "Local Peer Discovery",
    localDiscoveryHint: "Finds peers on your home network.",
    requireEncryption: "Require Encryption",
    requireEncryptionHint:
      "Only encrypted connections, both ways: fewer peers, since some don't encrypt. Connections open when it's turned on stay until they end.",
    firewallNote:
      "The first time a torrent runs, Windows may ask whether Tsundoku can accept connections. Declined, torrents still download, but fewer peers can connect in.",
    /** What the engine says of its network, under the port (`NetworkStatus`). */
    network: {
      notRunning:
        "Nothing listens yet: the engine starts with the first magnet link read or torrent started, and what it finds shows here.",
      opening: (port: number) => `Opening port ${port}…`,
      listening: (port: number) => `Listening on port ${port}.`,
      elsewhere: (port: number, instead: number, taken: boolean) =>
        taken
          ? `Another program holds port ${port}, so it listens on port ${instead} instead.`
          : `Port ${port} couldn't be opened, so it listens on port ${instead} instead.`,
      failed: (port: number, taken: boolean) =>
        taken
          ? `Another program holds port ${port}, so no peer can connect in.`
          : `Port ${port} couldn't be opened, so no peer can connect in.`,
      forwardingOff: "Your router isn't asked to forward it.",
      noAnswer: "No router has answered the request to forward it yet.",
      forwarded: (by: string) => `Your router forwards it (${by}).`,
      forwardedAs: (port: number, by: string) => `Your router forwards its port ${port} to it (${by}).`,
      notForwarded: (by: string) => `Your router answered, and didn't forward it (${by}).`,
      /** A peer from outside the home network connected in over TCP: by IPv4, IPv6 or both. */
      connectedIn: (versions: string) =>
        `A peer from outside your network has connected in over ${versions}, so the port can be reached.`,
      connectedInV6Only: "A peer from outside your network has connected in over IPv6, none over IPv4 yet.",
      notConnectedInYet: "No peer from outside your network has connected in yet.",
      /** Through the proxy (`NetworkStatus::Proxied`). */
      proxied: (address: string) => `Peers and trackers are reached through the proxy at ${address}; nothing listens on the port.`,
      proxyConnected: "A torrent is connected to peers through the proxy.",
      proxyNotConnected: "No torrent is connected to a peer through it now.",
      proxyFailed: "The proxy couldn't be used, so no peer is reached until it can be.",
      /** How the router was asked (`PortMapper`). */
      mappers: { upnp: "UPnP", natPmp: "NAT-PMP" },
    },
    kilobytesPerSecond: "KB/s",
    /** A ratio, a time or a limit that isn't a number above 0. */
    notANumberAboveZero: "Enter a number above 0.",
    archives: "Archives",
    fileTypes: "File Types",
    unpackArchives: "Unpack Archives After Downloading",
    unpackArchivesHint:
      "Zip, 7z and rar archives, in one file or split into parts, are unpacked beside them. An archive split over several links is unpacked once its last part is downloaded. A rule can say otherwise for the downloads it matches, and a followed source for its own.",
    inspectRemoteZip: "Inspect Remote Archives",
    inspectRemoteZipHint:
      "When enabled, direct HTTP .zip, .7z, and .rar links that support byte ranges are peeked automatically so you can inspect contents or pick individual files before downloading. When off, you can still click Inspect Contents on any supported archive link or override per rule.",
    unpackPlace: "Where to Unpack",
    /** The places as the toggles name them, in Settings → Archives and a rule's editor. */
    unpackPlaceChoices: { smart: "Smart", inPlace: "In Place", archiveFolder: "Folder" },
    /** The places in full, where a sentence names one: a rule's line, Test a Link. */
    unpackPlaces: {
      smart: "Smart",
      archiveFolder: "In a Folder Named After the Archive",
      inPlace: "In Place",
    },
    /** A rule's or a watched source's own two choices, before the places (`unpackPlaceChoices`). */
    unpackChoices: { default: "Default", off: "Skip" },
    /** A rule's or a watched source's choice as a phrase: a rule's line, an open source's card. */
    leavesArchivesPacked: "Leaves archives packed",
    unpacksArchives: (place: string) => `Unpacks archives: ${place}`,
    afterUnpacking: "After Unpacking",
    afterUnpackingChoices: { recycleBin: "Recycle Bin", delete: "Delete", keep: "Keep" },
    /** The (?) beside Archives: what Where to Unpack's and After Unpacking's choices do. */
    archivesHelp: {
      label: "How Unpacking Works",
      unpackPlace: [
        "Smart puts an archive's one file or folder beside it as it is, and several in a folder named after the archive, so there's never a folder in a folder or a pile of loose files.",
        "In Place puts everything beside the archive as it is, with no folder made for it. Folder puts everything in a folder named after the archive, even a single file.",
        "When the archive is already in a folder with its name, as a rule's {title} gives, Smart and Folder use that folder rather than making another inside it.",
        "A name already taken gets “(2)”, so nothing is replaced. A rule can pick another way, or none, for the downloads it matches, and a followed source for its own, over the rules.",
      ],
      afterUnpacking: [
        "What happens to the archive, all its parts, once what it holds is beside it. Recycle Bin moves them there, where they can be put back from; Delete deletes them for good; Keep leaves them where they are.",
        "An archive that couldn't be unpacked is always kept, so Retry unpacks it without downloading again.",
      ],
      inspectRemoteZip: [
        "Uses HTTP Range requests to peek inside remote .zip, .7z, and .rar archives before downloading (up to 4 MiB of metadata).",
        "When you leave every file ticked, the whole archive downloads normally. For .zip, non-solid or multi-block solid .7z, and non-solid single-volume .rar archives, picking a subset fetches and extracts only the needed byte ranges straight into the destination folder.",
        "Single-block solid .7z and solid .rar archives still show a read-only preview of their contents and History indicators, then download in full.",
      ],
    },
    /** In Archives, where the passwords were before 0.2.6. */
    archivePasswordsElsewhere: "An archive that has a password is opened with the ones in Passwords, below.",
    passwords: "Passwords",
    passwordList: "Your Passwords",
    passwordListHint:
      "Tried in order on a link or an archive that needs a password, until one opens it. Type one and press Enter to add it. They're kept in Tsundoku's settings as they are, not hidden.",
    passwordListPlaceholder: "Add a Password",
    removePassword: (password: string) => `Remove ${password}`,
    passwordListSaved: (count: number) =>
      count === 0 ? "Saved: no passwords." : count === 1 ? "Saved: 1 password." : `Saved: ${count} passwords.`,
    savePastPasswords: "Save Past Passwords",
    savePastPasswordsHint:
      "A password you enter that opens a link or an archive is kept, apart from yours above, and tried after them the next time one is needed.",
    pastPasswordsKept: (count: number) => (count === 1 ? "1 past password is kept." : `${count} past passwords are kept.`),
    forgetPastPasswords: "Forget Past Passwords",
    confirmForgetPastPasswords: (count: number) =>
      `Click again to forget ${count.toLocaleString()} ${count === 1 ? "password" : "passwords"}`,
    forgetPastPasswordsFailed: "Couldn't forget the past passwords.",
    /** The (?) beside Passwords: what's tried on a link or an archive that needs a password, and what's kept. */
    passwordsHelp: {
      label: "How Passwords Are Tried",
      order: "What's Tried",
      orderParagraphs: [
        "When a link or an archive needs a password, Tsundoku tries your passwords first, in their order, then the past ones, and asks you only when none of them opens it.",
        "A link is tried with at most 20 passwords, and only with the past ones of its own site, since trying a password sends it to that site. An archive is opened on this PC, so every past password is tried on it, and so is the one that opened its link.",
      ],
      past: "Past Passwords",
      pastParagraphs: [
        "While Save Past Passwords is on, a password you enter on a link, a download or an archive is kept once it has opened it, with the site it came from. Past passwords never join your own list.",
        "Turning it off stops keeping and trying them, and leaves the ones kept until you forget them. They're kept in Tsundoku's data as they are, not hidden, and never written to a download's log or Copy Details.",
      ],
    },
    pacing: "Pacing",
    pacingIntro: "Some sites block accounts that read too fast, so Tsundoku goes easy on these.",
    pacedSites: { instagram: "Instagram", x: "X", pixiv: "Pixiv", tumblr: "Tumblr", fanbox: "Fanbox" },
    /** One line per site, around its fields: "X from [0] to [2] seconds, [1] at once". */
    pacingLine: { from: "from", to: "to", seconds: "seconds,", atOnce: "at once" },
    pauseFrom: (site: string) => `${site}: Shortest Pause`,
    pauseTo: (site: string) => `${site}: Longest Pause`,
    siteAtOnce: (site: string) => `${site}: Downloads at Once`,
    /** Around the hourly limit's field: "At most [No Limit] Instagram files an hour". */
    hourlyLimitLine: { before: "At most", after: "Instagram files an hour" },
    hourlyLimit: "Hourly Limit",
    hourlyLimitPlaceholder: "No Limit",
    pacingHelp: {
      label: "How Pacing Works",
      pause: "Pause",
      pauseParagraphs: (longest: number) => [
        "Before each file of a post, and between the site's links read in Pending, Tsundoku waits a random time in the site's range, up to " +
          `${longest} seconds. 0 to 0 is no pause.`,
        "Instagram starts with 3 to 5 seconds, Pixiv with 1 to 2, the others with 0 to 2.",
      ],
      atOnce: "At Once",
      atOnceParagraphs: [
        "How many of the site's downloads run at the same time: one to start with, three for Pixiv. The site's other downloads wait their turn while downloads from other sites go ahead.",
        "Each download running pauses on its own, so two at once read about twice as fast as one. This number takes the place of Downloads per Site, in Downloads, while Downloads at Once still limits every download together.",
      ],
      hourlyLimitParagraphs: [
        "Leave it empty for no limit. Once the past hour holds this many Instagram files, the next Instagram download waits, then continues by itself.",
      ],
    },
    browser: {
      title: "Browser Extension",
      extension: "Browser Extension",
      extensionHint: "Shows Tsundoku each download you start in the browser, so it can look at or take them.",
      take: "Take Browser Downloads",
      takeHint: "What happens to a download you start in the browser when no rule decides otherwise.",
      takeChoices: {
        take: {
          label: "Take",
          detail: "Tsundoku downloads the file itself, and the browser's own download is cancelled.",
        },
        adopt: {
          label: "Adopt",
          detail: "The browser downloads the file, then Tsundoku moves it to its folder and adds it to History.",
        },
        leave: {
          label: "Leave",
          detail: "The browser keeps its downloads. Tsundoku only notes below which ones it could have taken.",
        },
      },
      aBrowser: "A Browser",
      /** The browsers on this PC, one row each, with how to install the extension. A step's every other part is shown as
       * what to type or look for. */
      rows: {
        noBrowser: "No browser found on this PC.",
        connected: "Connected",
        connectedNow: (extension: string) => `Extension ${extension}, connected now`,
        connectedAgo: (extension: string, ago: string) => `Extension ${extension}, last connected ${ago}`,
        notSetUp: "Not set up yet",
        setUp: "Set Up",
        hideSteps: "Hide Steps",
        off: (browser: string) =>
          `The extension is set to Off in ${browser}, so Tsundoku sees no downloads. Turn it On from its button.`,
        older: (installed: string, shipped: string) =>
          `Its extension is ${installed}, and Tsundoku ships ${shipped}: install the new file.`,
        firefoxSteps: (browser: string): string[][] => [
          [
            "In ",
            "about:config",
            ", set ",
            "xpinstall.signatures.required",
            browser === "Firefox"
              ? " to false: Mozilla hasn't signed the extension. Only Firefox's Developer Edition and ESR allow it."
              : " to false: Mozilla hasn't signed the extension.",
          ],
          ["In ", "about:addons", ", click the gear, then Install Add-on From File…, and pick the file below."],
        ],
        chromiumSteps: (browser: string, address: string): string[][] => [
          [`In ${browser}, open `, address, " and turn on Developer Mode."],
          ["Click Load Unpacked and pick the folder below."],
        ],
        openPage: { firefox: "Open Add-ons Page", chromium: "Open Extensions Page" },
        copyAndOpen: (browser: string) => `Copy Address and Open ${browser}`,
        copied: "Address Copied",
        pasteIt: (browser: string) => `Address copied. Paste it in ${browser}'s address bar.`,
        showFile: "Show File",
        showFolder: "Show Folder",
        onceOnly: (browser: string) =>
          `Once only for each profile of ${browser}: Tsundoku keeps this folder up to date, and the extension follows by itself.`,
        eachVersion: "Tsundoku tells you when it has a newer file to install.",
      },
      helperFailed: "The browser can't start Tsundoku: its registration couldn't be written.",
      helperMissing:
        "The browser connection isn't registered for this copy yet. Repair it so the extension can reach Tsundoku.",
      helperOtherCopy: (path: string) => `Another copy holds the browser connection (${path}).`,
      repairConnection: "Repair Connection",
      repairFailed: "Couldn't repair the browser connection.",
      pipeFailed: "Tsundoku can't hear the browser: its connection couldn't be opened.",
      shortcutsHint:
        "Hold Alt while clicking a download to leave it to the browser, or Shift+Alt while clicking to download again even if downloaded before.",
      showFile: "Show Extension File",
      showFailed: "Couldn't show the extension's file.",
      packFailed: "Couldn't write the extension's file.",
      seen: "Seen in the Browser",
      clearSeen: "Clear",
      seenHint: "Since Tsundoku started, newest first. Nothing here is kept.",
      seenEmptyTitle: "Nothing Seen Yet",
      seenEmpty: "Downloads you start in the browser show here, with whether Tsundoku could have taken them.",
      unnamed: "Unnamed Download",
      taken: "Taken",
      adopted: "Adopted",
      duplicate: "Downloaded Before",
      sent: "Sent",
      downloadedBeforeAt: (date: string) => `Previously downloaded on ${date} — sent to Pending.`,
      wouldTake: "Would Take",
      left: "Left to the Browser",
      looking: "Looking…",
      caughtOnceStarted: "caught once started",
      afterRedirect: "after a redirect",
      answeredIn: (ms: number) => `answered in ${ms} ms`,
      browserFinished: "finished in the browser",
      browserCancelled: "cancelled in the browser",
      browserFailed: "failed in the browser",
      reasons: {
        refused: (status: number) => `The site answered Tsundoku with ${status} instead of the file.`,
        page: "A web page came instead of the file.",
        noSize: "The site didn't say the file's size.",
        otherSize: (site: string, browser: string) => `The site gave ${site}, and the browser was told ${browser}.`,
        noAnswer: "The site didn't answer in time.",
        unreachable: "Tsundoku couldn't reach the site.",
        redirects: "Too many redirects.",
        notWeb: "Not a web address.",
        late: (seconds: string) => `Tsundoku's answer took ${seconds} s, too late to take it.`,
        noReply: "Tsundoku's answer didn't reach the browser in time.",
        form: (method: string) => `A form's answer (${method}), which can't be asked for twice.`,
        pickedFolder: "Saved to a chosen folder instead of the browser's default download folder.",
        notTorrent: "The file wasn't a valid .torrent.",
        rule: (rule: number, name: string | null) =>
          rule === 0
            ? name
              ? `Left to the browser by ${name}.`
              : "Left to the browser by Leave to Browser."
            : name
              ? `Left to the browser by ${name} (Rule ${rule}).`
              : `Left to the browser by Rule ${rule}.`,
        bypassed: "You held Alt while clicking to leave it to the browser.",
      },
    },
    signIns: {
      title: "Sign-Ins",
      siteSignIns: "Site Sign-Ins",
      siteSignInsHint:
        "Sign in to any site using Tsundoku's isolated window (capturing HttpOnly cookies), or import a Netscape cookies.txt file. Built-in sign-ins take priority over automatic browser cookies and stay encrypted for your Windows account, out of backups.",
      signInToSite: "Sign In to a Site…",
      importCookiesFile: "Import cookies.txt…",
      chooseCookiesFileTitle: "Choose a Netscape cookies.txt File",
      cookiesFileFilter: "Netscape Cookie Files",
      openSignInWindow: "Open Sign-In Window",
      siteUrlLabel: "Site or Login URL",
      siteUrlPlaceholder: "e.g. exhentai.org or https://x.com/i/flow/login",
      labelFieldLabel: "Account Label",
      labelPlaceholder: "Optional name (e.g. Main Account)",
      siteDomainOptionalLabel: "Site Domain",
      siteDomainOptionalPlaceholder: "Optional (detected from file if blank)",
      chosenFileLabel: (name: string) => `Selected: ${name}`,
      chooseFileButton: "Choose File…",
      importAction: "Import",
      cancelAction: "Cancel",
      saveSignInAction: "Save Sign-In",
      discardAction: "Discard",
      showWindowAction: "Show Window",
      goAction: "Go",
      navigateUrlLabel: "Window Address",
      navigateUrlPlaceholder: "Go to another login or confirmation page URL…",
      activeWindowNotice: (site: string) =>
        `Sign in inside ${site}'s window, navigate to the logged-in page if needed, then click Save Sign-In.`,
      closedWindowCaptured: (site: string, count: number) =>
        `${site}'s sign-in window closed with ${count.toLocaleString()} captured cookies. Save them now or discard this session.`,
      emptySiteSignIns: "No saved site sign-ins yet.",
      builtInBadge: "Built-In",
      importedBadge: "Imported",
      cookieCount: (count: number) => (count === 1 ? "1 cookie" : `${count.toLocaleString()} cookies`),
      updatedAgo: (ago: string) => `Updated ${ago}`,
      refreshAction: "Refresh…",
      replaceAction: "Replace…",
      renameAction: "Rename",
      saveNameAction: "Save",
      removeAction: "Remove",
      siteSignInSaved: (label: string) => `Saved sign-in for ${label}.`,
      siteSignInRemoved: (label: string) => `Removed sign-in for ${label}.`,
      siteErrors: {
        invalidSite: "Enter a valid website domain or URL (such as exhentai.org).",
        noCookies: "No valid non-expired cookies were found yet. Make sure you finished signing in before saving.",
        invalidCookieFile: "That file could not be read as a Netscape cookies.txt file.",
        notFound: "That saved site sign-in was not found.",
        storage: "Couldn't store the encrypted site sign-in on disk.",
        chooseFileFirst: "Choose a cookies.txt file to import first.",
      },
      pixiv: "Pixiv",
      signedInAs: (name: string, account: string) => (account ? `Signed in as ${name} (${account})` : `Signed in as ${name}`),
      signedOut: "Not signed in",
      signIn: "Sign In…",
      signOut: "Sign Out",
      pixivHint:
        "Pixiv needs Tsundoku signed in to it, rather than your browser's cookies. Sign In opens Pixiv's own login page in a window of Tsundoku's: sign in there once with your pixiv account. Tsundoku never sees your password, and keeps the sign-in encrypted for your Windows account, out of backups.",
      waiting: "Finish signing in in Pixiv's window.",
      fanbox: "Fanbox",
      fanboxSignedIn: "Signed in with your pixiv account",
      fanboxHint:
        "Fanbox signs in with your pixiv account. Sign In opens Fanbox's sign-in in a window of Tsundoku's: continue there once as your pixiv account. Tsundoku then reads Fanbox in that window's session. Signing out of Fanbox leaves Pixiv signed in; signing out of Pixiv signs out of Fanbox too.",
      fanboxWaiting: "Finish signing in in Fanbox's window.",
      fanboxFailed: "Fanbox's sign-in didn't work.",
      checkHint:
        "Tsundoku reads your Pixiv messages for a warning about downloading too much when it starts using Pixiv, then every hour and every 100 files while it goes on, and pauses Pixiv's downloads when it finds one.",
      checked: (ago: string) => `Messages checked ${ago}: no warning.`,
      notChecked: "Messages not checked yet.",
      checking: "Reading your Pixiv messages…",
      checkNow: "Check Now",
      warned: "Pixiv warned your account: see the notice at the top.",
      notSignedIn:
        "Tsundoku can't read your Pixiv messages: Pixiv's website no longer counts its window as signed in. Sign in again to keep checking them.",
      signInAgain: "Sign In Again…",
      checkFailed: "Tsundoku couldn't read your Pixiv messages.",
      errors: {
        network: "Pixiv couldn't be reached. Check your connection, then sign in again.",
        refused: "Pixiv didn't accept the sign-in, which happens when it takes more than 30 seconds to finish. Sign in again.",
        storage: "The sign-in couldn't be saved in Tsundoku's data folder.",
      },
    },
    cookies: "Cookies",
    cookiesBrowser: "Read Cookies from",
    cookiesNone: "None",
    cookiesHint:
      "For links that need you signed in or old enough: Tsundoku reads your browser's cookies, as if you were browsing there. Automatic picks the browser profile signed in to each site.",
    chromiumWarning: (browser: string) =>
      `${browser} locks its sign-ins, so they come through Tsundoku's extension in it, while ${browser} is open. Firefox and Zen need neither.`,
    browsers: {
      automatic: "Automatic",
      firefox: "Firefox",
      zen: "Zen",
      libreWolf: "LibreWolf",
      floorp: "Floorp",
      waterfox: "Waterfox",
      chrome: "Chrome",
      edge: "Edge",
      brave: "Brave",
      opera: "Opera",
      vivaldi: "Vivaldi",
      chromium: "Chromium",
      dia: "Dia",
      tsundoku: "Tsundoku Sign-In",
    },
    saved: "Saved.",
    sites: {
      title: "Supported Sites",
      intro:
        "Every site Tsundoku can download from. Sites that need an account show which browser profiles are signed in to them; Tsundoku uses the most recent one.",
      loading: "Listing the supported sites…",
      search: "Search Sites",
      signedIn: "Signed In",
      notSignedIn: "Not Signed In",
      allSites: (count: number) => `All Sites (${count.toLocaleString()})`,
      noMatches: "No sites match.",
      profile: (browser: string, profile: string) => `${browser} · ${profile}`,
      signInHint: (site: string) => `Sign in to ${site} in a browser`,
      imagesNotSetUp: "Image sites such as Pixiv and DeviantArt are listed once image downloads are set up in Tools.",
    },
    about: "About",
    dataFolder: "Data Folder",
    dataFolderHint: "Settings, the history, the tools and each download's log.",
    openDataFolder: "Open Folder",
    dataFolderOpenFailed: "Couldn't open the data folder.",
    removedLinks: "Removed Links",
    removedLinksHint: (count: number) =>
      count === 0
        ? "No removed links are remembered right now."
        : `${count.toLocaleString()} previously removed ${count === 1 ? "link" : "links"} remembered so re-adding them stays quiet under Removed Before.`,
    clearRemovedLinks: "Clear Removed Links",
    removedLinksCleared: (count: number) =>
      count === 0
        ? "No removed links were stored."
        : `Cleared ${count.toLocaleString()} remembered ${count === 1 ? "link" : "links"}.`,
    removedLinksClearFailed: "Couldn't clear removed links.",
    debugLog: "Debug Log",
    debugLogHint:
      "Writes what happens to each link and download, with the time, to find why one failed. Passwords are never written.",
    debugLogModes: {
      off: "Off",
      on: "On",
      advanced: "Advanced",
    },
    debugLogModeHints: {
      off: "Nothing is written.",
      on: "Writes one log for 7 days, then turns off.",
      advanced: "Always on: a new log every 7 days, keeping the one before.",
    },
    /** While On writes its log: its last day, in the reader's format. */
    debugLogOnUntil: (lastDay: string) => `On until ${lastDay}, then it turns off.`,
    /** While Advanced writes its log: the first and last days of the log being written, in the reader's format. */
    debugLogAdvanced: (firstDay: string, lastDay: string) =>
      `This log covers ${firstDay} to ${lastDay}. The one before it is kept too.`,
    openDebugLog: "Open Log",
    showDebugLog: "Show in Folder",
    exportDebugLog: "Export Log…",
    debugLogExport: {
      title: "Export Debug Log",
      subtitle: "Passwords, cookies, Authorization headers, tracker passkeys, and auth tokens are always removed.",
      timeRange: "Time Range",
      ranges: {
        lastHour: "Last Hour",
        last24Hours: "Last 24 Hours",
        currentLog: "Current Log",
        allKeptLogs: "All Kept Logs",
      },
      includeSummary: "Include App & Tools Summary",
      includeSummaryHint:
        "Prepends Tsundoku, Windows, tool, and libtorrent versions plus non-sensitive settings.",
      privacyHeading: "Privacy Redactions",
      privacy: {
        hidePaths: {
          label: "Hide Windows Username & Local Paths",
          hint: "Masks user folders and local Windows or network paths into <user> and <path>.",
        },
        redactUrlsToDomain: {
          label: "Redact URLs to Domain Only",
          hint: "Keeps the site domain while stripping paths, video IDs, query strings, and magnet links.",
        },
        hideTitlesAndCreators: {
          label: "Hide Titles, Filenames & Creator Names",
          hint: "Redacts quoted titles, media filenames, and uploader or creator labels.",
        },
        hideBrowserProfiles: {
          label: "Hide Browser Profile & Container Names",
          hint: "Masks browser profile names, profile folders, and Firefox/Zen container labels.",
        },
        redactIpsAndProxies: {
          label: "Redact IP Addresses & Proxy Hosts",
          hint: "Masks IPv4/IPv6 addresses and proxy hostnames while preserving version numbers.",
        },
      },
      previewHeading: "Sanitized Preview",
      previewStats: (lines: number, size: string) => `${lines.toLocaleString()} ${lines === 1 ? "line" : "lines"} · ${size}`,
      previewLoading: "Preparing sanitized preview…",
      previewEmpty: "No log entries match the selected time range.",
      previewTruncated: (shownLines: number, totalLines: number) =>
        `Showing the first ${shownLines.toLocaleString()} of ${totalLines.toLocaleString()} lines. Copying or saving exports the entire sanitized log.`,
      copyToClipboard: "Copy to Clipboard",
      copiedButton: "Copied",
      copiedStatus: "Copied sanitized log to clipboard.",
      saveToFile: "Save to File…",
      saveAsZip: "Save as .zip…",
      saveFileTitle: "Export Sanitized Debug Log",
      saveZipTitle: "Export Sanitized Debug Log Archive",
      logFilterName: "Log File",
      zipFilterName: "ZIP Archive",
      savedStatus: (fileName: string) => `Saved ${fileName}.`,
      exportFailed: "Couldn't export the debug log.",
      copyFailed: "Couldn't copy the debug log.",
    },
    debugLogVerbose: "Verbose Logging",
    debugLogVerboseHint:
      "Includes per-profile cookie probes, rule routing decisions, startup phase timings, torrent file scans, and slow UI calls. Passwords and cookies are still omitted.",
    debugLogSaveFailed: "Couldn't change the debug log.",
    debugLogOpenFailed: "Couldn't open the debug log.",
    errorBoundaryTitle: "Something Went Wrong",
    errorBoundaryMessage: "Tsundoku ran into an unexpected interface error.",
    errorBoundaryReload: "Reload Window",
    openDownloadFolder: "Open Folder",
    downloadFolderOpenFailed: "Couldn't open the download folder.",
    backup: "Back Up and Restore",
    backupHint:
      "Your settings, presets, folder rules and history in one file, to keep them safe or move them to another PC. The tools and logs aren't in it.",
    backUp: "Back Up…",
    restore: "Restore…",
    /** The name a new backup is offered, with today's date as 2026-11-06. */
    backupFileName: (date: string) => `Tsundoku Backup ${date}.zip`,
    backupDialogTitle: "Save a Backup",
    restoreDialogTitle: "Choose a Backup to Restore",
    backupFilter: "Tsundoku Backups",
    backupSaved: "Backup saved.",
    restoreTitle: "Restore This Backup?",
    restoreMessage:
      "Your settings, presets, folder rules and history will be replaced by the backup's. They're saved first as a backup in the data folder's backups folder, so restoring that undoes this. Tsundoku then restarts: downloads running now are paused, and can be resumed.",
    restoreConfirm: "Restore",
    backupErrors: {
      write: "Couldn't save the backup.",
      read: "Couldn't open this file.",
      notABackup: "This file isn't a Tsundoku backup, or it's damaged.",
      newerVersion: (version: string) =>
        `This backup was made by Tsundoku ${version}, which is newer than this one. Update Tsundoku, then restore it.`,
      storage: "Couldn't restore the backup, so nothing was changed.",
    },
  },
  /** Custom stacking notification overlay window (`ToastOverlay.tsx`). */
  notifications: {
    region: "Notifications",
    dismiss: "Dismiss Notification",
    openIn: (view: string) => `Open in ${view}`,
    targets: {
      pending: "Pending",
      queue: "Downloads",
      torrents: "Torrents",
      watched: "Feeds",
    },
  },
  packages: {
    addToPackage: "Add to Package…",
    addGroupToPackage: (count: number) => `Add ${counted(count, "Link", "Links")} to Package…`,
    removeFromPackage: "Remove from Package",
    removeGroupFromPackage: (count: number) => `Remove ${counted(count, "Link", "Links")} from Package`,
    activePackages: "Active Packages",
    recentPackages: "Recent Packages",
    newPackage: "New Package…",
    selectedPackage: (name: string) => `Package: ${name}`,
    noneSelected: "Package…",
    clearSelection: "No Package",
    mixedSummary: (count: number, eligible: number) =>
      `${count.toLocaleString()} of ${eligible.toLocaleString()} in a package`,
    header: {
      linkCount: (count: number) => counted(count, "link", "links"),
      startAll: (name: string) => `Start All in ${name}`,
      pauseAll: (name: string) => `Pause All in ${name}`,
      resumeAll: (name: string) => `Resume All in ${name}`,
      retryFailed: (name: string) => `Retry Failed in ${name}`,
      openFolder: (name: string) => `Open Folder for ${name}`,
      openFolderLabel: "Open Folder",
      edit: (name: string) => `Edit ${name}…`,
      editLabel: "Edit Package…",
      dissolve: (name: string) => `Dissolve ${name}`,
      dissolveLabel: "Dissolve Package",
      removeAll: (name: string) => `Remove All in ${name}`,
      cancelAll: (name: string) => `Cancel All in ${name}`,
      clearFinished: (name: string) => `Clear Finished in ${name}`,
      progress: (name: string) => `Downloading ${name}`,
      actions: (name: string) => `Actions for ${name}`,
    },
    dialog: {
      newTitle: "New Package",
      editTitle: "Edit Package",
      nameLabel: "Package Name",
      namePlaceholder: "e.g. Summer Anime 2026",
      baseFolderLabel: "Save In",
      baseFolderHint: "Base folder where this package saves.",
      browse: "Browse…",
      browseTitle: "Choose Package Base Folder",
      subfolderToggle: "Create Subfolder Named After Package",
      previewLabel: (folder: string) => `Saves in ${folder}`,
      previousMatchHint: (folder: string) => `Previously saved to ${folder}`,
      reuseDestination: "Reuse Destination",
      reusingBanner: (name: string) => `Reusing previous package ${name}.`,
      pastSuggestions: "Recent Matching Packages",
      create: "Create Package",
      resurrect: "Reuse Package",
      save: "Save Changes",
      doneMoveTitle: "Move Finished Downloads?",
      doneMoveMessage: (count: number, destination: string) =>
        `${count === 1 ? "1 finished download in this package is" : `${count} finished downloads in this package are`} already in Downloads. Move ${count === 1 ? "its file" : "their files"} to ${destination}, or leave finished files where they are?`,
      back: "Back",
      leaveFiles: "Leave Files in Place",
      moveFiles: "Move Finished Files",
    },
    dissolveConfirm: {
      title: (name: string) => `Dissolve ${name}?`,
      message: (paused: number) =>
        `${paused === 1 ? "1 paused download in this package goes" : `${paused} paused downloads in this package go`} back to the usual folder, losing what was downloaded so far. Unstarted items revert to rules, and finished files stay untouched.`,
      confirm: "Dissolve Package",
    },
    editResult: {
      moved: (count: number, folder: string) => `Moved ${counted(count, "finished file", "finished files")} to ${folder}.`,
      missing: (count: number) => `${counted(count, "finished file was", "finished files were")} missing on disk.`,
      failed: (count: number) => `${counted(count, "finished file", "finished files")} couldn't move.`,
      skippedRunning: (count: number) =>
        `${counted(count, "active download stays", "active downloads stay")} in the previous folder while running.`,
    },
    errors: {
      emptyName: "Enter a name for the package.",
      emptyFolder: "Choose a folder for the package.",
      notFound: "That package doesn't exist anymore.",
      storage: "Couldn't save the package.",
    },
  },
  mirrors: {
    pill: (count: number) => (count === 1 ? "+1 Mirror" : `+${count} Mirrors`),
    popoverTitle: "Available Mirrors",
    available: (count: number) => (count === 1 ? "1 Mirror Available" : `${count.toLocaleString()} Mirrors Available`),
    active: "Active",
    useThisMirror: "Use This Mirror",
    tryAnotherMirror: "Try Another Mirror",
    switchMirror: "Switch Mirror",
    switchMirrorMenu: "Switch Mirror…",
    switchMirrorAvailable: (count: number) => `Switch Mirror (${count} Available)`,
    knownMirrors: (count: number) => (count === 1 ? "1 Known Mirror" : `${count.toLocaleString()} Known Mirrors`),
    downloadAgainFrom: "Download Again From…",
    original: "Original",
    addedAsMirror: (title: string) => `Added as mirror to ${title}.`,
    status: {
      ready: "Ready",
      untried: "Untried",
      needsAccount: "Needs Account",
      dead: "Dead",
      failed: "Failed",
    },
    kind: {
      mirror: "Mirror",
      aggregator: "Mirror Page",
      shortLink: "Short Link",
    },
  },
  remoteZip: {
    inspectContents: "Inspect Contents",
    inspecting: "Inspecting…",
    showFiles: "Show Files",
    solidReadOnlyNote:
      "This is a solid archive, so individual files can't be downloaded separately. It will download in full.",
    fallback: {
      rangeNotSupported:
        "This server didn't support inspecting this archive remotely. It will download as the whole archive.",
      encrypted: "This archive is encrypted and can't be inspected remotely. It will download as the whole archive.",
      unsupportedCompression:
        "This archive uses a compression method that can't be extracted selectively. It will download as the whole archive.",
      unsafePath:
        "This archive contains unsafe paths and can't be extracted selectively. It will download as the whole archive.",
      centralDirectoryTooLarge:
        "This archive's file list is too large or took too many requests to inspect remotely. It will download as the whole archive.",
      multiPart:
        "Multi-part archives can't be inspected remotely. It will download as the whole archive.",
      empty: "This archive doesn't contain any downloadable files. It will download as the whole archive.",
      invalidArchive: "Couldn't read this archive's file list remotely. It will download as the whole archive.",
      network: "Couldn't reach the server to inspect this archive. Try again, or download the whole archive.",
    },
  },
  quickSettings: {
    buttonLabel: (view: string) => `${view} Settings`,
    allSettings: (view: string) => `All ${view} Settings…`,
    switchToFeedsNeedsAutoSwitch:
      "Turn on Switch to Relevant Tab When Items Arrive in Settings to enable this.",
  },
} as const
