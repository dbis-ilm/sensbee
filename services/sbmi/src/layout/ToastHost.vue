<script setup lang="ts">
import { notify } from '@/state'
import type { ToastVariant } from '@/shared/state/NotifyManager'

const headerClass: Record<ToastVariant, string> = {
  success: 'text-bg-primary bg-primary',
  warning: 'text-bg-warning bg-warning',
  danger: 'text-bg-danger bg-danger',
}
</script>

<template>
  <div class="toast-container position-fixed bottom-0 end-0 p-1" aria-live="polite" aria-atomic="true">
    <div
      v-for="toast in notify.toasts"
      :key="toast.id"
      class="toast show align-items-center mb-2"
      role="alert"
      aria-live="assertive"
      aria-atomic="true"
    >
      <div class="toast-header p-2 pe-3" :class="headerClass[toast.variant]">
        <strong class="me-auto">{{ toast.title }}</strong>
        <button type="button" class="btn-close" aria-label="Close" @click="notify.dismiss(toast.id)"></button>
      </div>
      <div class="toast-body">
        {{ toast.body }}
      </div>
    </div>
  </div>
</template>
