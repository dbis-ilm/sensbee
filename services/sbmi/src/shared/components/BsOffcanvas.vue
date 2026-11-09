<script setup lang="ts">
import { Offcanvas } from 'bootstrap'
import { onBeforeUnmount, onMounted, ref, useId, useTemplateRef, watch } from 'vue'

// Bootstrap offcanvas (side panel), opened and closed with v-model:open.
// Bootstrap handles display, animation, Escape and backdrop.
// The content only exists while the panel is open (and during its closing animation), so closed panels cost nothing,
// e.g. the map of the location picker or a code editor. State that must survive closing belongs to the parent.

withDefaults(
  defineProps<{
    title: string
    /** Side the panel comes from */
    placement?: 'start' | 'end'
    /** Half the screen instead of a third on desktop, e.g. for code editors */
    wide?: boolean
  }>(),
  { placement: 'start', wide: false },
)

const open = defineModel<boolean>('open', { required: true })

const titleId = useId()
const element = useTemplateRef<HTMLElement>('element')
let offcanvas: Offcanvas | null = null
/** Whether the content is rendered */
const rendered = ref(open.value)

onMounted(() => {
  const el = element.value!
  offcanvas = new Offcanvas(el)
  el.addEventListener('hidden.bs.offcanvas', () => {
    // Closed by Bootstrap (X, Escape, click outside)
    open.value = false
    // Only now: the content stays visible during the closing animation. Removing it also starts the next opening at
    // the top again.
    rendered.value = false
  })
  if (open.value) {
    offcanvas.show()
  }
})

watch(open, (isOpen) => {
  if (isOpen) {
    rendered.value = true
    offcanvas?.show()
  } else {
    offcanvas?.hide()
  }
})

onBeforeUnmount(() => offcanvas?.dispose())
</script>

<template>
  <!-- Teleported: the main area has pointer-events: none -->
  <Teleport to="body">
    <div
      ref="element"
      class="offcanvas sbmi-offcanvas"
      :class="[`offcanvas-${placement}`, { 'sbmi-offcanvas-wide': wide }]"
      tabindex="-1"
      :aria-labelledby="titleId"
    >
      <div class="offcanvas-header">
        <h5 :id="titleId" class="offcanvas-title">{{ title }}</h5>
        <button type="button" class="btn-close" data-bs-dismiss="offcanvas" aria-label="Close"></button>
      </div>
      <div class="offcanvas-body">
        <slot v-if="rendered" />
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
/* Never narrower than the forms need (e.g. the column rows of the sensor form), but at most the whole screen */
.sbmi-offcanvas {
  min-width: min(38rem, 100vw);
}

.sbmi-offcanvas .offcanvas-body {
  /* Header and body both have padding (1rem each), which leaves a large gap below the title */
  padding-top: 0.5rem;
  /* Room for the scrollbar is always reserved, so the content doesn't get narrower when long content scrolls */
  scrollbar-gutter: stable;
}

/* One third (wide: half) of the screen on desktop */
@media (min-width: 992px) {
  .sbmi-offcanvas {
    width: 33.33%;
  }

  .sbmi-offcanvas-wide {
    width: 50%;
  }
}
</style>
