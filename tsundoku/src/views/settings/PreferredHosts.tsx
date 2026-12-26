import { ArrowDown, ArrowUp, Globe, Trash2 } from "lucide-react"
import { SelectInput } from "../../components/Field"
import { IconButton } from "../../components/IconButton"
import { SiteIcon } from "../../components/SiteIcon"
import { movedHost } from "../../preferredHosts"
import { useMirrorHosts } from "../../queries"
import { strings } from "../../strings"

const text = strings.settings.preferredHosts

interface PreferredHostsProps {
  /** The hosts' domains, the first one taken first. */
  domains: readonly string[]
  disabled: boolean
  onChange: (domains: string[]) => void
}

/** Settings → Downloads → Preferred Hosts: the hosts a file on several of them is taken from first, in order. */
export function PreferredHosts({ domains, disabled, onChange }: PreferredHostsProps) {
  const { data: hosts = [] } = useMirrorHosts()
  const nameOf = (domain: string) => hosts.find((host) => host.domain === domain)?.name ?? domain
  const others = hosts
    .filter((host) => !domains.includes(host.domain))
    .sort((first, second) => first.name.localeCompare(second.name))

  return (
    <div id="settings-preferred-hosts" className="flex scroll-mt-4 flex-col gap-1.5">
      <p className="font-medium">{text.label}</p>
      {domains.length > 0 && (
        <ol aria-label={text.label} className="flex w-80 max-w-full flex-col divide-y divide-line rounded-lg border border-line">
          {domains.map((domain, index) => {
            const name = nameOf(domain)
            return (
              <li key={domain} className="flex items-center gap-2 py-1 pr-1 pl-3">
                <span className="w-4 shrink-0 text-xs text-fg-muted tabular-nums">{index + 1}</span>
                <SiteIcon
                  page={`https://${domain}/`}
                  site={name}
                  fallback={<Globe size={16} className="shrink-0 text-fg-muted" />}
                />
                <span className="min-w-0 flex-1 truncate">{name}</span>
                <IconButton
                  label={text.moveUp(name)}
                  icon={ArrowUp}
                  disabled={disabled || index === 0}
                  onClick={() => onChange(movedHost(domains, index, -1))}
                />
                <IconButton
                  label={text.moveDown(name)}
                  icon={ArrowDown}
                  disabled={disabled || index === domains.length - 1}
                  onClick={() => onChange(movedHost(domains, index, 1))}
                />
                <IconButton
                  label={text.remove(name)}
                  icon={Trash2}
                  disabled={disabled}
                  onClick={() => onChange(domains.filter((other) => other !== domain))}
                />
              </li>
            )
          })}
        </ol>
      )}
      {others.length > 0 && (
        <SelectInput
          aria-label={text.add}
          className="w-48"
          value=""
          disabled={disabled}
          onChange={(event) => {
            if (event.target.value) onChange([...domains, event.target.value])
          }}
        >
          <option value="">{text.add}</option>
          {others.map((host) => (
            <option key={host.domain} value={host.domain}>
              {host.name}
            </option>
          ))}
        </SelectInput>
      )}
      <p className="text-xs text-fg-muted">{text.hint}</p>
    </div>
  )
}
