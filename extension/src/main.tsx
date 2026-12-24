import { useEffect, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { demoState } from './dev/demo.ts'
import { delayed, fading } from './delay.ts'
import { Overlay } from './Overlay.tsx'
import { parseState, type State } from './state.ts'
import { twitchExt, type Listener } from './twitch.ts'

// `bun run build:demo` shows a made-up build until a message arrives.
const FIRST = process.env.DEMO === '1' ? demoState('match') : null

function App() {
  const [state, setState] = useState<State | null>(FIRST)
  useEffect(() => {
    const ext = twitchExt()
    if (!ext) return
    let latency = 0
    ext.onContext((context) => {
      latency = context.hlsLatencyBroadcaster ?? latency
    })
    const shown = fading(setState)
    const queue = delayed(() => latency, shown.show)
    const listener: Listener = (_target, _type, message) => {
      const next = parseState(message)
      if (next) queue.push(next)
    }
    ext.listen('broadcast', listener)
    return () => {
      ext.unlisten('broadcast', listener)
      queue.stop()
      shown.stop()
    }
  }, [])
  return <Overlay state={state} />
}

createRoot(document.getElementById('root')!).render(<App />)
