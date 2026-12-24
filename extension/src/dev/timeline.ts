import type { State } from '../state.ts'

/** What `detector track` prints: each state with the second it came up. */
export type Timeline = { at: number; state: State }[]

export function stateAt(timeline: Timeline, seconds: number): State | null {
  return timeline.findLast((entry) => entry.at <= seconds)?.state ?? null
}
