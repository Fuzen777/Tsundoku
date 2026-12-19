// On-demand content script for scanning images on the active tab when the popup's Images tab opens.
// Strictly passive until asked via `scanPageImages` message; performs zero background scanning.

;(() => {
  const MAX_SCANNED_IMAGES = 500
  const MAX_BG_ELEMENTS = 3000
  const LAZY_ATTRS = [
    'data-full-src',
    'data-hi-res-src',
    'data-original',
    'data-lazy-src',
    'data-src',
    'data-url',
  ]
  const IMAGE_FORMATS = new Set(['jpg', 'png', 'webp', 'gif', 'avif'])
  const FORMAT_ALIASES = new Map([
    ['jpg', 'jpg'],
    ['jpeg', 'jpg'],
    ['jfif', 'jpg'],
    ['pjpeg', 'jpg'],
    ['png', 'png'],
    ['webp', 'webp'],
    ['gif', 'gif'],
    ['avif', 'avif'],
    ['bmp', 'bmp'],
    ['svg', 'svg'],
    ['ico', 'ico'],
  ])
  const QUERY_FORMAT_KEYS = ['format', 'fm', 'f', 'ext']

  function normalizeImageKey(rawUrl, baseUrl) {
    if (typeof rawUrl !== 'string') return ''
    const trimmed = rawUrl.trim()
    if (!trimmed || /^(?:data|blob|javascript|about):/i.test(trimmed)) return ''
    try {
      const parsed = new URL(trimmed, baseUrl || undefined)
      if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') return ''
      parsed.hash = ''
      return parsed.href
    } catch {
      return ''
    }
  }

  function inferImageFormat(url, mimeOrHint) {
    if (typeof mimeOrHint === 'string' && mimeOrHint.trim()) {
      const cleaned = mimeOrHint.trim().toLowerCase().split(';')[0]
      const sub = cleaned.includes('/') ? cleaned.split('/')[1] : cleaned
      const mapped = FORMAT_ALIASES.get(sub.replace(/\+xml$/, ''))
      if (mapped && IMAGE_FORMATS.has(mapped)) return mapped
    }
    if (typeof url === 'string' && url.trim()) {
      try {
        const parsed = new URL(url.trim())
        const extMatch = /\.([a-z0-9]{2,5})$/i.exec(parsed.pathname)
        if (extMatch) {
          const mapped = FORMAT_ALIASES.get(extMatch[1].toLowerCase())
          if (mapped && IMAGE_FORMATS.has(mapped)) return mapped
        }
        for (const key of QUERY_FORMAT_KEYS) {
          const param = parsed.searchParams.get(key)
          if (!param) continue
          const mapped = FORMAT_ALIASES.get(param.trim().toLowerCase())
          if (mapped && IMAGE_FORMATS.has(mapped)) return mapped
        }
      } catch {
        /* ignore */
      }
    }
    return 'other'
  }

  function isDirectImageUrl(url, baseUrl) {
    const normalized = normalizeImageKey(url, baseUrl)
    if (!normalized) return false
    try {
      const parsed = new URL(normalized)
      if (/\.(?:jpe?g|jfif|png|webp|gif|avif|bmp)$/i.test(parsed.pathname)) return true
      for (const key of QUERY_FORMAT_KEYS) {
        const value = parsed.searchParams.get(key)
        if (value && FORMAT_ALIASES.has(value.trim().toLowerCase())) {
          const mapped = FORMAT_ALIASES.get(value.trim().toLowerCase())
          if (mapped !== 'svg' && mapped !== 'ico') return true
        }
      }
    } catch {
      return false
    }
    return false
  }

  function parseBestSrcsetUrl(srcset, baseUrl) {
    if (typeof srcset !== 'string' || !srcset.trim()) return ''
    const entries = srcset.split(/,(?=\s*(?:[^\s,]+\s*(?:[0-9.]+[wx])?(?:,|$)))/i)
    let bestWidthUrl = ''
    let bestWidth = -1
    let bestDensityUrl = ''
    let bestDensity = -1
    let fallbackUrl = ''

    for (const rawEntry of entries) {
      const trimmed = rawEntry.trim()
      if (!trimmed) continue
      const parts = trimmed.split(/\s+/)
      const candidateUrl = normalizeImageKey(parts[0], baseUrl)
      if (!candidateUrl) continue
      if (!fallbackUrl) fallbackUrl = candidateUrl

      const descriptor = parts[1] ?? ''
      const widthMatch = /^(\d+)w$/i.exec(descriptor)
      if (widthMatch) {
        const width = Number.parseInt(widthMatch[1], 10)
        if (width > bestWidth) {
          bestWidth = width
          bestWidthUrl = candidateUrl
        }
        continue
      }
      const densityMatch = /^(\d+(?:\.\d+)?)x$/i.exec(descriptor)
      if (densityMatch) {
        const density = Number.parseFloat(densityMatch[1])
        if (density > bestDensity) {
          bestDensity = density
          bestDensityUrl = candidateUrl
        }
        continue
      }
      if (bestDensity < 1) {
        bestDensity = 1
        bestDensityUrl = candidateUrl
      }
    }

    return bestWidthUrl || bestDensityUrl || fallbackUrl
  }

  function imageFileName(url, format) {
    const ext = IMAGE_FORMATS.has(format) ? format : 'jpg'
    try {
      const parsed = new URL(url)
      const segment = parsed.pathname.split('/').filter(Boolean).at(-1) ?? ''
      if (segment) {
        const decoded = decodeURIComponent(segment).trim()
        if (decoded) {
          if (/\.(?:jpe?g|jfif|png|webp|gif|avif|bmp)$/i.test(decoded)) return decoded
          return `${decoded}.${ext}`
        }
      }
    } catch {
      /* ignore */
    }
    return `image.${ext}`
  }

  function hostOf(url) {
    try {
      return new URL(url).hostname.replace(/^www\./i, '').toLowerCase()
    } catch {
      return ''
    }
  }

  function elementDimensions(el) {
    const naturalW = Number(el?.naturalWidth) || 0
    const naturalH = Number(el?.naturalHeight) || 0
    if (naturalW > 0 || naturalH > 0) {
      return { width: Math.round(naturalW), height: Math.round(naturalH) }
    }
    if (typeof el?.getBoundingClientRect === 'function') {
      const rect = el.getBoundingClientRect()
      return {
        width: Math.max(0, Math.round(Number(rect?.width) || 0)),
        height: Math.max(0, Math.round(Number(rect?.height) || 0)),
      }
    }
    return { width: 0, height: 0 }
  }

  function extractCssUrls(value, baseUrl) {
    if (typeof value !== 'string' || !value.includes('url(')) return []
    const urls = []
    const re = /url\(\s*(['"]?)([^'")]+)\1\s*\)/gi
    for (const match of value.matchAll(re)) {
      const resolved = normalizeImageKey(match[2], baseUrl)
      if (resolved) urls.push(resolved)
    }
    return urls
  }

  function parentAnchorImageUrl(img, baseUrl) {
    let node = img?.parentElement ?? null
    for (let depth = 0; depth < 3 && node; depth += 1) {
      if (typeof node.matches === 'function' && node.matches('a[href]')) {
        const href = node.getAttribute?.('href') ?? ''
        const resolved = normalizeImageKey(href, baseUrl)
        if (resolved && isDirectImageUrl(resolved, baseUrl)) {
          return resolved
        }
        return ''
      }
      node = node.parentElement ?? null
    }
    return ''
  }

  function scanDocument(doc, win) {
    const pageUrl = String(win?.location?.href ?? doc?.location?.href ?? '')
    const pageTitle = String(doc?.title ?? '')
    const collected = new Map()

    function addCandidate({ url, previewUrl, alt, width, height, formatHint }) {
      const normalized = normalizeImageKey(url, pageUrl)
      if (!normalized) return
      const w = Math.max(0, Math.round(Number(width) || 0))
      const h = Math.max(0, Math.round(Number(height) || 0))
      const format = inferImageFormat(normalized, formatHint)
      const preview = normalizeImageKey(previewUrl, pageUrl) || normalized
      const cleanAlt = typeof alt === 'string' ? alt.trim() : ''

      const existing = collected.get(normalized)
      if (existing) {
        existing.width = Math.max(existing.width, w)
        existing.height = Math.max(existing.height, h)
        if (!existing.alt && cleanAlt) existing.alt = cleanAlt
        if (existing.format === 'other' && format !== 'other') existing.format = format
        if (existing.previewUrl === existing.url && preview !== normalized) existing.previewUrl = preview
      } else if (collected.size < MAX_SCANNED_IMAGES) {
        collected.set(normalized, {
          url: normalized,
          previewUrl: preview,
          name: imageFileName(normalized, format),
          alt: cleanAlt,
          host: hostOf(normalized),
          format,
          width: w,
          height: h,
        })
      }
    }

    // 1. <img> elements (with parent <picture><source>, srcset, lazy attrs, and full-res parent <a href>).
    const imgs = doc?.querySelectorAll?.('img') ?? []
    for (const img of imgs) {
      const dims = elementDimensions(img)
      const alt = img.getAttribute?.('alt') ?? ''
      let bestUrl = ''
      let formatHint = ''

      const parent = img.parentElement
      if (parent && String(parent.tagName ?? '').toLowerCase() === 'picture') {
        const sources = parent.querySelectorAll?.('source[srcset]') ?? []
        for (const source of sources) {
          const picked = parseBestSrcsetUrl(source.getAttribute?.('srcset'), pageUrl)
          if (picked) {
            bestUrl = picked
            formatHint = source.getAttribute?.('type') ?? ''
          }
        }
      }

      if (!bestUrl) {
        bestUrl = parseBestSrcsetUrl(img.getAttribute?.('srcset'), pageUrl)
      }
      if (!bestUrl) {
        for (const attr of LAZY_ATTRS) {
          const value = img.getAttribute?.(attr)
          const normalized = normalizeImageKey(value, pageUrl)
          if (normalized) {
            bestUrl = normalized
            break
          }
        }
      }
      const renderedSrc = normalizeImageKey(img.currentSrc || img.getAttribute?.('src'), pageUrl)
      if (!bestUrl) bestUrl = renderedSrc

      const fullHref = parentAnchorImageUrl(img, pageUrl)
      const targetUrl = fullHref || bestUrl
      if (targetUrl) {
        addCandidate({
          url: targetUrl,
          previewUrl: renderedSrc || bestUrl || targetUrl,
          alt,
          width: dims.width,
          height: dims.height,
          formatHint,
        })
      }
    }

    // 2. Standalone <picture><source srcset> elements without an <img>.
    const standaloneSources = doc?.querySelectorAll?.('picture source[srcset]') ?? []
    for (const source of standaloneSources) {
      const picked = parseBestSrcsetUrl(source.getAttribute?.('srcset'), pageUrl)
      if (!picked) continue
      const dims = elementDimensions(source.parentElement)
      addCandidate({
        url: picked,
        previewUrl: picked,
        alt: '',
        width: dims.width,
        height: dims.height,
        formatHint: source.getAttribute?.('type') ?? '',
      })
    }

    // 3. CSS background-image URLs (bounded element scan to avoid stalling huge DOMs).
    if (typeof win?.getComputedStyle === 'function' && typeof doc?.querySelectorAll === 'function') {
      const elements = doc.querySelectorAll('*')
      const limit = Math.min(elements.length, MAX_BG_ELEMENTS)
      for (let index = 0; index < limit; index += 1) {
        const el = elements[index]
        if (!el) continue
        const tag = String(el.tagName ?? '').toLowerCase()
        if (tag === 'html' || tag === 'head' || tag === 'script' || tag === 'style' || tag === 'meta' || tag === 'link') {
          continue
        }
        const inlineBg = el.style?.backgroundImage ?? ''
        const bgValue = inlineBg && inlineBg !== 'none' ? inlineBg : win.getComputedStyle(el)?.backgroundImage ?? ''
        if (!bgValue || bgValue === 'none' || !bgValue.includes('url(')) continue
        const urls = extractCssUrls(bgValue, pageUrl)
        if (urls.length === 0) continue
        const dims = elementDimensions(el)
        for (const url of urls) {
          addCandidate({
            url,
            previewUrl: url,
            alt: '',
            width: dims.width,
            height: dims.height,
            formatHint: '',
          })
        }
      }
    }

    return {
      pageUrl,
      pageTitle,
      images: Array.from(collected.values()),
    }
  }

  globalThis.TsundokuImageScan = {
    MAX_SCANNED_IMAGES,
    parseBestSrcsetUrl,
    inferImageFormat,
    isDirectImageUrl,
    scanDocument,
  }

  const extBrowser = typeof globalThis.browser !== 'undefined' ? globalThis.browser : null
  if (!extBrowser?.runtime?.onMessage || extBrowser.extension?.inIncognitoContext) {
    return
  }

  const GUARD = Symbol.for('tsundoku.imageScan')
  if (globalThis[GUARD]) return
  globalThis[GUARD] = true

  extBrowser.runtime.onMessage.addListener((message) => {
    if (message?.type !== 'scanPageImages') return undefined
    return Promise.resolve(scanDocument(document, window))
  })
})()
