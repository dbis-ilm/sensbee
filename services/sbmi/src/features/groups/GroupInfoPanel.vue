<script setup lang="ts">
import { computed, ref, useId } from 'vue'

import { COLUMNS_HINT } from '@/features/sensors/columns'
import ColumnsTable from '@/features/sensors/ColumnsTable.vue'
import type { SensorOverview } from '@/features/sensors/types'
import OwnerLabel from '@/features/users/OwnerLabel.vue'
import BsModal from '@/shared/components/BsModal.vue'
import CopyableId from '@/shared/components/CopyableId.vue'
import HelpIcon from '@/shared/components/HelpIcon.vue'
import SectionPanel from '@/shared/components/SectionPanel.vue'
import SelectMenu, { type SelectOption } from '@/shared/components/SelectMenu.vue'
import { vHint } from '@/shared/directives/hint'
import { byName } from '@/shared/utils/sort'
import { groups, sensors, session } from '@/state'

import type { DataMigration, SensorGroupInfo } from './types'

// Everything about one sensor group: details, columns and its sensors. Shown next to the sensor list like the sensor
// info (SensorInfoPanel.vue), loaded by SensorsView.vue (useShownInfo.ts).
// Only for the owner and admins, the backend doesn't show groups to anybody else.

const props = defineProps<{
  group: SensorGroupInfo
}>()

const emit = defineEmits<{
  close: []
  /** Asks to load the info again, e.g. after a sensor was added */
  reload: []
  edit: [id: string]
  /** Asks to create a new sensor in the group (the form is in SensorsView.vue) */
  createSensor: [group: SensorGroupInfo]
  /** Asks to delete the group (the dialog is in SensorsView.vue) */
  delete: [group: { id: string; name: string }]
}>()

const HINTS = {
  columns: `${COLUMNS_HINT} All sensors of the group have these columns and store their data together.`,
  sensors: 'A sensor can only be in one group and can\'t be removed from it again. Sensors share the same column schema as the group and store their data in a shared table.',
} as const

// --- Sensors ---

interface Member {
  id: string
  /** null if the sensor is not in the sensor list (no access) */
  name: string | null
}

/** By name, sensors without access (shown by id) last */
const members = computed<Member[]>(() => {
  const all = props.group.members.map((id) => ({
    id,
    name: sensors.list.find((sensor) => sensor.id === id)?.name ?? null,
  }))
  const known = all.filter((member): member is { id: string; name: string } => member.name !== null).sort(byName)
  return [...known, ...all.filter((member) => member.name === null)]
})

function isOwn(sensorId: string): boolean {
  const sensor = sensors.list.find((other) => other.id === sensorId)
  return session.isSelf(sensor?.owner_id)
}

// --- Add an existing sensor ---

const id = useId()

/** Sensors without group. Whether one can be added (permissions, data, columns) is checked by the backend. */
const addableSensors = computed(() => sensors.list.filter((sensor) => sensor.group === null))
const addableOptions = computed<SelectOption<string>[]>(() =>
  addableSensors.value.map((sensor) => ({ value: sensor.id, label: sensor.name })),
)

/** 'NONE': no migration, adding fails if the sensor has data */
type MigrationChoice = DataMigration | 'NONE'

const MIGRATION_OPTIONS: readonly { value: MigrationChoice; label: string; hint: string }[] = [
  {
    value: 'NONE',
    label: 'Only add the sensor if it has no data yet',
    hint: 'Nothing is deleted. A sensor with data is not added.',
  },
  {
    value: 'MIGRATE',
    label: 'Move the data into the group',
    hint: 'The data is kept. Requires the same column schema as the group.',
  },
  {
    value: 'PURGE',
    label: 'Delete the data',
    hint: 'The data the sensor has stored so far is permanently deleted.',
  },
]

// The target stays set after closing, so the content doesn't vanish during Bootstrap's closing animation
const addOpen = ref(false)
const addSensorId = ref('')
const migration = ref<MigrationChoice>('NONE')
const adding = ref(false)

const addSensor = computed<SensorOverview | null>(
  () => addableSensors.value.find((sensor) => sensor.id === addSensorId.value) ?? null,
)

function openAdd(): void {
  addSensorId.value = addableSensors.value[0]?.id ?? ''
  // The safe choice: nothing is lost
  migration.value = 'NONE'
  addOpen.value = true
}

async function confirmAdd(): Promise<void> {
  const sensor = addSensor.value
  if (!sensor) {
    return
  }
  adding.value = true
  try {
    const data = migration.value === 'NONE' ? null : migration.value
    if (await groups.addMember(props.group, sensor, data)) {
      addOpen.value = false
      emit('reload')
    }
  } finally {
    adding.value = false
  }
}
</script>

<template>
  <SectionPanel :title="group.name" icon="bi-diagram-3-fill">
    <template #actions>
      <button
        type="button"
        class="btn btn-sm btn-primary"
        title="Edit"
        aria-label="Edit"
        @click="emit('edit', group.id)"
      >
        <i class="bi bi-pencil-square"></i>
      </button>
      <!-- Disabled buttons show no tooltip, so the reason is on a wrapper (popover when tapped on touch screens). Only
           while disabled: on touch screens, tapping the enabled button would show it as well. -->
      <span
        v-if="group.members.length > 0"
        v-hint="'Only groups without sensors can be deleted'"
        class="d-inline-block"
      >
        <button type="button" class="btn btn-sm btn-danger" aria-label="Delete" disabled>
          <i class="bi bi-x-circle"></i>
        </button>
      </span>
      <button
        v-else
        type="button"
        class="btn btn-sm btn-danger"
        title="Delete"
        aria-label="Delete"
        @click="emit('delete', { id: group.id, name: group.name })"
      >
        <i class="bi bi-x-circle"></i>
      </button>
      <button type="button" class="btn btn-sm btn-secondary" title="Close" aria-label="Close" @click="emit('close')">
        <i class="bi bi-x-lg"></i>
      </button>
    </template>

    <!-- Like the sensor info: left what the group is (details, columns), right its sensors -->
    <div class="sbmi-box-grid">
      <div>
        <section class="sbmi-box">
          <h6>Details</h6>
          <dl class="mb-0 sbmi-details">
            <dt class="fw-light">ID</dt>
            <dd><CopyableId :value="group.id" /></dd>

            <dt class="fw-light">Description</dt>
            <dd class="text-break sbmi-pre-line">
              <template v-if="group.description">{{ group.description }}</template>
              <span v-else class="fw-light">None</span>
            </dd>

            <dt class="fw-light">Owner</dt>
            <dd class="text-break mb-0"><OwnerLabel :owner-id="group.owner" /></dd>
          </dl>
        </section>

        <section class="sbmi-box">
          <h6>Columns <HelpIcon :text="HINTS.columns" /></h6>
          <ColumnsTable :columns="group.columns" />
        </section>
      </div>

      <div>
        <section class="sbmi-box">
          <!-- Short button labels if the full ones don't fit next to the title (see the styles) -->
          <div class="d-flex flex-wrap justify-content-between align-items-center gap-2 mb-2 sbmi-sensors-header">
            <!-- One line: Vue removes the whitespace between tags on separate lines -->
            <h6 class="mb-0">Sensors <span class="badge text-bg-secondary">{{ group.members.length }}</span> <HelpIcon :text="HINTS.sensors" /></h6>
            <span class="d-flex gap-1">
              <button
                type="button"
                class="btn btn-sm btn-secondary text-nowrap"
                aria-label="New sensor"
                @click="emit('createSensor', group)"
              >
                <!-- One line: Vue removes the whitespace between tags on separate lines -->
                <i class="bi bi-plus-square"></i> <span class="sbmi-label-long">New sensor</span><span class="sbmi-label-short">New</span>
              </button>
              <button
                type="button"
                class="btn btn-sm btn-secondary text-nowrap"
                aria-label="Add existing sensor"
                @click="openAdd"
              >
                <i class="bi bi-link"></i> <span class="sbmi-label-long">Add existing</span><span class="sbmi-label-short">Add</span>
              </button>
            </span>
          </div>
          <p v-if="members.length === 0" class="fw-light mb-0">No sensors in this group yet.</p>
          <!-- Rows like in the sensor list, opening the sensor's info -->
          <div v-else class="list-group">
            <template v-for="member in members" :key="member.id">
              <RouterLink
                v-if="member.name !== null"
                class="list-group-item list-group-item-action d-flex align-items-center gap-2 sbmi-list-row"
                :to="{ name: 'sensors', params: { id: member.id } }"
                :title="`Show info (${member.id})`"
              >
                <span class="sbmi-own-icon">
                  <i v-if="isOwn(member.id)" class="bi bi-person-fill" title="Your sensor" aria-label="Your sensor"></i>
                </span>
                <i class="bi bi-broadcast"></i>
                <span class="flex-grow-1 text-break">{{ member.name }}</span>
              </RouterLink>
              <!-- Not in the sensor list: no access to its info -->
              <div
                v-else
                class="list-group-item d-flex align-items-center gap-2 sbmi-list-row text-body-secondary"
                title="You have no access to this sensor"
              >
                <span class="sbmi-own-icon"></span>
                <i class="bi bi-broadcast"></i>
                <span class="flex-grow-1 text-break small font-monospace">{{ member.id }}</span>
              </div>
            </template>
          </div>
        </section>
      </div>
    </div>
  </SectionPanel>

  <BsModal v-model:open="addOpen" :title="`Add sensor to ${group.name}`">
    <form @submit.prevent="confirmAdd">
      <div class="mb-3">
        <label :for="`${id}-add-sensor`" class="form-label">Sensor</label>
        <!-- Not required like the select was: "Add" is disabled without a sensor -->
        <SelectMenu
          :id="`${id}-add-sensor`"
          v-model="addSensorId"
          :options="addableOptions"
          placeholder="No sensors without group to add"
          :disabled="addableSensors.length === 0"
        />
        <div class="form-text">Sensors that are not in a group yet.</div>
      </div>

      <div v-if="addSensor" class="mb-3">
        <div class="mb-2">How to handle existing sensor data?</div>
        <div v-for="option in MIGRATION_OPTIONS" :key="option.value" class="form-check">
          <input
            :id="`${id}-migration-${option.value}`"
            v-model="migration"
            type="radio"
            class="form-check-input"
            :value="option.value"
          >
          <label class="form-check-label" :for="`${id}-migration-${option.value}`">
            {{ option.label }}
            <span class="d-block form-text mt-0">{{ option.hint }}</span>
          </label>
        </div>
      </div>

      <p class="form-text">
        The sensor gets the column schema of the group. It can't be removed from the group again.
      </p>
      <button type="submit" class="btn btn-primary w-100" :disabled="adding || !addSensor">
        Add to group
      </button>
    </form>
  </BsModal>
</template>

<style scoped>
/* Same width as in the sensor list, so the icons line up */
.sbmi-own-icon {
  width: 1em;
  flex-shrink: 0;
}

/* Sized by the width of the header itself (not the screen), so the labels switch exactly when the full ones don't fit
   next to the title. Only the header: a container is the reference for fixed positioned menus inside it. */
.sbmi-sensors-header {
  container-type: inline-size;
}

.sbmi-label-short {
  display: none;
}

@container (max-width: 22rem) {
  .sbmi-label-long {
    display: none;
  }

  .sbmi-label-short {
    display: inline;
  }
}

/* Like in the sensor list: compact rows, higher on touch screens (no mouse) to be easier to hit */
.sbmi-list-row {
  padding-top: 0.25rem;
  padding-bottom: 0.25rem;
}

@media (pointer: coarse) {
  .sbmi-list-row {
    padding-top: 0.5rem;
    padding-bottom: 0.5rem;
  }
}
</style>
