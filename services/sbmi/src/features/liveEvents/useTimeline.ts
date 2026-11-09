import { computed, onBeforeUnmount, onMounted, ref, type Ref } from 'vue'

import { DAY, HOUR, MINUTE, SECOND, formatClock, formatDay, formatTime, isSameDay } from './format'

const DEFAULT_SPAN = 15 * MINUTE
const MIN_SPAN = 30 * SECOND
const MAX_SPAN = 14 * DAY

/** Steps of the grid lines and axis labels, the smallest one with enough room between the labels is used */
const STEPS = [
  ...[1, 5, 10, 15, 30].map((n) => n * SECOND),
  ...[1, 2, 5, 10, 15, 30].map((n) => n * MINUTE),
  ...[1, 2, 3, 6, 12].map((n) => n * HOUR),
  ...[1, 2, 7].map((n) => n * DAY),
]
const MIN_LABEL_DISTANCE = 90

export interface AxisLabel {
  time: number
  x: number
  text: string
  /** Shows a day (midnight, or the first label of a day that isn't today) */
  isDay: boolean
}

function clampSpan(span: number): number {
  return Math.min(Math.max(span, MIN_SPAN), MAX_SPAN)
}

/**
 * The time range shown by the live events panel. While following, it ends at the current time and moves with it.
 * Moving or zooming into the past stops following, moving back to the current time follows again.
 *
 * @param width Width of the timeline in px
 */
export function useTimeline(width: Readonly<Ref<number>>) {
  const now = ref(Date.now())
  const span = ref(DEFAULT_SPAN)
  /** End of the range while not following */
  const pastEnd = ref(now.value)
  const following = ref(true)

  let timer: number | undefined
  onMounted(() => {
    timer = window.setInterval(() => (now.value = Date.now()), 1000)
  })
  onBeforeUnmount(() => window.clearInterval(timer))

  const end = computed(() => (following.value ? now.value : pastEnd.value))
  const start = computed(() => end.value - span.value)

  /** Position of a time in px, from the start of the range */
  function x(time: number): number {
    return ((time - start.value) / span.value) * width.value
  }

  /** Time at a position in px */
  function timeAt(position: number): number {
    return start.value + (position / Math.max(width.value, 1)) * span.value
  }

  /** Shows the range that ends at the given time */
  function show(newEnd: number, newSpan = span.value): void {
    const current = Date.now()
    now.value = current
    span.value = clampSpan(newSpan)
    // At (or past) the current time: follow again
    if (newEnd >= current - span.value * 0.01) {
      following.value = true
    } else {
      following.value = false
      pastEnd.value = newEnd
    }
  }

  /** Moves by the given px, positive to later times */
  function moveBy(px: number): void {
    show(end.value + (px / Math.max(width.value, 1)) * span.value)
  }

  /** factor > 1 zooms out. The anchor (default: the middle) keeps its place, while following the current time does. */
  function zoom(factor: number, anchor?: number): void {
    const newSpan = clampSpan(span.value * factor)
    if (following.value) {
      show(Date.now(), newSpan)
      return
    }
    const at = anchor ?? end.value - span.value / 2
    show(at + ((end.value - at) * newSpan) / span.value, newSpan)
  }

  /** Shows the time range with some room around it */
  function showRange(first: number, last: number): void {
    const padding = Math.max((last - first) * 0.12, 20 * SECOND)
    show(last + padding, Math.max(last - first + 2 * padding, 2 * MINUTE))
  }

  const step = computed(
    () => STEPS.find((candidate) => (candidate / span.value) * width.value >= MIN_LABEL_DISTANCE) ?? STEPS.at(-1)!,
  )

  /** First grid line: steps are whole minutes / hours / days of the local time */
  const firstStep = computed(() => {
    const offset = new Date(start.value).getTimezoneOffset() * MINUTE
    return Math.ceil((start.value - offset) / step.value) * step.value + offset
  })

  /** For a repeating background: distance of the grid lines and position of the first one, in px */
  const grid = computed(() => ({ size: (step.value / span.value) * width.value, offset: x(firstStep.value) }))

  const axisLabels = computed<AxisLabel[]>(() => {
    if (width.value <= 0) {
      return []
    }
    const labels: AxisLabel[] = []
    let dayShown = false
    for (let time = firstStep.value; time < end.value; time += step.value) {
      const position = x(time)
      // Room for "now" at the end, labels are centered on their time
      if (position < 20 || width.value - position < (following.value ? 44 : 20)) {
        continue
      }
      const date = new Date(time)
      const midnight = date.getHours() === 0 && date.getMinutes() === 0 && date.getSeconds() === 0
      let isDay = step.value >= DAY || midnight
      let text = isDay ? formatDay(time) : step.value < MINUTE ? formatTime(time, false) : formatClock(time)
      // Without any day shown, the first label tells which day it is (if not today)
      if (!dayShown && !isDay && !isSameDay(time, now.value)) {
        text = `${formatDay(time)} ${text}`
        isDay = true
      }
      dayShown ||= isDay
      labels.push({ time, x: position, text, isDay })
    }
    return labels
  })

  return {
    now,
    span,
    start,
    end,
    following,
    grid,
    axisLabels,
    x,
    timeAt,
    show,
    moveBy,
    zoom,
    showRange,
  }
}
