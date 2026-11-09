import type { DataAggregation, DataOperation, SensorColumn } from './types'

// Query parameters of the data endpoints (see sensor_mgmt/src/handler/data_hdl.rs: DataLoadRequestParams,
// SensorDataDeletionParams), offered in the data panel so they don't have to be looked up in the API docs. The API key
// (`key`) is chosen separately.

export const AGGREGATIONS: readonly DataAggregation[] = ['MIN', 'MAX', 'SUM', 'AVG', 'COUNT']

/** Which input a parameter gets */
export type ParamKind =
  /** Positive integer */
  | 'number'
  /** ASC / DESC */
  | 'ordering'
  /** One sensor column */
  | 'column'
  /** Local date and time, sent as UTC */
  | 'datetime'
  | 'boolean'
  /** Several sensor columns, each with an optional aggregation */
  | 'columns'

export interface ParamDefinition {
  /** Query parameter */
  name: string
  label: string
  kind: ParamKind
  /** What it does, shown in the "Add parameter" menu and as tooltip */
  hint: string
  /** Unit after the input (kind 'number') */
  unit?: string
}

const FROM: ParamDefinition = {
  name: 'from',
  label: 'From',
  kind: 'datetime',
  hint: 'Only entries at or after this time.',
}
const TO: ParamDefinition = {
  name: 'to',
  label: 'To',
  kind: 'datetime',
  hint: 'Only entries at or before this time.',
}
const FROM_INCLUSIVE: ParamDefinition = {
  name: 'from_inclusive',
  label: 'Include "From"',
  kind: 'boolean',
  hint: 'Whether entries exactly at "From" are included. Default: yes.',
}
const TO_INCLUSIVE: ParamDefinition = {
  name: 'to_inclusive',
  label: 'Include "To"',
  kind: 'boolean',
  hint: 'Whether entries exactly at "To" are included. Default: yes.',
}

export const DATA_PARAMS: Readonly<Record<DataOperation, readonly ParamDefinition[]>> = {
  load: [
    {
      name: 'limit',
      label: 'Limit',
      kind: 'number',
      hint: 'Maximum number of entries. Default: 10',
      unit: 'entries',
    },
    {
      name: 'ordering',
      label: 'Ordering',
      kind: 'ordering',
      hint: 'Sort direction. Default: descending (newest first)',
    },
    {
      name: 'order_col',
      label: 'Order by',
      kind: 'column',
      hint: 'Column to sort by. Default: the time.',
    },
    FROM,
    TO,
    FROM_INCLUSIVE,
    TO_INCLUSIVE,
    {
      name: 'cols',
      label: 'Columns',
      kind: 'columns',
      hint: 'Only return these columns. Default: all columns and the time. With a time grouping, every column needs an aggregation.',
    },
    {
      name: 'time_grouping',
      label: 'Time grouping',
      kind: 'number',
      hint: 'Groups the entries into intervals of this many seconds (e.g. 3600 = 1 hour). Every returned column then needs an aggregation, the time interval is returned as grouped_time.',
      unit: 'seconds',
    },
  ],
  ingest: [],
  delete: [
    FROM,
    TO,
    FROM_INCLUSIVE,
    TO_INCLUSIVE,
    {
      name: 'purge',
      label: 'Delete all',
      kind: 'boolean',
      hint: 'Confirmation to delete all data of the sensor.',
    },
  ],
}

/** A parameter added in the data panel */
export interface ParamEntry {
  definition: ParamDefinition
  /** All kinds except 'columns' ('true' / 'false' for booleans). A number once typed into a number input. */
  value: string | number
  /** Kind 'columns': the selected columns by name, with their aggregation ('' for none) */
  columns: Record<string, DataAggregation | ''>
}

export function newParamEntry(definition: ParamDefinition, sensorColumns: readonly SensorColumn[]): ParamEntry {
  const DEFAULTS: Record<ParamKind, string> = {
    number: '',
    ordering: 'DESC',
    column: sensorColumns[0]?.name ?? '',
    datetime: '',
    boolean: 'true',
    columns: '',
  }
  return { definition, value: DEFAULTS[definition.kind], columns: {} }
}

/** "2025-02-11T08:27:17", as the backend expects it (UTC, no time zone) */
export function toBackendTime(date: Date): string {
  return date.toISOString().slice(0, 19)
}

/**
 * Value of the query parameter
 *
 * @returns null while incomplete or invalid: then it is not sent
 */
export function paramValue(entry: ParamEntry, sensorColumns: readonly SensorColumn[]): string | null {
  // v-model of a number input stores numbers
  const value = String(entry.value).trim()
  switch (entry.definition.kind) {
    case 'number':
      return /^\d+$/.test(value) && Number(value) > 0 ? value : null
    case 'datetime': {
      // datetime-local value, local time
      const date = new Date(value)
      return value !== '' && !Number.isNaN(date.getTime()) ? toBackendTime(date) : null
    }
    case 'columns': {
      // In the order of the sensor's columns: col1,col2.SUM
      const selected = sensorColumns
        .filter((column) => column.name in entry.columns)
        .map((column) => {
          const aggregation = entry.columns[column.name]
          return aggregation ? `${column.name}.${aggregation}` : column.name
        })
      return selected.length > 0 ? selected.join(',') : null
    }
    default:
      return value !== '' ? value : null
  }
}

/** The query parameters of the entries, without the incomplete ones */
export function buildQuery(
  key: string,
  entries: readonly ParamEntry[],
  sensorColumns: readonly SensorColumn[],
): URLSearchParams {
  const query = new URLSearchParams()
  if (key) {
    query.set('key', key)
  }
  for (const entry of entries) {
    const value = paramValue(entry, sensorColumns)
    if (value !== null) {
      query.set(entry.definition.name, value)
    }
  }
  return query
}

/** Example values per column type */
const EXAMPLE_VALUES: Record<SensorColumn['val_type'], number | string> = {
  INT: 0,
  FLOAT: 0.5,
  STRING: 'text',
}

/** An ingest body with one entry: the current time and an example value for every column */
export function exampleIngestBody(sensorColumns: readonly SensorColumn[]): string {
  const entry: Record<string, unknown> = { timestamp: toBackendTime(new Date()) }
  for (const column of sensorColumns) {
    entry[column.name] = EXAMPLE_VALUES[column.val_type]
  }
  return JSON.stringify([entry], null, 2)
}

/**
 * The ingest body with the "timestamp" of every entry set to the current time, null if no entry has one.
 * Only entries of a list that already have a timestamp are changed.
 */
export function withCurrentTimestamps(body: unknown): unknown[] | null {
  if (!Array.isArray(body)) {
    return null
  }
  const now = toBackendTime(new Date())
  let changed = false
  const entries = body.map((entry: unknown) => {
    if (typeof entry !== 'object' || entry === null || Array.isArray(entry) || !('timestamp' in entry)) {
      return entry
    }
    changed = true
    return { ...entry, timestamp: now }
  })
  return changed ? entries : null
}
