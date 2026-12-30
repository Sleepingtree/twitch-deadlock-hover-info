// Where things are in Deadlock's HUD, measured on a 2560x1440 frame.
// The item grid must match detector/src/layout.rs, the skills detector/src/skills.rs.
export type LayoutName = 'match' | 'shop'
export type Box = { x: number; y: number; width: number; height: number }

export const FRAME = { width: 2560, height: 1440 }

const GRID_TOP = { match: 1261, shop: 1208 }
/** The four skills' discs. Seasonal events put frames around them that spread them out. */
const BARS = {
  match: { radius: 48, centers: [[1099, 1363], [1219, 1341], [1340, 1341], [1459, 1363]] },
  matchFestive: { radius: 56, centers: [[1073, 1365], [1211, 1343], [1349, 1343], [1487, 1365]] },
  shop: { radius: 42, centers: [[1130, 1377], [1230, 1377], [1330, 1377], [1430, 1377]] },
  shopFestive: { radius: 48, centers: [[1106, 1378], [1222, 1378], [1338, 1378], [1454, 1378]] },
  // Not a bar: the loading screen's page with the player's hero ("Joining the fight as...").
  loading: { radius: 52, centers: [[396, 823], [528, 823], [660, 823], [798, 823]] },
} as const
export type BarName = keyof typeof BARS

export const isBar = (name: unknown): name is BarName =>
  typeof name === 'string' && Object.hasOwn(BARS, name)

export function itemBox(layout: LayoutName, slot: number): Box {
  return {
    x: 34 + 82 * (slot % 6),
    y: GRID_TOP[layout] + 82 * Math.floor(slot / 6),
    width: 72,
    height: 72,
  }
}

/** A seasonal event's slots, one per tier: small ones right of the grid (I, III above II, IV). */
export function eventBox(layout: LayoutName, tier: number): Box {
  return {
    x: tier < 3 ? 542 : 598,
    y: GRID_TOP[layout] + (tier % 2 ? 24 : 80),
    width: 50,
    height: 50,
  }
}

export function skillBox(bar: BarName, index: number): Box {
  const { radius, centers } = BARS[bar]
  const [x, y] = centers[index]!
  return { x: x - radius, y: y - radius, width: radius * 2, height: radius * 2 }
}

/** Twitch's player controls take the mouse this close to the player's bottom, in CSS pixels. */
const CONTROLS = 80
/** How far above them the mouse already opens the larger copy, however low the HUD's icons are. */
const REACH = 56
/** Between the larger copy's icons, and around them. */
export const GAP = 6

/**
 * Where a part of the HUD (`icons`, on the player) gets its larger copy, clear of the controls and of the
 * icons themselves. `near` is where the mouse opens it: from the copy down to the player's bottom.
 */
export function enlarged(icons: Box, columns: number, rows: number, scale: number, playerHeight: number) {
  const size = Math.max(90 * scale, 38)
  const width = columns * (size + GAP) + GAP
  const height = rows * (size + GAP) + GAP
  const x = Math.max(icons.x + (icons.width - width) / 2, GAP)
  const bottom = Math.min(icons.y, playerHeight - CONTROLS) - GAP
  const top = Math.min(bottom, playerHeight - CONTROLS - REACH)
  const left = Math.min(x, icons.x)
  const right = Math.max(x + width, icons.x + icons.width)
  return {
    size,
    copy: { x, y: bottom - height, width, height },
    near: { x: left, y: top, width: right - left, height: playerHeight - top },
  }
}

/** The smallest box around all of these. */
export function around(boxes: Box[]): Box {
  const x = Math.min(...boxes.map((box) => box.x))
  const y = Math.min(...boxes.map((box) => box.y))
  const right = Math.max(...boxes.map((box) => box.x + box.width))
  const bottom = Math.max(...boxes.map((box) => box.y + box.height))
  return { x, y, width: right - x, height: bottom - y }
}

/** The part of the player the 16:9 video fills: the rest is black bars. */
export function videoBox(player: { width: number; height: number }): Box {
  const scale = Math.min(player.width / FRAME.width, player.height / FRAME.height)
  const width = FRAME.width * scale
  const height = FRAME.height * scale
  return { x: (player.width - width) / 2, y: (player.height - height) / 2, width, height }
}
