// The least of Marionette, the remote control Firefox-based browsers have built in (started with `-marionette`): enough
// for the self-test to install the packed extension as about:addons' Install Add-on From File does, to stay and not
// as a temporary add-on, and to open a page. A message is its length in bytes, a colon, then JSON: a command is
// [0, id, name, parameters] and its answer [1, id, error, result].

import net from 'node:net'

function pause(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms))
}

function dial(port) {
  return new Promise((resolve, reject) => {
    const socket = net.connect({ host: '127.0.0.1', port })
    socket.once('connect', () => resolve(socket))
    socket.once('error', reject)
  })
}

/**
 * Connects to the browser's remote control once it listens. `send` answers a command's result, or throws its error;
 * `isOpen` says whether the browser still holds the connection, which it does until it closes.
 */
export async function control(port, ms) {
  const until = Date.now() + ms
  let socket = null
  let refusal = null
  while (!socket && Date.now() < until) {
    try {
      socket = await dial(port)
    } catch (error) {
      refusal = error
      await pause(300)
    }
  }
  if (!socket) throw new Error(`The browser's remote control never answered on port ${port} (${refusal?.message}).`)

  const waiting = new Map()
  let open = true
  let buffer = Buffer.alloc(0)
  let nextId = 1
  socket.on('data', (chunk) => {
    buffer = Buffer.concat([buffer, chunk])
    let colon = buffer.indexOf(0x3a)
    while (colon > 0) {
      const length = Number(buffer.subarray(0, colon).toString())
      if (buffer.length < colon + 1 + length) return
      const message = JSON.parse(buffer.subarray(colon + 1, colon + 1 + length).toString('utf8'))
      buffer = buffer.subarray(colon + 1 + length)
      // The browser's greeting isn't an answer.
      if (Array.isArray(message)) waiting.get(message[1])?.(message[2], message[3])
      colon = buffer.indexOf(0x3a)
    }
  })
  socket.on('error', () => {})
  socket.on('close', () => {
    open = false
    for (const answer of [...waiting.values()]) answer({ message: 'the browser closed the connection' }, null)
  })

  function send(name, parameters = {}, waitMs = 60_000) {
    return new Promise((resolve, reject) => {
      const id = nextId
      nextId += 1
      const timer = setTimeout(() => {
        waiting.delete(id)
        reject(new Error(`${name} wasn't answered in time`))
      }, waitMs)
      waiting.set(id, (error, result) => {
        clearTimeout(timer)
        waiting.delete(id)
        if (error) reject(new Error(error.message ?? error.error ?? String(error)))
        else resolve(result)
      })
      const body = Buffer.from(JSON.stringify([0, id, name, parameters]))
      socket.write(Buffer.concat([Buffer.from(`${body.length}:`), body]))
    })
  }

  return { send, isOpen: () => open, close: () => socket.destroy() }
}

/** A port nothing listens on, for the browser's remote control. */
export function freePort() {
  return new Promise((resolve, reject) => {
    const server = net.createServer()
    server.once('error', reject)
    server.listen(0, '127.0.0.1', () => {
      const { port } = server.address()
      server.close(() => resolve(port))
    })
  })
}
