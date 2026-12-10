import {
  Archive,
  ArrowDown,
  ArrowDownUp,
  ArrowUp,
  AudioLines,
  BookOpen,
  Captions,
  Clock,
  Disc3,
  File,
  Film,
  HardDrive,
  Images,
  Layers,
  Magnet,
  Users,
  type LucideIcon,
} from "lucide-react"
import type { Torrent } from "../bindings/Torrent"
import type { TorrentProgress } from "../bindings/TorrentProgress"
import { strings } from "../strings"
import {
  torrentKind,
  torrentSlots,
  torrentTone,
  type TorrentCulprit,
  type TorrentKind,
  type TorrentTone,
} from "../torrents"
import { classes } from "./styles"

/** Each tone's look (DESIGN.md → Torrent Health): the tile tinted with it, and the stage and the stats it's about in
 * it. */
const TONES: Record<TorrentTone, { tile: string; text: string }> = {
  good: { tile: "bg-success/15 text-success", text: "text-success" },
  slow: { tile: "bg-warning/15 text-warning", text: "text-warning" },
  noPeers: { tile: "bg-danger/15 text-danger", text: "text-danger" },
  seeding: { tile: "bg-accent/15 text-accent", text: "text-accent" },
}

/** The icon of what a torrent holds (`TorrentKind`). */
const KIND_ICONS: Record<TorrentKind, LucideIcon> = {
  videos: Film,
  audio: AudioLines,
  images: Images,
  subtitles: Captions,
  archives: Archive,
  documents: BookOpen,
  other: File,
  discImages: Disc3,
  mixed: Layers,
}

interface TorrentPartProps {
  torrent: Torrent
  progress: TorrentProgress | null
}

/** A torrent's 40 px tile: what it holds (`torrentKind`), named by its hover text, or a magnet while its file list is
 * read; tinted with its tone (`torrentTone`): green, amber or red as it downloads, the accent as it seeds. */
export function TorrentTile({ torrent, progress }: TorrentPartProps) {
  const kind = torrentKind(torrent)
  const tone = torrentTone(torrent, progress)
  const Icon = kind ? KIND_ICONS[kind] : Magnet
  return (
    <div
      className={classes(
        "flex size-10 shrink-0 items-center justify-center rounded-md transition-colors",
        tone ? TONES[tone].tile : "bg-input text-fg-muted",
      )}
      data-tooltip={kind ? strings.torrents.kinds[kind] : undefined}
    >
      <Icon size={20} strokeWidth={1.5} aria-hidden />
    </div>
  )
}

/**
 * A started torrent's stats in fixed slots (`torrentSlots`), so each sits at the same spot on every row: its stage in
 * its tone with how far it is, then its size, its speeds, its peers, its ratio and its time left, each after a muted
 * icon and named by its hover text; one that doesn't apply leaves its slot empty. The stats its tone is about take its
 * color. Where the row is narrow, the slots wrap.
 */
export function TorrentStatSlots({ torrent, progress }: TorrentPartProps) {
  const slots = torrentSlots(torrent, progress)
  const tone = torrentTone(torrent, progress)
  const text = strings.torrents.slots
  const about = (stat: TorrentCulprit) => (tone && slots.culprits.includes(stat) ? TONES[tone].text : undefined)
  return (
    <div className="flex flex-wrap items-center gap-y-1 text-xs tabular-nums">
      <div className="flex w-32 shrink-0 items-baseline gap-1">
        {slots.stage && (
          <span className={classes("font-medium", tone ? TONES[tone].text : "text-fg-secondary")}>{slots.stage}</span>
        )}
        {slots.percent && <span className="text-fg-secondary">{slots.percent}</span>}
      </div>
      <Slot width="w-38" icon={HardDrive} name={text.size} value={slots.size} />
      <Slot
        width="w-24"
        icon={ArrowDown}
        name={text.downloadSpeed}
        value={slots.downloadSpeed}
        tone={about("downloadSpeed")}
      />
      <Slot width="w-24" icon={ArrowUp} name={text.uploadSpeed} value={slots.uploadSpeed} />
      <Slot
        width="w-24"
        icon={Users}
        name={torrent.state === "seeding" ? text.peersName : text.seedsOfPeersName}
        value={slots.peers}
        tone={about("peers")}
      />
      <Slot width="w-28" icon={ArrowDownUp} name={text.ratio} value={slots.ratio} />
      <Slot width="w-24" icon={Clock} name={text.timeLeft} value={slots.timeLeft} />
      {slots.note && (
        <span className="min-w-0 flex-1 truncate text-fg-secondary" data-tooltip={slots.note}>
          {slots.note}
        </span>
      )}
    </div>
  )
}

interface SlotProps {
  /** Its fixed width, the same on every row. */
  width: string
  icon: LucideIcon
  /** The stat's name: its hover text, and what screen readers say before it. */
  name: string
  value: string | null
  /** Its tone's text color, when the tone is about it. */
  tone?: string
}

function Slot({ width, icon: Icon, name, value, tone }: SlotProps) {
  return (
    <div className={classes("flex shrink-0", width)}>
      {value !== null && (
        <span className="flex min-w-0 items-center gap-1.5 pr-2" data-tooltip={name}>
          <Icon size={12} className="shrink-0 text-fg-muted" aria-hidden />
          <span className="sr-only">{name}: </span>
          <span className={classes("truncate", tone ?? "text-fg")}>{value}</span>
        </span>
      )}
    </div>
  )
}
