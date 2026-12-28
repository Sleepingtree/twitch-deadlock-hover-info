import { expect, test } from 'bun:test'
import snapshot from '../../data/snapshot.json'
import type { Snapshot } from '../src/data.ts'
import { delayed, fading } from '../src/delay.ts'
import { stateAt } from '../src/dev/timeline.ts'
import { fillIn, parseTexts } from '../scripts/game-text.ts'
import { iconsOf } from '../scripts/icons.ts'
import { eventBox, itemBox, videoBox } from '../src/hud.ts'
import { toRuns } from '../src/richText.ts'
import { progress } from '../src/progress.ts'
import { parseState } from '../src/state.ts'

test('reads the state the detector writes', async () => {
  const sample = await Bun.file(`${import.meta.dir}/../../data/state.sample.json`).text()
  const state = parseState(sample)
  expect(state?.layout).toBe('match')
  expect(state?.bar).toBe('matchFestive')
  expect(snapshot.heroes.find((h) => h.id === state?.hero)?.name).toBe('Bebop')
  expect(state?.items).toHaveLength(12)
  expect(snapshot.items.find((i) => i.id === state?.items[0])?.name).toBe('Point Blank')
  expect(state?.event.map((id) => snapshot.items.find((i) => i.id === id)?.name)).toEqual([
    undefined, 'Icicle Drop', undefined, undefined,
  ])
})

test('ignores messages it does not understand', () => {
  for (const bad of ['', 'null', '{}', '{"v":2}', '{"v":1,"layout":"x","hero":null,"bar":null,"items":[]}', '{"v":1,"layout":"match","hero":null,"bar":"toString","alternate":false,"items":[]}'])
    expect(parseState(bad)).toBeNull()
})

test('reads messages from before there were event items', () => {
  const old = '{"v":1,"layout":"match","hero":null,"bar":null,"alternate":false,"items":[7]}'
  expect(parseState(old)).toMatchObject({ items: [7], event: [] })
})

test('every event item has a name, a tier and its text', () => {
  const items = (snapshot as unknown as Snapshot).items.filter((i) => i.event)
  expect(items.length).toBeGreaterThan(0)
  const text = (item: (typeof items)[number]) => item.sections.flatMap((s) => s.text.map((r) => r.text)).join('')
  // "?" after a full stop = a value of the match itself that was filled in as unknown.
  const bad = items.filter((i) => i.name.includes('_') || !(i.tier >= 1 && i.tier <= 4) || !text(i) || /[{}]|\.\?/.test(text(i)))
  expect(bad.map((i) => i.name)).toEqual([])
})

test('a full state fits in one Twitch message (5 KB)', () => {
  const items = Array.from({ length: 12 }, () => 4294967295)
  expect(JSON.stringify({ v: 1, layout: 'match', hero: 99, bar: 'matchFestive', alternate: false, items, event: items.slice(0, 4) }).length).toBeLessThan(5000)
})

test('descriptions become plain runs', () => {
  const html = 'Deal <svg viewBox="0"><path d="M0"/></svg>\n<span class="highlight">fire</span> &amp; ice<br><br>Slow'
  expect(toRuns(html)).toEqual([
    { text: 'Deal ' },
    { text: 'fire', strong: true },
    { text: ' & ice\n\nSlow' },
  ])
})

test('brackets around a key icon go with it', () => {
  expect(toRuns('Move (<svg><path/></svg>): leap')).toEqual([{ text: 'Move: leap' }])
})

test('no markup is left in the snapshot', () => {
  const texts: string[] = []
  JSON.stringify(snapshot, (_key, value: unknown) => {
    if (typeof value === 'string') texts.push(value)
    return value
  })
  expect(texts.filter((t) => /<\/?[a-z]|\{[a-z]/i.test(t))).toEqual([])
})

test('the video is centred between black bars', () => {
  expect(videoBox({ width: 1280, height: 800 })).toEqual({ x: 0, y: 40, width: 1280, height: 720 })
  expect(itemBox('match', 7)).toEqual({ x: 116, y: 1343, width: 72, height: 72 })
  expect(eventBox('match', 1)).toEqual({ x: 542, y: 1285, width: 50, height: 50 })
  expect(eventBox('shop', 4)).toEqual({ x: 598, y: 1288, width: 50, height: 50 })
})

test('messages wait for the video and stay in order', async () => {
  let latency = 0.05
  const shown: number[] = []
  const queue = delayed<number>(() => latency, (n) => shown.push(n))
  queue.push(1)
  latency = 0
  queue.push(2)
  expect(shown).toEqual([])
  await Bun.sleep(120)
  expect(shown).toEqual([1, 2])
})

test('the zones go when the app stops sending, not while it repeats itself', async () => {
  const shown: (number | null)[] = []
  const fade = fading<number>((n) => shown.push(n), 100)
  for (const n of [1, 1, 1]) {
    fade.show(n)
    await Bun.sleep(60)
  }
  expect(shown).toEqual([1, 1, 1])
  await Bun.sleep(100)
  expect(shown).toEqual([1, 1, 1, null])
})

test('a replay shows the last state before the video position, also after seeking back', () => {
  const timeline = [2, 5].map((at) => ({ at, state: { ...parseState('{"v":1,"layout":null,"hero":null,"bar":null,"alternate":false,"items":[]}')!, hero: at } }))
  expect([0, 2, 4.9, 7, 3].map((t) => stateAt(timeline, t)?.hero)).toEqual([undefined, 2, 2, 5, 2])
})

test('every skill says what it does, in both of Silver\'s forms', () => {
  const skills = (snapshot as unknown as Snapshot).heroes.flatMap((h) =>
    h.abilities.flatMap((a) => (a.alternate ? [a, a.alternate] : [a])),
  )
  expect(skills.filter((a) => !a.text.length || a.upgrades.some((u) => !u.length)).map((a) => a.name)).toEqual([])
  expect(skills.filter((a) => a.form === 'Wolf form').map((a) => a.name)).toEqual([
    'Go For The Throat', 'Mauling Leap', 'Tail Whack',
  ])
})

test("the game's own texts are read and filled in", () => {
  const texts = parseTexts(`"lang"\n{\n\t"a_desc""Deal <b class=\\"x\\">{s:Hit}</b> {g:citadel_inline_attribute:'Heal'}"\n\t"InlineAttribute_Heal"\t"heal"\n}`)
  expect(fillIn(texts.get('a_desc')!, texts, () => '5')).toBe('Deal <b class="x">5</b> heal')
})

test('finds the picture of everything in the snapshot, both forms included', () => {
  const ability = { id: 2, name: 'Bite', text: [], stats: [], upgrades: [] }
  const other = { ...ability, id: 3, name: 'Wolf bite' }
  const item = { id: 1, name: 'Boots', slot: 'vitality' as const, tier: 1, cost: 800, active: false, sections: [] }
  const small: Snapshot = {
    fetchedAt: '',
    items: [item],
    heroes: [{ id: 9, name: 'Silver', abilities: [{ ...ability, alternate: other }] }],
  }
  const raw = [{ id: 1, shop_image: 'a' }, { id: 2, image: 'b' }, { id: 3, image: 'c' }]
  const heroes = [{ id: 9, images: { icon_image_small: 'd' } }]
  expect(iconsOf(small, raw, heroes)).toEqual([
    { url: 'a', file: 'icons/items/1.png' },
    { url: 'b', file: 'icons/abilities/2.png' },
    { url: 'c', file: 'icons/abilities/3.png' },
    { url: 'd', file: 'heroes/9.png' },
  ])
  expect(() => iconsOf(small, raw.slice(1), heroes)).toThrow('Boots')
})

test('the setup page links to the installer that a release has', async () => {
  const root = `${import.meta.dir}/../..`
  const page = await Bun.file(`${root}/extension/src/config.html`).text()
  const installer = await Bun.file(`${root}/app/installer.iss`).text()
  const name = /^OutputBaseFilename=(.+?)\r?$/m.exec(installer)![1]
  const repo = /^#define Page "(.+)"/m.exec(installer)![1]
  expect(page).toContain(`href="${repo}/releases/latest/download/${name}.exe"`)
})

test('the setup page says whether the app sends, and whether a hero is made out', async () => {
  const state = parseState(await Bun.file(`${import.meta.dir}/../../data/state.sample.json`).text())!
  expect(progress(null).on).toBe(false)
  expect(progress(state)).toMatchObject({ on: true, title: 'It works' })
  expect(progress({ ...state, hero: null })).toMatchObject({ on: true, title: 'The app is connected' })
})
