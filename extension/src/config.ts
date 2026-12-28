// The setup page for streamers. Its steps are in config.html; this fills in whether the app's messages arrive.
import { fading } from './delay.ts'
import { progress } from './progress.ts'
import { parseState, type State } from './state.ts'
import { twitchExt } from './twitch.ts'

function show(state: State | null) {
  const { on, title, text } = progress(state)
  document.getElementById('status')!.classList.toggle('on', on)
  document.getElementById('title')!.textContent = title
  document.getElementById('text')!.textContent = text
}

show(null)
const shown = fading(show)
twitchExt()?.listen('broadcast', (_target, _type, message) => {
  const state = parseState(message)
  if (state) shown.show(state)
})
