interface PdfPreviewProps {
  url: string
  fileName: string
}

/** Native WebView2 PDF viewer isolated on `preview.localhost` (no Tauri IPC access). */
export function PdfPreview({ url, fileName }: PdfPreviewProps) {
  return (
    <div className="size-full p-2">
      <iframe
        src={url}
        aria-label={fileName}
        className="size-full rounded-md border border-line bg-bg"
      />
    </div>
  )
}
