import type { ReactNode } from "react"
import {
  ArrowDown,
  ArrowDownUp,
  ArrowUp,
  Check,
  Clock,
  Globe,
  HardDrive,
  Magnet,
  Users,
  type LucideIcon,
} from "lucide-react"
import type { Torrent } from "../bindings/Torrent"
import type { TorrentProgress } from "../bindings/TorrentProgress"
import { fileTypeIcon } from "../fileIcons"
import { typeName } from "../fileTypes"
import { useFileTypes } from "../queries"
import { strings } from "../strings"
import {
  pieceRuns,
  torrentFraction,
  torrentIdle,
  torrentKind,
  torrentNameContents,
  torrentRuns,
  torrentRing,
  torrentSlots,
  torrentTone,
  type TorrentCulprit,
  type PieceKind,
  type TorrentSlots,
  type TorrentTone,
} from "../torrents"
import { SiteIcon } from "./SiteIcon"
import { classes } from "./styles"

/** Each tone's look (DESIGN.md → Torrent Health): the tile and a chip tinted with it, the stage and the stats it's
 * about in it, Compact's dot and a ring's arc filled with it. */
const TONES: Record<TorrentTone, { tint: string; text: string; dot: string; stroke: string }> = {
  good: { tint: "bg-success/15 text-success", text: "text-success", dot: "bg-success", stroke: "stroke-success" },
  slow: { tint: "bg-warning/15 text-warning", text: "text-warning", dot: "bg-warning", stroke: "stroke-warning" },
  noPeers: { tint: "bg-danger/15 text-danger", text: "text-danger", dot: "bg-danger", stroke: "stroke-danger" },
  seeding: { tint: "bg-accent/15 text-accent", text: "text-accent", dot: "bg-accent", stroke: "stroke-accent" },
  finished: { tint: "bg-success/15 text-success", text: "text-success", dot: "bg-success", stroke: "stroke-success" },
}

/** What a torrent holds (`torrentKind`): its file type's icon and name. Null before its file list is read. */
function useTorrentKind(torrent: Torrent): { Icon: LucideIcon; name: string } | null {
  const types = useFileTypes()
  const kind = torrentKind(torrent, types)
  return kind === null ? null : { Icon: fileTypeIcon(kind), name: typeName(types, kind, kind) }
}

interface TorrentPartProps {
  torrent: Torrent
  progress: TorrentProgress | null
}

/** A torrent's 40 px tile (Slots, and Rings before it starts): what it holds (`torrentKind`), named by its hover text,
 * or a magnet while its file list is read; tinted with its tone (`torrentTone`): green, amber or red as it downloads,
 * the accent as it seeds. */
export function TorrentTile({ torrent, progress }: TorrentPartProps) {
  const kind = useTorrentKind(torrent)
  const tone = torrentTone(torrent, progress)
  const Icon = kind?.Icon ?? Magnet
  return (
    <div
      className={classes(
        "flex size-10 shrink-0 items-center justify-center rounded-md transition-colors",
        tone ? TONES[tone].tint : "bg-input text-fg-muted",
      )}
      data-tooltip={kind?.name}
    >
      <Icon size={20} strokeWidth={1.5} aria-hidden />
    </div>
  )
}

/** What a torrent holds as a muted 16 px icon, named by its hover text (Compact). */
export function TorrentKindIcon({ torrent }: { torrent: Torrent }) {
  const kind = useTorrentKind(torrent)
  const Icon = kind?.Icon ?? Magnet
  return (
    <span className="flex text-fg-muted" data-tooltip={kind?.name}>
      <Icon size={16} aria-hidden />
    </span>
  )
}

/** Compact's 8 px dot, filled with its tone, or a line's gray without one. */
export function TorrentHealthDot({ torrent, progress }: TorrentPartProps) {
  const tone = torrentTone(torrent, progress)
  return <span className={classes("size-2 rounded-full transition-colors", tone ? TONES[tone].dot : "bg-line-strong")} />
}

/** The stage in its tone's color, in medium weight, or secondary without one. */
function Stage({ slots, tone }: { slots: TorrentSlots; tone: TorrentTone | null }) {
  if (!slots.stage) return null
  return <span className={classes("font-medium", tone ? TONES[tone].text : "text-fg-secondary")}>{slots.stage}</span>
}

/** Its tone's text color for a stat it's about, else nothing. */
function toneOf(slots: TorrentSlots, tone: TorrentTone | null, stat: TorrentCulprit): string | undefined {
  return tone && slots.culprits.includes(stat) ? TONES[tone].text : undefined
}

// ---- Slots ------------------------------------------------------------------------------------------------------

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
  return (
    <div className="flex flex-wrap items-center gap-y-1 text-xs tabular-nums">
      <div className="flex w-32 shrink-0 items-baseline gap-1">
        <Stage slots={slots} tone={tone} />
        {slots.percent && <span className="text-fg-secondary">{slots.percent}</span>}
      </div>
      <Slot width="w-38" icon={HardDrive} name={text.size} value={slots.size} />
      <Slot
        width="w-24"
        icon={ArrowDown}
        name={text.downloadSpeed}
        value={slots.downloadSpeed}
        tone={toneOf(slots, tone, "downloadSpeed")}
      />
      <Slot width="w-24" icon={ArrowUp} name={text.uploadSpeed} value={slots.uploadSpeed} />
      <Slot
        width="w-24"
        icon={Users}
        name={torrent.state === "seeding" ? text.peersName : text.seedsOfPeersName}
        value={slots.peers}
        tone={toneOf(slots, tone, "peers")}
      />
      <Slot width="w-28" icon={ArrowDownUp} name={text.ratio} value={slots.ratio} />
      <Slot width="w-24" icon={Clock} name={text.timeLeft} value={slots.timeLeft} />
      {slots.note && <Note note={slots.note} />}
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

/** Where it moves to, or that it seeds until stopped, after its stats. */
function Note({ note }: { note: string }) {
  return (
    <span className="min-w-0 flex-1 truncate text-xs text-fg-secondary" data-tooltip={note}>
      {note}
    </span>
  )
}

/** Each kind of cell's fill on the bar's `--color-line` track: what it has in the accent (half of it where some
 * pieces are missing), what no peer connected has in red, the rest bare. */
const PIECE_FILLS: Record<PieceKind, string> = {
  had: "bg-accent",
  some: "bg-accent/50",
  missing: "",
  unavailable: "bg-danger/60",
  leftOut: "",
}

/** A downloading torrent's bar drawn from its pieces (`TorrentProgress::pieces`): each run of cells of a kind one
 * stretch, as wide as its share; 4 px high, as the progress bar. With `edge`, it runs along the bottom edge of its card
 * instead, inside the border and following its corners, so it takes no room: the card is `relative`. */
export function TorrentPieceBar({ pieces, edge = false }: { pieces: string; edge?: boolean }) {
  return (
    <div
      role="img"
      aria-label={strings.torrents.pieces}
      data-tooltip={strings.torrents.pieces}
      className={edge ? classes(EDGE, "flex") : "flex h-1 overflow-hidden rounded-full bg-line"}
    >
      {pieceRuns(pieces).map((run, index) => (
        <div key={index} className={PIECE_FILLS[run.kind]} style={{ flex: `${run.length} 1 0` }} />
      ))}
    </div>
  )
}

/** Where a bar runs along a card's bottom edge: inside its 1 px border, following its 8 px corners. */
const EDGE = "absolute inset-x-0 bottom-0 h-1 overflow-hidden rounded-b-[7px] bg-line"

/** A started torrent's bar along its card's bottom edge (every layout since 0.2.87, Fuzen's ask): its pieces while it
 * downloads (`TorrentPieceBar`), else how far it's checked or moved while it's doing that, as the progress bar shows
 * it (sliding while that isn't known); nothing otherwise. `piecesOnly` (Rings, whose ring says how far) draws only the
 * pieces. */
export function TorrentEdgeBar({ torrent, progress, piecesOnly = false }: TorrentPartProps & { piecesOnly?: boolean }) {
  if (torrent.state === "downloading" && progress?.pieces) return <TorrentPieceBar pieces={progress.pieces} edge />
  if (piecesOnly || !(torrentRuns(torrent) || torrent.state === "moving")) return null
  const fraction = torrentFraction(torrent, progress)
  const percent = fraction === undefined ? undefined : Math.round(Math.min(Math.max(fraction, 0), 1) * 100)
  return (
    <div
      role="progressbar"
      aria-label={strings.torrents.slots.progress}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={percent}
      className={EDGE}
    >
      {percent === undefined ? (
        <div className="absolute inset-y-0 left-0 w-1/3 animate-indeterminate bg-accent" />
      ) : (
        <div
          className="h-full bg-accent transition-[width] duration-500 ease-linear motion-reduce:transition-none"
          style={{ width: `${percent}%` }}
        />
      )}
    </div>
  )
}

// ---- Rings ------------------------------------------------------------------------------------------------------

/** The ring's radius and stroke, in a 44 px box. */
const RING_RADIUS = 19
const RING_STROKE = 3.5
const RING_LENGTH = 2 * Math.PI * RING_RADIUS

/** A started torrent's 44 px ring (`torrentRing`), in place of the tile and the bar (Rings): its arc in its tone's
 * color (green once finished; without one, gray while it waits on someone and the accent while it works), filling as it downloads, is checked or moves, or toward its
 * target ratio as it seeds; inside, its percent, its ratio while it seeds, or a check once finished. */
export function TorrentRing({ torrent, progress }: TorrentPartProps) {
  const ring = torrentRing(torrent, progress)
  const tone = torrentTone(torrent, progress)
  if (!ring) return <TorrentTile torrent={torrent} progress={progress} />
  const finished = ring.center === null
  const percent = Math.round(ring.value * 100)
  return (
    <div
      role="progressbar"
      aria-label={strings.torrents.slots.progress}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={percent}
      className="relative flex size-11 shrink-0 items-center justify-center"
    >
      <svg viewBox="0 0 44 44" className="absolute inset-0 size-11 -rotate-90" aria-hidden>
        <circle cx={22} cy={22} r={RING_RADIUS} fill="none" strokeWidth={RING_STROKE} className="stroke-line" />
        <circle
          cx={22}
          cy={22}
          r={RING_RADIUS}
          fill="none"
          strokeWidth={RING_STROKE}
          // A round cap would draw a dot at nothing done.
          strokeLinecap={ring.value > 0 ? "round" : "butt"}
          strokeDasharray={`${RING_LENGTH * ring.value} ${RING_LENGTH}`}
          className={classes(
            "transition-[stroke-dasharray] duration-500 ease-linear motion-reduce:transition-none",
            tone ? TONES[tone].stroke : torrentIdle(torrent) ? "stroke-fg-muted" : "stroke-accent",
          )}
        />
      </svg>
      {finished ? (
        <Check size={16} className={tone ? TONES[tone].text : "text-fg-muted"} aria-hidden />
      ) : (
        <span className={classes("text-[11px] font-semibold tabular-nums", tone ? "text-fg" : "text-fg-secondary")}>
          {ring.center}
        </span>
      )}
    </div>
  )
}

/** A torrent's name, then in 12 px muted text what it holds, its file count and (before it starts) size, and its
 * first tracker with the site's icon. */
export function TorrentNameLine({
  torrent,
  title,
  details = "all",
  unstarted = false,
}: {
  torrent: Torrent
  title: string
  /** After the name: what it holds, its file count and its tracker (Rings), or only its tracker (Slots, 0.2.94). */
  details?: "all" | "tracker"
  /** Read-but-unstarted Slots/Rings rows fold file count + size into this line to keep the card at two rows. */
  unstarted?: boolean
}) {
  const held = useTorrentKind(torrent)
  const kind = details === "all" ? held : null
  const nameContents = torrentNameContents(torrent, details, unstarted)
  const tracker = torrent.trackers[0]?.name ?? null
  const Icon = kind?.Icon ?? null
  const parts: ReactNode[] = []
  if (Icon && kind) {
    parts.push(
      <span key="kind" className="inline-flex items-center gap-1.5">
        <Icon size={12} aria-hidden />
        <span>{kind.name}</span>
      </span>,
    )
  }
  if (nameContents.files) parts.push(<span key="files">{nameContents.files}</span>)
  if (nameContents.size) parts.push(<span key="size">{nameContents.size}</span>)
  if (tracker) {
    parts.push(
      <span key="tracker" className="inline-flex min-w-0 items-center gap-1.5">
        <TrackerIcon tracker={tracker} />
        <span className="max-w-48 truncate">{tracker}</span>
      </span>,
    )
  }
  return (
    <div className="flex min-w-0 items-baseline gap-3">
      <p className="truncate font-medium" data-tooltip={title}>
        {title}
      </p>
      {parts.length > 0 && (
        <p className="flex shrink-0 items-center gap-1.5 self-center text-xs text-fg-muted tabular-nums">
          {parts.flatMap((part, index) =>
            index === 0
              ? [part]
              : [
                  <span key={`sep-${index}`} aria-hidden>
                    {strings.separator.trim()}
                  </span>,
                  part,
                ],
          )}
        </p>
      )}
    </div>
  )
}

/** A torrent's first tracker as its site's 12 px icon (`SiteIcon`, read once by the core and kept; `Globe` without
 * one); `named` where its name isn't beside it, which its hover text then gives. */
function TrackerIcon({ tracker, named = false }: { tracker: string; named?: boolean }) {
  return (
    <span className="flex shrink-0" data-tooltip={named ? tracker : undefined}>
      <SiteIcon page={`https://${tracker}/`} site={tracker} fallback={<Globe size={12} aria-hidden />} className="size-3" />
    </span>
  )
}

/** A torrent's name in Compact's column, its first tracker's icon after it in muted text (0.2.94, as Rings and Slots
 * have it), the name truncating first. */
export function TorrentCompactName({ torrent, title }: { torrent: Torrent; title: string }) {
  const tracker = torrent.trackers[0]?.name ?? null
  return (
    <div className="flex min-w-0 items-center gap-2">
      <p className="truncate font-medium" data-tooltip={title}>
        {title}
      </p>
      {tracker && (
        <span className="text-fg-muted">
          <TrackerIcon tracker={tracker} named />
        </span>
      )}
    </div>
  )
}

/** A started torrent's stats as chips (Rings): its stage tinted with its tone (its ring says how far it is), then each
 * stat that applies after a muted icon, named by its hover text, the ones its tone is about tinted with it too. */
export function TorrentChips({ torrent, progress }: TorrentPartProps) {
  const slots = torrentSlots(torrent, progress)
  const tone = torrentTone(torrent, progress)
  const text = strings.torrents.slots
  const about = (stat: TorrentCulprit) => (tone && slots.culprits.includes(stat) ? tone : null)
  return (
    <div className="flex flex-wrap items-center gap-1.5">
      {slots.stage && (
        <Chip tone={tone} name={null}>
          {slots.stage}
        </Chip>
      )}
      <StatChip icon={HardDrive} name={text.size} value={slots.size} />
      <StatChip icon={ArrowDown} name={text.downloadSpeed} value={slots.downloadSpeed} tone={about("downloadSpeed")} />
      <StatChip icon={ArrowUp} name={text.uploadSpeed} value={slots.uploadSpeed} />
      <StatChip
        icon={Users}
        name={torrent.state === "seeding" ? text.peersName : text.seedsOfPeersName}
        value={slots.peers}
        tone={about("peers")}
      />
      <StatChip icon={ArrowDownUp} name={text.ratio} value={slots.ratio} />
      <StatChip
        icon={Clock}
        name={text.timeLeft}
        value={
          slots.timeLeft === null || slots.timeLeft === text.noTimeLeft
            ? slots.timeLeft
            : strings.torrents.timeLeftChip(slots.timeLeft)
        }
      />
      {slots.note && <Note note={slots.note} />}
    </div>
  )
}

function StatChip({
  icon: Icon,
  name,
  value,
  tone = null,
}: {
  icon: LucideIcon
  name: string
  value: string | null
  tone?: TorrentTone | null
}) {
  if (value === null) return null
  return (
    <Chip tone={tone} name={name}>
      <Icon size={12} className={tone ? undefined : "text-fg-muted"} aria-hidden />
      <span className="sr-only">{name}: </span>
      {value}
    </Chip>
  )
}

/** A 24 px chip with 12 px text: `--color-input`, or tinted with a tone in medium weight. */
function Chip({ tone, name, children }: { tone: TorrentTone | null; name: string | null; children: ReactNode }) {
  return (
    <span
      className={classes(
        "inline-flex h-6 shrink-0 items-center gap-1 rounded-md px-2 text-xs tabular-nums",
        tone ? classes(TONES[tone].tint, "font-medium") : "bg-input text-fg",
      )}
      data-tooltip={name ?? undefined}
    >
      {children}
    </span>
  )
}

// ---- Compact ----------------------------------------------------------------------------------------------------

/**
 * Compact's columns, shared by the header and every row: the dot, what it holds, how far it is (a pill), the name, the
 * stage, the size, the download speed, the upload speed, the seeds and peers, the ratio, the time left and the
 * buttons (212 px for up to 6 single-row icon buttons). Where the list is under 72 rem wide (a container query on it),
 * Up and Ratio are left out. Its bar runs along the card's bottom edge (`TorrentEdgeBar`).
 */
export const TORRENT_COLUMNS =
  "grid items-center gap-x-3 grid-cols-[16px_8px_16px_40px_minmax(0,1fr)_88px_144px_80px_96px_72px_212px] @6xl:grid-cols-[16px_8px_16px_40px_minmax(0,1fr)_88px_144px_80px_80px_96px_88px_72px_212px]"

/** A column only shown where the list is wide enough. */
const WIDE_ONLY = "hidden @6xl:block"

/** Height in pixels of Compact's sticky column header bar (`h-8`). */
export const COMPACT_COLUMNS_HEIGHT = 32

/** Compact's header, naming the columns over the list in 12 px medium muted text. */
export function TorrentColumnsHeader({ sticky = false }: { sticky?: boolean }) {
  const text = strings.torrents.columns
  const grid = (
    <div
      className={classes(
        TORRENT_COLUMNS,
        sticky
          ? "h-8 border-x border-transparent pr-3 pl-4 text-xs font-medium whitespace-nowrap text-fg-muted"
          : "border border-transparent pr-3 pl-4 text-xs font-medium whitespace-nowrap text-fg-muted",
      )}
      aria-hidden={!sticky}
    >
      <span />
      <span />
      <span />
      <span />
      <span>{text.name}</span>
      <span>{text.status}</span>
      <span className="text-right">{text.size}</span>
      <span className="text-right">{text.down}</span>
      <span className={classes(WIDE_ONLY, "text-right")}>{text.up}</span>
      <span className="text-right">{text.peers}</span>
      <span className={classes(WIDE_ONLY, "text-right")}>{text.ratio}</span>
      <span className="text-right">{text.timeLeft}</span>
      <span />
    </div>
  )
  if (!sticky) return grid
  return (
    <div data-sticky-columns className="sticky top-0 z-30 -mx-1 border-b border-line bg-bg px-1" aria-hidden>
      {grid}
    </div>
  )
}

/** Compact's pill beside what a torrent holds: how far it is (downloaded, checked or moved), 11 px medium on
 * `--color-input`; an empty cell before it starts. */
export function TorrentProgressPill({ torrent, progress }: TorrentPartProps) {
  if (!progress) return <span />
  const fraction = Math.min(Math.max(progress.checked ?? torrentFraction(torrent, progress) ?? 0, 0), 1)
  return (
    <span
      className="inline-flex h-5 items-center justify-center rounded-full bg-input text-[11px] font-medium text-fg-secondary tabular-nums"
      data-tooltip={strings.torrents.slots.progress}
    >
      {strings.torrents.slots.percent(Math.floor(fraction * 100))}
    </span>
  )
}

/** A started torrent's cells in Compact's columns: its stage, then its size ("3.1 GB of 5.0 GB" while some is
 * missing) and each stat right-aligned, the ones its tone is about in its color, named by its hover text. */
export function TorrentColumnCells({ torrent, progress }: TorrentPartProps) {
  const slots = torrentSlots(torrent, progress)
  const tone = torrentTone(torrent, progress)
  const text = strings.torrents.slots
  return (
    <>
      <span className="truncate text-xs">
        <Stage slots={slots} tone={tone} />
      </span>
      <Cell name={text.size} value={slots.size} />
      <Cell name={text.downloadSpeed} value={slots.downloadSpeed} tone={toneOf(slots, tone, "downloadSpeed")} />
      <Cell name={text.uploadSpeed} value={slots.uploadSpeed} className={WIDE_ONLY} />
      <Cell
        name={torrent.state === "seeding" ? text.peersName : text.seedsOfPeersName}
        value={slots.peers}
        tone={toneOf(slots, tone, "peers")}
      />
      <Cell name={text.ratio} value={slots.ratio} className={WIDE_ONLY} />
      <Cell name={text.timeLeft} value={slots.timeLeft} />
    </>
  )
}

function Cell({ name, value, tone, className }: { name: string; value: string | null; tone?: string; className?: string }) {
  return (
    <span
      className={classes("truncate text-right text-xs tabular-nums", tone ?? "text-fg", className)}
      data-tooltip={value === null ? undefined : name}
    >
      {value !== null && <span className="sr-only">{name}: </span>}
      {value ?? ""}
    </span>
  )
}
