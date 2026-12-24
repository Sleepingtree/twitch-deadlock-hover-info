/**
 * Messages reach viewers before the video does. Hands each one over once the video has caught up,
 * in order. `latency` is in seconds and can change between messages.
 */
export function delayed<T>(latency: () => number, show: (value: T) => void) {
  let last = 0
  // Timers due together can fire in either order, so each one takes the oldest message.
  const waiting: T[] = []
  const timers = new Set<ReturnType<typeof setTimeout>>()
  return {
    push(value: T) {
      const wait = Math.min(Math.max(latency() || 0, 0), 60) * 1000
      last = Math.max(performance.now() + wait, last)
      waiting.push(value)
      const timer = setTimeout(() => {
        timers.delete(timer)
        show(waiting.shift()!)
      }, last - performance.now())
      timers.add(timer)
    },
    stop() {
      timers.forEach(clearTimeout)
      timers.clear()
      waiting.length = 0
    },
  }
}
