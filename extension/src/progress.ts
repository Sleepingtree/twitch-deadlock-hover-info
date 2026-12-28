import type { State } from './state.ts'

/** What the setup page says about the app's messages. null = none, or none for a while. */
export function progress(state: State | null): { on: boolean; title: string; text: string } {
  if (!state)
    return {
      on: false,
      title: 'Nothing from the app yet',
      text: "This turns green once you're live with Deadlock running. You can leave this page open to check.",
    }
  if (state.hero === null)
    return { on: true, title: 'The app is connected', text: 'Your hero shows up once your skills are on screen.' }
  return { on: true, title: 'It works', text: 'Your viewers can hover your items and skills now.' }
}
