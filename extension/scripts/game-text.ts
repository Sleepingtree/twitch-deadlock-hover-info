// Descriptions the API doesn't have, from the text files of an installed Deadlock (only read).
import { readdir } from 'node:fs/promises'

const GAME = process.env.DEADLOCK_DIR ?? 'C:/Program Files (x86)/Steam/steamapps/common/Deadlock'
const FOLDER = `${GAME}/game/citadel/resource/localization`

/** Every English text by its key, or null when the game isn't there. */
export async function gameText(): Promise<Map<string, string> | null> {
  const folders = await readdir(FOLDER).catch(() => null)
  if (!folders) return null
  const texts = new Map<string, string>()
  for (const folder of folders) {
    const file = Bun.file(`${FOLDER}/${folder}/${folder}_english.txt`)
    if (await file.exists()) parseTexts(await file.text(), texts)
  }
  return texts
}

export function parseTexts(file: string, into = new Map<string, string>()) {
  for (const [, key, text] of file.matchAll(/^\s*"([^"]+)"\s*"((?:[^"\\]|\\.)*)"/gm))
    into.set(key!, text!.replace(/\\n/g, '\n').replace(/\\(.)/g, '$1'))
  return into
}

const KEYS: Record<string, string> = { ADS: 'alt-fire' }

/** Fills in what the game would: attribute names, keys and the ability's numbers. */
export function fillIn(text: string, texts: Map<string, string>, value: (name: string) => string) {
  return text
    .replace(/\{g:citadel_inline_attribute:'(\w+)'\}/g, (_, n: string) => texts.get(`InlineAttribute_${n}`) ?? n)
    .replace(/\{g:citadel_binding:'(\w+)'\}/g, (_, n: string) => KEYS[n] ?? n)
    .replace(/\{s:(\w+)\}/g, (_, n: string) => value(n))
}
