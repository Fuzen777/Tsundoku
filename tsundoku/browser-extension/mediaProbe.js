// Passive MAIN-world MediaSource / fetch / XHR observer for attributing blob: videos to real stream URLs.
// Never clones or reads response bodies; only observes URLs and headers.

;(() => {
  const GUARD = Symbol.for('tsundoku.mediaProbe')
  if (globalThis[GUARD]) return
  globalThis[GUARD] = true

  const EVENT_NAME = 'tsundoku:media-probe'
  const MAX_BLOB_MAP = 30
  const MAX_RECENT_URLS = 40
  const CORRELATION_WINDOW_MS = 4000
  const EMIT_THROTTLE_MS = 250

  let nextSourceId = 1
  const mediaSourceIds = new WeakMap()
  const sourceBufferMeta = new WeakMap()
  const sourceLastEmit = new Map()
  /** @type {Map<string, string>} blobUrl -> sourceId */
  const blobToSource = new Map()
  /** @type {Map<string, string[]>} sourceId -> blobUrls */
  const sourceToBlobs = new Map()
  /** @type {Array<{ url: string, mime: string, at: number }>} */
  const recentUrls = []

  function toAbsoluteHttpUrl(raw) {
    if (typeof raw !== 'string' || !raw) return null
    try {
      const parsed = new URL(raw, globalThis.location?.href)
      return parsed.protocol === 'http:' || parsed.protocol === 'https:' ? parsed.href : null
    } catch {
      return null
    }
  }

  function isLikelyMediaUrl(url, mime) {
    const lowerMime = String(mime || '').toLowerCase()
    if (
      lowerMime.includes('mpegurl') ||
      lowerMime.includes('dash+xml') ||
      lowerMime.startsWith('video/') ||
      lowerMime.startsWith('audio/mp4')
    ) {
      return true
    }
    try {
      const path = new URL(url).pathname.toLowerCase()
      return /\.(?:m3u8|mpd|mp4|m4v|webm|mkv|mov|ogv)$/i.test(path)
    } catch {
      return false
    }
  }

  function emit(detail) {
    try {
      document.dispatchEvent(new CustomEvent(EVENT_NAME, { detail }))
    } catch {
      /* ignore */
    }
  }

  function recordUrl(rawUrl, rawMime) {
    const url = toAbsoluteHttpUrl(rawUrl)
    if (!url) return
    const mime = String(rawMime || '').split(';')[0].trim().toLowerCase()
    if (!isLikelyMediaUrl(url, mime)) return
    const now = Date.now()
    const existingIdx = recentUrls.findIndex((entry) => entry.url === url)
    if (existingIdx >= 0) recentUrls.splice(existingIdx, 1)
    recentUrls.push({ url, mime, at: now })
    if (recentUrls.length > MAX_RECENT_URLS) {
      recentUrls.splice(0, recentUrls.length - MAX_RECENT_URLS)
    }
    emit({ kind: 'media', url, mime })
  }

  function getOrAssignSourceId(mediaSource) {
    let id = mediaSourceIds.get(mediaSource)
    if (!id) {
      id = `ms-${nextSourceId}`
      nextSourceId += 1
      mediaSourceIds.set(mediaSource, id)
    }
    return id
  }

  function rememberBlob(blobUrl, sourceId) {
    if (blobToSource.has(blobUrl)) blobToSource.delete(blobUrl)
    blobToSource.set(blobUrl, sourceId)
    while (blobToSource.size > MAX_BLOB_MAP) {
      const oldest = blobToSource.keys().next().value
      const oldSource = blobToSource.get(oldest)
      blobToSource.delete(oldest)
      const list = sourceToBlobs.get(oldSource)
      if (list) {
        const filtered = list.filter((entry) => entry !== oldest)
        if (filtered.length > 0) sourceToBlobs.set(oldSource, filtered)
        else {
          sourceToBlobs.delete(oldSource)
          sourceLastEmit.delete(oldSource)
        }
      }
    }
    const existing = sourceToBlobs.get(sourceId) ?? []
    if (!existing.includes(blobUrl)) {
      existing.push(blobUrl)
      sourceToBlobs.set(sourceId, existing)
    }
  }

  const mediaSourceCtors = []
  if (typeof globalThis.MediaSource === 'function') mediaSourceCtors.push(globalThis.MediaSource)
  if (
    typeof globalThis.ManagedMediaSource === 'function' &&
    globalThis.ManagedMediaSource !== globalThis.MediaSource
  ) {
    mediaSourceCtors.push(globalThis.ManagedMediaSource)
  }

  const originalCreateObjectURL = globalThis.URL?.createObjectURL
  if (typeof originalCreateObjectURL === 'function') {
    globalThis.URL.createObjectURL = function createObjectURL(obj) {
      const result = originalCreateObjectURL.call(this, obj)
      try {
        if (
          typeof result === 'string' &&
          result.startsWith('blob:') &&
          mediaSourceCtors.some((Ctor) => obj instanceof Ctor)
        ) {
          rememberBlob(result, getOrAssignSourceId(obj))
        }
      } catch {
        /* ignore */
      }
      return result
    }
  }

  for (const Ctor of mediaSourceCtors) {
    const proto = Ctor?.prototype
    const originalAddSourceBuffer = proto?.addSourceBuffer
    if (typeof originalAddSourceBuffer === 'function') {
      proto.addSourceBuffer = function addSourceBuffer(mimeType) {
        const buffer = originalAddSourceBuffer.call(this, mimeType)
        try {
          if (buffer && typeof buffer === 'object') {
            sourceBufferMeta.set(buffer, {
              sourceId: getOrAssignSourceId(this),
              mimeType: typeof mimeType === 'string' ? mimeType : '',
            })
          }
        } catch {
          /* ignore */
        }
        return buffer
      }
    }
  }

  const sourceBufferProto = globalThis.SourceBuffer?.prototype
  const originalAppendBuffer = sourceBufferProto?.appendBuffer
  if (typeof originalAppendBuffer === 'function') {
    sourceBufferProto.appendBuffer = function appendBuffer(data) {
      try {
        const meta = sourceBufferMeta.get(this)
        if (meta) {
          const now = Date.now()
          const last = sourceLastEmit.get(meta.sourceId) ?? 0
          if (now - last >= EMIT_THROTTLE_MS) {
            sourceLastEmit.set(meta.sourceId, now)
            const urls = recentUrls
              .filter((entry) => now - entry.at <= CORRELATION_WINDOW_MS)
              .map((entry) => entry.url)
            const blobs = sourceToBlobs.get(meta.sourceId) ?? []
            if (urls.length > 0 && blobs.length > 0) {
              for (const blobUrl of blobs) {
                emit({ kind: 'mse', blobUrl, urls, mime: meta.mimeType })
              }
            }
          }
        }
      } catch {
        /* ignore */
      }
      return originalAppendBuffer.call(this, data)
    }
  }

  const originalFetch = globalThis.fetch
  if (typeof originalFetch === 'function') {
    globalThis.fetch = function fetch(input, init) {
      const requestUrl =
        typeof input === 'string'
          ? input
          : typeof input?.url === 'string'
            ? input.url
            : input instanceof URL
              ? input.href
              : ''
      const promise = originalFetch.call(this, input, init)
      try {
        promise.then(
          (response) => {
            try {
              const contentType = response?.headers?.get?.('content-type') ?? ''
              const finalUrl = response?.url || requestUrl
              recordUrl(finalUrl, contentType)
            } catch {
              /* ignore */
            }
          },
          () => {
            /* ignore */
          },
        )
      } catch {
        /* ignore */
      }
      return promise
    }
  }

  const xhrProto = globalThis.XMLHttpRequest?.prototype
  const originalXhrOpen = xhrProto?.open
  const originalXhrSend = xhrProto?.send
  const xhrMeta = new WeakMap()

  if (typeof originalXhrOpen === 'function' && typeof originalXhrSend === 'function') {
    xhrProto.open = function open(method, url, ...rest) {
      try {
        xhrMeta.set(this, { url: typeof url === 'string' ? url : String(url ?? '') })
      } catch {
        /* ignore */
      }
      return originalXhrOpen.call(this, method, url, ...rest)
    }
    xhrProto.send = function send(body) {
      try {
        this.addEventListener(
          'loadend',
          () => {
            try {
              const meta = xhrMeta.get(this)
              const finalUrl = this.responseURL || meta?.url || ''
              const contentType = this.getResponseHeader?.('content-type') ?? ''
              recordUrl(finalUrl, contentType)
            } catch {
              /* ignore */
            }
          },
          { once: true },
        )
      } catch {
        /* ignore */
      }
      return originalXhrSend.call(this, body)
    }
  }
})()
