export const SECOND = 1000
export const MINUTE = 60 * SECOND
export const HOUR = 60 * MINUTE
export const DAY = 24 * HOUR

const pad = (value: number, length = 2): string => String(value).padStart(length, '0')

/** Local time of day, e.g. "14:02:11.312" */
export function formatTime(time: number, milliseconds = true): string {
  const date = new Date(time)
  const base = `${pad(date.getHours())}:${pad(date.getMinutes())}:${pad(date.getSeconds())}`
  return milliseconds ? `${base}.${pad(date.getMilliseconds(), 3)}` : base
}

/** Local time of day without seconds, e.g. "14:02" */
export function formatClock(time: number): string {
  const date = new Date(time)
  return `${pad(date.getHours())}:${pad(date.getMinutes())}`
}

/** Day in the browser's locale, e.g. "19 Oct" */
export function formatDay(time: number): string {
  return new Date(time).toLocaleDateString(undefined, { day: 'numeric', month: 'short' })
}

export function isSameDay(a: number, b: number): boolean {
  return new Date(a).toDateString() === new Date(b).toDateString()
}

/** Time of day, with the day in front if it isn't today */
export function formatWhen(time: number, milliseconds = true): string {
  const text = formatTime(time, milliseconds)
  return isSameDay(time, Date.now()) ? text : `${formatDay(time)}, ${text}`
}

export function formatDuration(ms: number): string {
  return ms < 10 ? `${ms.toFixed(1)} ms` : `${Math.round(ms)} ms`
}

/** e.g. "12 s ago" */
export function formatAgo(ms: number): string {
  const seconds = Math.max(0, Math.round(ms / SECOND))
  if (seconds < 60) {
    return `${seconds} s ago`
  }
  const minutes = Math.floor(seconds / 60)
  if (minutes < 60) {
    return `${minutes} min ago`
  }
  const hours = Math.floor(minutes / 60)
  return hours < 48 ? `${hours} h ago` : `${Math.floor(hours / 24)} days ago`
}
