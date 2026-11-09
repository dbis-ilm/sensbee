<script setup lang="ts">
import SelectMenu, { type SelectOption } from '@/shared/components/SelectMenu.vue'

import {
  COLUMN_INGESTS,
  COLUMN_TYPES,
  INGEST_HINTS,
  columnError,
  deletedColumns,
  newColumn,
  type ColumnDraft,
} from './columns'
import { COLUMN_NAME_MAX, COLUMN_UNIT_MAX, type ColumnIngest, type ColumnType, type SensorColumn } from './types'

// Form part to define the columns of a new sensor or sensor group, or to edit the existing ones. At least one column,
// the last one can't be removed. The form checks hasColumnErrors() before submitting.
//
// When editing, the drafts of existing columns keep their original (the backend keeps their data via its name).
// Changes that affect stored data (removed columns, lossy type changes) are confirmed by the form before submitting
// (ColumnChangesModal.vue).

const props = withDefaults(
  defineProps<{
    /** The existing columns when editing, null when creating */
    original?: readonly SensorColumn[] | null
  }>(),
  { original: null },
)

const TYPE_OPTIONS: readonly SelectOption<ColumnType>[] = COLUMN_TYPES.map((type) => ({ value: type, label: type }))
// The hint of the chosen mode is the tooltip of the select as well
const INGEST_OPTIONS: readonly SelectOption<ColumnIngest>[] = COLUMN_INGESTS.map((ingest) => ({
  value: ingest,
  label: ingest,
  title: INGEST_HINTS[ingest],
}))

const columns = defineModel<ColumnDraft[]>({ required: true })

function addColumn(): void {
  columns.value.push(newColumn())
}

function removeColumn(column: ColumnDraft): void {
  columns.value = columns.value.filter((other) => other !== column)
}

/** Tooltip of the name: what happens to the column's data (only when editing) */
function nameHint(column: ColumnDraft): string | undefined {
  if (props.original === null) {
    return undefined
  }
  if (column.original !== null) {
    return column.name.trim() !== column.original.name ? `Renamed, was "${column.original.name}"` : 'Existing column'
  }
  return reusesDeletedName(column)
    ? `New, empty column. The data of the removed column "${column.name.trim()}" is deleted.`
    : 'New column, empty for the existing data'
}

/** A new column with the name of a removed one: it doesn't get the old data (only shown as hint, it's allowed) */
function reusesDeletedName(column: ColumnDraft): boolean {
  const name = column.name.trim()
  return (
    props.original !== null &&
    column.original === null &&
    deletedColumns(props.original, columns.value).some((deleted) => deleted.name === name)
  )
}
</script>

<template>
  <div class="d-flex justify-content-between align-items-center mb-2">
    <span>Columns</span>
    <button type="button" class="btn btn-sm btn-secondary" @click="addColumn">
      <i class="bi bi-plus-lg"></i> Add column
    </button>
  </div>
  <!-- Below sm on two lines: name and remove button, then type, unit and ingest mode (see the styles) -->
  <div v-for="column in columns" :key="column.key" class="input-group has-validation mb-2 sbmi-column">
    <input
      v-model="column.name"
      type="text"
      class="form-control sbmi-column-name"
      :class="{ 'is-invalid': columnError(column, columns), 'border-warning': reusesDeletedName(column) }"
      :placeholder="original !== null && column.original === null ? 'New column name' : 'Column name'"
      aria-label="Column name"
      required
      :maxlength="COLUMN_NAME_MAX"
      pattern='[^"]*\S[^"]*'
      :title="nameHint(column) ?? 'Must not be empty or contain &quot;'"
    >
    <SelectMenu
      v-model="column.val_type"
      :options="TYPE_OPTIONS"
      class="sbmi-column-select sbmi-column-type"
      aria-label="Type"
    />
    <input
      v-model="column.val_unit"
      type="text"
      class="form-control sbmi-column-unit"
      placeholder="Unit"
      aria-label="Unit"
      :maxlength="COLUMN_UNIT_MAX"
    >
    <SelectMenu
      v-model="column.val_ingest"
      :options="INGEST_OPTIONS"
      class="sbmi-column-select sbmi-column-ingest"
      aria-label="Ingest mode"
    />
    <button
      type="button"
      class="btn btn-outline-danger sbmi-column-remove"
      :title="column.original !== null ? 'Remove column (deletes its data)' : 'Remove column'"
      :aria-label="column.original !== null ? 'Remove column (deletes its data)' : 'Remove column'"
      :disabled="columns.length === 1"
      @click="removeColumn(column)"
    >
      <i class="bi bi-x-circle"></i>
    </button>
    <div class="invalid-feedback">{{ columnError(column, columns) }}</div>
  </div>
  <div v-if="original !== null" class="form-text">
    Existing columns keep their data when renamed. Changing the ingest mode only affects new data. Removing columns
    and lossy type changes require subsequent confirmation.
  </div>
</template>

<style scoped>
/* The name gets the most room, the selects only what they need */
.sbmi-column-name {
  flex-grow: 2;
}

/* :deep: SelectMenu has two root elements (button and menu), so the class isn't scoped to this component */
:deep(.sbmi-column-select) {
  flex: 0 0 auto;
  width: auto;
}

/* Below sm the five controls don't fit in one line. The input group wraps: the name leaves just enough room for the
   remove button (moved next to it), type, unit and ingest mode go to the second line. */
@media (max-width: 575.98px) {
  .sbmi-column {
    row-gap: 0.25rem;
  }

  .sbmi-column-name {
    flex: 1 1 calc(100% - 3rem);
  }

  .sbmi-column-remove {
    order: 1;
  }

  /* !important: the input group's own rules for these are more specific. The type starts the second line: no overlap
     with the control before it, rounded on the left. */
  :deep(.sbmi-column-type) {
    order: 2;
    margin-left: 0 !important;
    border-top-left-radius: var(--bs-border-radius) !important;
    border-bottom-left-radius: var(--bs-border-radius) !important;
  }

  .sbmi-column-unit {
    order: 3;
  }

  /* Ends the second line: rounded on the right */
  :deep(.sbmi-column-ingest) {
    order: 4;
    border-top-right-radius: var(--bs-border-radius) !important;
    border-bottom-right-radius: var(--bs-border-radius) !important;
  }

  .sbmi-column .invalid-feedback {
    order: 5;
  }
}
</style>
