// Snapshots items, heroes and their icons from the community API (deadlock-api.com), so viewers'
// browsers never call it. Rerun after a game patch.
//   data/snapshot.json          tooltips (committed)
//   data/icons/items/<id>.png   what the detector matches, and what the overlay shows
//   data/icons/abilities/<id>.png
import { mkdir, rm } from 'node:fs/promises'
import type { Ability, Hero, Item, Section, Snapshot, Stat } from '../src/data.ts'
import { toRuns, type Run } from '../src/richText.ts'
import { fillIn, gameText } from './game-text.ts'

const API = 'https://api.deadlock-api.com/v1/assets'
// What to call the two forms of heroes with two sets of skills.
const FORMS: Record<string, [string, string]> = { Silver: ['Human form', 'Wolf form'] }
const DATA = `${import.meta.dir}/../../data`

type Property = { value?: string | number; label?: string; postfix?: string; prefix?: string; disable_value?: string }
type Raw = {
  type: string
  id: number
  class_name: string
  name: string
  image?: string
  shop_image?: string
  item_slot_type?: Item['slot']
  item_tier?: number
  cost?: number
  shopable?: boolean
  is_active_item?: boolean
  properties?: Record<string, Property>
  description?: Record<string, string | null>
  tooltip_details?: {
    info_sections?: {
      loc_string?: string
      properties_block?: { properties?: { important_property?: string }[] }[]
    }[]
  }
  dependent_abilities?: Record<string, { flags?: string[] }>
  upgrades?: { property_upgrades?: { name: string; bonus: string | number }[] }[]
  tooltip_sections?: {
    section_type?: string
    section_attributes: {
      loc_string?: string
      properties?: string[]
      elevated_properties?: string[]
      important_properties?: string[]
    }[]
  }[]
}
type RawHero = {
  id: number
  name: string
  player_selectable: boolean
  disabled: boolean
  items: Record<string, string>
}

async function get<T>(url: string): Promise<T> {
  const res = await fetch(url)
  if (!res.ok) throw new Error(`${res.status} ${url}`)
  return (await res.json()) as T
}

// Named neither by the API nor by the game.
const UNNAMED: Record<string, { label: string; postfix: string }> = {
  LifeStealPercentOnHit: { label: 'Lifesteal', postfix: '%' },
}
const label = (name: string, p?: Property) => p?.label || texts?.get(`${name}_label`) || UNNAMED[name]?.label
const postfix = (name: string, p?: Property) =>
  p?.postfix ?? texts?.get(`${name}_postfix`) ?? UNNAMED[name]?.postfix ?? ''

function stat(props: Raw['properties'], name: string): Stat[] {
  const p = props?.[name]
  const text = label(name, p)
  if (!text || p?.value == null) return []
  const raw = String(p.value)
  if (raw === String(p.disable_value) || Number.parseFloat(raw) === 0) return []
  const number = /^-?[\d.]+/.exec(raw)?.[0] ?? raw
  const sign = p.prefix?.includes('sign') && !number.startsWith('-') ? '+' : ''
  return [{ label: text, value: `${sign}${number}${postfix(name, p)}` }]
}

function sections(raw: Raw): Section[] {
  const out = (raw.tooltip_sections ?? []).flatMap((s) =>
    s.section_attributes.map((a) => ({
      kind: s.section_type ?? 'innate',
      text: toRuns(a.loc_string ?? ''),
      stats: [
        ...new Set([
          ...(a.elevated_properties ?? []),
          ...(a.important_properties ?? []),
          ...(a.properties ?? []),
        ]),
      ].flatMap((name) => stat(raw.properties, name)),
    })),
  )
  if (!out.some((s) => s.text.length) && raw.description?.desc)
    out.push({ kind: 'passive', text: toRuns(raw.description.desc), stats: [] })
  return out.filter((s) => s.text.length || s.stats.length)
}

/** Upgrades that only change numbers have no description: say it from the numbers. */
function upgrade(raw: Raw, index: number): Run[] {
  const text = raw.description?.[`t${index + 1}_desc`]
  if (text) return toRuns(text)
  const parts = (raw.upgrades?.[index]?.property_upgrades ?? []).flatMap(({ name, bonus }) => {
    const p = raw.properties?.[name]
    const text = label(name, p)
    if (!p || !text) return []
    const number = Number.parseFloat(String(bonus))
    return [`${number > 0 ? '+' : ''}${number}${postfix(name, p)} ${text}`]
  })
  return parts.length ? [{ text: parts.join(', ') }] : []
}

/** The description, from whichever place has it. "#key" stands for a text the API didn't find. */
function abilityText(raw: Raw): Run[] {
  const sections = (raw.tooltip_details?.info_sections ?? []).flatMap((s) => s.loc_string ?? [])
  const usable = sections.filter((text) => !text.startsWith('#'))
  const text = raw.description?.desc || usable.join('<br><br>')
  if (text) return toRuns(text)
  const found = ['desc', 'desc_active'].map((key) => texts?.get(`${raw.class_name}_${key}`)).find(Boolean)
  if (found && texts)
    return toRuns(fillIn(found, texts, (name) => String(raw.properties?.[name]?.value ?? '?')))
  console.warn(`No description for ${raw.name} (${raw.class_name}); is Deadlock installed here?`)
  return []
}

function toAbility(raw: Raw): Ability {
  if (raw.image) icons.push({ url: raw.image, file: `abilities/${raw.id}.png` })
  const important = (raw.tooltip_details?.info_sections ?? [])
    .flatMap((s) => s.properties_block ?? [])
    .flatMap((b) => b.properties ?? [])
    .flatMap((p) => p.important_property ?? [])
  const basic = ['AbilityCooldown', 'AbilityDuration', 'AbilityCastRange', 'AbilityCharges']
  return {
    id: raw.id,
    name: raw.name,
    text: abilityText(raw),
    stats: [...new Set([...important, ...basic])].flatMap((name) => stat(raw.properties, name)),
    upgrades: [0, 1, 2].map((i) => upgrade(raw, i)),
  }
}

const texts = await gameText()
const [raw, rawHeroes] = await Promise.all([
  get<Raw[]>(`${API}/items`),
  get<RawHero[]>(`${API}/heroes`),
])
const byClass = new Map(raw.map((r) => [r.class_name, r]))
const icons: { url: string; file: string }[] = []

const items: Item[] = raw
  // Seasonal event items have no name or text, only their class name.
  .filter((r) => r.type === 'upgrade' && r.shopable && r.shop_image && r.name !== r.class_name)
  .map((r) => {
    icons.push({ url: r.shop_image!, file: `items/${r.id}.png` })
    return {
      id: r.id,
      name: r.name,
      slot: r.item_slot_type!,
      tier: r.item_tier!,
      cost: r.cost ?? 0,
      active: !!r.is_active_item,
      sections: sections(r),
    }
  })
  .sort((a, b) => a.name.localeCompare(b.name))

const heroes: Hero[] = rawHeroes
  .filter((h) => h.player_selectable && !h.disabled)
  .map((h) => ({
    id: h.id,
    name: h.name,
    abilities: [1, 2, 3, 4].map((n): Ability => {
      const a = byClass.get(h.items[`signature${n}`] ?? '')
      if (!a) throw new Error(`${h.name}: no ability ${n}`)
      const [form, otherForm] = FORMS[h.name] ?? []
      const other = Object.entries(a.dependent_abilities ?? {})
        .filter(([, link]) => link.flags?.includes('DisplayAsSubAbility'))
        .flatMap(([name]) => byClass.get(name) ?? [])[0]
      if (!other) return toAbility(a)
      return { ...toAbility(a), form, alternate: { ...toAbility(other), form: otherForm } }
    }),
  }))
  .sort((a, b) => a.name.localeCompare(b.name))

// Everything downloads before the old icons go, so a failed run leaves them alone.
const files: { file: string; bytes: ArrayBuffer }[] = []
const queue = [...icons]
await Promise.all(
  Array.from({ length: 8 }, async () => {
    for (let icon = queue.pop(); icon; icon = queue.pop()) {
      const res = await fetch(icon.url)
      if (!res.ok) throw new Error(`${res.status} ${icon.url}`)
      files.push({ file: icon.file, bytes: await res.arrayBuffer() })
    }
  }),
)
await rm(`${DATA}/icons`, { recursive: true, force: true })
await mkdir(`${DATA}/icons/items`, { recursive: true })
await mkdir(`${DATA}/icons/abilities`, { recursive: true })
for (const { file, bytes } of files) await Bun.write(`${DATA}/icons/${file}`, bytes)

const snapshot: Snapshot = { fetchedAt: new Date().toISOString().slice(0, 10), items, heroes }
await Bun.write(`${DATA}/snapshot.json`, `${JSON.stringify(snapshot, null, 1)}\n`)
console.log(`${items.length} items, ${heroes.length} heroes, ${files.length} icons`)
