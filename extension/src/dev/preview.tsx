// The overlay without Twitch:
//   /        a made-up build over a still frame (?layout=shop for the other HUD position, ?layout=loading for
//            the loading screen)
//   /replay  a piece of a recording, with what the detector read in it
//   /live    the running game, about a second behind
import { useEffect, useRef, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { Overlay } from '../Overlay.tsx'
import { parseState, type State } from '../state.ts'
import { demoState } from './demo.ts'
import { stateAt, type Timeline } from './timeline.ts'

function Still() {
  const asked = new URLSearchParams(location.search).get('layout')
  const layout = asked === 'shop' || asked === 'loading' ? asked : 'match'
  return (
    <>
      <img className="picture" src={`/frames/${layout}.png`} alt="" />
      <Overlay state={demoState(layout)} />
    </>
  )
}

function Replay() {
  const video = useRef<HTMLVideoElement>(null)
  const [timeline, setTimeline] = useState<Timeline>([])
  const [now, setNow] = useState(0)
  const [length, setLength] = useState(0)
  useEffect(() => {
    void fetch('/frames/replay.json')
      .then((res) => res.json() as Promise<Timeline>)
      .then(setTimeline)
    const timer = setInterval(() => setNow(video.current?.currentTime ?? 0), 100)
    return () => clearInterval(timer)
  }, [])
  const toggle = () => {
    const v = video.current
    if (v?.paused) void v.play()
    else v?.pause()
  }
  return (
    <>
      <video
        ref={video}
        className="picture"
        src="/frames/replay.mp4"
        autoPlay
        muted
        loop
        onLoadedMetadata={(e) => setLength(e.currentTarget.duration)}
      />
      <Overlay state={stateAt(timeline, now)} />
      <div className="controls">
        <button type="button" onClick={toggle}>
          Play / pause
        </button>
        <input
          type="range"
          aria-label="Position"
          max={length}
          step={0.1}
          value={now}
          onChange={(e) => {
            if (video.current) video.current.currentTime = Number(e.target.value)
            setNow(Number(e.target.value))
          }}
        />
        <span>
          {Math.floor(now)} / {Math.floor(length)} s
        </span>
      </div>
    </>
  )
}

function Live() {
  const [state, setState] = useState<State | null>(null)
  const [tick, setTick] = useState(0)
  const [loaded, setLoaded] = useState(false)
  useEffect(() => {
    const timer = setInterval(() => setTick(Date.now()), 1000)
    const socket = new WebSocket(`ws://${location.host}/states`)
    socket.onmessage = (e) => setState(parseState(String(e.data)))
    return () => {
      clearInterval(timer)
      socket.close()
    }
  }, [])
  return (
    <>
      <img
        className="picture"
        src={`/frames/live.jpg?${tick}`}
        alt=""
        hidden={!loaded}
        onLoad={() => setLoaded(true)}
        onError={() => setLoaded(false)}
      />
      {!loaded && <p className="waiting">Waiting for Deadlock…</p>}
      <Overlay state={state} />
    </>
  )
}

const Page = { '/replay': Replay, '/live': Live }[location.pathname] ?? Still
createRoot(document.getElementById('root')!).render(<Page />)
