<script setup lang="ts">
import { computed, shallowRef, watch } from 'vue'

import BsOffcanvas from '@/shared/components/BsOffcanvas.vue'
import CopyableId from '@/shared/components/CopyableId.vue'

import { OPERATION_LABELS, statusHint, statusText } from './events'
import { formatDuration, formatTime, formatWhen } from './format'
import './live-events.css'
import type { LiveEvent } from './types'

// Details of a marker of the live events panel: the list of its events if there are several, and one event with
// everything the backend sent for it.

const props = defineProps<{
  /** The events of the clicked marker, sorted by time */
  events: readonly LiveEvent[]
  sensorName: string
}>()

const open = defineModel<boolean>('open', { required: true })

/** The shown event, null for the list */
const selected = shallowRef<LiveEvent | null>(null)

watch(
  () => props.events,
  (events) => {
    selected.value = events.length === 1 ? (events[0] ?? null) : null
  },
  { immediate: true },
)

const title = computed(() => {
  const event = selected.value
  if (event) {
    return `${props.sensorName}: ${event.protocol} ${OPERATION_LABELS[event.operation]}`
  }
  return `${props.events.length} events of ${props.sensorName}`
})

function dotClass(event: LiveEvent): string[] {
  return [`sbmi-status-${event.statusClass}`, ...(event.operation === 'delete' ? ['sbmi-event-dot-delete'] : [])]
}

/** The payload formatted, if it is JSON */
const payloadText = computed(() => {
  const payload = selected.value?.payload
  if (payload === null || payload === undefined) {
    return null
  }
  try {
    return JSON.stringify(JSON.parse(payload), null, 2)
  } catch {
    return payload
  }
})

const rawText = computed(() => (selected.value ? JSON.stringify(selected.value.raw, null, 2) : ''))
</script>

<template>
  <BsOffcanvas v-model:open="open" :title="title" placement="end">
    <template v-if="selected">
      <button v-if="events.length > 1" type="button" class="btn btn-sm btn-link px-0 mb-2" @click="selected = null">
        <i class="bi bi-arrow-left"></i> All {{ events.length }} events
      </button>

      <dl class="sbmi-details">
        <dt class="fw-light">Status</dt>
        <dd>
          <span class="d-flex align-items-center gap-2">
            <span class="sbmi-event-dot" :class="dotClass(selected)"></span>
            <span class="font-monospace fw-semibold">{{ selected.status }}</span>
            {{ statusText(selected) }}
          </span>
          <div v-if="statusHint(selected)" class="small fw-light mt-1">{{ statusHint(selected) }}</div>
        </dd>

        <dt class="fw-light">Time</dt>
        <dd>
          {{ new Date(selected.time).toLocaleDateString() }} {{ formatTime(selected.time) }}
          <span class="small fw-light">({{ new Date(selected.time).toISOString().slice(11, 23) }} UTC)</span>
        </dd>

        <dt class="fw-light">Protocol</dt>
        <dd>{{ selected.protocol }}</dd>

        <dt class="fw-light">Operation</dt>
        <dd>{{ OPERATION_LABELS[selected.operation] }}</dd>

        <dt class="fw-light">Duration</dt>
        <dd>{{ formatDuration(selected.durationMs) }}</dd>

        <dt class="fw-light">Path</dt>
        <dd class="small font-monospace text-break">{{ selected.path }}</dd>

        <dt class="fw-light">Trace</dt>
        <dd>
          <CopyableId v-if="selected.traceId" :value="selected.traceId" label="trace id" />
          <span v-else class="fw-light">None</span>
        </dd>
      </dl>

      <!-- Only MQTT messages that were stored have one -->
      <template v-if="payloadText !== null">
        <h6>Payload</h6>
        <pre class="border rounded p-2 small sbmi-event-text">{{ payloadText }}</pre>
      </template>

      <details>
        <summary class="mb-2">Raw event</summary>
        <pre class="border rounded p-2 small sbmi-event-text">{{ rawText }}</pre>
      </details>
    </template>

    <table v-else class="table table-sm table-hover align-middle">
      <thead>
        <tr>
          <th>Time</th>
          <th>Type</th>
          <th>Status</th>
          <th>Duration</th>
        </tr>
      </thead>
      <tbody>
        <!-- Not buttons: a row can't be one. Keyboard support is added by hand. -->
        <tr
          v-for="event in events"
          :key="event.key"
          class="sbmi-clickable"
          role="button"
          tabindex="0"
          :title="`Show event of ${formatWhen(event.time)}`"
          @click="selected = event"
          @keydown.enter.prevent="selected = event"
          @keydown.space.prevent="selected = event"
        >
          <td class="font-monospace small">{{ formatTime(event.time) }}</td>
          <td>
            <span class="d-flex align-items-center gap-2">
              <span class="sbmi-event-dot" :class="dotClass(event)"></span>{{ OPERATION_LABELS[event.operation] }}
            </span>
          </td>
          <td>
            <!-- Gap instead of a space: Vue drops the whitespace between elements on separate lines -->
            <span class="d-flex align-items-center gap-2">
              <span class="font-monospace fw-semibold">{{ event.status }}</span>
              <span class="small fw-light">{{ statusText(event) }}</span>
            </span>
          </td>
          <td class="small">{{ formatDuration(event.durationMs) }}</td>
        </tr>
      </tbody>
    </table>
  </BsOffcanvas>
</template>

<style scoped>
/* As tall as needed, the panel scrolls. Only long lines scroll sideways. */
.sbmi-event-text {
  overflow-x: auto;
}

.sbmi-clickable {
  cursor: pointer;
}
</style>
