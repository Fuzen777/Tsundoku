import { ExternalLink } from "lucide-react"
import { openWebPage } from "../../api"
import { LinkButton } from "../../components/LinkButton"
import { StatusMessage } from "../../components/StatusMessage"
import { useLibtorrentRelease } from "../../queries"
import { strings } from "../../strings"

const text = strings.libtorrentRelease

/** Settings → About's libtorrent, in a copy that looks (a dev build, a portable copy built on a PC): the version
 * built in, and a newer release with its page once one is out. */
export function LibtorrentRow() {
  const { data: notice } = useLibtorrentRelease()
  if (!notice) return null
  const newer = notice.newer
  return (
    <>
      <div className="border-t border-line pt-3">
        <p className="font-medium">{text.title}</p>
        <p className="text-fg-secondary">{strings.version(notice.linked)}</p>
        <p className="text-xs text-fg-muted">{text.hint}</p>
      </div>
      {newer && (
        <StatusMessage tone="neutral" message={text.newer(newer.version, notice.linked)}>
          <LinkButton icon={ExternalLink} label={text.releasePage} onClick={() => void openWebPage(newer.page)} />
        </StatusMessage>
      )}
    </>
  )
}
