// On-demand content script behind Send This Page: what the page shows and links to, for Tsundoku's Look for Files on This
// Page. Strictly passive until asked via `scanPageFiles`; Tsundoku decides what is worth listing (page_files.rs).

;(() => {
  const MAX_FOUND = 2000
  const MAX_TEXT = 200
  const MAX_ADDRESS = 4000
  const LAZY_ATTRS = ['data-full-src', 'data-original', 'data-lazy-src', 'data-src', 'data-url']
  const IMAGE_ADDRESS = /\.(?:jpe?g|jfif|png|webp|gif|avif|bmp|tiff?|heic|heif|jxl)$/i

  function wholeAddress(address, baseUrl) {
    const trimmed = typeof address === 'string' ? address.trim() : ''
    if (!trimmed) return ''
    try {
      const url = new URL(trimmed, baseUrl || undefined)
      if (!['http:', 'https:', 'magnet:'].includes(url.protocol) || url.href.length > MAX_ADDRESS) return ''
      return url.href
    } catch {
      return ''
    }
  }

  function leadsToImage(address) {
    try {
      return IMAGE_ADDRESS.test(new URL(address).pathname)
    } catch {
      return false
    }
  }

  function wordsOf(text) {
    return String(text ?? '')
      .replace(/\s+/g, ' ')
      .trim()
      .slice(0, MAX_TEXT)
  }

  function pixels(value) {
    const rounded = Math.round(Number(value) || 0)
    return rounded > 0 ? rounded : null
  }

  function imageAddress(img, baseUrl) {
    const largest = globalThis.TsundokuImageScan?.parseBestSrcsetUrl(img.getAttribute('srcset'), baseUrl)
    if (largest) return largest
    for (const name of LAZY_ATTRS) {
      const address = wholeAddress(img.getAttribute(name), baseUrl)
      if (address) return address
    }
    return wholeAddress(img.currentSrc || img.getAttribute('src'), baseUrl)
  }

  /** Every address in the page's order, each once per kind of element, without what a page hides in a frame. */
  function scanPageFiles(doc) {
    const baseUrl = doc.baseURI
    const found = []
    const seen = new Set()
    const add = (url, element, facts = {}) => {
      if (!url || found.length >= MAX_FOUND || seen.has(`${element} ${url}`)) return
      seen.add(`${element} ${url}`)
      found.push({ url, element, ...facts })
    }
    for (const node of doc.querySelectorAll('a[href], img, video, audio')) {
      const tag = node.tagName.toLowerCase()
      if (tag === 'a') {
        add(wholeAddress(node.getAttribute('href'), baseUrl), 'link', {
          text: wordsOf(node.textContent),
          download: node.hasAttribute('download'),
        })
        continue
      }
      if (tag === 'img') {
        // A link to a picture shows a thumbnail of it.
        const link = node.closest('a[href]')
        if (link && leadsToImage(wholeAddress(link.getAttribute('href'), baseUrl))) continue
        add(imageAddress(node, baseUrl), 'image', {
          text: wordsOf(node.getAttribute('alt')),
          width: pixels(node.naturalWidth),
          height: pixels(node.naturalHeight),
        })
        continue
      }
      const sources = [node.getAttribute('src'), ...Array.from(node.querySelectorAll('source[src]'), (source) => source.getAttribute('src'))]
      for (const source of sources) add(wholeAddress(source, baseUrl), tag)
    }
    return { title: wordsOf(doc.title), found }
  }

  globalThis.TsundokuPageScan = { MAX_FOUND, scanPageFiles }

  const extBrowser = typeof globalThis.browser !== 'undefined' ? globalThis.browser : null
  if (!extBrowser?.runtime?.onMessage || extBrowser.extension?.inIncognitoContext) return

  const GUARD = Symbol.for('tsundoku.pageScan')
  if (globalThis[GUARD]) return
  globalThis[GUARD] = true

  extBrowser.runtime.onMessage.addListener((message) => {
    if (message?.type !== 'scanPageFiles') return undefined
    return Promise.resolve(scanPageFiles(document))
  })
})()
