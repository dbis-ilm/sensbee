<script setup lang="ts">
import { hasPopoverHint, vHint } from '@/shared/directives/hint'

defineProps<{
  /** Shown as tooltip (popover when tapped on touch screens) and read by screen readers */
  text: string
}>()

/**
 * Inside a <label>, a tap would also activate the labelled field, which takes the focus and closes the popover right
 * away. Only with the popover: on desktop, clicking works as before.
 */
function onClick(event: MouseEvent): void {
  if (event.currentTarget instanceof Element && hasPopoverHint(event.currentTarget)) {
    event.preventDefault()
  }
}
</script>

<template>
  <!-- After a title that needs an explanation: <h6>Columns <HelpIcon text="..." /></h6> -->
  <i
    v-hint="text"
    class="bi bi-info-circle sbmi-help"
    role="img"
    :aria-label="text"
    @click="onClick"
  ></i>
</template>
