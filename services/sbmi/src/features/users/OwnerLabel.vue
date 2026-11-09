<script setup lang="ts">
import { computed, onMounted } from 'vue'

import CopyableId from '@/shared/components/CopyableId.vue'
import { session, users } from '@/state'

// The owner of a sensor or sensor group: "You" for yourself, for admins the name with a link to the user (the users
// list is for admins only, it is loaded when needed), otherwise the id.

const props = defineProps<{
  /** null if the owner was deleted */
  ownerId: string | null | undefined
}>()

onMounted(() => {
  if (session.isAdmin && users.list.length === 0) {
    void users.load()
  }
})

const user = computed(() => users.list.find((other) => other.id === props.ownerId) ?? null)
</script>

<template>
  <span v-if="!ownerId" class="fw-light">System</span>
  <template v-else-if="session.isSelf(ownerId)">You</template>
  <!-- The email is unique and one of the search fields of the users page -->
  <RouterLink
    v-else-if="user"
    :to="{ name: 'users', query: { search: user.email } }"
    class="link-body-emphasis"
    :title="user.email"
  >
    {{ user.name }}
  </RouterLink>
  <CopyableId v-else :value="ownerId" />
</template>
