import { Card } from "../../components/Card"
import { Checkbox } from "../../components/Field"
import { Section } from "../../components/Section"
import { StatusMessage } from "../../components/StatusMessage"
import { useSaveAddingOptions, useSaveDownloadOptions } from "../../queries"
import { strings } from "../../strings"

const text = strings.settings

/**
 * Settings → General → Interface & Behavior: built-in previewer double-click routing, full-page picking, and
 * automatic profile pre-fetching in Pending.
 */
export function InterfaceSection() {
  const downloads = useSaveDownloadOptions()
  const adding = useSaveAddingOptions()

  return (
    <Section title={text.interfaceBehavior}>
      <Card className="flex flex-col gap-4 p-4">
        <div id="settings-double-click-preview" className="flex scroll-mt-4 flex-col gap-1">
          <Checkbox
            label={text.doubleClickPreview}
            checked={downloads.options?.doubleClickPreview ?? false}
            disabled={!downloads.options}
            onChange={(doubleClickPreview) => void downloads.save({ doubleClickPreview })}
          />
          <p className="pl-6 text-xs text-fg-muted">{text.doubleClickPreviewHint}</p>
        </div>
        <div id="settings-pick-in-full-page" className="flex scroll-mt-4 flex-col gap-1">
          <Checkbox
            label={text.pickInFullPage}
            checked={adding.options?.pickInFullPage ?? true}
            disabled={!adding.options}
            onChange={(pickInFullPage) => void adding.save({ pickInFullPage })}
          />
          <p className="pl-6 text-xs text-fg-muted">{text.pickInFullPageHint}</p>
        </div>
        <div id="settings-prefetch-profiles" className="flex scroll-mt-4 flex-col gap-1">
          <Checkbox
            label={text.prefetchProfiles}
            checked={adding.options?.prefetchProfiles ?? false}
            disabled={!adding.options}
            onChange={(prefetchProfiles) => void adding.save({ prefetchProfiles })}
          />
          <p className="pl-6 text-xs text-fg-muted">{text.prefetchProfilesHint}</p>
        </div>
        {downloads.error && <StatusMessage tone="danger" {...downloads.error} />}
        {adding.error && <StatusMessage tone="danger" {...adding.error} />}
      </Card>
    </Section>
  )
}
