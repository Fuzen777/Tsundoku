import { describe, expect, it } from "vitest"
import apiSource from "./api.ts?raw"

const rustSources = import.meta.glob<string>("../src-tauri/src/**/*.rs", {
  query: "?raw",
  import: "default",
  eager: true,
})

interface RustCommand {
  name: string
  file: string
  params: string[]
}

interface ApiInvoke {
  command: string
  keys: string[]
}

/** Strips line (`//`) and block comments while preserving string literals (`language: "rust"` leaves lifetimes intact). */
function stripComments(source: string, language: "rust" | "ts"): string {
  let result = ""
  let i = 0
  while (i < source.length) {
    const ch = source[i]
    const next = source[i + 1]

    if (ch === "/" && next === "/") {
      i += 2
      while (i < source.length && source[i] !== "\n") i++
      continue
    }

    if (ch === "/" && next === "*") {
      i += 2
      while (i < source.length && !(source[i] === "*" && source[i + 1] === "/")) i++
      i += 2
      continue
    }

    if (language === "rust" && ch === "r" && (next === '"' || next === "#")) {
      let hashes = 0
      let probe = i + 1
      while (source[probe] === "#") {
        hashes++
        probe++
      }
      if (source[probe] === '"') {
        const closing = `"${"#".repeat(hashes)}`
        result += source.slice(i, probe + 1)
        i = probe + 1
        while (i < source.length && !source.startsWith(closing, i)) {
          result += source[i]
          i++
        }
        result += closing
        i += closing.length
        continue
      }
    }

    if (ch === '"' || (language === "ts" && (ch === "'" || ch === "`"))) {
      const quote = ch
      result += ch
      i++
      while (i < source.length) {
        const inner = source[i]
        result += inner
        if (inner === "\\" && i + 1 < source.length) {
          result += source[i + 1]
          i += 2
          continue
        }
        i++
        if (inner === quote) break
      }
      continue
    }

    result += ch
    i++
  }
  return result
}

/** Splits `text` on commas outside angle brackets, parentheses, square brackets, and braces. */
function splitTopLevelCommas(text: string): string[] {
  const parts: string[] = []
  let angle = 0
  let paren = 0
  let bracket = 0
  let brace = 0
  let start = 0

  for (let i = 0; i < text.length; i++) {
    const ch = text[i]
    const prev = text[i - 1]
    if (ch === "<") angle++
    else if (ch === ">" && prev !== "=") angle = Math.max(0, angle - 1)
    else if (ch === "(") paren++
    else if (ch === ")") paren = Math.max(0, paren - 1)
    else if (ch === "[") bracket++
    else if (ch === "]") bracket = Math.max(0, bracket - 1)
    else if (ch === "{") brace++
    else if (ch === "}") brace = Math.max(0, brace - 1)
    else if (ch === "," && angle === 0 && paren === 0 && bracket === 0 && brace === 0) {
      const slice = text.slice(start, i).trim()
      if (slice) parts.push(slice)
      start = i + 1
    }
  }

  const tail = text.slice(start).trim()
  if (tail) parts.push(tail)
  return parts
}

function readBalanced(source: string, openIndex: number, openChar: string, closeChar: string): [string, number] {
  let depth = 0
  for (let i = openIndex; i < source.length; i++) {
    const ch = source[i]
    if (ch === openChar) depth++
    else if (ch === closeChar) {
      depth--
      if (depth === 0) return [source.slice(openIndex + 1, i), i]
    }
  }
  throw new Error(`Unbalanced ${openChar}${closeChar} starting at index ${openIndex}`)
}

function skipWhitespace(source: string, index: number): number {
  let i = index
  while (i < source.length && /\s/.test(source[i])) i++
  return i
}

function snakeToCamel(name: string): string {
  const clean = name.replace(/^mut\s+/, "").replace(/^r#/, "").trim()
  return clean.replace(/_([a-z0-9])/g, (_, ch: string) => ch.toUpperCase())
}

function isTauriInjectedType(typeText: string, localStateAliases: ReadonlySet<string>): boolean {
  const normalized = typeText.replace(/^&\s*(?:mut\s+)?/, "").replace(/^(?:tauri::(?:ipc::)?)+/, "").trim()
  if (/^(?:State|AppHandle|Window|WebviewWindow|Request)\b/.test(normalized)) return true
  const baseName = normalized.match(/^([A-Za-z_]\w*)/)?.[1]
  return baseName !== undefined && localStateAliases.has(baseName)
}

/** Extracts `#[tauri::command]` definitions and their JS-facing `camelCase` argument keys from Rust source files. */
export function parseRustCommands(files: Record<string, string>): Map<string, RustCommand> {
  const commands = new Map<string, RustCommand>()
  const aliasPattern = /type\s+(\w+)(?:<[^>]*>)?\s*=\s*(?:tauri::)?State</g
  const commandPattern =
    /#\[tauri::command[^\]]*\](?:\s*#\[[^\]]*\])*\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+(\w+)\s*(?:<[^>]*>)?\s*\(/g

  for (const [file, rawSource] of Object.entries(files)) {
    const clean = stripComments(rawSource, "rust")
    const stateAliases = new Set<string>()
    for (const match of clean.matchAll(aliasPattern)) {
      stateAliases.add(match[1])
    }

    for (const match of clean.matchAll(commandPattern)) {
      const name = match[1]
      const openParen = (match.index ?? 0) + match[0].length - 1
      const [paramBlock] = readBalanced(clean, openParen, "(", ")")
      const params: string[] = []
      for (const param of splitTopLevelCommas(paramBlock)) {
        const colon = param.indexOf(":")
        if (colon === -1) continue
        const rawName = param.slice(0, colon).trim()
        const rawType = param.slice(colon + 1).trim()
        if (!isTauriInjectedType(rawType, stateAliases)) {
          params.push(snakeToCamel(rawName))
        }
      }
      commands.set(name, { name, file, params })
    }
  }

  return commands
}

/** Extracts command names registered in `tauri::generate_handler![...]` from `lib.rs`. */
export function parseRegisteredHandlers(libSource: string): Set<string> {
  const clean = stripComments(libSource, "rust")
  const macroIndex = clean.indexOf("tauri::generate_handler![")
  if (macroIndex === -1) return new Set()
  const openBracket = clean.indexOf("[", macroIndex)
  const [inner] = readBalanced(clean, openBracket, "[", "]")
  const handlers = new Set<string>()
  for (const entry of splitTopLevelCommas(inner)) {
    const leaf = entry.split("::").pop()?.trim()
    if (leaf) handlers.add(leaf)
  }
  return handlers
}

/** Extracts every `invoke(...)` command name and top-level object payload key list from `api.ts`. */
export function parseApiInvokes(source: string): ApiInvoke[] {
  const clean = stripComments(source, "ts")
  const results: ApiInvoke[] = []
  const callPattern = /\binvoke\b/g

  for (const match of clean.matchAll(callPattern)) {
    let cursor = skipWhitespace(clean, (match.index ?? 0) + match[0].length)
    if (clean[cursor] === "<") {
      const [, closeAngle] = readBalanced(clean, cursor, "<", ">")
      cursor = skipWhitespace(clean, closeAngle + 1)
    }
    if (clean[cursor] !== "(") continue

    const [argsText] = readBalanced(clean, cursor, "(", ")")
    const args = splitTopLevelCommas(argsText)
    if (args.length === 0) continue

    const cmdMatch = args[0].match(/^["']([^"']+)["']$/)
    if (!cmdMatch) continue

    const keys: string[] = []
    if (args[1]?.startsWith("{") && args[1].endsWith("}")) {
      const inner = args[1].slice(1, -1)
      for (const prop of splitTopLevelCommas(inner)) {
        const key = prop.split(":")[0]?.trim()
        if (key) keys.push(key)
      }
    }

    results.push({ command: cmdMatch[1], keys })
  }

  return results
}

function findContractMismatches(
  invokes: readonly ApiInvoke[],
  commands: ReadonlyMap<string, RustCommand>,
  handlers: ReadonlySet<string>,
): string[] {
  const errors: string[] = []
  for (const { command, keys } of invokes) {
    const rust = commands.get(command)
    if (!rust) {
      errors.push(`${command}: missing #[tauri::command] in src-tauri/src`)
      continue
    }
    if (!handlers.has(command)) {
      errors.push(`${command}: not registered in tauri::generate_handler!`)
    }
    const apiSorted = [...keys].sort()
    const rustSorted = [...rust.params].sort()
    if (JSON.stringify(apiSorted) !== JSON.stringify(rustSorted)) {
      errors.push(
        `${command} (${rust.file}): api keys [${apiSorted.join(", ")}] != rust params [${rustSorted.join(", ")}]`,
      )
    }
  }
  return errors
}

describe("Tauri IPC contract", () => {
  const commands = parseRustCommands(rustSources)
  const libEntry = Object.entries(rustSources).find(([path]) => path.endsWith("/lib.rs"))
  const handlers = libEntry ? parseRegisteredHandlers(libEntry[1]) : new Set<string>()
  const invokes = parseApiInvokes(apiSource)

  it("loads Rust command definitions, registered handlers, and api.ts invokes", () => {
    expect(libEntry).toBeDefined()
    expect(commands.size).toBeGreaterThan(200)
    expect(handlers.size).toBeGreaterThan(200)
    expect(invokes.length).toBeGreaterThan(200)
  })

  it("detects parameter key mismatches such as passing skipRules instead of rules", () => {
    const sampleCommands = parseRustCommands({
      "downloads.rs": `
        type Rules<'a> = State<'a, Arc<RuleManager>>;
        #[tauri::command]
        pub fn save_skip_rules(
          browser: State<'_, crate::browser::Browser>,
          manager: Rules<'_>,
          rules: SkipRules,
        ) -> Result<SkipRules, RuleError> { todo!() }
      `,
    })
    const sampleInvokes = parseApiInvokes(`
      export function saveSkipRules(skipRules: SkipRules) {
        return invoke<SkipRules>("save_skip_rules", { skipRules })
      }
    `)
    const mismatches = findContractMismatches(sampleInvokes, sampleCommands, new Set(["save_skip_rules"]))
    expect(mismatches).toEqual([
      "save_skip_rules (downloads.rs): api keys [skipRules] != rust params [rules]",
    ])
  })

  it("matches every invoke() command and payload key in api.ts with Rust handlers", () => {
    const mismatches = findContractMismatches(invokes, commands, handlers)
    expect(mismatches).toEqual([])
  })
})
