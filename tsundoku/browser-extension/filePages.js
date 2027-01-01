/**
 * The pages of file hosts that only show a file's name to a person, past a "check you're a person" page: Tsundoku takes
 * the name from the title of the tab a person opened, and nothing else of the page. Another host only needs its domain
 * here and in Tsundoku's own list (`hosts::window_sites`), which its tests compare.
 */

/** Tsundoku's `hosts::window_sites`, by domain. */
export const FILE_PAGE_SITES = ['workupload.com', 'buzzheavier.com']

/**
 * A file page's address without its query, or null for any other page.
 * @param {unknown} url
 * @returns {string | null}
 */
export function filePageAddress(url) {
  let page
  try {
    page = new URL(String(url ?? ''))
  } catch {
    return null
  }
  if (!/^https?:$/.test(page.protocol) || page.pathname === '/') return null
  const isListed = FILE_PAGE_SITES.some((site) => page.hostname === site || page.hostname.endsWith(`.${site}`))
  return isListed ? page.origin + page.pathname : null
}

/**
 * The titles of the file pages among some tabs, private windows left out.
 * @param {readonly { url?: string, title?: string, incognito?: boolean }[]} tabs
 * @returns {{ url: string, title: string }[]}
 */
export function filePagesIn(tabs) {
  const pages = []
  for (const tab of tabs) {
    const url = tab?.incognito ? null : filePageAddress(tab?.url)
    const title = typeof tab?.title === 'string' ? tab.title.trim() : ''
    if (url && title) pages.push({ url, title: title.slice(0, 300) })
  }
  return pages
}
