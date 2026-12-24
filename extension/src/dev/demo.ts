// A made-up state, for the preview and the demo build. The builds match detector/frames/*.png.
import snapshot from '../../../data/snapshot.json'
import type { LayoutName } from '../hud.ts'
import type { State } from '../state.ts'

const BUILDS = {
  match: [
    'Trophy Collector', 'Enduring Speed', 'Spirit Snatch', 'Mystic Reverb', null, null,
    "Enchanter's Emblem", 'Tankbuster', 'Boundless Spirit', 'Spirit Burn', null, null,
  ],
  shop: [
    'Close Quarters', 'Weakening Headshot', 'Bullet Resist Shredder', 'Spirit Snatch',
    'Rapid Recharge', 'Escalating Resilience', 'Battle Vest', 'Melee Charge',
    'Cultist Sacrifice', 'Spirit Resilience', 'Lifestrike', 'Plated Armor',
  ],
}

/** By tier. */
const EVENT = {
  match: ['Wind-Up Toy', 'Advent Calendar', 'Snow Angel', 'Shake The Globe'],
  shop: ['Stocking Stuffer', 'Snow Shovel', 'Jolly Old Elf', 'Krampusnacht'],
}

const idOf = (name: string | null) => snapshot.items.find((i) => i.name === name)?.id ?? null

export function demoState(layout: LayoutName): State {
  const hero = layout === 'shop' ? 'Billy' : 'Bebop'
  return {
    v: 1,
    layout,
    hero: snapshot.heroes.find((h) => h.name === hero)?.id ?? null,
    bar: layout === 'shop' ? 'shopFestive' : 'matchFestive',
    alternate: false,
    items: BUILDS[layout].map(idOf),
    event: EVENT[layout].map(idOf),
  }
}
