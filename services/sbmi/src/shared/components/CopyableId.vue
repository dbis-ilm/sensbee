<script setup lang="ts">
withDefaults(
  defineProps<{
    value: string
    /** What is copied, for the button's tooltip ("Copy id") */
    label?: string
  }>(),
  { label: 'id' },
)

async function copy(text: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text)
  } catch {
    // Only available in secure contexts (https, localhost)
  }
}
</script>

<template>
  <!-- An id or key in monospace, with a button to copy it. Never wraps: cut off with "…" if there is not enough room,
       the full value is shown as tooltip and the button stays visible. -->
  <!-- min-width 0: lets it shrink in a flex row, so the value can be cut off -->
  <span class="d-flex align-items-center gap-1" style="min-width: 0">
    <span class="small font-monospace text-truncate" :title="value">{{ value }}</span>
    <button
      type="button"
      class="btn btn-sm btn-link link-body-emphasis py-0 px-1 flex-shrink-0 sbmi-copy-button"
      :title="`Copy ${label}`"
      :aria-label="`Copy ${label}`"
      @click="copy(value)"
    >
      <i class="bi bi-copy"></i>
    </button>
  </span>
</template>

<style scoped>
/* Touch screens (no mouse): larger to hit, the negative margin keeps the line as high as before. !important: py-0 /
   px-1 are. */
@media (pointer: coarse) {
  .sbmi-copy-button {
    margin-top: -0.375rem;
    margin-bottom: -0.375rem;
    padding: 0.375rem 0.625rem !important;
  }
}
</style>
