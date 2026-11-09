<script setup lang="ts">
defineProps<{
  // Only what is shown, so it works for any role-like object (Role lives in features/users/types.ts)
  role: { id: string; name: string }
}>()
</script>

<template>
  <span class="badge text-bg-primary" :data-role-id="role.id">{{ role.name }}</span>
</template>
