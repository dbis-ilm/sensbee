<script setup lang="ts">
import { computed, defineAsyncComponent, ref, shallowRef, useId, watch } from 'vue'

import BsOffcanvas from '@/shared/components/BsOffcanvas.vue'
import ConfirmDeleteModal from '@/shared/components/ConfirmDeleteModal.vue'
import CopyableId from '@/shared/components/CopyableId.vue'
import HelpIcon from '@/shared/components/HelpIcon.vue'
import SelectMenu, { type SelectOption } from '@/shared/components/SelectMenu.vue'
import { vHint } from '@/shared/directives/hint'
import { config, sensors } from '@/state'

import {
  AGGREGATIONS,
  DATA_PARAMS,
  buildQuery,
  exampleIngestBody,
  newParamEntry,
  paramValue,
  withCurrentTimestamps,
  type ParamDefinition,
  type ParamEntry,
} from './dataParams'
import { DATA_METHODS } from './SensorsApi'
import {
  OPERATION_LABELS,
  type ApiKey,
  type DataAggregation,
  type DataOperation,
  type DataResult,
  type SensorInfo,
} from './types'

// Ace is large, it is only loaded when the editor is shown (ingest)
const CodeEditor = defineAsyncComponent(() => import('@/shared/components/CodeEditor.vue'))

// Fetches (load), ingests and deletes the data of a sensor through the data API, like an API client would. Was the query
// wizard of the old SBMI, which could only fetch data. The parameters are chosen from a menu instead of being typed by
// name, and the request URL is shown to copy.

const props = defineProps<{
  sensor: SensorInfo
  /** The current user's API keys for the sensor */
  apiKeys: readonly ApiKey[]
  /** Whether incoming data goes through a data transformer, undefined if unknown (guests) */
  hasTransformer: boolean | undefined
}>()

const open = defineModel<boolean>('open', { required: true })

const id = useId()

const OPERATIONS: readonly { value: DataOperation; label: string; icon: string }[] = [
  { value: 'load', label: 'Fetch', icon: 'bi-download' },
  { value: 'ingest', label: 'Ingest', icon: 'bi-upload' },
  { value: 'delete', label: 'Delete', icon: 'bi-trash' },
]

const AGGREGATION_OPTIONS: readonly SelectOption<DataAggregation | ''>[] = [
  { value: '', label: 'No aggregation' },
  ...AGGREGATIONS.map((aggregation) => ({ value: aggregation, label: aggregation })),
]
// Typed like the value of a parameter entry, which holds them
const ORDERING_OPTIONS: readonly SelectOption<ParamEntry['value']>[] = [
  { value: 'DESC', label: 'Descending' },
  { value: 'ASC', label: 'Ascending' },
]
const BOOLEAN_OPTIONS: readonly SelectOption<ParamEntry['value']>[] = [
  { value: 'true', label: 'Yes' },
  { value: 'false', label: 'No' },
]

const HINTS = {
  key:
    "The data API doesn't use your login. Without an API key, only what the Guest role may do with the sensor is " +
    'allowed. API keys are created in the sensor info.',
  keyMismatch:
    'The API key belongs to another sensor or operation: READ keys load data, WRITE keys ingest and delete it.',
  body:
    'A JSON list of entries: the column names with their values, and optionally a "timestamp" (UTC, not in the ' +
    'future; default: now). Entries without timestamp sent together all get the same time.',
  bodyTransformer:
    "The sensor's data transformer converts the sent JSON into entries first, so send what it expects.",
} as const

const operation = ref<DataOperation>('load')
/** Id of the API key, '' for none */
const key = ref('')
const params = ref<ParamEntry[]>([])
const body = ref('')
// Shallow: only replaced as a whole and only displayed, a deep ref would make every loaded entry reactive
const result = shallowRef<DataResult | null>(null)
/** Operation of the shown result */
const resultOperation = ref<DataOperation>('load')
const running = ref(false)
const view = ref<'raw' | 'table'>('raw')

/** Keys that work for the operation: READ to load, WRITE to send and delete */
const matchingKeys = computed(() =>
  props.apiKeys.filter((apiKey) => apiKey.operation === (operation.value === 'load' ? 'READ' : 'WRITE')),
)

const keyOptions = computed<SelectOption<string>[]>(() => [
  { value: '', label: 'None (Guest access)' },
  ...matchingKeys.value.map((apiKey) => ({ value: apiKey.id, label: apiKey.name })),
])

const columnOptions = computed<SelectOption<ParamEntry['value']>[]>(() =>
  props.sensor.columns.map((column) => ({ value: column.name, label: column.name })),
)

function selectFirstKey(): void {
  key.value = matchingKeys.value[0]?.id ?? ''
}

// Another sensor, or its columns were edited (the parameters and the example body use the column names): start over.
// As a string: the info is a new object after every reload, also without changes.
watch(
  () => `${props.sensor.id}/${JSON.stringify(props.sensor.columns)}`,
  () => {
    operation.value = 'load'
    params.value = []
    body.value = exampleIngestBody(props.sensor.columns)
    result.value = null
    selectFirstKey()
  },
  { immediate: true },
)

// Each opening starts without the previous result. Not on closing: the result would vanish during the closing animation.
// The chosen key is kept, otherwise the first one is chosen (e.g. a key created in the sensor info since the last opening).
watch(open, (isOpen) => {
  if (isOpen) {
    result.value = null
    if (!matchingKeys.value.some((apiKey) => apiKey.id === key.value)) {
      selectFirstKey()
    }
  }
})

// Parameters both operations have (e.g. the time range) are kept, the result of the previous operation is not
watch(operation, (newOperation) => {
  const names = new Set(DATA_PARAMS[newOperation].map((definition) => definition.name))
  params.value = params.value.filter((entry) => names.has(entry.definition.name))
  result.value = null
  selectFirstKey()
})

// The chosen key was deleted in the sensor info
watch(matchingKeys, (keys) => {
  if (key.value !== '' && !keys.some((apiKey) => apiKey.id === key.value)) {
    selectFirstKey()
  }
})

// --- Parameters ---

/** Parameters of the operation that are not added yet, for the "Add parameter" menu */
const availableParams = computed(() =>
  DATA_PARAMS[operation.value].filter(
    (definition) => !params.value.some((entry) => entry.definition.name === definition.name),
  ),
)

function addParam(definition: ParamDefinition): void {
  params.value.push(newParamEntry(definition, props.sensor.columns))
}

function removeParam(entry: ParamEntry): void {
  params.value = params.value.filter((other) => other !== entry)
}

function toggleColumn(entry: ParamEntry, name: string, selected: boolean): void {
  if (selected) {
    entry.columns[name] = ''
  } else {
    delete entry.columns[name]
  }
}

function param(name: string): ParamEntry | undefined {
  return params.value.find((entry) => entry.definition.name === name)
}

/** Value that is sent, null if the parameter is missing or incomplete */
function sentValue(name: string): string | null {
  const entry = param(name)
  return entry ? paramValue(entry, props.sensor.columns) : null
}

/** Requests the backend will reject, and parameters that are not sent */
const warnings = computed(() => {
  const list: string[] = []

  const incomplete = params.value.filter((entry) => paramValue(entry, props.sensor.columns) === null)
  if (incomplete.length > 0) {
    const labels = incomplete.map((entry) => `"${entry.definition.label}"`).join(', ')
    list.push(`Not sent until filled in: ${labels}.`)
  }

  if (operation.value === 'load') {
    const cols = param('cols')
    const aggregations = cols ? Object.values(cols.columns) : []
    if (sentValue('time_grouping') !== null && (aggregations.length === 0 || aggregations.includes(''))) {
      list.push('With a time grouping, choose the columns in "Columns" and give each an aggregation.')
    }
    if (sentValue('time_grouping') === null && aggregations.some((aggregation) => aggregation !== '')) {
      list.push('Aggregations need a time grouping.')
    }
  }

  if (operation.value === 'ingest' && parsedBody.value === undefined) {
    list.push('The data is not valid JSON.')
  }

  if (operation.value === 'delete' && !hasRange.value && sentValue('purge') !== 'true') {
    list.push('Without "From" and "To" all data is deleted, which needs "Delete all".')
  }
  return list
})

// --- Request ---

const path = computed(() =>
  sensors.dataPath(props.sensor.id, operation.value, buildQuery(key.value, params.value, props.sensor.columns)),
)

const url = computed(() => config.url(path.value).toString())

/** The data to send, parsed from the editor. undefined if it isn't valid JSON. */
const parsedBody = computed<unknown>(() => {
  try {
    return JSON.parse(body.value) as unknown
  } catch {
    return undefined
  }
})

const canRun = computed(() => !running.value && (operation.value !== 'ingest' || parsedBody.value !== undefined))

// Deleting is confirmed first
const confirmOpen = ref(false)

/** Whether a time range limits the deletion (otherwise everything is deleted) */
const hasRange = computed(() => sentValue('from') !== null || sentValue('to') !== null)

function formatParamTime(name: string): string | null {
  const entry = param(name)
  return entry && sentValue(name) !== null ? new Date(entry.value).toLocaleString() : null
}

function onRun(): void {
  if (operation.value === 'delete') {
    confirmOpen.value = true
  } else {
    void run()
  }
}

async function run(): Promise<void> {
  const requestOperation = operation.value
  let requestBody: unknown = undefined
  if (requestOperation === 'ingest') {
    // Every ingest gets the current time, the editor shows what is sent
    const stamped = withCurrentTimestamps(parsedBody.value)
    if (stamped) {
      body.value = JSON.stringify(stamped, null, 2)
    }
    requestBody = stamped ?? parsedBody.value
  }
  running.value = true
  try {
    result.value = await sensors.runData(path.value, requestOperation, requestBody)
    resultOperation.value = requestOperation
    confirmOpen.value = false
  } finally {
    running.value = false
  }
}

// --- Result ---

/** The loaded entries, null if the result isn't a list of entries */
const rows = computed<Record<string, unknown>[] | null>(() => {
  const value = result.value
  if (!value || value.error !== null || resultOperation.value !== 'load' || !Array.isArray(value.body)) {
    return null
  }
  return value.body as Record<string, unknown>[]
})

/** More entries would make the panel slow to render, the rest is only counted */
const MAX_SHOWN_ROWS = 250

const shownRows = computed(() => rows.value?.slice(0, MAX_SHOWN_ROWS) ?? null)
const hiddenRowCount = computed(() => (rows.value?.length ?? 0) - (shownRows.value?.length ?? 0))

/** Time column of the backend: created_at, or grouped_time with a time grouping */
const TIME_FIELDS = ['created_at', 'grouped_time']

/**
 * All fields of the entries: the time first, then the sensor's columns in their order, then anything else. The
 * backend sends the fields sorted by name.
 */
const rowFields = computed(() => {
  const fields = new Set((rows.value ?? []).flatMap((row) => Object.keys(row)))
  const order = [...TIME_FIELDS, ...props.sensor.columns.map((column) => column.name)]
  return [...order.filter((field) => fields.has(field)), ...[...fields].filter((field) => !order.includes(field))]
})

/**
 * The entries as JSON with their fields in the order of rowFields, for the raw view. Written by hand: objects always
 * put integer-like keys (e.g. a column named "1") first, so reordering the objects isn't enough.
 */
function formatRows(entries: readonly Record<string, unknown>[], fields: readonly string[]): string {
  if (entries.length === 0) {
    return '[]'
  }
  const formatted = entries.map((row) => {
    const lines = fields
      .filter((field) => field in row)
      .map((field) => `    ${JSON.stringify(field)}: ${JSON.stringify(row[field])}`)
    return `  {\n${lines.join(',\n')}\n  }`
  })
  return `[\n${formatted.join(',\n')}\n]`
}

function formatCell(value: unknown): string {
  return typeof value === 'object' && value !== null ? JSON.stringify(value) : String(value)
}

/** The response body of a successful request, null without one (errors show their message instead) */
const resultText = computed(() => {
  const value = result.value
  if (!value || value.error !== null || value.body === undefined) {
    return null
  }
  // Fetched entries with the time first, like the table
  return shownRows.value ? formatRows(shownRows.value, rowFields.value) : JSON.stringify(value.body, null, 2)
})

/** Short description of a successful result */
const successText = computed(() => {
  const value = result.value
  if (!value || value.error !== null) {
    return null
  }
  switch (resultOperation.value) {
    case 'load':
      return rows.value ? `${rows.value.length} ${rows.value.length === 1 ? 'entry' : 'entries'}` : null
    case 'ingest':
      return value.status === 204 ? 'Nothing stored: the data transformer returned no entries' : 'Data stored'
    case 'delete':
      return 'Data deleted'
  }
  return null
})
</script>

<template>
  <BsOffcanvas v-model:open="open" :title="`Data of ${sensor.name}`" wide>
    <div class="btn-group w-100 mb-3" role="group" aria-label="Operation">
      <template v-for="option in OPERATIONS" :key="option.value">
        <input
          :id="`${id}-operation-${option.value}`"
          v-model="operation"
          type="radio"
          class="btn-check"
          :value="option.value"
          autocomplete="off"
        >
        <label class="btn btn-outline-primary" :for="`${id}-operation-${option.value}`">
          <i class="bi" :class="option.icon"></i> {{ option.label }}
        </label>
      </template>
    </div>

    <div class="input-group mb-3">
      <!-- Gap instead of spaces: Vue drops the whitespace between elements on separate lines -->
      <label :for="`${id}-key`" class="input-group-text gap-1">
        API key
        <!-- Both labels on top of each other, the other one hidden: the badge keeps its width when switching -->
        <span class="badge text-bg-secondary sbmi-stack">
          <span :class="{ invisible: operation !== 'load' }">{{ OPERATION_LABELS.READ }}</span>
          <span :class="{ invisible: operation === 'load' }">{{ OPERATION_LABELS.WRITE }}</span>
        </span>
        <HelpIcon :text="HINTS.key" />
      </label>
      <SelectMenu :id="`${id}-key`" v-model="key" :options="keyOptions" />
    </div>

    <!-- Parameters (none for ingest) -->
    <div v-if="DATA_PARAMS[operation].length > 0" class="mb-3">
      <div class="d-flex justify-content-between align-items-center mb-2">
        <span>Parameters</span>
        <div class="dropdown">
          <!-- Fixed positioning like the selects: an absolutely positioned menu makes the scrolling panel body longer,
               so it gets scrollable while the menu is open -->
          <button
            type="button"
            class="btn btn-sm btn-outline-primary dropdown-toggle"
            data-bs-toggle="dropdown"
            data-bs-popper-config='{"strategy":"fixed"}'
            aria-expanded="false"
            :disabled="availableParams.length === 0"
          >
            <i class="bi bi-plus-circle"></i> Add parameter
          </button>
          <ul class="dropdown-menu dropdown-menu-end sbmi-param-menu">
            <li v-for="definition in availableParams" :key="definition.name">
              <button type="button" class="dropdown-item text-wrap" @click="addParam(definition)">
                {{ definition.label }} <span class="font-monospace small text-body-secondary">{{ definition.name }}</span>
                <div class="small text-body-secondary">{{ definition.hint }}</div>
              </button>
            </li>
          </ul>
        </div>
      </div>

      <p v-if="params.length === 0" class="fw-light small mb-0">None, the defaults of the backend are used.</p>

      <div v-for="entry in params" :key="entry.definition.name" class="mb-2">
        <!-- Columns: one row per sensor column, with the aggregation for time groupings -->
        <div v-if="entry.definition.kind === 'columns'" class="border rounded p-2">
          <div class="d-flex justify-content-between align-items-center mb-1">
            <span v-hint="entry.definition.hint" class="sbmi-help">{{ entry.definition.label }}</span>
            <button
              type="button"
              class="btn btn-sm btn-outline-danger"
              title="Remove parameter"
              aria-label="Remove parameter"
              @click="removeParam(entry)"
            >
              <i class="bi bi-x-circle"></i>
            </button>
          </div>
          <div
            v-for="column in sensor.columns"
            :key="column.name"
            class="d-flex align-items-center gap-2 mb-1"
          >
            <div class="form-check flex-grow-1 mb-0">
              <input
                :id="`${id}-col-${column.name}`"
                class="form-check-input"
                type="checkbox"
                :checked="column.name in entry.columns"
                @change="toggleColumn(entry, column.name, ($event.target as HTMLInputElement).checked)"
              >
              <label class="form-check-label text-break" :for="`${id}-col-${column.name}`">{{ column.name }}</label>
            </div>
            <!-- Always shown (disabled for unchecked columns), so the rows don't change their height -->
            <SelectMenu
              :model-value="entry.columns[column.name] ?? ''"
              :options="AGGREGATION_OPTIONS"
              class="form-select-sm w-auto"
              :disabled="!(column.name in entry.columns)"
              :aria-label="`Aggregation of ${column.name}`"
              @update:model-value="entry.columns[column.name] = $event"
            />
          </div>
        </div>

        <div v-else class="input-group input-group-sm">
          <span v-hint="entry.definition.hint" class="input-group-text sbmi-help sbmi-param-label">
            {{ entry.definition.label }}
          </span>

          <template v-if="entry.definition.kind === 'number'">
            <input
              v-model="entry.value"
              type="number"
              min="1"
              step="1"
              class="form-control"
              :aria-label="entry.definition.label"
            >
            <span v-if="entry.definition.unit" class="input-group-text">{{ entry.definition.unit }}</span>
          </template>

          <input
            v-else-if="entry.definition.kind === 'datetime'"
            v-model="entry.value"
            type="datetime-local"
            step="1"
            class="form-control"
            :aria-label="entry.definition.label"
          >

          <SelectMenu
            v-else-if="entry.definition.kind === 'ordering'"
            v-model="entry.value"
            :options="ORDERING_OPTIONS"
            :aria-label="entry.definition.label"
          />

          <SelectMenu
            v-else-if="entry.definition.kind === 'column'"
            v-model="entry.value"
            :options="columnOptions"
            :aria-label="entry.definition.label"
          />

          <SelectMenu
            v-else-if="entry.definition.kind === 'boolean'"
            v-model="entry.value"
            :options="BOOLEAN_OPTIONS"
            :aria-label="entry.definition.label"
          />

          <button
            type="button"
            class="btn btn-outline-danger"
            title="Remove parameter"
            aria-label="Remove parameter"
            @click="removeParam(entry)"
          >
            <i class="bi bi-x-circle"></i>
          </button>
        </div>
      </div>
    </div>

    <!-- Data to ingest -->
    <div v-if="operation === 'ingest'" class="mb-3">
      <div class="d-flex justify-content-between align-items-center mb-2">
        <span>
          Data
          <HelpIcon :text="hasTransformer ? `${HINTS.body} ${HINTS.bodyTransformer}` : HINTS.body" />
        </span>
        <button
          type="button"
          class="btn btn-sm btn-outline-secondary"
          title="An entry with the current time and an example value for every column"
          @click="body = exampleIngestBody(sensor.columns)"
        >
          <i class="bi bi-arrow-counterclockwise"></i> Example
        </button>
      </div>
      <CodeEditor v-model="body" mode="json" :min-lines="6" :max-lines="20" />
      <div v-if="hasTransformer" class="form-text">{{ HINTS.bodyTransformer }}</div>
    </div>

    <div v-for="warning in warnings" :key="warning" class="alert alert-warning py-1 px-2 small mb-2">
      <i class="bi bi-exclamation-triangle"></i> {{ warning }}
    </div>

    <!-- The request, to use it elsewhere -->
    <div class="mb-3">
      <div class="mb-2">Request</div>
      <div class="d-flex align-items-center gap-2 border rounded p-2">
        <span class="badge text-bg-secondary">{{ DATA_METHODS[operation] }}</span>
        <CopyableId :value="url" label="URL" class="flex-grow-1 justify-content-between" />
      </div>
    </div>

    <button
      type="button"
      class="btn w-100 mb-3"
      :class="operation === 'delete' ? 'btn-danger' : 'btn-primary'"
      :disabled="!canRun"
      @click="onRun"
    >
      <template v-if="operation === 'load'"><i class="bi bi-download"></i> Fetch data</template>
      <template v-else-if="operation === 'ingest'"><i class="bi bi-upload"></i> Ingest data</template>
      <template v-else><i class="bi bi-trash"></i> Delete data</template>
    </button>

    <!-- Result of the last request -->
    <section v-if="result" class="border-top pt-3">
      <div class="d-flex flex-wrap justify-content-between align-items-center gap-2 mb-2">
        <div class="d-flex flex-wrap align-items-center gap-2">
          <span class="badge" :class="result.error === null ? 'text-bg-success' : 'text-bg-danger'">
            {{ result.status || 'No response' }}
          </span>
          <span v-if="successText">{{ successText }}</span>
          <span class="fw-light small">{{ result.ms }} ms</span>
        </div>
        <div v-if="rows && rows.length > 0" class="btn-group btn-group-sm" role="group" aria-label="Result view">
          <input :id="`${id}-view-raw`" v-model="view" type="radio" class="btn-check" value="raw" autocomplete="off">
          <label class="btn btn-outline-primary" :for="`${id}-view-raw`">Raw</label>
          <input :id="`${id}-view-table`" v-model="view" type="radio" class="btn-check" value="table" autocomplete="off">
          <label class="btn btn-outline-primary" :for="`${id}-view-table`">Table</label>
        </div>
      </div>

      <div v-if="result.error !== null" class="alert alert-danger py-2 small text-break">
        {{ result.error }}
        <div v-if="result.status === 401" class="mt-1">
          {{ HINTS.key }}
        </div>
        <div v-else-if="result.status === 403" class="mt-1">
          {{ HINTS.keyMismatch }}
        </div>
      </div>

      <div v-if="rows && rows.length > 0 && view === 'table'" class="table-responsive">
        <table class="table table-sm table-striped table-bordered mb-0">
          <thead>
            <tr>
              <th v-for="field in rowFields" :key="field" class="text-nowrap">{{ field }}</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="(row, index) in shownRows" :key="index">
              <td v-for="field in rowFields" :key="field" class="text-nowrap">
                <span v-if="row[field] === null || row[field] === undefined" class="fw-light">null</span>
                <template v-else>{{ formatCell(row[field]) }}</template>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
      <pre v-else-if="resultText !== null" class="border rounded p-2 small mb-0 sbmi-result-raw">{{ resultText }}</pre>
      <p v-if="hiddenRowCount > 0" class="fw-light small text-center mt-2 mb-0">
        {{ hiddenRowCount }} more {{ hiddenRowCount === 1 ? 'entry' : 'entries' }} not shown
      </p>
    </section>
  </BsOffcanvas>

  <ConfirmDeleteModal
    v-model:open="confirmOpen"
    :title="`Delete data of ${sensor.name}`"
    :busy="running"
    irreversible
    @confirm="run"
  >
    <p v-if="hasRange">Are you sure you want to delete the data of this sensor in this time range?</p>
    <p v-else>Are you sure you want to delete <strong>all</strong> data of this sensor?</p>
    <template #item>
      {{ sensor.name }}
      <template v-if="hasRange">
        <br>
        From: {{ formatParamTime('from') ?? 'the beginning' }}
        <br>
        To: {{ formatParamTime('to') ?? 'now' }}
      </template>
    </template>
    <template #button>
      <template v-if="hasRange">Delete the data</template>
      <template v-else>Delete <strong>all</strong> data</template>
    </template>
  </ConfirmDeleteModal>
</template>

<style scoped>
/* Room for the hints in the "Add parameter" menu */
.sbmi-param-menu {
  width: min(28rem, 90vw);
  /* Set to the room next to the button when it opens (dropdownHeight.ts). Fallback: below half the screen, so it fits
     on the side with more room. dvh: vh includes the part covered by the browser's address bar on phones. */
  max-height: 45dvh;
  overflow-y: auto;
}

/* Children in the same grid cell: as wide as the widest */
.sbmi-stack {
  display: inline-grid;
}

.sbmi-stack > * {
  grid-area: 1 / 1;
}

/* The inputs of all parameters start at the same position */
.sbmi-param-label {
  min-width: 8rem;
}

/* As tall as needed, the panel scrolls. Only long lines scroll sideways. */
.sbmi-result-raw {
  overflow-x: auto;
}
</style>
