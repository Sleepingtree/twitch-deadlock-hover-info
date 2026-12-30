import { isBar, type BarName, type LayoutName } from './hud.ts'

/** What the streamer's PC sends. Written by detector/src/tracker.rs. */
export type State = {
  v: 1
  /** null = the item grid isn't on screen, as on the loading screen. */
  layout: LayoutName | null
  /** The last one made out in this match. null = not yet. */
  hero: number | null
  /** null = the skills aren't on screen, or not made out yet. */
  bar: BarName | null
  /** The hero is in their other form (Silver as a wolf), with other skills. */
  alternate: boolean
  items: (number | null)[]
  /** The seasonal event's items, by tier. */
  event: (number | null)[]
}

const idOrNull = (v: unknown): v is number | null => v === null || typeof v === 'number'

/** The message, or null when it isn't one we understand (such as a newer version). */
export function parseState(message: string): State | null {
  let s: Partial<State> | null
  try {
    s = JSON.parse(message) as Partial<State> | null
  } catch {
    return null
  }
  if (typeof s !== 'object' || s?.v !== 1) return null
  if (s.layout !== null && s.layout !== 'match' && s.layout !== 'shop') return null
  if (s.bar !== null && !isBar(s.bar)) return null
  if (typeof s.alternate !== 'boolean') return null
  // Not in messages from before there were event items.
  const event = s.event ?? []
  if (!Array.isArray(event) || !event.every(idOrNull)) return null
  if (!idOrNull(s.hero) || !Array.isArray(s.items) || !s.items.every(idOrNull)) return null
  return {
    v: 1,
    layout: s.layout,
    hero: s.hero,
    bar: s.bar,
    alternate: s.alternate,
    items: s.items.slice(0, 12),
    event: event.slice(0, 4),
  }
}
