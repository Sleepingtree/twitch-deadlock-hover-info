import { useEffect, useState, type ReactNode } from 'react'
import snapshot from '../../data/snapshot.json'
import type { Snapshot } from './data.ts'
import { FRAME, eventBox, itemBox, skillBox, videoBox, type Box } from './hud.ts'
import type { State } from './state.ts'
import { AbilityCard, ItemCard } from './Tooltip.tsx'

const { items, heroes } = snapshot as Snapshot
const itemById = new Map(items.map((item) => [item.id, item]))
const heroById = new Map(heroes.map((hero) => [hero.id, hero]))

type Thing = { key: string; name: string; icon: string; box: Box; card: ReactNode }

function thingsOn(state: State): Thing[] {
  const { layout, bar } = state
  if (!layout) return []
  const itemIn = (key: string, id: number | null, box: Box): Thing[] => {
    const item = id === null ? undefined : itemById.get(id)
    if (!item) return []
    return [{ key, name: item.name, icon: `icons/items/${item.id}.png`, box, card: <ItemCard item={item} /> }]
  }
  const owned = [
    ...state.items.flatMap((id, slot) => itemIn(`item${slot}`, id, itemBox(layout, slot))),
    ...state.event.flatMap((id, i) => itemIn(`event${i}`, id, eventBox(layout, i + 1))),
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

export function Overlay({ state }: { state: State | null }) {
  const video = useVideoBox()
  const [hovered, setHovered] = useState<string | null>(null)
  const [open, setOpen] = useState(false)
  const things = state ? thingsOn(state) : []
  if (!things.length) return null
  const shown = things.find((thing) => thing.key === hovered)
  const scale = video.width / FRAME.width
  const hover = (key: string) => ({
    onMouseEnter: () => setHovered(key),
    onMouseLeave: () => setHovered((now) => (now === key ? null : now)),
  })

  return (
    <>
      {things.map(({ key, box }) => (
        <div
          key={key}
          className="zone"
          {...hover(key)}
          style={{
            left: video.x + box.x * scale,
            top: video.y + box.y * scale,
            width: box.width * scale,
            height: box.height * scale,
          }}
        />
      ))}
      {/* The HUD's icons are where Twitch puts its player controls, so the build is also here. */}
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
      {shown && <div className={open ? 'tooltip beside-build' : 'tooltip'}>{shown.card}</div>}
    </>
  )
}
