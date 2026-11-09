<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useRoute } from 'vue-router'

import BsOffcanvas from '@/shared/components/BsOffcanvas.vue'
import ConfirmDeleteModal from '@/shared/components/ConfirmDeleteModal.vue'
import CopyableId from '@/shared/components/CopyableId.vue'
import RoleBadge from '@/shared/components/RoleBadge.vue'
import SearchInput from '@/shared/components/SearchInput.vue'
import SectionPanel from '@/shared/components/SectionPanel.vue'
import { useSearch } from '@/shared/utils/search'
import { byName } from '@/shared/utils/sort'
import { roles, session, users } from '@/state'

import type { Role, UserInfo } from './types'

onMounted(() => {
  void users.load()
  // For the "assign role" dropdown
  void roles.load()
})

// Matches name, email and role names (custom and system roles)
const { query: search, results: shownUsers } = useSearch(
  () => users.list,
  (user) => [user.name, user.email, ...user.roles.map((role) => role.name)],
)

// Links to a user (e.g. the owner in the sensor info) open the page with a search for its email
const initialSearch = useRoute().query.search
if (typeof initialSearch === 'string') {
  search.value = initialSearch
}

/** Custom roles first, system roles last, each by name */
function sortedRoles(user: UserInfo): Role[] {
  return [
    ...user.roles.filter((role) => !role.system).sort(byName),
    ...user.roles.filter((role) => role.system).sort(byName),
  ]
}

/** Whether the backend accepts assigning / revoking the role: custom roles, and Admin for root users */
function canChange(role: Role): boolean {
  return !role.system || (session.isRoot && role.name === 'Admin')
}

/**
 * Whether the role can be revoked from the user. Root users can't revoke Admin from themselves:
 * admin rights only come from the Admin role, so they could not assign it back.
 */
function canRevoke(user: UserInfo, role: Role): boolean {
  return canChange(role) && !(role.system && role.name === 'Admin' && session.isSelf(user.id))
}

/** Roles the user doesn't have yet and that can be assigned */
function assignableRoles(user: UserInfo): Role[] {
  return roles.list.filter((role) => !user.roles.some((assigned) => assigned.id === role.id) && canChange(role))
}

function hasSystemRole(user: UserInfo, name: string): boolean {
  return user.roles.some((role) => role.system && role.name === name)
}

/** Same rules as the backend: not yourself (as before), never root users, admins only by root users */
function canDelete(user: UserInfo): boolean {
  return (
    !session.isSelf(user.id) &&
    !hasSystemRole(user, 'Root') &&
    (!hasSystemRole(user, 'Admin') || session.isRoot)
  )
}

// The targets stay set after closing, so the content doesn't vanish during Bootstrap's closing animation.

// --- Edit ---

const editOpen = ref(false)
const editTarget = ref<UserInfo | null>(null)
const editName = ref('')
const editEmail = ref('')
const saving = ref(false)

function openEdit(user: UserInfo): void {
  editName.value = user.name
  editEmail.value = user.email
  editTarget.value = user
  editOpen.value = true
}

async function saveEdit(user: UserInfo): Promise<void> {
  saving.value = true
  try {
    if (await users.editInfo(user.id, { name: editName.value.trim(), email: editEmail.value.trim() })) {
      editOpen.value = false
    }
  } finally {
    saving.value = false
  }
}

// --- Delete ---

const deleteOpen = ref(false)
const deleteTarget = ref<UserInfo | null>(null)
const deleting = ref(false)

function openDelete(user: UserInfo): void {
  deleteTarget.value = user
  deleteOpen.value = true
}

async function confirmDelete(user: UserInfo): Promise<void> {
  deleting.value = true
  try {
    if (await users.delete(user)) {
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
      <SearchInput v-model="search" placeholder="Search user..." />
    </template>

    <!-- No .table-responsive: the panel body scrolls already -->
    <div>
      <!-- Fixed column widths, so the columns don't jump with the content. Below md each user is a card instead of a
           row (see the styles). -->
      <table class="table table-striped-columns table-bordered mb-0 sbmi-users-table">
        <colgroup>
          <col style="width: 30%">
          <col style="width: 25%">
          <col>
          <!-- Room for verify, edit and delete -->
          <col style="width: 7.75rem">
        </colgroup>
        <thead>
          <tr>
            <th>User</th>
            <th>Email</th>
            <th>Roles</th>
            <th>Actions</th>
          </tr>
        </thead>
        <tbody>
          <tr v-if="shownUsers.length === 0">
            <td colspan="4" class="text-center fw-light">
              <template v-if="users.loading">Loading ...</template>
              <template v-else-if="users.list.length > 0">No users match "{{ search.trim() }}".</template>
              <template v-else>No users found.</template>
            </td>
          </tr>
          <tr v-for="user in shownUsers" :key="user.id">
            <td class="text-break sbmi-user-name">
              {{ user.name }}
              <span v-if="session.isSelf(user.id)" class="badge text-bg-secondary ms-1">You</span>
              <CopyableId :value="user.id" class="fw-light" />
            </td>
            <td class="text-break sbmi-user-email">{{ user.email }}</td>
            <td class="sbmi-user-roles">
              <div class="d-flex flex-wrap align-items-center gap-1">
                <div v-for="role in sortedRoles(user)" :key="role.id" class="btn-group btn-group-sm" role="group">
                  <span class="btn btn-outline-secondary pe-none"><RoleBadge :role="role" /></span>
                  <button
                    v-if="canRevoke(user, role)"
                    type="button"
                    class="btn btn-danger"
                    :title="`Revoke ${role.name}`"
                    :aria-label="`Revoke ${role.name}`"
                    @click="users.revokeRole(user.id, role.id)"
                  >
                    <i class="bi bi-x-circle"></i>
                  </button>
                </div>
                <div class="dropdown">
                  <!-- Fixed positioning: the scrolling panel body would cut off an absolutely positioned menu -->
                  <button
                    type="button"
                    class="btn btn-sm btn-secondary dropdown-toggle"
                    data-bs-toggle="dropdown"
                    data-bs-popper-config='{"strategy":"fixed"}'
                    aria-expanded="false"
                    title="Assign role"
                    aria-label="Assign role"
                  >
                    <i class="bi bi-plus-circle"></i>
                  </button>
                  <ul class="dropdown-menu sbmi-role-menu">
                    <li class="sbmi-role-menu-header">
                      <h6 class="dropdown-header">Assignable roles</h6>
                      <hr class="dropdown-divider">
                    </li>
                    <!-- Only the roles scroll, so the scrollbar starts below the header -->
                    <li class="sbmi-role-menu-list">
                      <ul class="list-unstyled mb-0">
                        <li v-for="role in assignableRoles(user)" :key="role.id">
                          <button type="button" class="dropdown-item" @click="users.assignRole(user.id, role.id)">
                            <RoleBadge :role="role" />
                          </button>
                        </li>
                        <li v-if="assignableRoles(user).length === 0">
                          <span class="dropdown-item-text fw-light">No roles to assign</span>
                        </li>
                      </ul>
                    </li>
                  </ul>
                </div>
              </div>
            </td>
            <td class="text-nowrap sbmi-user-actions">
              <button
                type="button"
                class="btn btn-sm btn-primary me-1"
                title="Edit"
                aria-label="Edit"
                @click="openEdit(user)"
              >
                <i class="bi bi-pencil-square"></i>
              </button>
              <button
                v-if="canDelete(user)"
                type="button"
                class="btn btn-sm btn-danger me-1"
                title="Delete"
                aria-label="Delete"
                @click="openDelete(user)"
              >
                <i class="bi bi-x-circle"></i>
              </button>
              <button
                  v-if="!user.verified"
                  type="button"
                  class="btn btn-sm btn-warning"
                  title="Not verified, click to verify"
                  aria-label="Verify"
                  @click="users.verify(user)"
              >
                <i class="bi bi-person-fill-exclamation"></i>
              </button>
            </td>
          </tr>
        </tbody>
      </table>
    </div>
  </SectionPanel>

  <BsOffcanvas v-model:open="editOpen" title="Edit user">
    <h4>Information</h4>
    <form v-if="editTarget" @submit.prevent="saveEdit(editTarget)">
      <div class="mb-3">
        <label for="userNameInput" class="form-label">Name</label>
        <input id="userNameInput" v-model="editName" type="text" class="form-control" required>
      </div>
      <div class="mb-3">
        <label for="userEmailInput" class="form-label">Email</label>
        <input id="userEmailInput" v-model="editEmail" type="email" class="form-control" required>
      </div>
      <button
        type="submit"
        class="btn btn-primary"
        :disabled="saving || editName.trim() === '' || editEmail.trim() === ''"
      >
        Submit
      </button>
    </form>
  </BsOffcanvas>

  <ConfirmDeleteModal
    v-model:open="deleteOpen"
    :title="`Delete ${deleteTarget?.name ?? ''}`"
    :busy="deleting"
    @confirm="deleteTarget && confirmDelete(deleteTarget)"
  >
    <p class="mb-0">Are you sure you want to delete this user?</p>
    <p class="fw-light">Their API keys are deleted as well. Their sensors are kept, without an owner.</p>
    <template v-if="deleteTarget" #item>
      {{ deleteTarget.name }}
      <br>
      {{ deleteTarget.email }}
      <br>
      {{ deleteTarget.id }}
    </template>
  </ConfirmDeleteModal>
</template>

<style scoped>
/* Column widths come from the <colgroup>, not from the content */
.sbmi-users-table {
  table-layout: fixed;
}

/* Below md the columns would be too narrow: each user is a card, name and actions on top, email and roles below */
@media (max-width: 767.98px) {
  .sbmi-users-table,
  .sbmi-users-table > tbody {
    display: block;
  }

  .sbmi-users-table > colgroup,
  .sbmi-users-table > thead {
    display: none;
  }

  .sbmi-users-table > tbody > tr {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    grid-template-areas:
      'name actions'
      'email email'
      'roles roles';
    gap: 0.25rem 0.5rem;
    margin-bottom: 0.5rem;
    padding: 0.5rem;
    border: var(--bs-border-width) solid var(--bs-border-color);
    border-radius: var(--bs-border-radius);
    background-color: var(--bs-body-bg);
  }

  /* No cell borders, padding and column stripes of .table, the card has its own */
  .sbmi-users-table > tbody > tr > td {
    padding: 0;
    border: 0;
    box-shadow: none;
    background-color: transparent;
  }

  /* "No users found" and the like */
  .sbmi-users-table > tbody > tr > td[colspan] {
    grid-column: 1 / -1;
  }

  .sbmi-user-name {
    grid-area: name;
  }

  .sbmi-user-email {
    grid-area: email;
  }

  .sbmi-user-roles {
    grid-area: roles;
  }

  .sbmi-user-actions {
    grid-area: actions;
  }
}

/* Limited height, so the menu fits above or below the button (Popper flips it). A column: the header keeps its height,
   the role list gets the rest and scrolls. Only while shown, Bootstrap hides the menu with display: none. */
.sbmi-role-menu {
  /* Set to the room next to the button when it opens (dropdownHeight.ts), this is the fallback. dvh: vh includes the
     part covered by the browser's address bar on phones. */
  max-height: 50dvh;
  padding-top: 0;
}

.sbmi-role-menu.show {
  display: flex;
  flex-direction: column;
}

.sbmi-role-menu-list {
  min-height: 0;
  overflow-y: auto;
}

/* Less space than Bootstrap's defaults, the header is only a label */
.sbmi-role-menu-header {
  padding-bottom: 0.25rem;
}

.sbmi-role-menu-header .dropdown-header {
  padding-top: 0.375rem;
  padding-bottom: 0.25rem;
}

.sbmi-role-menu-header .dropdown-divider {
  margin: 0;
}
</style>
