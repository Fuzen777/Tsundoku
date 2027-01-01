/**
 * What opening a file's page on a file host does, picked per host in the extension's options: nothing (until the person
 * turns it on), copy its link, or send it to Tsundoku. Only a page for one file or shared folder counts. Hosts people
 * also browse for other reasons (Google Drive, Dropbox, the Internet Archive…) are left out.
 */

/** Where the choices are kept: `{ [host ID]: 'copy' | 'send' }`, a host without one being off. */
export const HOST_PAGES_STORAGE_KEY = 'fileHostPages'

/** Whether any of it is on: the one switch over every host. */
export const HOST_PAGES_ON_STORAGE_KEY = 'fileHostPagesOn'

/** Hosts whose download also starts once their page's check is passed, when its link is sent: `{ [host ID]: true }`. */
export const HOST_STARTS_STORAGE_KEY = 'fileHostStarts'

/** @typedef {'off' | 'copy' | 'send'} HostPageAction */

const uuid = /^\/(?:[a-z]{2}\/)?dl?\/[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}\/?$/i

/** @type {readonly { id: string, name: string, domains: readonly string[], canStart?: boolean, isFilePage: (url: URL) => boolean }[]} */
export const FILE_HOSTS = [
  {
    id: 'mediafire',
    name: 'MediaFire',
    domains: ['mediafire.com'],
    isFilePage: ({ hostname, pathname, search }) =>
      !/^download\d/i.test(hostname) &&
      (/^\/(?:file|file_premium|download|folder)\/[a-z0-9]{11,}/i.test(pathname) ||
        (pathname === '/' && /^\?[a-z0-9]{11,}$/i.test(search))),
  },
  {
    id: 'mega',
    name: 'MEGA',
    domains: ['mega.nz', 'mega.co.nz'],
    // Without its key, after the "#", a link opens nothing.
    isFilePage: ({ pathname, hash }) =>
      (/^\/(?:file|folder)\/[\w-]+/.test(pathname) && hash.length > 1) || /^#F?![\w-]+![\w-]+/.test(hash),
  },
  {
    id: 'buzzheavier',
    name: 'Buzzheavier',
    domains: ['buzzheavier.com'],
    canStart: true,
    isFilePage: ({ pathname }) => /^\/(?:f\/)?[a-z0-9]{8,}\/?$/i.test(pathname),
  },
  {
    id: 'workupload',
    name: 'Workupload',
    domains: ['workupload.com'],
    isFilePage: ({ pathname }) => /^\/file\/\w+\/?$/.test(pathname),
  },
  {
    id: '1fichier',
    name: '1fichier',
    domains: ['1fichier.com'],
    isFilePage: ({ hostname, pathname, search }) =>
      pathname === '/' && (/^\?[a-z0-9]{10,}(?:&|$)/i.test(search) || /^[a-z0-9]{10,}\.1fichier\.com$/i.test(hostname)),
  },
  {
    id: 'gofile',
    name: 'GoFile',
    domains: ['gofile.io'],
    isFilePage: ({ pathname }) => /^\/d\/[\w-]+\/?$/.test(pathname),
  },
  {
    id: 'pixeldrain',
    name: 'Pixeldrain',
    domains: ['pixeldrain.com'],
    isFilePage: ({ pathname }) => /^\/[ul]\/\w+\/?$/.test(pathname),
  },
  {
    id: 'wetransfer',
    name: 'WeTransfer',
    domains: ['wetransfer.com'],
    isFilePage: ({ pathname }) => /^\/downloads\/[0-9a-f]{10,}\/\w+/i.test(pathname),
  },
  {
    id: 'swisstransfer',
    name: 'SwissTransfer',
    domains: ['swisstransfer.com'],
    isFilePage: ({ pathname }) => uuid.test(pathname),
  },
  {
    id: 'transfernow',
    name: 'TransferNow',
    domains: ['transfernow.net'],
    isFilePage: ({ pathname, searchParams }) =>
      /^\/(?:[a-z]{2}\/)?dl\/\w+/i.test(pathname) ||
      (/^\/(?:[a-z]{2}\/)?dltransfer\/?$/i.test(pathname) && searchParams.has('utm_source')),
  },
  {
    id: 'filemail',
    name: 'Filemail',
    domains: ['filemail.com'],
    isFilePage: ({ pathname }) => /^\/[dt]\/[a-z0-9]{8,}\/?$/i.test(pathname),
  },
  {
    id: 'filesfm',
    name: 'Files.fm',
    domains: ['files.fm', 'failiem.lv'],
    isFilePage: ({ pathname }) => /^\/[uf]\/\w+\/?$/.test(pathname),
  },
  {
    id: 'uploadee',
    name: 'upload.ee',
    domains: ['upload.ee'],
    isFilePage: ({ pathname }) => /^\/files\/\d+\//.test(pathname),
  },
  {
    id: 'icedrive',
    name: 'Icedrive',
    domains: ['icedrive.net'],
    isFilePage: ({ pathname }) => /^\/s\/\w+\/?$/.test(pathname),
  },
  {
    id: 'pcloud',
    name: 'pCloud',
    domains: ['pcloud.link', 'pcloud.com'],
    isFilePage: ({ hostname, pathname, search, hash }) =>
      (/\.pcloud\.link$/i.test(hostname) && pathname === '/publink/show' && /[?&]code=\w/.test(search)) ||
      (/^#page=publink&/.test(hash) && /&code=\w/.test(hash)),
  },
]

/**
 * The host whose file's or shared folder's page an address is, or null.
 * @param {unknown} address
 */
export function fileHostOf(address) {
  let url
  try {
    url = new URL(String(address ?? ''))
  } catch {
    return null
  }
  if (!/^https?:$/.test(url.protocol)) return null
  const host = FILE_HOSTS.find(({ domains }) =>
    domains.some((domain) => url.hostname === domain || url.hostname.endsWith(`.${domain}`)),
  )
  return host?.isFilePage(url) ? host : null
}

/**
 * The stored choices, with only hosts and actions that exist.
 * @param {unknown} stored
 * @returns {Record<string, 'copy' | 'send'>}
 */
export function normalizeHostPages(stored) {
  /** @type {Record<string, 'copy' | 'send'>} */
  const actions = {}
  for (const { id } of FILE_HOSTS) {
    const action = /** @type {any} */ (stored)?.[id]
    if (action === 'copy' || action === 'send') actions[id] = action
  }
  return actions
}

/**
 * Whether the switch over every host is on. Choices made before there was one count as turning it on.
 * @param {Record<string, unknown> | null | undefined} stored What the extension's storage holds.
 */
export function areHostPagesOn(stored) {
  const on = stored?.[HOST_PAGES_ON_STORAGE_KEY]
  return typeof on === 'boolean' ? on : Object.keys(normalizeHostPages(stored?.[HOST_PAGES_STORAGE_KEY])).length > 0
}

/**
 * What to store when the switch is turned: the choices are kept either way, and every host starts on Send the first time.
 * @param {boolean} on
 * @param {Record<string, unknown> | null | undefined} stored
 */
export function turnedHostPages(on, stored) {
  const isFirstTime = on && !stored?.[HOST_PAGES_STORAGE_KEY]
  return {
    [HOST_PAGES_ON_STORAGE_KEY]: on,
    ...(isFirstTime ? { [HOST_PAGES_STORAGE_KEY]: Object.fromEntries(FILE_HOSTS.map(({ id }) => [id, 'send'])) } : {}),
  }
}

/**
 * The hosts' choices in a few words, such as "13 Send, 1 Copy Link, 1 Off".
 * @param {Record<string, 'copy' | 'send'>} actions
 */
export function hostPagesSummary(actions) {
  const count = (action) => FILE_HOSTS.filter(({ id }) => (actions[id] ?? 'off') === action).length
  if (count('off') === FILE_HOSTS.length) return 'All Off'
  return [
    [count('send'), 'Send'],
    [count('copy'), 'Copy Link'],
    [count('off'), 'Off'],
  ]
    .filter(([hosts]) => hosts > 0)
    .map(([hosts, label]) => `${hosts} ${label}`)
    .join(', ')
}

/**
 * The stored hosts whose download starts by itself, with only those that can.
 * @param {unknown} stored
 * @returns {Record<string, true>}
 */
export function normalizeHostStarts(stored) {
  /** @type {Record<string, true>} */
  const starts = {}
  for (const { id, canStart } of FILE_HOSTS) {
    if (canStart && /** @type {any} */ (stored)?.[id] === true) starts[id] = true
  }
  return starts
}

/**
 * What to do about a tab whose page has just loaded: null for a private window, any other page, a host left off and
 * while the switch over them all is off.
 * @param {{ url?: string, incognito?: boolean }} tab
 * @param {Record<string, unknown> | null | undefined} stored What the extension's storage holds.
 * @returns {{ action: 'copy' | 'send', hostId: string, url: string } | null}
 */
export function hostPageAction(tab, stored) {
  if (!tab?.url || tab.incognito || !areHostPagesOn(stored)) return null
  const host = fileHostOf(tab.url)
  const action = host && normalizeHostPages(stored?.[HOST_PAGES_STORAGE_KEY])[host.id]
  return action ? { action, hostId: host.id, url: tab.url } : null
}

/**
 * What a confirmation calls a page: its title, or its address while that is still a check's.
 * @param {{ url: string, title?: string }} tab
 */
export function hostPageName({ url, title }) {
  const shown = title?.trim() ?? ''
  const isCheck = /^(?:just a moment|un instant|attention required)/i.test(shown)
  return shown && !isCheck ? shown : url.replace(/^https?:\/\/(?:www\.)?/i, '').split(/[?#]/)[0]
}
