// Downloads the pictures from the community API (deadlock-api.com) into data/, which git doesn't
// have: they're Valve's.
//   icons/items/<id>.png      what the detector matches, and what the overlay shows
//   icons/abilities/<id>.png
//   heroes/<id>.png           for the app's window; not in icons/, which viewers download
// By itself (`bun run fetch:icons`) it gets those of the committed data/snapshot.json, without changing
// it: for a fresh clone, also without the game installed. fetch-data.ts uses it for a new snapshot.
import { mkdir, rm } from 'node:fs/promises'
import type { Ability, Snapshot } from '../src/data.ts'

export const API = 'https://api.deadlock-api.com/v1/assets'
export const DATA = `${import.meta.dir}/../../data`
export type Icon = { url: string; file: string }
type Raw = { id: number; image?: string; shop_image?: string }
type RawHero = { id: number; images: { icon_image_small: string } }

export async function get<T>(url: string): Promise<T> {
  const res = await fetch(url)
  if (!res.ok) throw new Error(`${res.status} ${url}`)
  return (await res.json()) as T
}

/** Everything downloads before the old pictures go, so a failed run leaves them alone. */
export async function download(icons: Icon[]) {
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
  for (const folder of ['icons', 'heroes']) await rm(`${DATA}/${folder}`, { recursive: true, force: true })
  for (const folder of ['icons/items', 'icons/abilities', 'heroes']) await mkdir(`${DATA}/${folder}`, { recursive: true })
  for (const { file, bytes } of files) await Bun.write(`${DATA}/${file}`, bytes)
}

/** The pictures a snapshot needs. */
export function iconsOf(snapshot: Snapshot, raw: Raw[], rawHeroes: RawHero[]): Icon[] {
  const byId = new Map(raw.map((r) => [r.id, r]))
  const heroes = new Map(rawHeroes.map((h) => [h.id, h]))
  const icon = (name: string, url: string | undefined, file: string): Icon => {
    if (!url) throw new Error(`The API has no picture for ${name} any more: run fetch:data for a new snapshot`)
    return { url, file }
  }
  const ability = (a: Ability): Icon[] => [
    icon(a.name, byId.get(a.id)?.image, `icons/abilities/${a.id}.png`),
    ...(a.alternate ? ability(a.alternate) : []),
  ]
  return [
    ...snapshot.items.map((i) => icon(i.name, byId.get(i.id)?.shop_image, `icons/items/${i.id}.png`)),
    ...snapshot.heroes.flatMap((h) => h.abilities.flatMap(ability)),
    ...snapshot.heroes.map((h) => icon(h.name, heroes.get(h.id)?.images.icon_image_small, `heroes/${h.id}.png`)),
  ]
}

if (import.meta.main) {
  const snapshot = (await Bun.file(`${DATA}/snapshot.json`).json()) as Snapshot
  const icons = iconsOf(snapshot, ...(await Promise.all([get<Raw[]>(`${API}/items`), get<RawHero[]>(`${API}/heroes`)])))
  await download(icons)
  console.log(`${icons.length} pictures for the snapshot of ${snapshot.fetchedAt}`)
}
