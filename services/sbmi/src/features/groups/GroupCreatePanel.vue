<script setup lang="ts">
import { computed, ref, useId, watch } from 'vue'

import {
  columnsChanged,
  criticalChanges,
  fromColumns,
  hasColumnErrors as columnsHaveErrors,
  newColumn,
  toColumns,
  toEditColumns,
  type ColumnDraft,
} from '@/features/sensors/columns'
import ColumnChangesModal from '@/features/sensors/ColumnChangesModal.vue'
import ColumnsEditor from '@/features/sensors/ColumnsEditor.vue'
import type { SensorColumn } from '@/features/sensors/types'
import BsOffcanvas from '@/shared/components/BsOffcanvas.vue'
import OptionalBadge from '@/shared/components/OptionalBadge.vue'
import { groups } from '@/state'

import { GROUP_NAME_MAX, type EditSensorGroupRequest, type SensorGroupInfo } from './types'

// Side panel with the form to create a new sensor group, or to edit an existing one. Changed columns apply to all
// sensors of the group. Like SensorCreatePanel.vue.

const props = withDefaults(
  defineProps<{
    /** Group to edit, null to create a new one. Read when the panel opens. */
    groupId?: string | null
  }>(),
  { groupId: null },
)

const emit = defineEmits<{
  /** After a group was edited successfully */
  saved: [id: string]
}>()

const open = defineModel<boolean>('open', { required: true })

const id = useId()

// --- Form state ---

const name = ref('')
const description = ref('')
const columns = ref<ColumnDraft[]>([])
const submitting = ref(false)

/** Id of the edited group once its data is in the form, null when creating */
const editId = ref<string | null>(null)
/** Name before editing, for the title */
const editName = ref('')
/** Columns before editing, null when creating */
const originalColumns = ref<SensorColumn[] | null>(null)
/** Number of sensors in the edited group, the column changes apply to all of them */
const memberCount = ref(0)
const loading = ref(false)

const isEdit = computed(() => props.groupId !== null)

function reset(): void {
  name.value = ''
  description.value = ''
  // When editing, the columns of the group are filled in once loaded
  columns.value = isEdit.value ? [] : [newColumn()]
  editId.value = null
  editName.value = ''
  originalColumns.value = null
  memberCount.value = 0
  // A load still running for a previous opening doesn't matter anymore
  loading.value = false
}

function fill(group: SensorGroupInfo): void {
  name.value = group.name
  description.value = group.description ?? ''
  columns.value = fromColumns(group.columns)
  originalColumns.value = group.columns
  memberCount.value = group.members.length
  editId.value = group.id
  editName.value = group.name
}

async function loadGroup(groupId: string): Promise<void> {
  loading.value = true
  try {
    const group = await groups.info(groupId)
    // Closed or switched to another group while loading
    if (!open.value || props.groupId !== groupId) {
      return
    }
    if (!group) {
      // The error toast is shown by the HttpClient
      open.value = false
      return
    }
    fill(group)
  } finally {
    // A load for another group may have started meanwhile
    if (props.groupId === groupId) {
      loading.value = false
    }
  }
}

// A fresh form every time the panel opens, filled with the group when editing
watch(
  open,
  (isOpen) => {
    if (!isOpen) {
      return
    }
    reset()
    if (props.groupId !== null) {
      void loadGroup(props.groupId)
    }
  },
  { immediate: true },
)

const hasColumnErrors = computed(() => columnsHaveErrors(columns.value))

/** Changes that affect stored data (removed columns, lossy type changes), confirmed before saving */
const columnChanges = computed(() =>
  isEdit.value && originalColumns.value ? criticalChanges(originalColumns.value, columns.value) : [],
)
const confirmChangesOpen = ref(false)

// --- Submit ---

/** Same for create and edit */
function buildEditRequest(): EditSensorGroupRequest {
  const trimmedDescription = description.value.trim()
  return {
    name: name.value.trim(),
    // When editing, a missing description removes it
    description: trimmedDescription !== '' ? trimmedDescription : undefined,
  }
}

/**
 * When editing: the columns only if they were changed. Existing columns reference their original name (keep data).
 *
 * @param forceConversion Whether lossy type changes may change stored values (confirmed by the user)
 */
function buildEditColumns(forceConversion: boolean): Pick<EditSensorGroupRequest, 'columns'> {
  const original = originalColumns.value
  if (original === null || !columnsChanged(original, columns.value)) {
    return {}
  }
  return { columns: toEditColumns(columns.value, forceConversion) }
}

async function submit(): Promise<void> {
  if (hasColumnErrors.value || loading.value) {
    return
  }
  // Changes of the stored data: saved once confirmed (confirmChanges())
  if (columnChanges.value.length > 0) {
    confirmChangesOpen.value = true
    return
  }
  await save(false)
}

function confirmChanges(): void {
  void save(true)
}

/** @param forceConversion See buildEditColumns() */
async function save(forceConversion: boolean): Promise<void> {
  submitting.value = true
  try {
    if (isEdit.value) {
      const groupId = editId.value
      const request = { ...buildEditRequest(), ...buildEditColumns(forceConversion) }
      const saved = groupId !== null && (await groups.edit(groupId, request))
      // Also on failure: the form shows the changes to fix
      confirmChangesOpen.value = false
      if (saved && groupId !== null) {
        open.value = false
        emit('saved', groupId)
      }
    } else if (await groups.create({ ...buildEditRequest(), columns: toColumns(columns.value) })) {
      open.value = false
    }
  } finally {
    submitting.value = false
  }
}
</script>

<template>
  <BsOffcanvas v-model:open="open" :title="isEdit ? `Edit ${editName || 'sensor group'}` : 'Create sensor group'">
    <p v-if="loading" class="fw-light">Loading sensor group ...</p>
    <!-- Required fields and lengths are checked by the browser on submit.
         While an edited group is loading, the form is still empty and can't be used. -->
    <form :inert="loading" :class="{ 'opacity-50': loading }" @submit.prevent="submit">
      <div class="mb-3">
        <label :for="`${id}-name`" class="form-label">Name</label>
        <input
          :id="`${id}-name`"
          v-model="name"
          type="text"
          class="form-control"
          required
          :maxlength="GROUP_NAME_MAX"
          pattern=".*\S.*"
          title="Must not be empty"
        >
      </div>
      <div class="mb-3">
        <label :for="`${id}-description`" class="form-label">Description <OptionalBadge /></label>
        <textarea
          :id="`${id}-description`"
          v-model="description"
          class="form-control"
          rows="2"
          placeholder="More detailed description"
        ></textarea>
      </div>

      <hr>
      <div class="mb-3">
        <ColumnsEditor v-model="columns" :original="isEdit ? originalColumns : null" />
        <div class="form-text">
          <template v-if="isEdit">
            Changes apply to all sensors ({{ memberCount }}) of the group.
          </template>
          <template v-else>All sensors of the group get these columns and store their data together.</template>
        </div>
      </div>

      <hr>
      <button type="submit" class="btn btn-primary w-100" :disabled="submitting || hasColumnErrors">
        {{ isEdit ? 'Save changes' : 'Create sensor group' }}
      </button>
    </form>
  </BsOffcanvas>

  <ColumnChangesModal
    v-model:open="confirmChangesOpen"
    :changes="columnChanges"
    :busy="submitting"
    :member-count="memberCount"
    @confirm="confirmChanges"
  />
</template>
