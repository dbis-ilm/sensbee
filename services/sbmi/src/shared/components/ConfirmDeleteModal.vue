<script setup lang="ts">
import BsModal from './BsModal.vue'

// Dialog asking to confirm a deletion. The default slot says what happens, the "item" slot names what is deleted.
// The dialog stays open: the caller closes it after success, so on failure it can be tried again.

defineProps<{
  title: string
  /** While the deletion is running: the button is disabled */
  busy: boolean
  /** Adds a warning that it can't be undone */
  irreversible?: boolean
}>()

const emit = defineEmits<{
  confirm: []
}>()

const open = defineModel<boolean>('open', { required: true })
</script>

<template>
  <BsModal v-model:open="open" :title="title">
    <form @submit.prevent="emit('confirm')">
      <slot />
      <div class="p-3 m-2 text-break">
        <slot name="item" />
      </div>
      <button type="submit" class="btn btn-danger w-100" :disabled="busy">
        <slot name="button">Delete</slot>
      </button>
      <p v-if="irreversible" class="form-text mb-0 mt-2">Warning: This action can't be undone.</p>
    </form>
  </BsModal>
</template>
