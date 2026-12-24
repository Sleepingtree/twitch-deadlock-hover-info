// The API's descriptions are HTML (highlight spans, inline SVG icons). Twitch review forbids
// injecting unvalidated HTML, so the snapshot stores plain runs of text instead.
export type Run = { text: string; strong?: true }

const ENTITIES: Record<string, string> = {
  amp: '&',
  lt: '<',
  gt: '>',
  quot: '"',
  '#39': "'",
  nbsp: ' ',
}

export function toRuns(html: string): Run[] {
  const runs: Run[] = []
  const source = html
    .replace(/<svg[\s\S]*?<\/svg>/gi, '')
    .replace(/\s+/g, ' ')
    // Brackets that only held a key's icon.
    .replace(/ ?\(\s*\)/g, '')
    .replace(/<\/?br\s*\/?>/gi, '\n')
  let depth = 0
  const opened: boolean[] = []
  for (const part of source.split(/(<[^>]*>)/)) {
    if (/^<[^>]*>$/.test(part)) {
      if (/^<\/(span|b|strong)/i.test(part)) {
        if (opened.pop()) depth--
      } else if (/^<(span|b|strong)\b/i.test(part)) {
        const strong = /^<(b|strong)\b/i.test(part) || /class="[^"]*highlight/i.test(part)
        opened.push(strong)
        if (strong) depth++
      }
      continue
    }
    const text = part
      .replace(/&(#39|\w+);/g, (all, name: string) => ENTITIES[name] ?? all)
      .replace(/[^\S\n]+/g, ' ')
    if (!text) continue
    const last = runs.at(-1)
    if (last && !!last.strong === depth > 0) last.text += text
    else runs.push(depth > 0 ? { text, strong: true } : { text })
  }
  for (const run of runs) run.text = run.text.replace(/ {2,}/g, ' ').replace(/ ?\n ?/g, '\n')
  if (runs[0]) runs[0].text = runs[0].text.trimStart()
  const last = runs.at(-1)
  if (last) last.text = last.text.trimEnd()
  return runs.filter((run) => run.text)
}
