<script setup lang="ts">
import CopyableId from '@/shared/components/CopyableId.vue'
import RoleBadge from '@/shared/components/RoleBadge.vue'
import { session } from '@/state'
</script>

<template>
  <div class="dropdown nav-item">
    <button type="button" class="nav-link dropdown-toggle" data-bs-toggle="dropdown" aria-expanded="false">
      <i class="bi" :class="session.isAdmin ? 'bi-person-badge' : 'bi-person-vcard'"></i>
      <span>&nbsp;&nbsp;{{ session.user?.name }}</span>
    </button>

    <!-- In the drawer (below lg) at most as wide as it (see the styles) -->
    <ul class="dropdown-menu sbmi-user-menu">
      <template v-if="session.isUser">
        <li><h6 class="dropdown-header">Email</h6></li>
        <li><span class="dropdown-item-text sbmi-user-email">{{ session.user?.email }}</span></li>

        <li><h6 class="dropdown-header">UUID</h6></li>
        <li v-if="session.userId" class="dropdown-item-text"><CopyableId :value="session.userId" /></li>

        <li><h6 class="dropdown-header">Roles</h6></li>
        <li>
          <span class="dropdown-item-text">
            <RoleBadge v-for="role in session.user?.roles" :key="role.id" :role="role" class="me-1" />
          </span>
        </li>

        <li><hr class="dropdown-divider"></li>
      </template>

      <li class="p-2">
        <button type="button" class="w-100 btn btn-danger" @click="session.logout()">
          <i class="bi bi-box-arrow-right"></i>&nbsp;Logout
        </button>
      </li>
    </ul>
  </div>
</template>

<style scoped>
/* In the drawer (below lg) the menu would be as wide as the UUID and the email and overflow it: at most the width of
   the dropdown (the drawer minus its padding). Long emails and role names break, the UUID is cut off with "…".
   From lg on unchanged. */
@media (max-width: 991.98px) {
  .sbmi-user-menu {
    max-width: 100%;
  }

  .sbmi-user-email {
    overflow-wrap: anywhere;
  }

  .sbmi-user-menu :deep(.badge) {
    white-space: normal;
  }
}
</style>
