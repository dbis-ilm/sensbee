<script lang="ts">
import { reactive, ref } from 'vue'

type OwnerFilter = 'mine' | 'all'

// Outside of setup, so they survive closing and reopening the section (until the page is reloaded)
const ownerFilter = ref<OwnerFilter>('all')
/** Ids of the opened groups */
const expanded = reactive(new Set<string>())
</script>

<script setup lang="ts">
import { computed, onMounted, useId, useTemplateRef, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'

import GroupCreatePanel from '@/features/groups/GroupCreatePanel.vue'
import GroupInfoPanel from '@/features/groups/GroupInfoPanel.vue'
import type { SensorGroupInfo } from '@/features/groups/types'
import ConfirmDeleteModal from '@/shared/components/ConfirmDeleteModal.vue'
import SearchInput from '@/shared/components/SearchInput.vue'
import SectionPanel from '@/shared/components/SectionPanel.vue'
import { matchesSearch, useSearch } from '@/shared/utils/search'
import { byName } from '@/shared/utils/sort'
import { groups, map, sensors, session } from '@/state'

import SensorCreatePanel from './SensorCreatePanel.vue'
import SensorInfoPanel from './SensorInfoPanel.vue'
import type { SensorGroupOverview, SensorOverview } from './types'
import { useShownInfo } from './useShownInfo'

onMounted(() => void load())

/** The sensors, and for users the groups they manage (empty groups, group info) */
function load(): void {
  void sensors.load()
  if (session.isUser) {
    void groups.load()
  }
}

const id = useId()

const OWNER_FILTERS: readonly { value: OwnerFilter; label: string }[] = [
  { value: 'mine', label: 'Mine' },
  { value: 'all', label: 'All' },
]

// Matches name, id (other places refer to sensors by id) and group name (finds all sensors of a group)
const { query: search, results: searchResults } = useSearch(
  () => sensors.list,
  (sensor) => [sensor.name, sensor.id, sensor.group?.name ?? ''],
)

function isOwn(sensor: SensorOverview): boolean {
  return session.isSelf(sensor.owner_id)
}

/** Guests own no sensors and have no filter */
const onlyOwn = computed(() => session.isUser && ownerFilter.value === 'mine')

const shownSensors = computed(() => (onlyOwn.value ? searchResults.value.filter(isOwn) : searchResults.value))

// --- Tree: the groups with their sensors, then the sensors without group (like folders and files) ---

interface GroupNode {
  group: SensorGroupOverview
  /** For sorting with byName */
  name: string
  sensors: SensorOverview[]
}

const tree = computed(() => {
  const nodes = new Map<string, GroupNode>()
  const ungrouped: SensorOverview[] = []

  // The list is sorted by name, so the sensors in each group are as well
  for (const sensor of shownSensors.value) {
    const group = sensor.group
    if (!group) {
      ungrouped.push(sensor)
      continue
    }
    let node = nodes.get(group.id)
    if (!node) {
      node = { group, name: group.name, sensors: [] }
      nodes.set(group.id, node)
    }
    node.sensors.push(sensor)
  }

  // Empty groups are only known from the groups list (own groups, for admins all). Not the groups whose sensors are
  // just hidden by the search or the owner filter.
  const withSensors = new Set(sensors.list.flatMap((sensor) => (sensor.group ? [sensor.group.id] : [])))
  for (const group of groups.list) {
    if (!withSensors.has(group.id) && matchesSearch(search.value, group.name, group.id)) {
      nodes.set(group.id, { group, name: group.name, sensors: [] })
    }
  }

  return { groups: [...nodes.values()].sort(byName), ungrouped }
})

/** While searching, all groups with matches are open. A single group without other sensors is always open. */
const forceOpen = computed(
  () => search.value.trim() !== '' || (tree.value.groups.length === 1 && tree.value.ungrouped.length === 0),
)

function isOpen(node: GroupNode): boolean {
  return forceOpen.value || expanded.has(node.group.id)
}

function toggle(node: GroupNode): void {
  if (!expanded.delete(node.group.id)) {
    expanded.add(node.group.id)
  }
}

/** Shown as separate boxes: one per group, the sensors without group last (node null) */
interface Block {
  key: string
  node: GroupNode | null
  sensors: SensorOverview[]
}

const blocks = computed<Block[]>(() => {
  const result: Block[] = tree.value.groups.map((node) => ({ key: node.group.id, node, sensors: node.sensors }))
  if (tree.value.ungrouped.length > 0) {
    result.push({ key: 'ungrouped', node: null, sensors: tree.value.ungrouped })
  }
  return result
})

const emptyText = computed(() => {
  if (sensors.loading) {
    return 'Loading ...'
  }
  if (sensors.list.length === 0 && groups.list.length === 0) {
    return 'No sensors found'
  }
  const query = search.value.trim()
  if (query !== '') {
    return onlyOwn.value ? `None of your sensors match "${query}".` : `No sensors match "${query}".`
  }
  // Only the owner filter is left that can hide all sensors
  return "You don't own any sensors."
})

// --- Show on map ---

const listColumn = useTemplateRef<HTMLElement>('listColumn')

function hasPosition(sensor: SensorOverview): boolean {
  return sensor.latitude !== null && sensor.longitude !== null
}

/** From lg on the list is a column on the right (see the template), below it takes the whole width */
const listBesideMap = window.matchMedia('(min-width: 992px)')

/** Only from the map button of the list: opening the info doesn't move the map */
function showOnMap(sensor: SensorOverview): void {
  if (!listBesideMap.matches) {
    // The list covers the whole map, the section is closed to show the location
    void router.push({ name: 'home' })
    map.focusMarker(sensor.id)
    return
  }
  // The info covers most of the map, so it is closed to show the location
  if (infoId.value || groupInfoId.value) {
    closeInfo()
  }
  // The list covers the right part of the map, the sensor is centered in the rest
  map.focusMarker(sensor.id, listColumn.value?.offsetWidth ?? 0)
}

// --- Info ---
// /sensors/<id> shows the info of that sensor next to the list, /sensors/group/<id> the info of that group, so they
// can be linked (opened by clicking a row or a marker on the map). The URL is the source: opening only navigates.

const route = useRoute()
const router = useRouter()

const isGroupRoute = computed(() => route.params.kind === 'group')
/** Id of the sensor whose info is shown */
const infoId = computed(() => (typeof route.params.id === 'string' && !isGroupRoute.value ? route.params.id : null))
/** Id of the group whose info is shown */
const groupInfoId = computed(() =>
  typeof route.params.id === 'string' && isGroupRoute.value ? route.params.id : null,
)

// Loaded here instead of in the panels: the previous info stays shown until the next one is loaded, also when switching
// between a sensor and a group (each kind has its own panel)
const {
  shown: shownInfo,
  reload: reloadInfo,
} = useShownInfo(() => {
  if (infoId.value) {
    return { kind: 'sensor', id: infoId.value }
  }
  return groupInfoId.value ? { kind: 'group', id: groupInfoId.value } : null
}, closeInfo)

/** Until the first info is loaded: the name from the lists */
const loadingTitle = computed(() =>
  infoId.value
    ? (sensors.list.find((sensor) => sensor.id === infoId.value)?.name ?? 'Sensor')
    : (groups.list.find((group) => group.id === groupInfoId.value)?.name ?? 'Sensor group'),
)

/** Changed in the sensor info. A failed save is reverted after the request: ignored if another sensor is shown by then. */
function setInboundTransformer(sensorId: string, transformerId: string | null | undefined): void {
  const shown = shownInfo.value
  if (shown?.kind === 'sensor' && shown.details.sensor.id === sensorId) {
    shown.inboundTransformerId = transformerId
  }
}

function openInfo(sensor: SensorOverview): void {
  void router.push({ name: 'sensors', params: { id: sensor.id } })
}

/** Clicking a group row: opens the group and shows its info, if the user may see it (owner and admins only) */
function selectGroup(node: GroupNode): void {
  expanded.add(node.group.id)
  if (groups.canManage(node.group.id)) {
    void router.push({ name: 'sensors', params: { kind: 'group', id: node.group.id } })
  }
}

function closeInfo(): void {
  void router.replace({ name: 'sensors', params: {} })
}

// The group of the open sensor, or the open group, is expanded, so it is visible (and highlighted) in the list, e.g.
// when opened by a link or a marker. Also follows the list: on page load it isn't loaded yet.
watch(
  [infoId, groupInfoId, () => sensors.list],
  ([id, groupId, list]) => {
    const expand = groupId ?? list.find((sensor) => sensor.id === id)?.group?.id
    if (expand) {
      expanded.add(expand)
    }
  },
  { immediate: true },
)

// --- Create / edit (edit and delete are started from the info panel) ---

const formOpen = ref(false)
/** Sensor to edit, null to create one */
const editId = ref<string | null>(null)
/** Group to create the sensor in (from the group info), null for a sensor without group */
const createInGroup = ref<SensorGroupInfo | null>(null)

function openCreate(): void {
  editId.value = null
  createInGroup.value = null
  formOpen.value = true
}

function openCreateInGroup(group: SensorGroupInfo): void {
  editId.value = null
  createInGroup.value = group
  formOpen.value = true
}

function openEdit(id: string): void {
  editId.value = id
  createInGroup.value = null
  formOpen.value = true
}

function onCreated(): void {
  // The group info lists the new sensor
  if (createInGroup.value && groupInfoId.value === createInGroup.value.id) {
    void reloadInfo()
  }
}

function onSaved(id: string): void {
  if (infoId.value === id) {
    void reloadInfo()
  }
}

// --- Create / edit groups (edit and delete are started from the group info) ---

const groupFormOpen = ref(false)
/** Group to edit, null to create one */
const groupEditId = ref<string | null>(null)

function openCreateGroup(): void {
  groupEditId.value = null
  groupFormOpen.value = true
}

function openEditGroup(id: string): void {
  groupEditId.value = id
  groupFormOpen.value = true
}

function onGroupSaved(id: string): void {
  if (groupInfoId.value === id) {
    void reloadInfo()
  }
}

// --- Delete ---

/** From the info panels */
interface DeleteTarget {
  kind: 'sensor' | 'group'
  id: string
  name: string
}

// The target stays set after closing, so the content doesn't vanish during Bootstrap's closing animation
const deleteOpen = ref(false)
const deleteTarget = ref<DeleteTarget | null>(null)
const deleting = ref(false)

function openDelete(kind: DeleteTarget['kind'], item: { id: string; name: string }): void {
  deleteTarget.value = { kind, id: item.id, name: item.name }
  deleteOpen.value = true
}

async function confirmDelete(): Promise<void> {
  const target = deleteTarget.value
  if (!target) {
    return
  }
  deleting.value = true
  try {
    const deleted = target.kind === 'sensor' ? await sensors.delete(target) : await groups.delete(target)
    if (deleted) {
      deleteOpen.value = false
      // Its info can't be loaded anymore
      const shownId = target.kind === 'sensor' ? infoId.value : groupInfoId.value
      if (shownId === target.id) {
        closeInfo()
      }
    }
  } finally {
    deleting.value = false
  }
}
</script>

<template>
  <!-- Narrow list on the right, so the map stays visible. The info of a sensor or group takes all the space left of
       it. Below lg both would take the whole width, one above the other: only the info is shown then, closing it goes
       back to the list. -->
  <div class="row g-0 justify-content-end">
    <div v-if="infoId || groupInfoId" class="col-12 col-lg">
      <!-- Shows the loaded info, which may still be the previous one while the next is loading -->
      <SensorInfoPanel
        v-if="shownInfo?.kind === 'sensor'"
        :details="shownInfo.details"
        :inbound-transformer-id="shownInfo.inboundTransformerId"
        @inbound-transformer-change="setInboundTransformer"
        @reload="reloadInfo"
        @close="closeInfo"
        @edit="openEdit"
        @delete="openDelete('sensor', $event)"
      />
      <GroupInfoPanel
        v-else-if="shownInfo?.kind === 'group'"
        :group="shownInfo.group"
        @reload="reloadInfo"
        @close="closeInfo"
        @edit="openEditGroup"
        @create-sensor="openCreateInGroup"
        @delete="openDelete('group', $event)"
      />
      <SectionPanel v-else :title="loadingTitle" :icon="infoId ? 'bi-broadcast' : 'bi-diagram-3-fill'">
        <!-- Same button as the info panels: the header has their height already, it doesn't move when they appear -->
        <template #actions>
          <button type="button" class="btn btn-sm btn-secondary" title="Close" aria-label="Close" @click="closeInfo">
            <i class="bi bi-x-lg"></i>
          </button>
        </template>
        <p class="text-center fw-light my-3">Loading ...</p>
      </SectionPanel>
    </div>
    <div
      ref="listColumn"
      class="col-12 col-lg-5 col-xl-4 col-xxl-3 sbmi-list-column"
      :class="{ 'd-none d-lg-block': infoId || groupInfoId }"
    >
      <SectionPanel closable>
        <template #actions>
          <div v-if="session.isUser" class="dropdown">
            <button type="button" class="btn btn-sm btn-primary dropdown-toggle" data-bs-toggle="dropdown" aria-expanded="false">
              <i class="bi bi-plus-square"></i> Create
            </button>
            <ul class="dropdown-menu dropdown-menu-end">
              <li>
                <button type="button" class="dropdown-item" @click="openCreate">
                  <i class="bi bi-broadcast"></i> Sensor
                </button>
              </li>
              <li>
                <button type="button" class="dropdown-item" @click="openCreateGroup">
                  <i class="bi bi-diagram-3-fill"></i> Sensor group
                </button>
              </li>
            </ul>
          </div>
        </template>

        <SearchInput
          v-model="search"
          placeholder="Search sensor..."
          label="Search sensor by name, id or group"
          class="w-100 mb-2"
        />

        <div v-if="session.isUser" class="btn-group btn-group-sm w-100 mb-3" role="group" aria-label="Show sensors">
          <template v-for="option in OWNER_FILTERS" :key="option.value">
            <input
              :id="`${id}-owner-${option.value}`"
              v-model="ownerFilter"
              type="radio"
              class="btn-check"
              :value="option.value"
              autocomplete="off"
            >
            <label class="btn btn-outline-primary" :for="`${id}-owner-${option.value}`">{{ option.label }}</label>
          </template>
        </div>

        <p v-if="blocks.length === 0" class="text-center fw-light my-3">{{ emptyText }}</p>

        <div v-for="block in blocks" :key="block.key" class="list-group mb-2">
          <!-- Clicking the row opens the group and shows its info (only for groups the user manages), the arrow only
               opens and closes it. Not a <button>: it contains the arrow button. Keyboard support is added by hand. -->
          <div
            v-if="block.node"
            class="list-group-item list-group-item-action d-flex align-items-center gap-2 sbmi-list-row sbmi-clickable sbmi-group-row"
            :class="{ active: groupInfoId === block.node.group.id }"
            role="button"
            tabindex="0"
            :aria-current="groupInfoId === block.node.group.id"
            :title="groups.canManage(block.node.group.id) ? 'Show group info' : undefined"
            @click="selectGroup(block.node)"
            @keydown.enter.self.prevent="selectGroup(block.node)"
            @keydown.space.self.prevent="selectGroup(block.node)"
          >
            <!-- Disabled while forced open (search, single group): toggling would have no visible effect -->
            <button
              type="button"
              class="btn btn-link text-reset p-0 border-0 sbmi-tree-chevron sbmi-group-toggle"
              :title="isOpen(block.node) ? 'Close group' : 'Open group'"
              :aria-label="isOpen(block.node) ? 'Close group' : 'Open group'"
              :aria-expanded="isOpen(block.node)"
              :disabled="forceOpen"
              @click.stop="toggle(block.node)"
            >
              <i class="bi" :class="isOpen(block.node) ? 'bi-chevron-down' : 'bi-chevron-right'"></i>
            </button>
            <i class="bi bi-diagram-3-fill" title="Sensor group" aria-label="Sensor group"></i>
            <span class="flex-grow-1 text-break fw-semibold">{{ block.node.name }}</span>
            <span class="badge text-bg-secondary">{{ block.node.sensors.length }}</span>
          </div>

          <div
            v-if="block.node && isOpen(block.node) && block.sensors.length === 0"
            class="list-group-item py-1 fw-light small"
          >
            No sensors in this group yet.
          </div>

          <template v-if="!block.node || isOpen(block.node)">
            <!-- Not a <button>: it contains the map button. Keyboard support is added by hand. -->
            <div
              v-for="sensor in block.sensors"
              :key="sensor.id"
              class="list-group-item list-group-item-action d-flex align-items-center gap-2 pe-1 sbmi-list-row sbmi-clickable"
              :class="{ active: infoId === sensor.id }"
              role="button"
              tabindex="0"
              :aria-current="infoId === sensor.id"
              :title="`Show info (${sensor.id})`"
              @click="openInfo(sensor)"
              @keydown.enter.self.prevent="openInfo(sensor)"
              @keydown.space.self.prevent="openInfo(sensor)"
            >
              <!-- Same width as the chevron of the groups, so the icons line up. Marks own sensors. -->
              <span class="sbmi-tree-chevron">
                <i v-if="isOwn(sensor)" class="bi bi-person-fill" title="Your sensor" aria-label="Your sensor"></i>
              </span>
              <i class="bi bi-broadcast"></i>
              <span class="flex-grow-1 text-break">{{ sensor.name }}</span>

              <!-- Invisible without location, so the names keep the same width -->
              <button
                type="button"
                class="btn btn-sm btn-link text-reset py-0 px-1 sbmi-map-button"
                :class="{ invisible: !hasPosition(sensor) }"
                title="Show on map"
                aria-label="Show on map"
                :disabled="!hasPosition(sensor)"
                @click.stop="showOnMap(sensor)"
              >
                <i class="bi bi-geo-alt-fill"></i>
              </button>
            </div>
          </template>
        </div>
      </SectionPanel>
    </div>
  </div>

  <SensorCreatePanel
    v-model:open="formOpen"
    :sensor-id="editId"
    :group="createInGroup"
    @saved="onSaved"
    @created="onCreated"
  />
  <GroupCreatePanel v-model:open="groupFormOpen" :group-id="groupEditId" @saved="onGroupSaved" />

  <ConfirmDeleteModal
    v-model:open="deleteOpen"
    :title="`Delete ${deleteTarget?.name ?? ''}`"
    :busy="deleting"
    irreversible
    @confirm="confirmDelete"
  >
    <template v-if="deleteTarget?.kind === 'group'">
      <p>Are you sure you want to delete this sensor group?</p>
    </template>
    <template v-else>
      <p class="mb-0">Are you sure you want to delete this sensor?</p>
      <p class="fw-light">All its data and all API keys for it are deleted as well.</p>
    </template>
    <template v-if="deleteTarget" #item>
      {{ deleteTarget.name }}
      <br>
      <span class="small font-monospace">{{ deleteTarget.id }}</span>
    </template>
    <template v-if="deleteTarget?.kind === 'sensor'" #button>
      Delete <strong>{{ deleteTarget.name }}</strong> and its data
    </template>
  </ConfirmDeleteModal>
</template>

<style scoped>
/* Group rows stand out from the sensor rows (except the one whose info is shown) */
.list-group-item.sbmi-group-row:not(.active) {
  background-color: var(--bs-secondary-bg);
}

.list-group-item.sbmi-group-row:not(.active):hover {
  background-color: color-mix(in srgb, var(--bs-secondary-bg), var(--bs-emphasis-color) 8%);
}

/* The arrow is a button of its own, with the row's look */
.sbmi-group-toggle {
  line-height: 1;
}

/* Forced open is not an inactive state, keep the arrow looking normal. Bootstrap lets clicks on disabled buttons through
   to the row (pointer-events: none), which would show the group info instead of doing nothing. */
.sbmi-group-toggle:disabled {
  opacity: 1;
  color: inherit;
  pointer-events: auto;
  cursor: default;
}

.sbmi-clickable {
  cursor: pointer;
}

/* Compact rows, higher on touch screens (no mouse) to be easier to hit */
.sbmi-list-row {
  padding-top: 0.25rem;
  padding-bottom: 0.25rem;
}

@media (pointer: coarse) {
  .sbmi-list-row {
    padding-top: 0.5rem;
    padding-bottom: 0.5rem;
  }

  /* Larger to hit, the negative margin keeps the row as high as the others. !important: py-0 / px-1 are. */
  .sbmi-map-button {
    margin-top: -0.375rem;
    margin-bottom: -0.375rem;
    padding: 0.375rem 0.625rem !important;
  }
}

/* The map button is inside the row, so hovering it would also highlight the row (except the selected one) */
.list-group-item-action.sbmi-clickable:not(.active):has(.sbmi-map-button:hover) {
  color: var(--bs-list-group-color);
  background-color: var(--bs-list-group-bg);
}

.sbmi-tree-chevron {
  width: 1em;
  flex-shrink: 0;
}

/* Next to the info (lg and up), the percentage width can get too narrow for the title and buttons in the header,
   the info takes less space instead */
@media (min-width: 992px) {
  .sbmi-list-column {
    min-width: 22rem;
  }
}
</style>
