import { addTorrentFile, checkLinkFile, linksInFileAt, linksInLinkFile, pickLinkFiles } from "./api"
import type { AddedTorrents } from "./bindings/AddedTorrents"
import type { FoundLinks } from "./bindings/FoundLinks"
import type { LinkFileError } from "./bindings/LinkFileError"
import { describeDownloadError, describeLinkFileError, type ErrorDescription } from "./errors"
import { strings } from "./strings"
import { addedTogether, NOTHING_ADDED } from "./torrents"

/** Over this many links, adding a dropped file's asks first, since checking them all takes a while. */
export const ASK_BEFORE_ADDING_OVER = 300

/** About how long checking a link takes: the tools start and answer, even for a site they turn down. */
const SECONDS_PER_LINK = 2.5

/** About how long checking this many links takes, in words: "about 25 minutes", "about 1.5 hours". */
export function checkingTime(links: number): string {
  const minutes = Math.max(1, Math.round((links * SECONDS_PER_LINK) / 60))
  if (minutes < 60) return strings.addBar.files.aboutMinutes(minutes)
  return strings.addBar.files.aboutHours(Math.round(minutes / 30) / 2)
}

export interface LinkFilesRead {
  /** Every link the files held, each once, in order. */
  links: string[]
  /** Every magnet link the files held, each once, in order: they go to the torrents. */
  magnets: string[]
  /** Every web link to a .torrent file the files held, each once, in order: fetched for the torrents, those that
   * aren't torrents then going on with `links`. */
  torrentFiles: string[]
  /** What adding the dropped .torrent files did: they're added as they're read, without the network. */
  torrents: AddedTorrents
  /** How many files were of a kind Tsundoku reads, whether or not they held any links. */
  readable: number
  /** The names of the files that held links. */
  sources: string[]
  /** Why files gave no links, each reason once (the names of files refused for the same reason are listed together). */
  problems: ErrorDescription[]
}

/** What one file gave: its links and magnet links, or, for a .torrent file, what adding it did. */
interface FileRead extends FoundLinks {
  torrents?: AddedTorrents
}

/** A file to read links from: its name, and how it's read. */
interface LinkSource {
  name: string
  read: () => Promise<FileRead>
}

/** The files the file dialog offers: those the core reads links from (`check_link_file`), which decides anyway. */
const LINK_FILE_EXTENSIONS = ["txt", "html", "htm", "url"]

/**
 * Reads files dropped on the window, one after another: the core checks each by its name and size before its bytes
 * are read, then reads its links from them (a text file, a bookmarks export or an Internet shortcut), or adds it to
 * the torrents (a .torrent file).
 */
export function readLinkFiles(files: readonly File[]): Promise<LinkFilesRead> {
  return readSources(
    files.map((file) => ({
      name: file.name,
      read: async () => {
        const kind = await checkLinkFile(file.name, file.size)
        const bytes = new Uint8Array(await file.arrayBuffer())
        if (kind !== "torrent") return linksInLinkFile(file.name, bytes)
        const torrents = await addTorrentFile(file.name, bytes).catch((error: unknown) => {
          throw {
            kind: "unreadable",
            name: file.name,
            detail: describeDownloadError(error).message,
          } satisfies LinkFileError
        })
        return { links: [], magnets: [], torrentFiles: [], torrents }
      },
    })),
  )
}

/** Asks for files of links on this PC (Choose File… in the empty views), and reads them, by the core: none when the
 * dialog is cancelled. */
export async function chooseLinkFiles(): Promise<LinkFilesRead | null> {
  const text = strings.addBar.files
  const paths = await pickLinkFiles(text.chooseTitle, text.chooseFilter, LINK_FILE_EXTENSIONS)
  if (paths.length === 0) return null
  return readSources(paths.map((path) => ({ name: path.split(/[\\/]/).pop() ?? path, read: () => linksInFileAt(path) })))
}

async function readSources(files: readonly LinkSource[]): Promise<LinkFilesRead> {
  const links = new Set<string>()
  const magnets = new Set<string>()
  const torrentFiles = new Set<string>()
  let torrents = NOTHING_ADDED
  const problems: ErrorDescription[] = []
  let readable = 0
  const sources: string[] = []
  for (const file of files) {
    try {
      const read = await file.read()
      for (const link of read.links) links.add(link)
      for (const magnet of read.magnets) magnets.add(magnet)
      for (const link of read.torrentFiles) torrentFiles.add(link)
      if (read.torrents) torrents = addedTogether(torrents, read.torrents)
      readable += 1
      if (read.links.length > 0 || read.magnets.length > 0 || read.torrentFiles.length > 0) sources.push(file.name)
    } catch (error) {
      if ((error as Partial<LinkFileError> | null)?.kind !== "unsupportedType") readable += 1
      const problem = describeLinkFileError(error, file.name)
      const same = problems.find((known) => known.message === problem.message)
      if (!same) problems.push(problem)
      else if (problem.detail) same.detail = same.detail ? `${same.detail}, ${problem.detail}` : problem.detail
    }
  }
  return {
    links: [...links],
    magnets: [...magnets],
    torrentFiles: [...torrentFiles],
    torrents,
    readable,
    sources,
    problems,
  }
}
