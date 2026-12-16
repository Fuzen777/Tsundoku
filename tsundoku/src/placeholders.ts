/** `text` with `{placeholder}` put in place of the text from `start` to `end` (the selection, or the cursor when they're
 * equal), and where the cursor goes after it. */
export function insertPlaceholder(
  text: string,
  placeholder: string,
  start: number,
  end: number,
): { text: string; cursor: number } {
  const token = `{${placeholder}}`
  return { text: text.slice(0, start) + token + text.slice(end), cursor: start + token.length }
}

/** A rule's post file name as the core uses it (`rules::file_name`): `{post}`, then `{number}`, added at the end when
 * it lacks them (`{numberIfMany}` counts as a number), so no two files share a name; `{post}` not when the rule's
 * `folder` holds `{id}`, which gives each post a folder of its own. */
export function withPostAndNumber(name: string, folder: string): string {
  const lowered = name.toLowerCase()
  let named = name.trim()
  if (!lowered.includes("{post}") && !folder.toLowerCase().includes("{id}")) named = `${named} {post}`.trim()
  if (!lowered.includes("{number}") && !lowered.includes("{numberifmany}")) named = `${named} {number}`.trim()
  return named
}

/** `template` with each `{placeholder}` it knows, in any case, replaced by its value. Other braces stay as they are. */
export function fillPlaceholders(template: string, values: Readonly<Record<string, string>>): string {
  const byName = new Map(Object.entries(values).map(([name, value]) => [name.toLowerCase(), value]))
  return template.replace(/\{([a-z]+)\}/gi, (whole, name: string) => byName.get(name.toLowerCase()) ?? whole)
}

/** What a rule's folder can hold, filled in with the download's own (`rules::placeholder_value` in the core). Besides
 * these, `{1}` to `{9}` take what a rule's pattern captured (`capturedGroups`). */
export const FOLDER_PLACEHOLDERS = [
  "site",
  "uploader",
  "account",
  "playlist",
  "title",
  "id",
  "kind",
  "source",
  "preset",
  "year",
  "month",
  "date",
  "added",
  "tags",
  "pages",
  "tracker",
] as const

/** The placeholders only some sites fill, by the site's name, which the placeholder buttons' site filter offers beside
 * the general ones (Fuzen's design): Pixiv's tags in each language and its works' details (`rules::placeholder_value`
 * and `post_names::PostNamePlaceholder` in the core). */
export const SITE_PLACEHOLDERS = {
  Pixiv: ["tagsJa", "tagsEn", "tagsBoth", "rating", "workType", "ai", "series"],
} as const satisfies Readonly<Record<string, readonly string[]>>

/** Which site group in `SITE_PLACEHOLDERS` matches `siteNameOrUrl` (domain, site label, or URL), if any. */
export function sitePlaceholderGroup(siteNameOrUrl: string): keyof typeof SITE_PLACEHOLDERS | null {
  const normalized = siteNameOrUrl.trim().toLowerCase()
  if (!normalized) return null
  let host: string
  if (normalized.includes("://")) {
    try {
      host = new URL(normalized).hostname.toLowerCase()
    } catch {
      host = normalized
    }
  } else {
    host = normalized.split("/")[0]?.split(":")[0] ?? normalized
  }
  if (host === "pixiv" || host === "pixiv.net" || host.endsWith(".pixiv.net")) return "Pixiv"
  return null
}

/** The folder placeholders offered for a watched source on `siteName`: omits torrent-only `{tracker}` and adds any
 * site-specific placeholders (e.g. Pixiv) automatically. */
export function watchedFolderPlaceholders(siteName: string): readonly string[] {
  const general = FOLDER_PLACEHOLDERS.filter((placeholder) => placeholder !== "tracker")
  const group = sitePlaceholderGroup(siteName)
  return group ? [...general, ...SITE_PLACEHOLDERS[group]] : general
}
