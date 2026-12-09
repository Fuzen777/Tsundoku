// What the helper and the self-test's runner both need to know.

import os from 'node:os'
import path from 'node:path'

/** The helper's name for the browser: what the extension asks for, and the registry entry's name. */
export const HOST_NAME = 'tsundoku_browser_prototype'

/** The extension's ID (its manifest's), the only one the browser lets start the helper. */
export const EXTENSION_ID = 'tsundoku-browser-prototype@fuzen777'

/**
 * Where the prototype keeps what it writes: the helper's registration, its log, the files it took and the self-test's
 * runs. Never the app's data folder. `TSUNDOKU_PROTOTYPE_DIR` picks another folder.
 */
export function dataFolder() {
  if (process.env.TSUNDOKU_PROTOTYPE_DIR) return path.resolve(process.env.TSUNDOKU_PROTOTYPE_DIR)
  if (process.platform === 'win32') {
    const local = process.env.LOCALAPPDATA ?? path.join(os.homedir(), 'AppData', 'Local')
    return path.join(local, 'TsundokuBrowserPrototype')
  }
  const share = process.env.XDG_DATA_HOME ?? path.join(os.homedir(), '.local', 'share')
  return path.join(share, 'tsundoku-browser-prototype')
}
