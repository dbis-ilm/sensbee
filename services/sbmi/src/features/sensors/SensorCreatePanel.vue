<script setup lang="ts">
import { computed, nextTick, ref, useId, useTemplateRef, watch } from 'vue'

import BsOffcanvas from '@/shared/components/BsOffcanvas.vue'
import LocationPicker from '@/shared/components/LocationPicker.vue'
import OptionalBadge from '@/shared/components/OptionalBadge.vue'
import RoleBadge from '@/shared/components/RoleBadge.vue'
import SelectMenu, { type SelectOption } from '@/shared/components/SelectMenu.vue'
import { roundCoordinate } from '@/shared/utils/coordinates'
import { config, groups, roles, sensors } from '@/state'

import {
  columnsChanged,
  criticalChanges,
  fromColumns,
  hasColumnErrors as columnsHaveErrors,
  newColumn,
  toColumns,
  toEditColumns,
  type ColumnDraft,
} from './columns'
import ColumnChangesModal from './ColumnChangesModal.vue'
import ColumnsEditor from './ColumnsEditor.vue'
import ColumnsTable from './ColumnsTable.vue'
import {
  OPERATION_LABELS,
  SENSOR_NAME_MAX,
  type CreateSensorRequest,
  type EditSensorRequest,
  type SensorColumn,
  type SensorInfo,
  type SensorOperation,
  type StorageConfig,
  type StorageType,
} from './types'

// Side panel with the form to create a new sensor, or to edit an existing one. A new sensor can also be created
// directly in a sensor group: it gets the group's columns. The columns of a sensor in a group can only be changed via
// the group (GroupCreatePanel.vue), they are only shown here.

const props = withDefaults(
  defineProps<{
    /** Sensor to edit, null to create a new one. Read when the panel opens. */
    sensorId?: string | null
    /** Group to create the new sensor in, null for a sensor without group. Not used when editing. */
    group?: { id: string; name: string; columns: SensorColumn[] } | null
  }>(),
  { sensorId: null, group: null },
)

const emit = defineEmits<{
  /** After a sensor was edited successfully */
  saved: [id: string]
  /** After a sensor was created successfully */
  created: [id: string]
}>()

const open = defineModel<boolean>('open', { required: true })

const id = useId()
const locationPicker = useTemplateRef<InstanceType<typeof LocationPicker>>('locationPicker')

/** Sent to the backend, shown with OPERATION_LABELS */
const OPERATIONS: readonly SensorOperation[] = ['INFO', 'READ', 'WRITE']

const STORAGE_OPTIONS: readonly SelectOption<StorageType>[] = [
  { value: 'DEFAULT', label: 'Default: keep all data' },
  { value: 'RINGBUFFERCOUNT', label: 'Count: keep the last X entries', group: 'Ring buffer' },
  { value: 'RINGBUFFERINTERVAL', label: 'Interval: keep the entries of the last X minutes', group: 'Ring buffer' },
]

// --- Form state ---

const name = ref('')
const description = ref('')
const lat = ref<number | ''>('')
const lng = ref<number | ''>('')
const columns = ref<ColumnDraft[]>([])
const storage = ref<StorageType>('DEFAULT')
const ringCount = ref<number | ''>('')
const ringInterval = ref<number | ''>('')
/** Checked permissions as "<role id>:<operation>" */
const granted = ref<string[]>([])
const submitting = ref(false)

/** Id of the edited sensor once its data is in the form, null when creating */
const editId = ref<string | null>(null)
/** Name before editing, for the title */
const editName = ref('')
/** Roles with permissions before editing (only read on submit, so not reactive) */
let initialRoleIds: ReadonlySet<string> = new Set()
/** Columns before editing, null when creating */
const originalColumns = ref<SensorColumn[] | null>(null)
/** Group of the edited sensor, null without one: its columns can't be changed here */
const editGroupId = ref<string | null>(null)
const loading = ref(false)

const isEdit = computed(() => props.sensorId !== null)
/** Creating a sensor in a group: the columns come from the group */
const inGroup = computed(() => !isEdit.value && props.group !== null)
/** Whether the columns can be entered or changed: not for sensors in a group */
const columnsEditable = computed(() => (isEdit.value ? editGroupId.value === null : !inGroup.value))

/** Name of the edited sensor's group, from the sensor list (the id if unknown) */
const editGroupName = computed(() => {
  const group = sensors.list.find((sensor) => sensor.id === editId.value)?.group
  return group && group.id === editGroupId.value ? group.name : editGroupId.value
})

const panelTitle = computed(() => {
  if (isEdit.value) {
    return `Edit ${editName.value || 'sensor'}`
  }
  return props.group ? `New sensor in ${props.group.name}` : 'Create sensor'
})

function reset(): void {
  name.value = ''
  description.value = ''
  lat.value = ''
  lng.value = ''
  // When editing, the columns of the sensor are filled in once loaded
  columns.value = isEdit.value ? [] : [newColumn()]
  storage.value = 'DEFAULT'
  ringCount.value = ''
  ringInterval.value = ''
  granted.value = []
  editId.value = null
  editName.value = ''
  initialRoleIds = new Set()
  originalColumns.value = null
  editGroupId.value = null
  // A load still running for a previous opening doesn't matter anymore
  loading.value = false
}

function fill(sensor: SensorInfo): void {
  name.value = sensor.name
  description.value = sensor.description ?? ''
  // Rounded like the picker does, stored values can have floating point noise
  lat.value = sensor.position ? roundCoordinate(sensor.position[0]) : ''
  lng.value = sensor.position ? roundCoordinate(sensor.position[1]) : ''
  storage.value = sensor.storage_type
  ringCount.value = sensor.storage_params?.count ?? ''
  ringInterval.value = sensor.storage_params?.interval ?? ''
  granted.value = sensor.permissions.flatMap((permission) => [
    ...(permission.allow_info ? [`${permission.role_id}:INFO`] : []),
    ...(permission.allow_read ? [`${permission.role_id}:READ`] : []),
    ...(permission.allow_write ? [`${permission.role_id}:WRITE`] : []),
  ])
  initialRoleIds = new Set(sensor.permissions.map((permission) => permission.role_id))
  columns.value = fromColumns(sensor.columns)
  originalColumns.value = sensor.columns
  editGroupId.value = sensor.group_id
  editId.value = sensor.id
  editName.value = sensor.name
}

async function loadSensor(sensorId: string): Promise<void> {
  loading.value = true
  try {
    const details = await sensors.info(sensorId)
    // Closed or switched to another sensor while loading
    if (!open.value || props.sensorId !== sensorId) {
      return
    }
    if (!details) {
      // The error toast is shown by the HttpClient
      open.value = false
      return
    }
    fill(details.sensor)
  } finally {
    // A load for another sensor may have started meanwhile
    if (props.sensorId === sensorId) {
      loading.value = false
    }
  }
  // After the picker got the coordinates
  await nextTick()
  locationPicker.value?.showLocation()
}

// A fresh form every time the panel opens, filled with the sensor when editing. The roles are needed for the
// permissions. The location picker is created with each opening (see BsOffcanvas.vue) and starts at the start position.
watch(
  open,
  (isOpen) => {
    if (!isOpen) {
      return
    }
    reset()
    void roles.load()
    if (props.sensorId !== null) {
      void loadSensor(props.sensorId)
    }
  },
  { immediate: true },
)

// --- Columns ---

const hasColumnErrors = computed(() => columnsEditable.value && columnsHaveErrors(columns.value))

/** Changes that affect stored data (removed columns, lossy type changes), confirmed before saving */
const columnChanges = computed(() =>
  isEdit.value && columnsEditable.value && originalColumns.value
    ? criticalChanges(originalColumns.value, columns.value)
    : [],
)
const confirmChangesOpen = ref(false)

// --- Permissions ---

const ROLE_HINTS: Record<string, string> = {
  Guest: 'Everybody, also without login or API key.',
  User: 'Every logged-in user',
}

/** Admin and Root are left out: admins can access every sensor anyway. System roles first, they are special. */
const permissionRoles = computed(() => {
  const offered = roles.list.filter((role) => !(role.system && (role.name === 'Admin' || role.name === 'Root')))
  return [...offered.filter((role) => role.system), ...offered.filter((role) => !role.system)]
})

// --- Submit ---

function storageConfig(): StorageConfig {
  // The inputs are required while shown, so they are numbers here
  switch (storage.value) {
    case 'RINGBUFFERCOUNT':
      return { variant: storage.value, params: { count: ringCount.value as number } }
    case 'RINGBUFFERINTERVAL':
      return { variant: storage.value, params: { interval: ringInterval.value as number } }
    default:
      return { variant: storage.value, params: {} }
  }
}

/** Same for create and edit */
function buildEditRequest(): EditSensorRequest {
  const trimmedDescription = description.value.trim()
  return {
    name: name.value.trim(),
    // When editing, a missing description / position removes it
    description: trimmedDescription !== '' ? trimmedDescription : undefined,
    // The picker only lets both or none through
    position: typeof lat.value === 'number' && typeof lng.value === 'number' ? [lat.value, lng.value] : undefined,
    storage: storageConfig(),
    // The backend only changes the permissions of the listed roles, so a role that loses all its permissions is sent
    // without operations. Other roles without operations are left out: each change makes the backend check all API
    // keys of the sensor.
    permissions: permissionRoles.value
      .map((role) => ({
        role_id: role.id,
        operations: OPERATIONS.filter((operation) => granted.value.includes(`${role.id}:${operation}`)),
      }))
      .filter((permission) => permission.operations.length > 0 || initialRoleIds.has(permission.role_id)),
  }
}

function buildCreateRequest(): CreateSensorRequest {
  return {
    ...buildEditRequest(),
    columns: toColumns(columns.value),
  }
}

/**
 * When editing: the columns only if they were changed (never for sensors in a group). Existing columns reference their
 * original name, so they keep their data.
 *
 * @param forceConversion Whether lossy type changes may change stored values (confirmed by the user)
 */
function buildEditColumns(forceConversion: boolean): Pick<EditSensorRequest, 'columns'> {
  const original = originalColumns.value
  if (!columnsEditable.value || original === null || !columnsChanged(original, columns.value)) {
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
      const sensorId = editId.value
      const request = { ...buildEditRequest(), ...buildEditColumns(forceConversion) }
      const saved = sensorId !== null && (await sensors.edit(sensorId, request))
      // Also on failure: the form shows the changes to fix
      confirmChangesOpen.value = false
      if (saved && sensorId !== null) {
        open.value = false
        emit('saved', sensorId)
      }
    } else {
      const newId = props.group
        ? await groups.createMember(props.group, buildEditRequest())
        : await sensors.create(buildCreateRequest())
      if (newId !== null) {
        open.value = false
        emit('created', newId)
      }
    }
  } finally {
    submitting.value = false
  }
}
</script>

<template>
  <BsOffcanvas v-model:open="open" :title="panelTitle">
    <p v-if="loading" class="fw-light">Loading sensor ...</p>
    <!-- Required fields, lengths and number ranges are checked by the browser on submit.
         While an edited sensor is loading, the form is still empty and can't be used. -->
    <form :inert="loading" :class="{ 'opacity-50': loading }" @submit.prevent="submit">
      <div class="mb-3">
        <label :for="`${id}-name`" class="form-label">Name</label>
        <input
          :id="`${id}-name`"
          v-model="name"
          type="text"
          class="form-control"
          required
          :maxlength="SENSOR_NAME_MAX"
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
        <div class="form-label">Location <OptionalBadge /></div>
        <LocationPicker ref="locationPicker" v-model:lat="lat" v-model:lng="lng" :settings="config.map" />
      </div>

      <!-- The columns of sensors in a group come from the group and are only shown -->
      <hr>
      <div v-if="inGroup && group" class="mb-3">
        <div class="mb-2">Columns</div>
        <ColumnsTable :columns="group.columns" />
        <div class="form-text">The columns of the group, all its sensors have them.</div>
      </div>
      <div v-else-if="isEdit && editGroupId !== null" class="mb-3">
        <div class="mb-2">Columns</div>
        <ColumnsTable :columns="originalColumns ?? []" />
        <!-- Only the owner of the group and admins can see its info. Closes the form, which would cover it. -->
        <div class="form-text">
          The shared columns of the group
          <RouterLink
            v-if="groups.canManage(editGroupId)"
            :to="{ name: 'sensors', params: { kind: 'group', id: editGroupId } }"
            class="link-body-emphasis"
            title="Show group info"
            @click="open = false"
          >
            <i class="bi bi-diagram-3-fill"></i> {{ editGroupName }}</RouterLink>
          <template v-else>{{ editGroupName }}</template>. They can only be changed in the group, for all its sensors.
        </div>
      </div>
      <div v-else class="mb-3">
        <ColumnsEditor v-model="columns" :original="isEdit ? originalColumns : null" />
      </div>

      <hr>
      <div class="mb-3">
        <label :for="`${id}-storage`" class="form-label">Storage</label>
        <SelectMenu :id="`${id}-storage`" v-model="storage" :options="STORAGE_OPTIONS" />
        <div v-if="storage === 'RINGBUFFERCOUNT'" class="input-group mt-2">
          <span class="input-group-text">Entries</span>
          <input
            v-model.number="ringCount"
            type="number"
            class="form-control"
            placeholder="10"
            aria-label="Number of entries"
            required
            min="1"
            step="1"
          >
        </div>
        <div v-else-if="storage === 'RINGBUFFERINTERVAL'" class="input-group mt-2">
          <span class="input-group-text">Interval in minutes</span>
          <input
            v-model.number="ringInterval"
            type="number"
            class="form-control"
            placeholder="10.5"
            aria-label="Interval in minutes"
            required
            min="0.01"
            step="any"
          >
        </div>
      </div>

      <hr>
      <div class="mb-3">
        <div class="mb-2">Permissions <OptionalBadge /></div>
        <p v-if="permissionRoles.length === 0" class="fw-light">
          {{ roles.loading ? 'Loading roles ...' : 'No roles found' }}
        </p>
        <!-- Below sm the buttons go below the role (right aligned) if they don't fit next to it -->
        <div
          v-for="role in permissionRoles"
          :key="role.id"
          class="d-flex flex-wrap flex-sm-nowrap align-items-center gap-2 mb-2"
        >
          <div class="flex-grow-1 text-break">
            <RoleBadge :role="role" class="text-wrap" />
            <span v-if="role.system && ROLE_HINTS[role.name]" class="form-text ms-2">{{ ROLE_HINTS[role.name] }}</span>
          </div>
          <div class="btn-group btn-group-sm ms-auto" role="group" :aria-label="`Permissions of ${role.name}`">
            <template v-for="operation in OPERATIONS" :key="operation">
              <input
                :id="`${id}-${role.id}-${operation}`"
                v-model="granted"
                type="checkbox"
                class="btn-check"
                :value="`${role.id}:${operation}`"
                autocomplete="off"
              >
              <label class="btn btn-outline-primary" :for="`${id}-${role.id}-${operation}`">
                {{ OPERATION_LABELS[operation] }}
              </label>
            </template>
          </div>
        </div>
        <div class="form-text">
          Only the owner and admins have full access to the sensor and can edit or delete it.<br>
        </div>
      </div>

      <hr>
      <button type="submit" class="btn btn-primary w-100" :disabled="submitting || hasColumnErrors">
        {{ isEdit ? 'Save changes' : 'Create sensor' }}
      </button>
    </form>
  </BsOffcanvas>

  <ColumnChangesModal
    v-model:open="confirmChangesOpen"
    :changes="columnChanges"
    :busy="submitting"
    @confirm="confirmChanges"
  />
</template>
