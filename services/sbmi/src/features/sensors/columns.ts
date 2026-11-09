// Column form state and checks, shared by the forms that define columns (sensors and sensor groups)

import {
  RESERVED_COLUMN_NAMES,
  type ColumnIngest,
  type ColumnType,
  type EditSensorColumn,
  type SensorColumn,
} from './types'

export const COLUMN_TYPES: readonly ColumnType[] = ['INT', 'FLOAT', 'STRING']
export const COLUMN_INGESTS: readonly ColumnIngest[] = ['LITERAL', 'INCREMENTAL']
export const INGEST_HINTS: Record<ColumnIngest, string> = {
  LITERAL: 'Stores each received value as it is',
  INCREMENTAL: 'Adds each received value to the last stored one (e.g. for counters)',
}

/** Tooltip of the columns where they are shown */
export const COLUMNS_HINT =
  'The values of each sensor data entry in the database. Ingest LITERAL stores each received value as it is, ' +
  'INCREMENTAL adds it to the last stored one (e.g. for counters). In addition, each sensor also features a time ' +
  'column \'created_at\' that indicates the event time of the ingested data (default = ingestion time).'

export interface ColumnDraft extends SensorColumn {
  /** For v-for, columns can be removed from the middle */
  key: number
  /** The existing column this draft edits (keeps its data), null for a new column */
  original: SensorColumn | null
}

let nextColumnKey = 0

export function newColumn(): ColumnDraft {
  return { key: nextColumnKey++, name: '', val_type: 'STRING', val_unit: '', val_ingest: 'LITERAL', original: null }
}

/** Drafts of existing columns, to edit them */
export function fromColumns(columns: readonly SensorColumn[]): ColumnDraft[] {
  return columns.map((column) => ({ ...column, key: nextColumnKey++, original: column }))
}

/**
 * Whether changing the type can lose values (as the backend decides it): FLOAT -> INT and STRING -> INT / FLOAT. Every
 * value can be converted to STRING, every INT to FLOAT.
 */
export function isLossyTypeChange(from: ColumnType, to: ColumnType): boolean {
  return from !== to && to !== 'STRING' && !(from === 'INT' && to === 'FLOAT')
}

/** What a lossy type change does with the stored values, null if the change can't lose values */
export function typeChangeHint(from: ColumnType, to: ColumnType): string | null {
  if (!isLossyTypeChange(from, to)) {
    return null
  }
  if (from === 'FLOAT') {
    return 'Values with decimals are rounded, values outside the INT range (±2,147,483,647) become NULL.'
  }
  return to === 'INT'
    ? 'Texts with a whole number become numbers (other notations are normalized, e.g. "042" -> 42), all other ' +
        'texts (e.g. "1.5", "abc") become NULL.'
    : 'Texts with a number become numbers (other notations are normalized, e.g. "1.50" -> 1.5), all other texts ' +
        '(e.g. "abc") become NULL.'
}

/** Whether the draft changes the type of its existing column in a way that can lose values */
export function hasLossyTypeChange(column: ColumnDraft): boolean {
  return column.original !== null && isLossyTypeChange(column.original.val_type, column.val_type)
}

/** A change that affects stored data, confirmed before saving */
export type CriticalChange =
  | { kind: 'deleted'; name: string }
  /** `name` is the new name, `previousName` the old one if renamed */
  | { kind: 'type'; name: string; previousName: string | null; from: ColumnType; to: ColumnType; hint: string }

/** Removed existing columns and lossy type changes, in the order of the columns */
export function criticalChanges(original: readonly SensorColumn[], columns: readonly ColumnDraft[]): CriticalChange[] {
  const deleted: CriticalChange[] = deletedColumns(original, columns).map((column) => ({
    kind: 'deleted',
    name: column.name,
  }))
  const typeChanges: CriticalChange[] = columns.flatMap((draft) => {
    const before = draft.original
    const hint = before ? typeChangeHint(before.val_type, draft.val_type) : null
    if (!before || hint === null) {
      return []
    }
    const name = draft.name.trim()
    return [
      {
        kind: 'type',
        name,
        previousName: name !== before.name ? before.name : null,
        from: before.val_type,
        to: draft.val_type,
        hint,
      },
    ]
  })
  return [...deleted, ...typeChanges]
}

/** Problems the input field itself can't check (required, length and '"' are checked by the browser) */
export function columnError(column: ColumnDraft, columns: readonly ColumnDraft[]): string | null {
  const columnName = column.name.trim()
  if (RESERVED_COLUMN_NAMES.includes(columnName)) {
    return `"${columnName}" is reserved by SensBee`
  }
  if (columnName !== '' && columns.some((other) => other !== column && other.name.trim() === columnName)) {
    return 'Column names must be unique'
  }
  return null
}

export function hasColumnErrors(columns: readonly ColumnDraft[]): boolean {
  return columns.some((column) => columnError(column, columns) !== null)
}

/** The column as sent to the backend */
function toColumn(column: ColumnDraft): SensorColumn {
  return {
    name: column.name.trim(),
    val_type: column.val_type,
    val_unit: column.val_unit.trim(),
    val_ingest: column.val_ingest,
  }
}

/** The columns as sent to the backend */
export function toColumns(columns: readonly ColumnDraft[]): SensorColumn[] {
  return columns.map(toColumn)
}

/**
 * The columns as sent to the backend when editing: existing columns reference their original name to keep the data.
 *
 * @param forceConversion Lossy type changes may change stored values (confirmed by the user, see criticalChanges()).
 *   Without it, the backend rejects them if any value would change.
 */
export function toEditColumns(columns: readonly ColumnDraft[], forceConversion: boolean): EditSensorColumn[] {
  return columns.map((column) => ({
    ...toColumn(column),
    ...(column.original !== null ? { prev_name: column.original.name } : {}),
    ...(forceConversion && hasLossyTypeChange(column) ? { force_conversion: true } : {}),
  }))
}

/** Existing columns no draft references anymore: they are deleted with their data */
export function deletedColumns(original: readonly SensorColumn[], columns: readonly ColumnDraft[]): SensorColumn[] {
  return original.filter((column) => !columns.some((draft) => draft.original?.name === column.name))
}

/** Whether the drafts differ from the existing columns (otherwise the columns aren't sent when editing) */
export function columnsChanged(original: readonly SensorColumn[], columns: readonly ColumnDraft[]): boolean {
  if (deletedColumns(original, columns).length > 0) {
    return true
  }
  return columns.some((draft) => {
    const column = toColumn(draft)
    const before = draft.original
    return (
      before === null ||
      column.name !== before.name ||
      column.val_type !== before.val_type ||
      column.val_unit !== before.val_unit ||
      column.val_ingest !== before.val_ingest
    )
  })
}
