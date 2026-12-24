// The parts of Twitch's Extension Helper we use. The HTML pages load it as window.Twitch.ext.
type Context = { hlsLatencyBroadcaster?: number }

export type TwitchExt = {
  onContext(callback: (context: Context, changed: string[]) => void): void
  listen(target: 'broadcast', callback: Listener): void
  unlisten(target: 'broadcast', callback: Listener): void
}
export type Listener = (target: string, contentType: string, message: string) => void

export function twitchExt(): TwitchExt | undefined {
  return (window as { Twitch?: { ext?: TwitchExt } }).Twitch?.ext
}
