import { useEffect, useRef, useState, type MouseEvent, type ReactNode } from 'react'
import snapshot from '../../data/snapshot.json'
import type { Snapshot } from './data.ts'
import { FRAME, GAP, around, enlarged, eventBox, itemBox, skillBox, videoBox, type Box } from './hud.ts'
import type { State } from './state.ts'
import { AbilityCard, ItemCard } from './Tooltip.tsx'

const { items, heroes } = snapshot as Snapshot
const itemById = new Map(items.map((item) => [item.id, item]))
const heroById = new Map(heroes.map((hero) => [hero.id, hero]))

/** `cell`: its column and row in the larger copy of its part of the HUD. */
type Thing = { key: string; name: string; icon: string; box: Box; part: Part; cell: [number, number]; card: ReactNode }
type Part = 'items' | 'skills' | 'loading'
/** Those that get a larger copy. The loading screen's icons are clear of Twitch's controls. */
const PARTS: Part[] = ['items', 'skills']

/** The larger copy stays this long once the mouse is on Twitch's controls, where we can't see it. */
const STAY_MS = 3000

function thingsOn(state: State): Thing[] {
  const { layout, bar } = state
  const itemIn = (key: string, id: number | null, box: Box, cell: [number, number]): Thing[] => {
    const item = id === null ? undefined : itemById.get(id)
    if (!item) return []
    const icon = `icons/items/${item.id}.png`
    return [{ key, name: item.name, icon, box, part: 'items', cell, card: <ItemCard item={item} /> }]
  }
  const owned = !layout ? [] : [
    ...state.items.flatMap((id, slot) => itemIn(`item${slot}`, id, itemBox(layout, slot), [slot % 6, Math.floor(slot / 6)])),
    ...state.event.flatMap((id, i) => itemIn(`event${i}`, id, eventBox(layout, i + 1), [6 + Math.floor(i / 2), i % 2])),
  ]
  const hero = state.hero === null ? undefined : heroById.get(state.hero)
  const skills = (bar && hero ? hero.abilities : []).map(
    (ability, i): Thing => {
      const { alternate } = ability
      const forms = alternate ? [ability, alternate] : [ability]
      // The form the hero is in now comes first.
      if (state.alternate) forms.reverse()
      return {
        key: `skill${i}`,
        name: forms.map((form) => form.name).join(' / '),
        icon: `icons/abilities/${forms[0]!.id}.png`,
        box: skillBox(bar!, i),
        part: bar === 'loading' ? 'loading' : 'skills',
        cell: [i, 0],
        card: forms.map((form) => <AbilityCard key={form.id} ability={form} />),
      }
    },
  )
  return [...skills, ...owned]
}

function useVideoBox() {
  const measure = () => videoBox({ width: window.innerWidth, height: window.innerHeight })
  const [box, setBox] = useState(measure)
  useEffect(() => {
    const update = () => setBox(measure())
    window.addEventListener('resize', update)
    return () => window.removeEventListener('resize', update)
  }, [])
  return box
}

/** Which part of the HUD the mouse is near. */
function useNear() {
  const [near, setNear] = useState<Part | null>(null)
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined)
  useEffect(() => () => clearTimeout(timer.current), [])
  const on = (part: Part) => ({
    onMouseEnter: () => {
      clearTimeout(timer.current)
      setNear(part)
    },
    onMouseLeave: (event: MouseEvent) => {
      clearTimeout(timer.current)
      // To something else of ours, or out of the overlay: most likely down onto the controls.
      if (event.relatedTarget instanceof Node) setNear(null)
      else timer.current = setTimeout(() => setNear(null), STAY_MS)
    },
  })
  return [near, on] as const
}

const place = ({ x, y, width, height }: Box) => ({ left: x, top: y, width, height })

export function Overlay({ state }: { state: State | null }) {
  const video = useVideoBox()
  const [hovered, setHovered] = useState<string | null>(null)
  const [open, setOpen] = useState(false)
  const [near, nearOn] = useNear()
  const scale = video.width / FRAME.width
  const things = (state ? thingsOn(state) : []).map((thing) => ({
    ...thing,
    box: {
      x: video.x + thing.box.x * scale,
      y: video.y + thing.box.y * scale,
      width: thing.box.width * scale,
      height: thing.box.height * scale,
    },
  }))
  if (!things.length) return null
  const shown = things.find((thing) => thing.key === hovered)
  const hover = (key: string) => ({
    onMouseEnter: () => setHovered(key),
    onMouseLeave: () => setHovered((now) => (now === key ? null : now)),
  })
  const parts = PARTS.flatMap((part) => {
    const own = things.filter((thing) => thing.part === part)
    if (!own.length) return []
    const [columns, rows] = [0, 1].map((side) => Math.max(...own.map((thing) => thing.cell[side]!)) + 1)
    return [{ part, own, ...enlarged(around(own.map((thing) => thing.box)), columns!, rows!, scale, window.innerHeight) }]
  })
  // Clear of the larger copy: beside the items; left of the skills, or above them when that's too narrow.
  const copy = parts.find(({ part }) => part === near)?.copy
  const beside = copy && near === 'items' && {
    left: Math.max(Math.min(copy.x + copy.width + 8, window.innerWidth - 308), 0),
    bottom: window.innerHeight - copy.y - copy.height,
  }
  const cards = Array.isArray(shown?.card) ? shown.card.length : 1
  const loading = things.filter(({ part }) => part === 'loading')
  const iconsEnd = around(loading.map((thing) => thing.box))
  // Right of the loading screen's icons, as far as there's room.
  const besideLoading = shown?.part === 'loading' && !open && {
    left: Math.max(Math.min(iconsEnd.x + iconsEnd.width + 12, window.innerWidth - cards * 308), 0),
  }
  const above = copy && near === 'skills' && 20 + cards * 308 > copy.x && { bottom: `max(21vh, ${window.innerHeight - copy.y + 8}px)` }

  return (
    <>
      {parts.map(({ part, own, size, copy, near: box }) => (
        <div key={part} className={near === part ? 'near open' : 'near'} {...nearOn(part)} style={place(box)}>
          {own.map(({ key, box }) => (
            <div key={key} className="zone" {...hover(key)} style={place(box)} />
          ))}
          {/* Twitch's player controls cover the HUD's icons, so they're also here, above the controls. */}
          {near === part && (
            <ul className="copy" style={place(copy)}>
              {own.map(({ key, name, icon, cell: [column, row] }) => (
                <li
                  key={key}
                  {...hover(key)}
                  style={place({
                    x: GAP + column * (size + GAP),
                    y: GAP + row * (size + GAP),
                    width: size,
                    height: size,
                  })}
                >
                  <img src={icon} alt={name} />
                </li>
              ))}
            </ul>
          )}
        </div>
      ))}
      {loading.map(({ key, box }) => (
        <div key={key} className="zone" {...hover(key)} style={place(box)} />
      ))}
      <div className="build">
        <button type="button" aria-expanded={open} onClick={() => setOpen(!open)}>
          Build
        </button>
        {open && (
          <ul>
            {things.map(({ key, name, icon }) => (
              <li key={key} {...hover(key)}>
                <img src={icon} alt={name} />
              </li>
            ))}
          </ul>
        )}
      </div>
      {shown && (
        <div className={open && !copy ? 'tooltip beside-build' : 'tooltip'} style={beside || above || besideLoading || undefined}>
          {shown.card}
        </div>
      )}
    </>
  )
}
