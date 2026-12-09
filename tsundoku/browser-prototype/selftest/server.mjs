// The self-test's web server: a stand-in for the sites a download comes from. Every address is one case the
// prototype has to handle (a plain file, one behind a sign-in cookie, one behind its page, one that answers once…),
// and every request it gets is noted, so the report can say what the browser and the helper each asked.

import http from 'node:http'
import crypto from 'node:crypto'

const KIB = 1024

/** The bytes of a test file: the same for a name and a size every time, so the report can check what arrived. */
export function fileBytes(name, size) {
  const chunks = []
  let made = 0
  for (let counter = 0; made < size; counter += 1) {
    const block = crypto.createHash('sha256').update(`${name}:${counter}`).digest()
    chunks.push(block)
    made += block.length
  }
  return Buffer.concat(chunks).subarray(0, size)
}

export function sha256(bytes) {
  return crypto.createHash('sha256').update(bytes).digest('hex')
}

/** The files the server gives, by the name they're saved under. */
export const FILES = {
  'plain.bin': 256 * KIB,
  'cookie.bin': 64 * KIB,
  'referer.bin': 64 * KIB,
  // Big, and sent slowly, so the browser is still receiving it long after the hold ended.
  'once.bin': 4 * KIB * KIB,
  'octet.bin': 64 * KIB,
  'redirected.bin': 64 * KIB,
  'post.bin': 64 * KIB,
  'slow-helper.bin': 64 * KIB,
  'no-helper.bin': 64 * KIB,
  'restart.bin': 64 * KIB,
  'observe.bin': 64 * KIB,
  'off.bin': 64 * KIB,
  'wake.bin': 64 * KIB,
  // Sent slowly too: the browser is still receiving it when the helper's own request has its answer.
  'inline.txt': 2 * KIB * KIB,
}

/** The files given as plain attachments, with nothing asked of who wants them. */
const PLAIN = new Set(['plain.bin', 'slow-helper.bin', 'no-helper.bin', 'restart.bin', 'observe.bin', 'off.bin', 'wake.bin'])

/** The start page: it stays open through the run, and starts one last download when the runner says so. */
const START_PAGE = `<p>The self-test starts once the extension is loaded.</p>
<script>
  async function waitForWake() {
    for (;;) {
      const phase = await (await fetch('/selftest/phase')).text()
      if (phase === 'wake') {
        const frame = document.createElement('iframe')
        frame.src = '/file/wake.bin'
        document.body.append(frame)
        return
      }
      await new Promise((resolve) => setTimeout(resolve, 1000))
    }
  }
  waitForWake()
</script>`

function cookiesOf(request) {
  const cookies = new Map()
  for (const pair of (request.headers.cookie ?? '').split(';')) {
    const [name, ...value] = pair.trim().split('=')
    if (name) cookies.set(name, value.join('='))
  }
  return cookies
}

function page(response, status, body) {
  const html = `<!doctype html><meta charset="utf-8"><title>Tsundoku browser prototype</title>${body}`
  response.writeHead(status, { 'Content-Type': 'text/html; charset=utf-8', 'Content-Length': Buffer.byteLength(html) })
  response.end(html)
}

function file(response, name, { kind = 'application/octet-stream', attachment = true, slow = false } = {}) {
  const bytes = fileBytes(name, FILES[name])
  const headers = { 'Content-Type': kind, 'Content-Length': bytes.length }
  if (attachment) headers['Content-Disposition'] = `attachment; filename="${name}"`
  response.writeHead(200, headers)
  if (!slow) {
    response.end(bytes)
    return
  }
  // In pieces a little apart, so the download outlasts the hold by seconds.
  const piece = 256 * KIB
  let sent = 0
  const timer = setInterval(() => {
    if (response.destroyed) {
      clearInterval(timer)
      return
    }
    response.write(bytes.subarray(sent, sent + piece))
    sent += piece
    if (sent >= bytes.length) {
      clearInterval(timer)
      response.end()
    }
  }, 150)
}

/**
 * Starts the server on this PC only, on a free port. `requests` fills with what was asked: the path, the method, who
 * asked (the browser or the helper, told apart by the header the helper's self-test adds), the names of the cookies,
 * whether a Referer came, and the status answered.
 */
export async function startServer(token) {
  const requests = []
  const usedOnce = new Set()
  let phase = 'run'

  const server = http.createServer((request, response) => {
    const url = new URL(request.url, 'http://127.0.0.1')
    if (url.pathname === '/selftest/phase') {
      response.writeHead(200, { 'Content-Type': 'text/plain', 'Cache-Control': 'no-store' })
      return response.end(phase)
    }
    const cookies = cookiesOf(request)
    const note = {
      path: url.pathname + url.search,
      method: request.method,
      by: request.headers['x-tsundoku-selftest'] === 'helper' ? 'helper' : 'browser',
      cookies: [...cookies.keys()],
      session: cookies.get('session') ?? null,
      referer: request.headers.referer ?? null,
      status: 0,
    }
    requests.push(note)
    response.on('finish', () => {
      note.status = response.statusCode
    })
    const base = `http://${request.headers.host}`

    switch (url.pathname) {
      case '/selftest/start':
        if (url.searchParams.get('token') !== token) return page(response, 403, 'Wrong token.')
        return page(response, 200, START_PAGE)
      case '/set-cookie': {
        const value = url.searchParams.get('value') ?? ''
        response.setHeader('Set-Cookie', `session=${value}; Path=/; HttpOnly`)
        return page(response, 200, `<p>Signed in as ${value}.</p>`)
      }
      case '/page/plain.html':
        return page(response, 200, '<p>Only a page.</p>')
      case '/page/referer.html':
        return page(response, 200, '<script>location.href = "/file/referer.bin"</script>')
      case '/page/post.html':
        return page(
          response,
          200,
          '<form method="post" action="/file/post.bin"><input name="item" value="1"></form>' +
            '<script>document.forms[0].submit()</script>',
        )
      case '/page/download-attribute.html':
        return page(
          response,
          200,
          '<a id="link" download="named.txt" href="/file/inline.txt">Save</a>' +
            '<script>document.getElementById("link").click()</script>',
        )
      case '/file/cookie.bin':
        if (cookies.get('session') !== url.searchParams.get('expect')) return page(response, 403, 'Sign in first.')
        return file(response, 'cookie.bin')
      case '/file/referer.bin':
        if (!(request.headers.referer ?? '').startsWith(`${base}/page/`)) return page(response, 403, 'Not from here.')
        return file(response, 'referer.bin')
      case '/file/once.bin': {
        const once = url.searchParams.get('once') ?? ''
        if (usedOnce.has(once)) return page(response, 410, 'This link was used already.')
        usedOnce.add(once)
        return file(response, 'once.bin', { slow: true })
      }
      case '/file/octet.bin':
        return file(response, 'octet.bin', { attachment: false })
      case '/redirect/file':
        response.writeHead(302, { Location: '/file/redirected.bin' })
        return response.end()
      case '/file/redirected.bin':
        return file(response, 'redirected.bin')
      case '/file/post.bin':
        if (request.method !== 'POST') return page(response, 405, 'Post the form.')
        request.resume()
        return file(response, 'post.bin')
      case '/file/inline.txt':
        return file(response, 'inline.txt', { kind: 'text/plain; charset=utf-8', attachment: false, slow: true })
      default: {
        const name = url.pathname.startsWith('/file/') ? url.pathname.slice('/file/'.length) : ''
        if (PLAIN.has(name)) return file(response, name)
        return page(response, 404, 'Nothing here.')
      }
    }
  })

  await new Promise((resolve, reject) => {
    server.once('error', reject)
    server.listen(0, '127.0.0.1', resolve)
  })
  const base = `http://127.0.0.1:${server.address().port}`
  return {
    base,
    requests,
    /** What the start page is told when it asks: `wake` makes it start its download. */
    setPhase: (next) => {
      phase = next
    },
    close: () =>
      new Promise((resolve) => {
        server.closeAllConnections()
        server.close(resolve)
      }),
  }
}
