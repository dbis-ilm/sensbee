<script setup lang="ts">
import { onMounted, ref } from 'vue'

import type { Role } from '@/features/users/types'
import BsModal from '@/shared/components/BsModal.vue'
import ConfirmDeleteModal from '@/shared/components/ConfirmDeleteModal.vue'
import CopyableId from '@/shared/components/CopyableId.vue'
import RoleBadge from '@/shared/components/RoleBadge.vue'
import SearchInput from '@/shared/components/SearchInput.vue'
import SectionPanel from '@/shared/components/SectionPanel.vue'
import { useSearch } from '@/shared/utils/search'
import { roles } from '@/state'

onMounted(() => void roles.load())

// Matches name and id (sensor permissions and users refer to roles by id)
const { query: search, results: shownRoles } = useSearch(() => roles.customRoles, (role) => [role.name, role.id])

// --- Create ---

const createOpen = ref(false)
const newName = ref('')
const creating = ref(false)

function openCreate(): void {
  newName.value = ''
  createOpen.value = true
}

async function create(): Promise<void> {
  creating.value = true
  try {
    if (await roles.create(newName.value.trim())) {
      createOpen.value = false
    }
  } finally {
    creating.value = false
  }
}

// --- Delete ---

// The target stays set after closing, so the content doesn't vanish during Bootstrap's closing animation
const deleteOpen = ref(false)
const deleteTarget = ref<Role | null>(null)
const deleting = ref(false)

function openDelete(role: Role): void {
  deleteTarget.value = role
  deleteOpen.value = true
}

async function confirmDelete(role: Role): Promise<void> {
  deleting.value = true
  try {
    if (await roles.delete(role)) {
      deleteOpen.value = false
    }
  } finally {
    deleting.value = false
  }
}
</script>

<template>
  <SectionPanel closable>
    <template #actions>
      <SearchInput v-model="search" placeholder="Search role..." label="Search role by name or id" />
      <button type="button" class="btn btn-sm btn-primary" @click="openCreate">
        <i class="bi bi-plus-square"></i> Add role
      </button>
    </template>

    <!-- System roles are not listed, they can't be edited -->
    <!-- Fixed column widths, so the columns don't jump with the content. Below md the id is shown below the name. -->
    <table class="table table-striped-columns table-bordered mb-0 sbmi-roles-table">
      <thead>
        <tr>
          <th class="sbmi-col-name">Name</th>
          <th class="d-none d-md-table-cell">ID</th>
          <th class="sbmi-col-actions">Actions</th>
        </tr>
      </thead>
      <tbody>
        <tr v-if="shownRoles.length === 0">
          <td colspan="3" class="text-center fw-light">
            <template v-if="roles.loading">Loading ...</template>
            <template v-else-if="roles.customRoles.length > 0">No roles match "{{ search.trim() }}".</template>
            <template v-else>No roles defined</template>
          </td>
        </tr>
        <tr v-for="role in shownRoles" :key="role.id">
          <td class="text-break">
            <RoleBadge :role="role" class="text-wrap" />
            <CopyableId :value="role.id" class="d-md-none fw-light" />
          </td>
          <td class="d-none d-md-table-cell"><CopyableId :value="role.id" /></td>
          <td>
            <button
              type="button"
              class="btn btn-sm btn-danger"
              title="Delete"
              aria-label="Delete"
              @click="openDelete(role)"
            >
              <i class="bi bi-x-circle"></i>
            </button>
          </td>
        </tr>
      </tbody>
    </table>
  </SectionPanel>

  <BsModal v-model:open="createOpen" title="Create new role">
    <form @submit.prevent="create">
      <div class="mb-3">
        <label for="roleNameInput" class="form-label">Name</label>
        <input id="roleNameInput" v-model="newName" type="text" class="form-control" required>
      </div>
      <button type="submit" class="btn btn-primary w-100" :disabled="creating || newName.trim() === ''">Submit</button>
    </form>
  </BsModal>

  <ConfirmDeleteModal
    v-model:open="deleteOpen"
    :title="`Delete ${deleteTarget?.name ?? ''}`"
    :busy="deleting"
    @confirm="deleteTarget && confirmDelete(deleteTarget)"
  >
    <p class="mb-0">Are you sure you want to delete this role?</p>
    <p class="fw-light">It is also removed from all users and sensor permissions.</p>
    <template v-if="deleteTarget" #item>
      {{ deleteTarget.name }}
      <br>
      {{ deleteTarget.id }}
    </template>
  </ConfirmDeleteModal>
</template>

<style scoped>
/* Column widths come from the header cells, not from the content. Not a <colgroup>: hidden cells (below md) don't
   remove its columns. */
.sbmi-roles-table {
  table-layout: fixed;
}

.sbmi-col-actions {
  width: 5.5rem;
}

/* Below md the name takes the room left, from md on the id does */
@media (min-width: 768px) {
  .sbmi-col-name {
    width: 35%;
  }
}
</style>
