import { useEffect, useState, type FormEvent } from "react"
import { FolderOpen, KeyRound, Loader2, Play } from "lucide-react"
import {
  cancelFilePreview,
  inspectArchiveEntryPreview,
  inspectFilePreview,
  openDownload,
  openDownloadFile,
  openTorrent,
  openTorrentFile,
  prepareMediaPreview,
  previewAssetUrl,
  showDownloadFileInFolder,
  showDownloadInFolder,
  showTorrentFileInFolder,
  showTorrentInFolder,
} from "../../api"
import type { FilePreviewError } from "../../bindings/FilePreviewError"
import type { PreviewDescriptor } from "../../bindings/PreviewDescriptor"
import type { PreviewSource } from "../../bindings/PreviewSource"
import { describeFilePreviewError, isCoreError, type ErrorDescription } from "../../errors"
import { adjacentItem, type ImageZoom } from "../../filePreview"
import { formatBytes, joinDetails } from "../../format"
import { strings } from "../../strings"
import { Button } from "../Button"
import { TextInput } from "../Field"
import { IconButton } from "../IconButton"
import { Lightbox } from "../Lightbox"
import { StatusMessage } from "../StatusMessage"
import { ArchivePreview } from "./ArchivePreview"
import { AudioPreview } from "./AudioPreview"
import { ComicPreview, ComicToolbar, type ComicFit } from "./ComicPreview"
import { EpubPreview } from "./EpubPreview"
import { ImagePreview, ImagePreviewToolbar } from "./ImagePreview"
import { PdfPreview } from "./PdfPreview"
import { TextPreview, TextPreviewToolbar } from "./TextPreview"
import { UnsupportedPreview } from "./UnsupportedPreview"
import { VideoPreview } from "./VideoPreview"

function sourceKey(source: PreviewSource): string {
  return source.kind === "download"
    ? `d:${source.downloadId}:${source.position ?? "p"}`
    : `t:${source.torrentId}:${source.fileIndex ?? "p"}`
}

async function openSourceExternally(source: PreviewSource): Promise<void> {
  if (source.kind === "download") {
    if (source.position !== null) await openDownloadFile(source.downloadId, source.position)
    else await openDownload(source.downloadId)
  } else if (source.fileIndex !== null) {
    await openTorrentFile(source.torrentId, source.fileIndex)
  } else {
    await openTorrent(source.torrentId)
  }
}

async function showSourceInFolder(source: PreviewSource): Promise<void> {
  if (source.kind === "download") {
    if (source.position !== null) await showDownloadFileInFolder(source.downloadId, source.position)
    else await showDownloadInFolder(source.downloadId)
  } else if (source.fileIndex !== null) {
    await showTorrentFileInFolder(source.torrentId, source.fileIndex)
  } else {
    await showTorrentInFolder(source.torrentId)
  }
}

interface FilePreviewLightboxProps {
  source: PreviewSource
  onChangeSource: (source: PreviewSource) => void
  onClose: () => void
}

export function FilePreviewLightbox({ source, onChangeSource, onClose }: FilePreviewLightboxProps) {
  return (
    <FilePreviewSession
      key={sourceKey(source)}
      source={source}
      onChangeSource={onChangeSource}
      onClose={onClose}
    />
  )
}

function FilePreviewSession({ source, onChangeSource, onClose }: FilePreviewLightboxProps) {
  const [passwordAttempt, setPasswordAttempt] = useState<{ value: string | null; seq: number }>({
    value: null,
    seq: 0,
  })
  const [nestedStack, setNestedStack] = useState<PreviewDescriptor[]>([])
  const [nestedError, setNestedError] = useState<ErrorDescription | null>(null)
  const [zoom, setZoom] = useState<ImageZoom>("fit")
  const [wrapText, setWrapText] = useState(true)
  const [viewSource, setViewSource] = useState(false)
  const [comicPage, setComicPage] = useState(0)
  const [comicFit, setComicFit] = useState<ComicFit>("height")
  const [actionError, setActionError] = useState<string | null>(null)

  const handleOpenExternal = () => {
    setActionError(null)
    openSourceExternally(source).catch((caught: unknown) => {
      setActionError(caught instanceof Error ? caught.message : strings.errors.unexpected)
    })
  }

  const handleShowInFolder = () => {
    setActionError(null)
    showSourceInFolder(source).catch((caught: unknown) => {
      setActionError(caught instanceof Error ? caught.message : strings.errors.unexpected)
    })
  }

  return (
    <FilePreviewLoader
      key={`${sourceKey(source)}#${passwordAttempt.seq}`}
      source={source}
      password={passwordAttempt.value}
      nestedStack={nestedStack}
      nestedError={nestedError}
      zoom={zoom}
      onZoomChange={setZoom}
      wrapText={wrapText}
      onToggleWrap={() => setWrapText((w) => !w)}
      viewSource={viewSource}
      onToggleSource={() => setViewSource((s) => !s)}
      comicPage={comicPage}
      onSelectComicPage={setComicPage}
      comicFit={comicFit}
      onToggleComicFit={() => setComicFit((f) => (f === "height" ? "width" : "height"))}
      actionError={actionError}
      onSubmitPassword={(pw) => {
        setPasswordAttempt((prev) => ({ value: pw, seq: prev.seq + 1 }))
      }}
      onOpenNested={(entryIndex, sessionToken) => {
        setNestedError(null)
        inspectArchiveEntryPreview(source, entryIndex, sessionToken).then(
          (entryDescriptor) => {
            setZoom("fit")
            setViewSource(false)
            setNestedStack((prev) => [...prev, entryDescriptor])
          },
          (caught: unknown) => setNestedError(describeFilePreviewError(caught)),
        )
      }}
      onBackFromNested={() => {
        setNestedError(null)
        setZoom("fit")
        setNestedStack((prev) => prev.slice(0, -1))
      }}
      onOpenExternal={handleOpenExternal}
      onShowInFolder={handleShowInFolder}
      onChangeSource={onChangeSource}
      onClose={onClose}
    />
  )
}

interface FilePreviewLoaderProps {
  source: PreviewSource
  password: string | null
  nestedStack: readonly PreviewDescriptor[]
  nestedError: ErrorDescription | null
  zoom: ImageZoom
  onZoomChange: (zoom: ImageZoom) => void
  wrapText: boolean
  onToggleWrap: () => void
  viewSource: boolean
  onToggleSource: () => void
  comicPage: number
  onSelectComicPage: (page: number) => void
  comicFit: ComicFit
  onToggleComicFit: () => void
  actionError: string | null
  onSubmitPassword: (pw: string) => void
  onOpenNested: (entryIndex: number, sessionToken: string | null) => void
  onBackFromNested: () => void
  onOpenExternal: () => void
  onShowInFolder: () => void
  onChangeSource: (source: PreviewSource) => void
  onClose: () => void
}

function FilePreviewLoader({
  source,
  password,
  nestedStack,
  nestedError,
  zoom,
  onZoomChange,
  wrapText,
  onToggleWrap,
  viewSource,
  onToggleSource,
  comicPage,
  onSelectComicPage,
  comicFit,
  onToggleComicFit,
  actionError,
  onSubmitPassword,
  onOpenNested,
  onBackFromNested,
  onOpenExternal,
  onShowInFolder,
  onChangeSource,
  onClose,
}: FilePreviewLoaderProps) {
  const [rootDescriptor, setRootDescriptor] = useState<PreviewDescriptor | null>(null)
  const [loadError, setLoadError] = useState<unknown>(null)

  useEffect(() => {
    let cancelled = false
    inspectFilePreview(source, password).then(
      (result) => {
        if (!cancelled) setRootDescriptor(result)
      },
      (caught: unknown) => {
        if (!cancelled) setLoadError(caught)
      },
    )
    return () => {
      cancelled = true
    }
  }, [password, source])

  const descriptor = nestedStack.at(-1) ?? rootDescriptor
  const inNested = nestedStack.length > 0
  const text = strings.filePreview

  const coreErr = isCoreError<FilePreviewError>(loadError) ? loadError : null
  const needsPassword = coreErr?.kind === "archivePasswordNeeded"

  const actions = (
    <>
      <IconButton label={text.openInDefaultApp} icon={Play} onClick={onOpenExternal} />
      <IconButton label={text.showInFolder} icon={FolderOpen} onClick={onShowInFolder} />
    </>
  )

  if (!descriptor) {
    return (
      <Lightbox title={text.loading} actions={actions} onClose={onClose}>
        {needsPassword ? (
          <ArchivePasswordPrompt
            wrong={coreErr.wrong}
            onSubmit={onSubmitPassword}
            onCancel={onClose}
          />
        ) : loadError ? (
          <div className="flex max-w-md flex-col items-center gap-4 rounded-md border border-line bg-card p-6">
            <StatusMessage tone="danger" {...describeFilePreviewError(loadError)} />
            <Button variant="primary" onClick={onOpenExternal}>
              <Play size={14} />
              {text.openInDefaultApp}
            </Button>
          </div>
        ) : (
          <div className="flex flex-col items-center gap-3 text-fg-secondary">
            <Loader2 size={28} className="animate-spin text-accent" />
            <p className="text-sm">{text.loading}</p>
          </div>
        )}
      </Lightbox>
    )
  }

  const { content } = descriptor
  const isComic = content.kind === "comic"
  const comicPages = isComic ? content.pageTokens.length : 0
  const siblingPrev = !inNested ? adjacentItem(descriptor.items, descriptor.currentItem, -1) : null
  const siblingNext = !inNested ? adjacentItem(descriptor.items, descriptor.currentItem, 1) : null

  const hasPrev = isComic ? comicPage > 0 : siblingPrev !== null
  const hasNext = isComic ? comicPage < comicPages - 1 : siblingNext !== null
  const onPrev = () => {
    if (isComic) onSelectComicPage(Math.max(0, comicPage - 1))
    else if (siblingPrev) onChangeSource(siblingPrev.source)
  }
  const onNext = () => {
    if (isComic) onSelectComicPage(Math.min(comicPages - 1, comicPage + 1))
    else if (siblingNext) onChangeSource(siblingNext.source)
  }

  const counter = isComic
    ? comicPages > 0
      ? text.counter(comicPage + 1, comicPages)
      : undefined
    : !inNested && descriptor.items.length > 1
      ? text.counter(descriptor.currentItem + 1, descriptor.items.length)
      : undefined

  const toolbar = (() => {
    switch (content.kind) {
      case "image":
        return <ImagePreviewToolbar zoom={zoom} onZoomChange={onZoomChange} />
      case "text":
        return (
          <TextPreviewToolbar
            format={content.format}
            wrap={wrapText}
            viewSource={viewSource}
            onToggleWrap={onToggleWrap}
            onToggleSource={onToggleSource}
          />
        )
      case "comic":
        return (
          <ComicToolbar
            fit={comicFit}
            pageIndex={comicPage}
            total={content.pageTokens.length}
            onToggleFit={onToggleComicFit}
          />
        )
      default:
        return undefined
    }
  })()

  const subtitle = joinDetails([
    descriptor.extension ? `.${descriptor.extension}` : null,
    descriptor.size !== null ? formatBytes(descriptor.size) : null,
    actionError,
  ])

  return (
    <Lightbox
      title={descriptor.fileName}
      subtitle={subtitle || undefined}
      counter={counter}
      onBack={inNested ? onBackFromNested : undefined}
      toolbar={toolbar}
      actions={actions}
      hasPrev={hasPrev}
      hasNext={hasNext}
      onPrev={onPrev}
      onNext={onNext}
      onClose={onClose}
    >
      <PreviewBody
        key={`${sourceKey(descriptor.source)}:${descriptor.cacheKey ?? "root"}`}
        descriptor={descriptor}
        zoom={zoom}
        onZoomChange={onZoomChange}
        wrapText={wrapText}
        viewSource={viewSource}
        comicPage={comicPage}
        comicFit={comicFit}
        onSelectComicPage={onSelectComicPage}
        nestedError={nestedError}
        onOpenNested={onOpenNested}
        onOpenExternal={onOpenExternal}
        onShowInFolder={onShowInFolder}
        onClose={onClose}
      />
    </Lightbox>
  )
}

function ArchivePasswordPrompt({
  wrong,
  onSubmit,
  onCancel,
}: {
  wrong: boolean
  onSubmit: (password: string) => void
  onCancel: () => void
}) {
  const [value, setValue] = useState("")
  const text = strings.filePreview
  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (value) onSubmit(value)
  }
  return (
    <form
      onSubmit={submit}
      className="flex w-sm max-w-[calc(100vw-2rem)] flex-col gap-3 rounded-md border border-line bg-card p-6 shadow-lg"
    >
      <div className="flex items-center gap-2 text-fg">
        <KeyRound size={18} className="text-warning" />
        <h2 className="text-base font-semibold">{text.archivePasswordTitle}</h2>
      </div>
      <p className="text-xs text-fg-secondary">
        {wrong ? text.archivePasswordWrong : text.archivePasswordPrompt}
      </p>
      <TextInput
        type="password"
        autoFocus
        placeholder={text.archivePasswordPlaceholder}
        value={value}
        onChange={(event) => setValue(event.target.value)}
      />
      <div className="flex justify-end gap-2 pt-1">
        <Button type="button" variant="ghost" onClick={onCancel}>
          {strings.dialogs.cancel}
        </Button>
        <Button type="submit" variant="primary" disabled={!value}>
          {text.unlock}
        </Button>
      </div>
    </form>
  )
}

function PreviewBody({
  descriptor,
  zoom,
  onZoomChange,
  wrapText,
  viewSource,
  comicPage,
  comicFit,
  onSelectComicPage,
  nestedError,
  onOpenNested,
  onOpenExternal,
  onShowInFolder,
  onClose,
}: {
  descriptor: PreviewDescriptor
  zoom: ImageZoom
  onZoomChange: (zoom: ImageZoom) => void
  wrapText: boolean
  viewSource: boolean
  comicPage: number
  comicFit: ComicFit
  onSelectComicPage: (page: number) => void
  nestedError: ErrorDescription | null
  onOpenNested: (entryIndex: number, sessionToken: string | null) => void
  onOpenExternal: () => void
  onShowInFolder: () => void
  onClose: () => void
}) {
  const { content } = descriptor
  const needsPrepare =
    (content.kind === "image" || content.kind === "video" || content.kind === "audio") && content.needsPrepare
  const [preparedToken, setPreparedToken] = useState<string | null>(
    content.kind === "image" || content.kind === "video" || content.kind === "audio"
      ? needsPrepare
        ? null
        : content.token
      : null,
  )
  const [prepareError, setPrepareError] = useState<string | null>(null)
  const [preparing, setPreparing] = useState(needsPrepare)

  useEffect(() => {
    if (!needsPrepare) return
    let cancelled = false
    prepareMediaPreview(descriptor.source, descriptor.cacheKey).then(
      (prepared) => {
        if (cancelled) return
        setPreparedToken(prepared.token)
        setPreparing(false)
      },
      (caught: unknown) => {
        if (cancelled) return
        setPrepareError(describeFilePreviewError(caught).message)
        setPreparing(false)
      },
    )
    return () => {
      cancelled = true
      void cancelFilePreview(descriptor.source, descriptor.cacheKey)
    }
  }, [descriptor.cacheKey, descriptor.source, needsPrepare])

  switch (content.kind) {
    case "image": {
      if (preparing) {
        return (
          <div className="flex flex-col items-center gap-3 text-fg-secondary">
            <Loader2 size={28} className="animate-spin text-accent" />
            <p className="text-sm">{strings.filePreview.preparingMedia}</p>
          </div>
        )
      }
      if (prepareError || !preparedToken) {
        return (
          <UnsupportedPreview
            fileName={descriptor.fileName}
            extension={descriptor.extension}
            size={descriptor.size}
            modifiedAt={descriptor.modifiedAt}
            reason={prepareError ?? strings.filePreview.mediaFallback}
            onOpenExternal={onOpenExternal}
            onShowInFolder={onShowInFolder}
          />
        )
      }
      return (
        <ImagePreview
          url={previewAssetUrl(preparedToken)}
          fileName={descriptor.fileName}
          zoom={zoom}
          onZoomChange={onZoomChange}
          onBackdropClick={onClose}
        />
      )
    }
    case "video":
      return (
        <VideoPreview
          url={preparedToken ? previewAssetUrl(preparedToken) : null}
          preparing={preparing}
          prepareError={prepareError}
          onOpenExternal={onOpenExternal}
        />
      )
    case "audio":
      return (
        <AudioPreview
          url={preparedToken ? previewAssetUrl(preparedToken) : null}
          fileName={descriptor.fileName}
          size={descriptor.size}
          preparing={preparing}
          prepareError={prepareError}
          onOpenExternal={onOpenExternal}
        />
      )
    case "pdf":
      return <PdfPreview url={previewAssetUrl(content.token)} fileName={descriptor.fileName} />
    case "text":
      return (
        <TextPreview
          format={content.format}
          text={content.text}
          sanitizedHtml={content.sanitizedHtml}
          truncated={content.truncated}
          wrap={wrapText}
          viewSource={viewSource}
        />
      )
    case "epub":
      return (
        <EpubPreview
          source={descriptor.source}
          cacheKey={descriptor.cacheKey}
          bookTitle={content.title}
          author={content.author}
          chapters={content.chapters}
        />
      )
    case "comic":
      return (
        <ComicPreview
          pageTokens={content.pageTokens}
          pageNames={content.pageNames}
          pageIndex={comicPage}
          fit={comicFit}
          onSelectPage={onSelectComicPage}
        />
      )
    case "archive":
      return (
        <div className="flex size-full min-h-0 flex-col">
          {nestedError && (
            <div className="px-4 pt-3">
              <StatusMessage tone="danger" {...nestedError} />
            </div>
          )}
          <ArchivePreview
            format={content.format}
            readOnly={content.readOnly}
            entries={content.entries}
            onPreviewEntry={(entry) => onOpenNested(entry.index, content.sessionToken)}
          />
        </div>
      )
    case "unsupported":
      return (
        <UnsupportedPreview
          fileName={descriptor.fileName}
          extension={descriptor.extension}
          size={descriptor.size}
          modifiedAt={descriptor.modifiedAt}
          reason={content.reason}
          onOpenExternal={onOpenExternal}
          onShowInFolder={onShowInFolder}
        />
      )
  }
}
