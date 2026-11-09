<script setup lang="ts">
import { computed, onMounted, ref, useId } from 'vue'

import OwnerLabel from '@/features/users/OwnerLabel.vue'
import BsModal from '@/shared/components/BsModal.vue'
import ConfirmDeleteModal from '@/shared/components/ConfirmDeleteModal.vue'
import CopyableId from '@/shared/components/CopyableId.vue'
import HelpIcon from '@/shared/components/HelpIcon.vue'
import RoleBadge from '@/shared/components/RoleBadge.vue'
import SectionPanel from '@/shared/components/SectionPanel.vue'
import SelectMenu, { type SelectOption } from '@/shared/components/SelectMenu.vue'
import { vHint } from '@/shared/directives/hint'
import { roundCoordinate } from '@/shared/utils/coordinates'
import { byName } from '@/shared/utils/sort'
import { dataTransformers, groups, liveEvents, roles, sensors, session } from '@/state'

import { COLUMNS_HINT } from './columns'
import ColumnsTable from './ColumnsTable.vue'
import SensorDataPanel from './SensorDataPanel.vue'
import {
  OPERATION_LABELS,
  type ApiKey,
  type ApiKeyOperation,
  type SensorAccess,
  type SensorDetails,
  type StorageType,
} from './types'

// Everything about one sensor: details, columns, storage, permissions and the API keys of the current user.
// Shown next to the sensor list, loaded by SensorsView.vue (useShownInfo.ts).

const props = defineProps<{
  details: SensorDetails
  /** Id of the data transformer for incoming data, null without one, undefined if unknown (guests, failed to load) */
  inboundTransformerId?: string | null
}>()

const emit = defineEmits<{
  close: []
  /** Asks to load the info again, e.g. after an API key was created */
  reload: []
  /** The data transformer of the sensor was changed (or reverted after a failed save), to update the shown info */
  inboundTransformerChange: [sensorId: string, transformerId: string | null | undefined]
  edit: [id: string]
  /** Asks to delete the sensor (the dialog is in SensorsView.vue) */
  delete: [sensor: { id: string; name: string }]
}>()

const id = useId()

const sensor = computed(() => props.details.sensor)

function can(access: SensorAccess): boolean {
  return props.details.access.includes(access)
}

onMounted(() => {
  // Role names for the permissions
  if (session.isUser && roles.list.length === 0) {
    void roles.load()
  }
  // Names of the data transformers, and the choice for incoming data
  if (session.isUser && dataTransformers.list.length === 0) {
    void dataTransformers.load()
  }
})

// --- Details ---

/** From the list: it has the group names */
const overview = computed(() => sensors.list.find((other) => other.id === sensor.value.id) ?? null)

const groupText = computed(() => {
  const groupId = sensor.value.group_id
  if (groupId === null) {
    return null
  }
  const group = overview.value?.group
  return group && group.id === groupId ? group.name : groupId
})

/** Names as in the create / edit form (the parameter tells count and interval ring buffers apart) */
const STORAGE_LABELS: Record<StorageType, string> = {
  DEFAULT: 'Default',
  RINGBUFFERCOUNT: 'Ring buffer',
  RINGBUFFERINTERVAL: 'Ring buffer',
}

/** Parameters of the storage mode as "key: value", e.g. "count: 10" (none for DEFAULT) */
const storageParams = computed(() =>
  Object.entries(sensor.value.storage_params ?? {}).map(([key, value]) => `${key}: ${value}`),
)

/** What the storage mode does, in words */
const storageHint = computed(() => {
  const params = sensor.value.storage_params ?? {}
  switch (sensor.value.storage_type) {
    case 'RINGBUFFERCOUNT':
      return `Keeps the last ${params.count} entries`
    case 'RINGBUFFERINTERVAL':
      return `Keeps the entries of the last ${params.interval} minutes`
    default:
      return 'Keeps all data'
  }
})

// Same names as the permissions and API keys (OPERATION_LABELS)
const ACCESS_LABELS: Record<SensorAccess, string> = {
  Info: OPERATION_LABELS.INFO,
  Read: OPERATION_LABELS.READ,
  Write: OPERATION_LABELS.WRITE,
  Edit: 'Edit',
  Delete: 'Delete',
  ApiKeyRead: `Create ${OPERATION_LABELS.READ} Keys`,
  ApiKeyWrite: `Create ${OPERATION_LABELS.WRITE} Keys`,
}

const ACCESS_HINTS: Record<SensorAccess, string> = {
  Info: 'You can see the sensor and its information',
  Read: 'You can read the data of the sensor (API key)',
  Write: 'You can send data to the sensor or delete its data (API key)',
  Edit: 'You can modify the sensor properties',
  Delete: 'You can delete the sensor',
  ApiKeyRead: 'You can create API keys to read the data',
  ApiKeyWrite: 'You can create API keys to send data',
}

/** Tooltips of the info icons next to the box titles */
const SECTION_HINTS = {
  permissions:
    `What the members of each role may do with this sensor. ${OPERATION_LABELS.INFO}: see the sensor and its ` +
    `information. ${OPERATION_LABELS.READ}: read its data. ${OPERATION_LABELS.WRITE}: send data or delete its data. ` +
    'The owner and admins always have full access.',
  apiKeys:
    'Keys to read or send the data of this sensor via the API without logging in. Only you can see your keys. Keep ' +
    'them secret, anyone with a key can use it.',
  transformer:
    'A data transformer runs a custom script on all incoming data before it is stored, e.g. to convert units or ' +
    'rename fields. Data transformers are managed in the data transformer editor.',
} as const

/** The operations of a role permission, in the order of the create / edit form */
const PERMISSION_FIELDS = [
  { field: 'allow_info', operation: OPERATION_LABELS.INFO },
  { field: 'allow_read', operation: OPERATION_LABELS.READ },
  { field: 'allow_write', operation: OPERATION_LABELS.WRITE },
] as const

/** With their roles, in the order of the create / edit form: system roles (Guest, User) first, then by name */
const sortedPermissions = computed(() =>
  sensor.value.permissions
    .map((permission) => {
      // Unknown until the roles are loaded: shown by id
      const role = roles.list.find((other) => other.id === permission.role_id)
      return { permission, role: role ?? { id: permission.role_id, name: permission.role_id, system: false } }
    })
    .sort((a, b) => Number(b.role.system) - Number(a.role.system) || byName(a.role, b.role)),
)

/** Whether the right column has any box (permissions, API keys, data transformer) */
const hasAccessBoxes = computed(
  () => can('Edit') || keyOperations.value.length > 0 || props.inboundTransformerId !== undefined,
)

// --- Data transformer for incoming data ---
// Was the "Inbound" part of the old pipeline editor. The event handlers (outbound) are kept when it changes.

let savingTransformer = false
/** Disabled look only for slow saves: a short save would just flash the select grey */
const showSavingTransformer = ref(false)

const transformerOptions = computed<SelectOption<string>[]>(() => [
  { value: '', label: 'None' },
  ...dataTransformers.list.map((transformer) => ({ value: transformer.id, label: transformer.name })),
])

/**
 * Saves the choice right away. On failure the select goes back to the saved value.
 * Shown before saving: the select shows the bound value, which would be the old choice until the request finishes.
 * @param value Id of the chosen transformer, '' for none
 */
async function onTransformerChange(value: string): Promise<void> {
  const sensorId = sensor.value.id
  // Another change while saving would race the first one: the select keeps showing the choice being saved
  if (savingTransformer) {
    return
  }
  const previousId = props.inboundTransformerId
  const transformerId = value || null
  emit('inboundTransformerChange', sensorId, transformerId)
  savingTransformer = true
  const showTimer = setTimeout(() => (showSavingTransformer.value = true), 300)
  try {
    // Ignored by SensorsView.vue if another sensor is shown meanwhile
    if (!(await sensors.setInboundTransformer(sensorId, transformerId))) {
      emit('inboundTransformerChange', sensorId, previousId)
    }
  } finally {
    clearTimeout(showTimer)
    savingTransformer = false
    showSavingTransformer.value = false
  }
}

// --- Data (fetch, ingest, delete) ---

const dataOpen = ref(false)

// --- API keys ---

/** Operations the current user may create keys for */
const keyOperations = computed<ApiKeyOperation[]>(() => [
  ...(can('ApiKeyRead') ? (['READ'] as const) : []),
  ...(can('ApiKeyWrite') ? (['WRITE'] as const) : []),
])

// The targets stay set after closing, so the content doesn't vanish during Bootstrap's closing animation.

const createKeyOpen = ref(false)
const keyName = ref('')
const keyOperation = ref<ApiKeyOperation>('READ')
const keyOperationOptions = computed<SelectOption<ApiKeyOperation>[]>(() =>
  keyOperations.value.map((operation) => ({ value: operation, label: OPERATION_LABELS[operation] })),
)
const creatingKey = ref(false)

function openCreateKey(): void {
  keyName.value = ''
  keyOperation.value = keyOperations.value[0] ?? 'READ'
  createKeyOpen.value = true
}

async function createKey(): Promise<void> {
  creatingKey.value = true
  try {
    const request = { name: keyName.value.trim(), operation: keyOperation.value }
    const key = await sensors.createApiKey(sensor.value.id, request)
    if (key) {
      createKeyOpen.value = false
      emit('reload')
    }
  } finally {
    creatingKey.value = false
  }
}

const deleteKeyOpen = ref(false)
const deleteKeyTarget = ref<ApiKey | null>(null)
const deletingKey = ref(false)

function openDeleteKey(key: ApiKey): void {
  deleteKeyTarget.value = key
  deleteKeyOpen.value = true
}

async function confirmDeleteKey(): Promise<void> {
  const key = deleteKeyTarget.value
  if (!key) {
    return
  }
  deletingKey.value = true
  try {
    if (await sensors.deleteApiKey(key)) {
      deleteKeyOpen.value = false
      emit('reload')
    }
  } finally {
    deletingKey.value = false
  }
}
</script>

<template>
  <SectionPanel :title="sensor.name" icon="bi-broadcast">
    <template #actions>
      <!-- The live events WebSocket needs a login, and the backend only sends events of sensors the user may read -->
      <button
        v-if="session.isUser && can('Read')"
        type="button"
        class="btn btn-sm"
        :class="liveEvents.isShown(sensor.id) ? 'btn-primary' : 'btn-outline-primary'"
        :title="liveEvents.isShown(sensor.id) ? 'Hide live events' : 'Show live events'"
        :aria-label="liveEvents.isShown(sensor.id) ? 'Hide live events' : 'Show live events'"
        :aria-pressed="liveEvents.isShown(sensor.id)"
        @click="liveEvents.toggle(sensor.id)"
      >
        <i class="bi bi-clock-history"></i>
      </button>
      <button
        type="button"
        class="btn btn-sm btn-primary"
        title="Fetch, ingest or delete data"
        aria-label="Fetch, ingest or delete data"
        @click="dataOpen = true"
      >
        <i class="bi bi-code-slash"></i>
      </button>
      <button
        v-if="can('Edit')"
        type="button"
        class="btn btn-sm btn-primary"
        title="Edit"
        aria-label="Edit"
        @click="emit('edit', sensor.id)"
      >
        <i class="bi bi-pencil-square"></i>
      </button>
      <button
        v-if="can('Delete')"
        type="button"
        class="btn btn-sm btn-danger"
        title="Delete"
        aria-label="Delete"
        @click="emit('delete', { id: sensor.id, name: sensor.name })"
      >
        <i class="bi bi-x-circle"></i>
      </button>
      <button type="button" class="btn btn-sm btn-secondary" title="Close" aria-label="Close" @click="emit('close')">
        <i class="bi bi-x-lg"></i>
      </button>
    </template>

    <!-- Left what the sensor is (details, columns), right who can do what with it (permissions, API keys, data
         transformer) -->
    <div class="sbmi-box-grid">
      <div>
        <section class="sbmi-box">
          <h6>Details</h6>
          <dl class="mb-0 sbmi-details">
            <dt class="fw-light">ID</dt>
            <dd><CopyableId :value="sensor.id" /></dd>

            <dt class="fw-light">Description</dt>
            <dd class="text-break sbmi-pre-line">
              <template v-if="sensor.description">{{ sensor.description }}</template>
              <span v-else class="fw-light">None</span>
            </dd>

            <dt class="fw-light">Owner</dt>
            <dd class="text-break"><OwnerLabel :owner-id="sensor.owner" /></dd>

            <dt class="fw-light">Location</dt>
            <dd>
              <template v-if="sensor.position">
                {{ roundCoordinate(sensor.position[0]) }}, {{ roundCoordinate(sensor.position[1]) }}
              </template>
              <span v-else class="fw-light">None</span>
            </dd>

            <template v-if="groupText !== null">
              <dt class="fw-light">Group</dt>
              <dd class="text-break">
                <!-- Only the owner of the group and admins can see its info -->
                <RouterLink
                  v-if="sensor.group_id && groups.canManage(sensor.group_id)"
                  :to="{ name: 'sensors', params: { kind: 'group', id: sensor.group_id } }"
                  class="link-body-emphasis"
                  title="Show group info"
                >
                  <i class="bi bi-diagram-3-fill"></i> {{ groupText }}
                </RouterLink>
                <template v-else><i class="bi bi-diagram-3-fill"></i> {{ groupText }}</template>
              </dd>
            </template>

            <dt class="fw-light">Storage</dt>
            <!-- What the mode does as tooltip (popover when tapped on touch screens) -->
            <dd class="d-flex flex-wrap align-items-center gap-1">
              <span v-hint="storageHint" class="d-inline-flex flex-wrap gap-1 sbmi-help">
                <span class="badge text-bg-primary">
                  {{ STORAGE_LABELS[sensor.storage_type] ?? sensor.storage_type }}
                </span>
                <span v-for="param in storageParams" :key="param" class="badge text-bg-secondary">{{ param }}</span>
              </span>
            </dd>

            <!-- Each badge explains itself as tooltip (popover when tapped on touch screens) -->
            <dt class="fw-light">Your access</dt>
            <dd class="d-flex flex-wrap align-items-center gap-1 mb-0">
              <span
                v-for="access in details.access"
                :key="access"
                v-hint="ACCESS_HINTS[access]"
                class="badge text-bg-secondary sbmi-help"
              >
                {{ ACCESS_LABELS[access] ?? access }}
              </span>
            </dd>
          </dl>
        </section>

        <section class="sbmi-box">
          <h6>Columns <HelpIcon :text="COLUMNS_HINT" /></h6>
          <ColumnsTable :columns="sensor.columns" />
        </section>
      </div>

      <!-- Not shown without any of its boxes (e.g. guests): the left column then takes the full width -->
      <div v-if="hasAccessBoxes">
        <!-- The backend only returns the permissions to users who may edit the sensor -->
        <section v-if="can('Edit')" class="sbmi-box">
          <h6>Permissions <HelpIcon :text="SECTION_HINTS.permissions" /></h6>
          <p v-if="sensor.permissions.length === 0" class="fw-light mb-0">
            No role has permissions, only the owner and admins have access.
          </p>
          <!-- A table like the other boxes. The buttons look like the permissions in the create / edit form, but are
               only shown. -->
          <table v-else class="table table-sm table-bordered align-middle mb-0">
            <thead>
              <tr>
                <th>Role</th>
                <th class="sbmi-shrink">Operations</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="{ permission, role } in sortedPermissions" :key="role.id">
                <td class="text-break"><RoleBadge :role="role" class="text-wrap" /></td>
                <td class="sbmi-shrink">
                  <div class="btn-group btn-group-sm" role="group" :aria-label="`Permissions of ${role.name}`">
                    <!-- .active looks like a checked toggle button in the form. Not .disabled: Bootstrap removes the
                         fill of active buttons with it. -->
                    <span
                      v-for="{ field, operation } in PERMISSION_FIELDS"
                      :key="field"
                      class="btn btn-outline-primary pe-none"
                      :class="{ active: permission[field] }"
                      :aria-label="`${operation}: ${permission[field] ? 'yes' : 'no'}`"
                    >
                      {{ operation }}
                    </span>
                  </div>
                </td>
              </tr>
            </tbody>
          </table>
        </section>

        <section v-if="keyOperations.length > 0" class="sbmi-box">
          <div class="d-flex justify-content-between align-items-center mb-2">
            <h6 class="mb-0">Your API keys <HelpIcon :text="SECTION_HINTS.apiKeys" /></h6>
            <button type="button" class="btn btn-sm btn-secondary" @click="openCreateKey">
              <i class="bi bi-key"></i> Create
            </button>
          </div>
          <table class="table table-sm table-bordered align-middle mb-1">
            <thead>
              <tr>
                <th>Name</th>
                <th class="sbmi-shrink">Operation</th>
                <th>Key</th>
                <!-- Fixed width: without keys there is no button to size the column -->
                <th class="sbmi-action-col"></th>
              </tr>
            </thead>
            <tbody>
              <tr v-if="details.apiKeys.length === 0">
                <td colspan="4" class="text-center fw-light">No API keys were created yet.</td>
              </tr>
              <tr v-for="key in details.apiKeys" :key="key.id">
                <td class="text-break">{{ key.name }}</td>
                <td class="sbmi-shrink">{{ OPERATION_LABELS[key.operation] }}</td>
                <td class="sbmi-truncate-col"><CopyableId :value="key.id" label="key" /></td>
                <td class="sbmi-action-col">
                  <button
                    type="button"
                    class="btn btn-sm btn-danger"
                    title="Delete key"
                    aria-label="Delete key"
                    @click="openDeleteKey(key)"
                  >
                    <i class="bi bi-x-circle"></i>
                  </button>
                </td>
              </tr>
            </tbody>
          </table>
        </section>

        <!-- Only for logged-in users (not loaded for guests), editable only for users who may edit the sensor -->
        <section v-if="inboundTransformerId !== undefined" class="sbmi-box">
          <h6>Inbound Data transformer <HelpIcon :text="SECTION_HINTS.transformer" /></h6>
          <div class="input-group">
            <SelectMenu
              :model-value="inboundTransformerId ?? ''"
              :options="transformerOptions"
              :disabled="showSavingTransformer || !can('Edit')"
              :title="can('Edit') ? undefined : 'Only users who may edit the sensor can change this'"
              aria-label="Data transformer for incoming data"
              @update:model-value="onTransformerChange"
            />
            <RouterLink
              v-if="inboundTransformerId"
              class="btn btn-outline-secondary"
              :to="{ name: 'transformers', params: { id: inboundTransformerId } }"
              title="Open in the data transformer editor"
              aria-label="Open in the data transformer editor"
            >
              <i class="bi bi-box-arrow-up-right"></i>
            </RouterLink>
          </div>
        </section>
      </div>
    </div>
  </SectionPanel>

  <SensorDataPanel
    v-model:open="dataOpen"
    :sensor="sensor"
    :api-keys="details.apiKeys"
    :has-transformer="inboundTransformerId === undefined ? undefined : inboundTransformerId !== null"
  />

  <BsModal v-model:open="createKeyOpen" title="Create API key">
    <form @submit.prevent="createKey">
      <div class="mb-3">
        <label :for="`${id}-key-name`" class="form-label">Name</label>
        <input
          :id="`${id}-key-name`"
          v-model="keyName"
          type="text"
          class="form-control"
          required
          pattern=".*\S.*"
          title="Must not be empty"
        >
      </div>
      <div class="mb-3">
        <label :for="`${id}-key-operation`" class="form-label">Operation</label>
        <SelectMenu :id="`${id}-key-operation`" v-model="keyOperation" :options="keyOperationOptions" />
      </div>
      <button type="submit" class="btn btn-primary w-100" :disabled="creatingKey">Create</button>
    </form>
  </BsModal>

  <ConfirmDeleteModal
    v-model:open="deleteKeyOpen"
    :title="`Delete ${deleteKeyTarget?.name ?? ''}`"
    :busy="deletingKey"
    @confirm="confirmDeleteKey"
  >
    <p>Are you sure you want to delete this API key? Requests using it will be rejected.</p>
    <template v-if="deleteKeyTarget" #item>
      {{ deleteKeyTarget.name }}
      <br>
      {{ OPERATION_LABELS[deleteKeyTarget.operation] }}
      <br>
      <span class="font-monospace small">{{ deleteKeyTarget.id }}</span>
    </template>
  </ConfirmDeleteModal>
</template>

<style scoped>
/* Column only as wide as its content (e.g. the permission buttons), the other columns take the rest */
.sbmi-shrink {
  width: 1%;
  white-space: nowrap;
}

/* Not as wide as its content (the key never wraps), but takes the room left, so the key is cut off with "…" */
.sbmi-truncate-col {
  max-width: 0;
}

/* Room for one small icon button (btn-sm) plus the cell padding, also when the table is empty */
.sbmi-action-col {
  width: 2.75rem;
  min-width: 2.75rem;
  text-align: center;
}
</style>
