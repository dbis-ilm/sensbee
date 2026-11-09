<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef, useTemplateRef, watch } from 'vue'

import { liveEvents, sensors } from '@/state'

import { OPERATION_LABELS, STATUS_LABELS, STATUS_ORDER, statusText, worstStatus } from './events'
import { formatAgo, formatDuration, formatTime, formatWhen } from './format'
import LiveEventDetails from './LiveEventDetails.vue'
import './live-events.css'
import type { EventProtocol, LiveEvent, StatusClass } from './types'
import { useTimeline } from './useTimeline'

// The live events of the sensors chosen in the sensor info, on one time axis: a row per sensor, a lane per protocol it
// sent data with. Colour is the status, shape the operation (circle ingest, diamond delete). Events too close together
// to tell apart are merged into one marker with their number. Shown above the sections (AppLayout.vue).

/** Diameter of a marker in px. Markers closer than this plus a small gap are merged. */
const MARKER_SIZE = 10
const MERGE_DISTANCE = MARKER_SIZE + 4
/** Width of the button of a single marker in px (bigger than the marker, easier to hit) */
const SINGLE_WIDTH = 16

const PROTOCOLS: readonly EventProtocol[] = ['HTTP', 'MQTT']

// --- Collapsed: only the header, to give the sections the room. Subscriptions and events keep running. ---

// Not remembered: the panel only appears when a sensor is added, and adding one opens it anyway
const collapsed = ref(false)

/** Shown while collapsed, so it's visible that something happened */
const addedAtCollapse = ref(0)
watch(collapsed, (isCollapsed) => {
  if (isCollapsed) {
    addedAtCollapse.value = liveEvents.addedCount
  }
})
const newWhileCollapsed = computed(() => liveEvents.addedCount - addedAtCollapse.value)

// A sensor added in the sensor info is always shown: it is added at the end, which may be scrolled out of view (very
// many sensors), and a collapsed panel opens
const rowsBox = useTemplateRef<HTMLElement>('rowsBox')
watch(
  () => liveEvents.sensorIds.length,
  async (count, previous) => {
    if (count <= previous) {
      return
    }
    collapsed.value = false
    await nextTick()
    rowsBox.value?.scrollTo({ top: rowsBox.value.scrollHeight })
  },
)

// --- Time range ---

const axis = useTemplateRef<HTMLElement>('axis')
const width = ref(0)
const resizeObserver = new ResizeObserver(() => {
  width.value = axis.value?.clientWidth ?? 0
})
onMounted(() => {
  if (axis.value) {
    resizeObserver.observe(axis.value)
  }
})
onBeforeUnmount(() => resizeObserver.disconnect())

const { now, span, start, end, following, grid, axisLabels, x, timeAt, show, moveBy, zoom, showRange } = useTimeline(width)

// --- Rows ---

/** Events close together, shown as one marker */
interface MarkerGroup {
  key: string
  events: LiveEvent[]
  /** Positions of the first and last event in px */
  x0: number
  x1: number
}

interface Lane {
  /** null for a sensor without events yet */
  protocol: EventProtocol | null
  groups: MarkerGroup[]
  /** Events before / after the shown range */
  earlier: LiveEvent[]
  later: LiveEvent[]
}

interface Row {
  sensorId: string
  name: string
  /** Time of the last event, null without events */
  last: number | null
  lanes: Lane[]
}

function sensorName(sensorId: string): string {
  return sensors.list.find((sensor) => sensor.id === sensorId)?.name ?? sensorId
}

/**
 * The events of a sensor by protocol. Cached per list: the manager replaces the list on every change, so it only has to
 * be split again then, not on every redraw (every second, while moving).
 */
const byProtocolCache = new WeakMap<readonly LiveEvent[], Map<EventProtocol, LiveEvent[]>>()

function byProtocol(events: readonly LiveEvent[]): Map<EventProtocol, LiveEvent[]> {
  let split = byProtocolCache.get(events)
  if (!split) {
    split = new Map()
    for (const event of events) {
      const list = split.get(event.protocol)
      if (list) {
        list.push(event)
      } else {
        split.set(event.protocol, [event])
      }
    }
    byProtocolCache.set(events, split)
  }
  return split
}

/** Index of the first event that matches, for a condition that is false up to some event and true from then on */
function firstIndex(events: readonly LiveEvent[], matches: (event: LiveEvent) => boolean): number {
  let low = 0
  let high = events.length
  while (low < high) {
    const middle = (low + high) >> 1
    if (matches(events[middle]!)) {
      high = middle
    } else {
      low = middle + 1
    }
  }
  return low
}

/** @param events Of this protocol, sorted by time */
function buildLane(protocol: EventProtocol, events: readonly LiveEvent[]): Lane {
  // Markers at the very edge are still drawn (half of them)
  const margin = width.value > 0 ? (MARKER_SIZE / width.value) * span.value : 0
  // Only the shown events are looked at, the others are only counted
  const from = firstIndex(events, (event) => event.time >= start.value - margin)
  const to = firstIndex(events, (event) => event.time > end.value + margin)
  const lane: Lane = { protocol, groups: [], earlier: events.slice(0, from), later: events.slice(to) }
  for (let index = from; index < to; index++) {
    const event = events[index]!
    const position = x(event.time)
    const last = lane.groups.at(-1)
    if (last && position - last.x1 < MERGE_DISTANCE) {
      last.events.push(event)
      last.x1 = position
    } else {
      lane.groups.push({ key: '', events: [event], x0: position, x1: position })
    }
  }
  // From the first and last event: stays the same while the marker doesn't change (keeps focus and selection)
  for (const group of lane.groups) {
    group.key = `${group.events[0]!.key}~${group.events.at(-1)!.key}`
  }
  return lane
}

const rows = computed<Row[]>(() =>
  liveEvents.sensorIds.map((sensorId) => {
    const events = liveEvents.events(sensorId)
    const split = byProtocol(events)
    const protocols = PROTOCOLS.filter((protocol) => split.has(protocol))
    return {
      sensorId,
      name: sensorName(sensorId),
      last: events.at(-1)?.time ?? null,
      lanes:
        protocols.length > 0
          ? protocols.map((protocol) => buildLane(protocol, split.get(protocol)!))
          : [{ protocol: null, groups: [], earlier: [], later: [] }],
    }
  }),
)

// --- Markers ---

function markerClass(group: MarkerGroup): (string | Record<string, boolean>)[] {
  const selected = { 'sbmi-selected': group.key === selectedKey.value }
  if (group.events.length === 1) {
    const event = group.events[0]!
    return [
      'sbmi-marker-one',
      `sbmi-status-${event.statusClass}`,
      { 'sbmi-marker-delete': event.operation === 'delete' },
      selected,
    ]
  }
  return ['sbmi-marker-many', `sbmi-status-${worstStatus(group.events)}`, selected]
}

function markerStyle(group: MarkerGroup): Record<string, string> {
  if (group.events.length === 1) {
    return { transform: `translate(${(group.x0 - SINGLE_WIDTH / 2).toFixed(1)}px, -50%)` }
  }
  // As wide as the time the events span, at least wide enough for the number
  const markerWidth = Math.max(group.x1 - group.x0 + 18, 28)
  const left = (group.x0 + group.x1) / 2 - markerWidth / 2
  return { width: `${markerWidth}px`, transform: `translate(${left.toFixed(1)}px, -50%)` }
}

/** Tooltip: the event, or how many events of which kind */
function markerTitle(group: MarkerGroup): string {
  const first = group.events[0]!
  if (group.events.length === 1) {
    return (
      `${first.protocol} ${OPERATION_LABELS[first.operation]} · ${first.status} ${statusText(first)}\n` +
      `${formatWhen(first.time)} · ${formatDuration(first.durationMs)}`
    )
  }
  const counts = new Map<string, number>()
  for (const event of group.events) {
    const kind = `${OPERATION_LABELS[event.operation]} · ${event.status} ${statusText(event)}`
    counts.set(kind, (counts.get(kind) ?? 0) + 1)
  }
  const kinds = [...counts.entries()].sort((a, b) => b[1] - a[1]).map(([kind, count]) => `${count}× ${kind}`)
  const last = group.events.at(-1)!
  return [
    `${group.events.length} events, ${formatWhen(first.time, false)} – ${formatTime(last.time, false)}`,
    ...kinds,
    'Click to list them',
  ].join('\n')
}

function hasDelete(group: MarkerGroup): boolean {
  return group.events.some((event) => event.operation === 'delete')
}

/** Share of each status, for the bar at the bottom of a merged marker */
function statusMix(group: MarkerGroup): { status: StatusClass; count: number }[] {
  return STATUS_ORDER.map((status) => ({
    status,
    count: group.events.filter((event) => event.statusClass === status).length,
  })).filter((part) => part.count > 0)
}

function edgeTitle(events: readonly LiveEvent[], direction: 'earlier' | 'later'): string {
  const first = events[0]!
  const last = events.at(-1)!
  return (
    `${events.length} ${direction} ${events.length === 1 ? 'event' : 'events'}\n` +
    `${formatWhen(first.time, false)} – ${formatWhen(last.time, false)}\nClick to show them`
  )
}

function showEvents(events: readonly LiveEvent[]): void {
  showRange(events[0]!.time, events.at(-1)!.time)
}

// --- Moving: drag the lanes, scroll to zoom, scroll sideways (touchpad) to move ---

// Both on the rows: only over the lanes column, also between the lanes. Elsewhere (sensor names) the rows behave as usual.

/** Bounds of the lanes column if the pointer is over it. The axis has the same position and width as the lanes. */
function lanesAt(clientX: number): DOMRect | null {
  const lanes = axis.value?.getBoundingClientRect()
  return lanes && clientX >= lanes.left && clientX <= lanes.right ? lanes : null
}

let drag: { pointerId: number; rows: HTMLElement; x: number; end: number; moved: boolean } | null = null
const dragging = ref(false)
/** The click at the end of a drag doesn't open a marker */
let suppressClick = false

function onPointerDown(event: PointerEvent): void {
  if (event.button !== 0 || (event.target as Element).closest('.sbmi-edge') || !lanesAt(event.clientX)) {
    return
  }
  const rows = event.currentTarget as HTMLElement
  drag = { pointerId: event.pointerId, rows, x: event.clientX, end: end.value, moved: false }
}

function onPointerMove(event: PointerEvent): void {
  if (!drag || event.pointerId !== drag.pointerId) {
    return
  }
  const dx = event.clientX - drag.x
  if (!drag.moved && Math.abs(dx) < 4) {
    return
  }
  if (!drag.moved) {
    // Only now, a click on a marker must still reach it. Keeps the pointer events coming outside of the window, so the
    // release isn't missed.
    try {
      drag.rows.setPointerCapture(drag.pointerId)
    } catch {
      // The pointer is gone already, pointerup / pointercancel ends the drag
    }
  }
  drag.moved = true
  dragging.value = true
  show(drag.end - (dx / Math.max(width.value, 1)) * span.value)
}

function onPointerUp(event: PointerEvent): void {
  if (!drag || event.pointerId !== drag.pointerId) {
    return
  }
  if (drag.moved) {
    suppressClick = true
    window.setTimeout(() => (suppressClick = false))
  }
  drag = null
  dragging.value = false
}

onMounted(() => {
  window.addEventListener('pointermove', onPointerMove)
  window.addEventListener('pointerup', onPointerUp)
  window.addEventListener('pointercancel', onPointerUp)
})
onBeforeUnmount(() => {
  window.removeEventListener('pointermove', onPointerMove)
  window.removeEventListener('pointerup', onPointerUp)
  window.removeEventListener('pointercancel', onPointerUp)
})

function onWheel(event: WheelEvent): void {
  const lanes = lanesAt(event.clientX)
  if (!lanes) {
    return
  }
  event.preventDefault()
  // Firefox can report lines instead of px
  const scale = event.deltaMode === WheelEvent.DOM_DELTA_LINE ? 33 : 1
  if (Math.abs(event.deltaX) > Math.abs(event.deltaY)) {
    moveBy(event.deltaX * scale)
    return
  }
  const delta = Math.max(-120, Math.min(120, event.deltaY * scale))
  zoom(Math.exp(delta * 0.002), timeAt(event.clientX - lanes.left))
}

// --- Details ---

const detailsOpen = ref(false)
const detailsEvents = shallowRef<readonly LiveEvent[]>([])
const detailsSensor = ref('')
/** Marker whose events are shown */
const selectedKey = ref<string | null>(null)

function openDetails(row: Row, group: MarkerGroup): void {
  if (suppressClick) {
    return
  }
  // A copy: the marker may merge with new events while the details are open
  detailsEvents.value = [...group.events]
  detailsSensor.value = row.name
  selectedKey.value = group.key
  detailsOpen.value = true
}

watch(detailsOpen, (isOpen) => {
  if (!isOpen) {
    selectedKey.value = null
  }
})
</script>

<template>
  <div class="m-2 p-2 border rounded bg-body-tertiary sbmi-live-panel">
    <!-- On narrow screens the buttons get a line of their own (right aligned), and the state goes below the title, if
         they don't fit -->
    <div class="d-flex flex-wrap justify-content-between align-items-center gap-2" :class="{ 'mb-2': !collapsed }">
      <!-- Title as large as in the sections, the state next to it smaller, so it matches the small buttons -->
      <div class="d-flex flex-wrap align-items-center gap-2">
        <h4 class="mb-0 text-nowrap"><i class="bi bi-clock-history"></i>&nbsp;Live Events</h4>
        <div class="d-flex align-items-center gap-2 fs-5">
          <span v-if="collapsed" class="small fw-light">
            {{ liveEvents.sensorIds.length }} {{ liveEvents.sensorIds.length === 1 ? 'sensor' : 'sensors' }}
          </span>
          <span v-if="collapsed && newWhileCollapsed > 0" class="badge text-bg-primary">
            {{ newWhileCollapsed }} new {{ newWhileCollapsed === 1 ? 'event' : 'events' }}
          </span>
          <span v-if="liveEvents.state === 'open'" class="badge text-bg-success" role="status">Connected</span>
          <span v-else-if="liveEvents.state === 'connecting'" class="badge text-bg-secondary" role="status">
            Connecting ...
          </span>
          <span v-else class="badge text-bg-danger" role="status">Disconnected</span>
        </div>
      </div>
      <div class="d-flex align-items-center gap-1 ms-auto">
        <!-- Always there, so the close button doesn't move. Disabled while following the current time anyway. -->
        <button
          type="button"
          class="btn btn-sm btn-primary"
          :title="following ? 'Showing live events' : 'Back to live, follow new events'"
          :aria-label="following ? 'Showing live events' : 'Back to live, follow new events'"
          :disabled="following"
          @click="show(Date.now())"
        >
          <i class="bi bi-skip-end-fill"></i>
        </button>
        <button
          type="button"
          class="btn btn-sm btn-secondary"
          :title="collapsed ? 'Expand' : 'Collapse, the events keep coming in'"
          :aria-label="collapsed ? 'Expand' : 'Collapse, the events keep coming in'"
          :aria-expanded="!collapsed"
          @click="collapsed = !collapsed"
        >
          <i class="bi" :class="collapsed ? 'bi-chevron-down' : 'bi-chevron-up'"></i>
        </button>
        <button
          type="button"
          class="btn btn-sm btn-secondary"
          title="Close, stop showing all sensors"
          aria-label="Close, stop showing all sensors"
          @click="liveEvents.clear()"
        >
          <i class="bi bi-x-lg"></i>
        </button>
      </div>
    </div>

    <!-- Grid lines move with the time: a repeating background. Hidden instead of removed while collapsed, the axis keeps
         its size observer. -->
    <div
      v-show="!collapsed"
      ref="rowsBox"
      class="sbmi-live-rows"
      :class="{ 'sbmi-dragging': dragging, 'sbmi-following': following }"
      :style="{ '--sbmi-grid-size': `${grid.size}px`, '--sbmi-grid-offset': `${grid.offset}px` }"
      @pointerdown="onPointerDown"
      @wheel="onWheel"
    >
      <div v-for="row in rows" :key="row.sensorId" class="sbmi-live-row">
        <div class="sbmi-live-label" :style="{ gridRow: `1 / span ${row.lanes.length}` }">
          <RouterLink
            :to="{ name: 'sensors', params: { id: row.sensorId } }"
            class="link-body-emphasis fw-semibold text-truncate text-decoration-none"
            :title="`Show info of ${row.name}`"
          >
            {{ row.name }}
          </RouterLink>
          <button
            type="button"
            class="btn btn-sm btn-link link-secondary p-0 sbmi-live-remove"
            :title="`Stop showing ${row.name}`"
            :aria-label="`Stop showing ${row.name}`"
            @click="liveEvents.remove(row.sensorId)"
          >
            <i class="bi bi-x-lg"></i>
          </button>
          <div class="small fw-light text-nowrap">
            {{ row.last === null ? 'No events yet' : `Last ${formatAgo(now - row.last)}` }}
          </div>
        </div>

        <template v-for="(lane, index) in row.lanes" :key="lane.protocol ?? 'none'">
          <div class="sbmi-live-protocol" :style="{ gridRow: index + 1 }">
            <span v-if="lane.protocol" class="badge border text-body-secondary font-monospace">{{ lane.protocol }}</span>
          </div>
          <div
            class="sbmi-live-track"
            :style="{ gridRow: index + 1 }"
            :aria-label="`${row.name}, ${lane.protocol ?? 'no'} events`"
          >
            <button
              v-for="group in lane.groups"
              :key="group.key"
              type="button"
              class="sbmi-marker"
              :class="markerClass(group)"
              :style="markerStyle(group)"
              :title="markerTitle(group)"
              :aria-label="markerTitle(group)"
              @click="openDetails(row, group)"
            >
              <template v-if="group.events.length > 1">
                <span v-if="hasDelete(group)" class="sbmi-marker-delete-sign" aria-hidden="true"></span>
                <span>{{ group.events.length }}</span>
                <span class="sbmi-marker-mix" aria-hidden="true">
                  <span
                    v-for="part in statusMix(group)"
                    :key="part.status"
                    :class="`sbmi-status-${part.status}`"
                    :style="{ flexGrow: part.count }"
                  ></span>
                </span>
              </template>
            </button>

            <!-- Events outside of the shown range: their number at the edge, a click shows them -->
            <button
              v-if="lane.earlier.length > 0"
              type="button"
              class="sbmi-edge sbmi-edge-start"
              :class="`sbmi-status-${worstStatus(lane.earlier)}`"
              :title="edgeTitle(lane.earlier, 'earlier')"
              :aria-label="edgeTitle(lane.earlier, 'earlier')"
              @click="showEvents(lane.earlier)"
            >
              <i class="bi bi-chevron-left"></i>{{ lane.earlier.length }}
            </button>
            <button
              v-if="lane.later.length > 0"
              type="button"
              class="sbmi-edge sbmi-edge-end"
              :class="`sbmi-status-${worstStatus(lane.later)}`"
              :title="edgeTitle(lane.later, 'later')"
              :aria-label="edgeTitle(lane.later, 'later')"
              @click="showEvents(lane.later)"
            >
              {{ lane.later.length }}<i class="bi bi-chevron-right"></i>
            </button>
          </div>
        </template>
      </div>
    </div>

    <!-- Same scrollbar gutter as the rows, so the axis lines up with the lanes -->
    <div v-show="!collapsed" class="sbmi-live-axis-row">
      <div ref="axis" class="sbmi-live-axis">
        <span
          v-for="label in axisLabels"
          :key="label.time"
          :class="{ 'sbmi-axis-day': label.isDay }"
          :style="{ left: `${label.x.toFixed(1)}px` }"
        >
          {{ label.text }}
        </span>
        <span v-if="following" class="sbmi-axis-now">now</span>
      </div>
    </div>

    <!-- v-if: v-show can't hide it, d-flex is !important -->
    <div
      v-if="!collapsed"
      class="d-flex flex-wrap align-items-center column-gap-3 row-gap-1 mt-1 pt-2 border-top small fw-light"
    >
      <span class="d-inline-flex align-items-center gap-1"><span class="sbmi-event-dot"></span>Ingest</span>
      <span class="d-inline-flex align-items-center gap-1">
        <span class="sbmi-event-dot sbmi-event-dot-delete"></span>Delete
      </span>
      <span v-for="status in STATUS_ORDER" :key="status" class="d-inline-flex align-items-center gap-1">
        <span class="sbmi-event-dot" :class="`sbmi-status-${status}`"></span>{{ STATUS_LABELS[status] }}
      </span>
      <!-- Zoom buttons for touch screens (no wheel), around the middle or the current time while following it -->
      <span class="d-inline-flex align-items-center gap-2 ms-sm-auto">
        <span class="sbmi-hint-mouse">Drag to move, scroll to zoom</span>
        <span class="sbmi-hint-touch">Drag to move</span>
        <span class="btn-group btn-group-sm" role="group" aria-label="Zoom">
          <button
            type="button"
            class="btn btn-outline-secondary"
            title="Zoom out"
            aria-label="Zoom out"
            @click="zoom(2)"
          >
            <i class="bi bi-zoom-out"></i>
          </button>
          <button
            type="button"
            class="btn btn-outline-secondary"
            title="Zoom in"
            aria-label="Zoom in"
            @click="zoom(0.5)"
          >
            <i class="bi bi-zoom-in"></i>
          </button>
        </span>
      </span>
    </div>
  </div>

  <LiveEventDetails v-model:open="detailsOpen" :events="detailsEvents" :sensor-name="detailsSensor" />
</template>

<style scoped>
.sbmi-live-panel {
  /* The main area lets clicks through to the map, panels take them */
  pointer-events: visible;
}

/* Touch screens (no mouse) can't scroll to zoom, they have the zoom buttons */
.sbmi-hint-touch {
  display: none;
}

@media (pointer: coarse) {
  .sbmi-hint-mouse {
    display: none;
  }

  .sbmi-hint-touch {
    display: inline;
  }
}

/* All sensors are shown. Only as a last resort, with very many of them, the rows scroll (the axis below stays), so the
   sections below keep some room. */
.sbmi-live-rows {
  /* dvh: vh includes the part covered by the browser's address bar on phones */
  max-height: 50dvh;
  overflow-y: auto;
}

/* Rows and axis reserve the same room for a scrollbar, so the lanes and the axis have the same width */
.sbmi-live-rows,
.sbmi-live-axis-row {
  scrollbar-gutter: stable;
}

/* Both directions: labels at the edge can stick out (centered on their time), that must not make it scroll */
.sbmi-live-axis-row {
  overflow: hidden;
}

.sbmi-live-row,
.sbmi-live-axis-row {
  display: grid;
  grid-template-columns: 10rem 3.5rem minmax(0, 1fr);
}

.sbmi-live-row {
  border-top: var(--bs-border-width) solid var(--bs-border-color);
  /* Dragging also works between the lanes (lanesAt()), not on the sensor names and protocols. A drag starting there
     doesn't select the sensor names. */
  cursor: grab;
  user-select: none;
}

.sbmi-live-label,
.sbmi-live-protocol {
  cursor: auto;
}

.sbmi-live-label {
  user-select: text;
}

.sbmi-live-row:last-child {
  border-bottom: var(--bs-border-width) solid var(--bs-border-color);
}

.sbmi-live-label {
  grid-column: 1;
  min-width: 0;
  padding: 0.25rem 0.5rem 0.25rem 0;
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-content: center;
  column-gap: 0.25rem;
}

.sbmi-live-label > .small {
  grid-column: 1 / -1;
}

/* Shown on hover, always on touch screens */
.sbmi-live-remove {
  line-height: 1;
  opacity: 0;
}

.sbmi-live-row:hover .sbmi-live-remove,
.sbmi-live-remove:focus-visible {
  opacity: 1;
}

@media (hover: none) {
  .sbmi-live-remove {
    opacity: 1;
  }
}

.sbmi-live-protocol {
  grid-column: 2;
  /* Fills the cell, so the grab cursor of the row only shows in the lanes column */
  display: flex;
  align-items: center;
}

.sbmi-live-track {
  grid-column: 3;
  /* Fixed height: centered in its row, which can be higher (sensor name and last event of a single lane) */
  align-self: center;
  position: relative;
  height: 1.875rem;
  margin: 0.1875rem 0;
  overflow: hidden;
  border-radius: var(--bs-border-radius-sm);
  background-color: var(--bs-secondary-bg);
  background-image: linear-gradient(to right, var(--bs-border-color-translucent) 1px, transparent 1px);
  background-size: var(--sbmi-grid-size) 100%;
  background-position: var(--sbmi-grid-offset) 0;
  background-repeat: repeat-x;
  cursor: grab;
  /* Dragging sideways moves the time, vertical swipes still scroll the page */
  touch-action: pan-y;
  user-select: none;
}

.sbmi-dragging .sbmi-live-row,
.sbmi-dragging .sbmi-live-track {
  cursor: grabbing;
}

/* The current time, while following it */
.sbmi-following .sbmi-live-track::after {
  content: '';
  position: absolute;
  top: 0.1875rem;
  bottom: 0.1875rem;
  right: 0;
  width: 2px;
  border-radius: 1px;
  background-color: var(--bs-primary);
  opacity: 0.5;
}

/* --- Markers --- */

.sbmi-marker {
  position: absolute;
  top: 50%;
  left: 0;
  padding: 0;
  border: 0;
  background: none;
  color: var(--bs-body-color);
  cursor: pointer;
}

.sbmi-marker-one {
  width: 1rem;
  height: 1.25rem;
  display: grid;
  place-items: center;
}

.sbmi-marker-one::before {
  content: '';
  width: 0.625rem;
  height: 0.625rem;
  border-radius: 50%;
  background-color: var(--sbmi-status);
  /* Keeps markers next to each other apart */
  box-shadow: 0 0 0 1.5px var(--bs-secondary-bg);
  transition: transform 0.12s;
}

.sbmi-marker-delete::before {
  width: 0.5625rem;
  height: 0.5625rem;
  border-radius: 1.5px;
  transform: rotate(45deg);
}

.sbmi-marker-one:hover::before {
  transform: scale(1.3);
}

.sbmi-marker-delete:hover::before {
  transform: rotate(45deg) scale(1.3);
}

.sbmi-marker-many {
  height: 1.25rem;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 0.25rem;
  padding: 0 0.375rem 2px;
  overflow: hidden;
  border: 1.5px solid var(--sbmi-status);
  border-radius: 0.625rem;
  background-color: color-mix(in srgb, var(--sbmi-status) 15%, var(--bs-body-bg));
  font: 600 0.6875rem/1 var(--bs-font-monospace);
  font-variant-numeric: tabular-nums;
}

.sbmi-marker-many:hover {
  background-color: color-mix(in srgb, var(--sbmi-status) 28%, var(--bs-body-bg));
}

/* Contains a delete */
.sbmi-marker-delete-sign {
  flex: none;
  width: 6px;
  height: 6px;
  border-radius: 1px;
  background-color: var(--bs-body-color);
  transform: rotate(45deg);
}

.sbmi-marker-mix {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  height: 3px;
  display: flex;
}

.sbmi-marker-mix > span {
  background-color: var(--sbmi-status);
}

.sbmi-marker:focus-visible,
.sbmi-marker.sbmi-selected {
  z-index: 2;
  outline: 2px solid var(--bs-primary);
  outline-offset: 1px;
  border-radius: 0.625rem;
}

.sbmi-marker-one:focus-visible,
.sbmi-marker-one.sbmi-selected {
  border-radius: 50%;
}

/* Number of events outside of the shown range */
.sbmi-edge {
  position: absolute;
  top: 50%;
  z-index: 3;
  transform: translateY(-50%);
  height: 1.25rem;
  display: inline-flex;
  align-items: center;
  gap: 0.125rem;
  padding: 0 0.375rem;
  border: 1.5px dashed var(--sbmi-status);
  border-radius: 0.625rem;
  background-color: var(--bs-body-bg);
  color: var(--bs-body-color);
  font: 600 0.6875rem/1 var(--bs-font-monospace);
  font-variant-numeric: tabular-nums;
  cursor: pointer;
}

.sbmi-edge:hover {
  border-style: solid;
}

.sbmi-edge:focus-visible {
  outline: 2px solid var(--bs-primary);
  outline-offset: 1px;
}

.sbmi-edge-start {
  left: 0.1875rem;
}

.sbmi-edge-end {
  right: 0.3125rem;
}

/* --- Axis --- */

.sbmi-live-axis {
  grid-column: 3;
  position: relative;
  height: 1.5rem;
  font-size: 0.75rem;
  color: var(--bs-secondary-color);
  font-variant-numeric: tabular-nums;
}

.sbmi-live-axis > span {
  position: absolute;
  top: 0.25rem;
  transform: translateX(-50%);
  white-space: nowrap;
}

.sbmi-live-axis > .sbmi-axis-day {
  color: var(--bs-body-color);
  font-weight: 500;
}

.sbmi-live-axis > .sbmi-axis-now {
  right: 0;
  transform: none;
  color: var(--bs-primary);
  font-weight: 600;
}

@media (max-width: 575.98px) {
  .sbmi-live-row,
  .sbmi-live-axis-row {
    grid-template-columns: 6.5rem 3rem minmax(0, 1fr);
  }
}

@media (prefers-reduced-motion: reduce) {
  .sbmi-marker-one::before {
    transition: none;
  }
}
</style>
