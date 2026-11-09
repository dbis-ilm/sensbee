<script setup lang="ts">
import { computed } from 'vue'
import { useRoute, useRouter } from 'vue-router'

// Frame of a section shown on top of the map: title and icon from the route, buttons in the header.
// At most one screen high: the header stays, the content scrolls inside the panel.

const props = defineProps<{
  /** Instead of the route's title, e.g. for a panel showing one item of the section */
  title?: string
  /** Bootstrap icon class, instead of the route's icon */
  icon?: string
  /** Close button after the actions that closes the section (back to the map only), like the sidebar does */
  closable?: boolean
}>()

const router = useRouter()

// Read once: while a section is closing, the route already belongs to the next section, so a reactive read would
// show the wrong title during the animation
const meta = useRoute().meta
const shownTitle = computed(() => props.title ?? meta.title)
const shownIcon = computed(() => props.icon ?? meta.icon)
</script>

<template>
  <div class="m-2 p-2 border rounded bg-body-tertiary sbmi-panel">
    <!-- The space below is outside the scrolling body, so scrolled content keeps a distance to the header -->
    <!-- Below md the actions get a line of their own (right aligned) if they don't fit next to the title. The search
         fields in them shrink then (SearchInput.vue). -->
    <div class="d-flex flex-wrap flex-md-nowrap justify-content-between align-items-center gap-2 mb-3">
      <h4 class="mb-0 text-break"><i class="bi" :class="shownIcon"></i>&nbsp;{{ shownTitle }}</h4>
      <div class="d-flex flex-grow-1 justify-content-end align-items-center gap-1 sbmi-panel-actions">
        <slot name="actions" />
        <button
          v-if="closable"
          type="button"
          class="btn btn-sm btn-secondary"
          title="Close"
          aria-label="Close"
          @click="router.push({ name: 'home' })"
        >
          <i class="bi bi-x-lg"></i>
        </button>
      </div>
    </div>

    <div class="sbmi-panel-body">
      <slot />
    </div>
  </div>
</template>

<style scoped>
.sbmi-panel {
  /* The main area lets clicks through to the map, panels take them */
  pointer-events: visible;
  display: flex;
  flex-direction: column;
  /* The main area (AppLayout.vue) minus the spacing around the panel (p-2 of .sbmi-content in AppLayout.vue and m-2
     above) and the live events panel above the sections, if shown */
  max-height: calc(var(--sbmi-main-height, 100dvh) - 2.5rem - var(--sbmi-live-events-height, 0px));
}

/* Without it, the actions are never narrower than the full width of their content (18rem for a search field, see
   SearchInput.vue), so the search fields can't shrink and the header overflows the panel */
.sbmi-panel-actions {
  min-width: 0;
}

/* Only the search fields shrink when the header gets narrow, buttons would wrap their label onto two lines */
.sbmi-panel-actions :deep(.btn) {
  flex-shrink: 0;
  white-space: nowrap;
}

.sbmi-panel-body {
  /* Allows the body to shrink below its content height and scroll instead */
  min-height: 0;
  overflow-y: auto;
  /* Room for the scrollbar: reserved for classic scrollbars, padding for overlay scrollbars (Windows 11, macOS) */
  scrollbar-gutter: stable;
  padding-right: 0.5rem;
}

/* Column names stay visible while scrolling a table */
.sbmi-panel-body :deep(thead th) {
  position: sticky;
  top: 0;
  z-index: 1;
}
</style>
