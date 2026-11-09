<script setup lang="ts">
import ConfirmDeleteModal from '@/shared/components/ConfirmDeleteModal.vue'

import type { CriticalChange } from './columns'

// Dialog asking to confirm column changes that affect stored data (removed columns, lossy type changes) before the
// sensor or sensor group is saved. Confirming allows the type changes to change the stored values (force_conversion).
// Like ConfirmDeleteModal.vue, the caller closes it.

defineProps<{
  changes: readonly CriticalChange[]
  /** While saving: the button is disabled */
  busy: boolean
  /** Number of sensors of an edited group (all of them are affected), null for a sensor */
  memberCount?: number | null
}>()

const emit = defineEmits<{
  confirm: []
}>()

const open = defineModel<boolean>('open', { required: true })
</script>

<template>
  <ConfirmDeleteModal v-model:open="open" title="Confirm column changes" :busy="busy" irreversible @confirm="emit('confirm')">
    <p class="mb-0">
      Saving the changes permanently changes the stored data<template v-if="memberCount != null">
        of all {{ memberCount }} sensor{{ memberCount === 1 ? '' : 's' }} of the group</template>:
    </p>
    <template #item>
      <ul class="mb-0 ps-3">
        <li v-for="change in changes" :key="`${change.kind}/${change.name}`" class="mb-1">
          <template v-if="change.kind === 'deleted'">
            Column <strong>{{ change.name }}</strong> is deleted with all its stored data.
          </template>
          <template v-else>
            Column <strong>{{ change.name }}</strong>
            <span v-if="change.previousName" class="fw-light">(was {{ change.previousName }})</span>
            changes from {{ change.from }} to {{ change.to }}: {{ change.hint }}
          </template>
        </li>
      </ul>
    </template>
    <template #button>Save changes</template>
  </ConfirmDeleteModal>
</template>
