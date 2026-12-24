import type { Run } from './richText.ts'

export type Stat = { label: string; value: string }
export type Section = { kind: string; text: Run[]; stats: Stat[] }

export type Item = {
  id: number
  name: string
  slot: 'weapon' | 'vitality' | 'spirit'
  tier: number
  cost: number
  active: boolean
  /** Which seasonal event it's from, such as "Christmas". Those have slots of their own. */
  event?: string
  sections: Section[]
}

export type Ability = {
  id: number
  name: string
  text: Run[]
  stats: Stat[]
  /** What each of the three upgrades does. */
  upgrades: Run[][]
  /** The hero's form this is the skill of, for heroes with two sets of skills. */
  form?: string
  /** The same skill in the hero's other form. */
  alternate?: Ability
}

export type Hero = { id: number; name: string; abilities: Ability[] }
export type Snapshot = { fetchedAt: string; items: Item[]; heroes: Hero[] }
