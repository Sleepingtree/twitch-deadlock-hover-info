import type { Ability, Item, Stat } from './data.ts'
import type { Run } from './richText.ts'

export function Text({ runs }: { runs: Run[] }) {
  return (
    <p>{runs.map((run, i) => (run.strong ? <strong key={i}>{run.text}</strong> : run.text))}</p>
  )
}

function Stats({ stats }: { stats: Stat[] }) {
  if (!stats.length) return null
  return (
    <dl>
      {stats.map((stat, i) => (
        <div key={i}>
          <dt>{stat.label}</dt>
          <dd>{stat.value}</dd>
        </div>
      ))}
    </dl>
  )
}

export function ItemCard({ item }: { item: Item }) {
  return (
    <article className={`card ${item.slot}`}>
      <header>
        <img src={`icons/items/${item.id}.png`} alt="" />
        <div>
          <h2>{item.name}</h2>
          <span>
            Tier {item.tier} {item.slot} · {item.cost.toLocaleString('en-US')} souls
            {item.event && ` · ${item.event}`}
          </span>
        </div>
      </header>
      {item.sections.map((section, i) => (
        <section key={i}>
          {section.kind !== 'innate' && <h3>{section.kind}</h3>}
          <Stats stats={section.stats} />
          {section.text.length > 0 && <Text runs={section.text} />}
        </section>
      ))}
    </article>
  )
}

export function AbilityCard({ ability }: { ability: Ability }) {
  return (
    <article className="card ability">
      <header>
        <img src={`icons/abilities/${ability.id}.png`} alt="" />
        <div>
          <h2>{ability.name}</h2>
          {ability.form && <span>{ability.form}</span>}
        </div>
      </header>
      <section>
        <Text runs={ability.text} />
        <Stats stats={ability.stats} />
      </section>
      {ability.upgrades.length > 0 && (
        <section>
          <h3>Upgrades</h3>
          <ol>
            {ability.upgrades.map((runs, i) => (
              <li key={i}>
                <Text runs={runs} />
              </li>
            ))}
          </ol>
        </section>
      )}
    </article>
  )
}
