// The overlay without Twitch, on http://127.0.0.1:3006:
//   bun run dev                                   a made-up build over a still frame (hot reload)
//   bun run replay "<recording>" [from] [seconds] the detector on a piece of a recording
//   bun run live                                  the detector on the running game
// The setup page for streamers is at /config in all of them.
// Pictures are kept in detector/frames/ (gitignored). replay and dev need ffmpeg or a frame there.
import { mkdir, rm } from 'node:fs/promises'
import config from '../src/config.html'
import preview from '../src/dev/preview.html'

const ROOT = `${import.meta.dir}/../..`
const FRAMES = `${ROOT}/detector/frames`
const [mode = 'dev', recording, from = '0', seconds = '120'] = process.argv.slice(2)
await mkdir(FRAMES, { recursive: true })

const detector = (...args: string[]) => [
  ...['cargo', 'run', '--release', '--quiet', '--manifest-path', `${ROOT}/detector/Cargo.toml`, '--'],
  ...args,
]

async function run(command: string[]) {
  const child = Bun.spawn(command, { stdout: 'pipe', stderr: 'inherit' })
  const out = await new Response(child.stdout).text()
  if ((await child.exited) !== 0) throw new Error(`${command[0]} failed`)
  return out
}

if (mode === 'replay') {
  if (!recording) throw new Error('Usage: bun run replay "<recording>" [from second] [seconds]')
  console.log(`Reading ${seconds} s of the recording...`)
  const to = String(Number(from) + Number(seconds))
  const [lines] = await Promise.all([
    run(detector('track', recording, '--from', from, '--to', to)),
    run([
      ...['ffmpeg', '-v', 'error', '-y', '-hwaccel', 'auto', '-ss', from, '-t', seconds, '-i', recording],
      ...['-an', '-vf', 'scale=-2:1080,fps=30', '-c:v', 'libx264', '-preset', 'veryfast', '-crf', '23'],
      ...['-pix_fmt', 'yuv420p', '-movflags', '+faststart', `${FRAMES}/replay.mp4`],
    ]),
  ])
  const timeline = lines.trim().split('\n').filter(Boolean).join(',')
  await Bun.write(`${FRAMES}/replay.json`, `[${timeline}]`)
}

let lastState = ''
const file = (folder: string) => async (req: Request) => {
  const found = Bun.file(`${ROOT}/${folder}${new URL(req.url).pathname}`)
  if (!(await found.exists())) return new Response('Not found', { status: 404 })
  // Seeking in the video asks for ranges.
  const range = /^bytes=(\d+)-(\d*)$/.exec(req.headers.get('range') ?? '')
  if (!range) return new Response(found, { headers: { 'accept-ranges': 'bytes' } })
  const start = Number(range[1])
  const end = Math.min(range[2] ? Number(range[2]) : Infinity, found.size - 1)
  return new Response(found.slice(start, end + 1), {
    status: 206,
    headers: { 'content-range': `bytes ${start}-${end}/${found.size}`, 'content-type': found.type },
  })
}
const server = Bun.serve({
  hostname: '127.0.0.1',
  port: Number(process.env.PORT ?? 3006),
  development: true,
  routes: {
    '/': preview,
    '/replay': preview,
    '/live': preview,
    '/config': config,
    '/icons/*': file('data'),
    '/frames/*': file('detector'),
    '/states': (req, srv) =>
      srv.upgrade(req) ? undefined : new Response('WebSocket only', { status: 400 }),
  },
  websocket: {
    open(socket) {
      socket.subscribe('states')
      if (lastState) socket.send(lastState)
    },
    message() {},
  },
})
console.log(`Overlay preview: ${server.url}${mode === 'dev' ? '' : mode}`)

if (mode === 'live') {
  await rm(`${FRAMES}/live.jpg`, { force: true })
  const title = process.env.DEADLOCK_TITLE ? ['--title', process.env.DEADLOCK_TITLE] : []
  const child = Bun.spawn(detector('live', '--picture', `${FRAMES}/live.jpg`, ...title), {
    stdout: 'pipe',
    stderr: 'inherit',
  })
  const stop = () => {
    child.kill()
    process.exit()
  }
  process.on('SIGINT', stop)
  process.on('SIGTERM', stop)
  let rest = ''
  for await (const chunk of child.stdout.pipeThrough(new TextDecoderStream())) {
    const lines = (rest + chunk).split('\n')
    rest = lines.pop() ?? ''
    for (const line of lines) {
      lastState = JSON.stringify((JSON.parse(line) as { state: unknown }).state)
      server.publish('states', lastState)
    }
  }
  throw new Error('The detector stopped')
}
