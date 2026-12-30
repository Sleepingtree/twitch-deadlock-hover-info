import { expect, test } from 'bun:test'
import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { Overlay } from '../src/Overlay.tsx'
import { demoState } from '../src/dev/demo.ts'
import { parseState } from '../src/state.ts'
import { around, enlarged, itemBox, skillBox, type Box } from '../src/hud.ts'

const on = (box: Box, scale: number): Box => ({
  x: box.x * scale,
  y: box.y * scale,
  width: box.width * scale,
  height: box.height * scale,
})

// Twitch's player controls take the mouse in the bottom 80 px.
test("the HUD's larger copy opens and stays clear of Twitch's player controls", () => {
  for (const height of [360, 480, 720, 900, 1440]) {
    const scale = height / 1440
    for (const layout of ['match', 'shop'] as const) {
      const items = around([0, 11].map((slot) => on(itemBox(layout, slot), scale)))
      const skills = around([0, 1, 2, 3].map((i) => on(skillBox(layout, i), scale)))
      const parts = [
        { icons: items, ...enlarged(items, 6, 2, scale, height) },
        { icons: skills, ...enlarged(skills, 4, 1, scale, height) },
      ]
      for (const { icons, size, copy, near } of parts) {
        const bottom = copy.y + copy.height
        expect(size).toBeGreaterThanOrEqual(38)
        expect(copy.y).toBeGreaterThanOrEqual(0)
        expect(bottom).toBeLessThanOrEqual(height - 80)
        expect(bottom).toBeLessThanOrEqual(icons.y)
        // Opens well above the controls, and there's no gap on the way to the copy.
        expect(near.y).toBeLessThanOrEqual(height - 80 - 50)
        expect(near.y).toBeLessThanOrEqual(bottom)
        expect(near.y + near.height).toBe(height)
      }
    }
  }
})

test("the loading screen's skills can be hovered on their icons, without a larger copy", () => {
  const state = parseState(JSON.stringify(demoState('loading')))
  const before = globalThis.window
  globalThis.window = { innerWidth: 1280, innerHeight: 720 } as typeof window
  try {
    const html = renderToStaticMarkup(createElement(Overlay, { state }))
    const lefts = [...html.matchAll(/class="zone" style="left:([\d.]+)px;top:([\d.]+)px/g)].map((m) => [m[1], m[2]].map(Number))
    expect(lefts).toEqual([[172, 385.5], [238, 385.5], [304, 385.5], [373, 385.5]])
    // It would open from the icons down to the player's bottom.
    expect(html).not.toContain('class="near"')
  } finally {
    globalThis.window = before
  }
})
