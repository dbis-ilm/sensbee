<script setup lang="ts">
import { Collapse } from 'bootstrap'
import { computed, onBeforeUnmount, ref, useTemplateRef, watch } from 'vue'
import { useRoute } from 'vue-router'

import LiveEventsPanel from '@/features/liveEvents/LiveEventsPanel.vue'
import { SECTIONS } from '@/router'
import { liveEvents } from '@/state'

import MapView from './MapView.vue'

import AppSidebar from './AppSidebar.vue'

// The live events panel is shown above the sections while sensors are chosen for it. Its height is passed on to the
// sections (--sbmi-live-events-height, see SectionPanel.vue), so together they fit on one screen and only the panels
// scroll. The panel limits its own height (LiveEventsPanel.vue), so the sections keep most of the screen.
const liveEventsBox = useTemplateRef<HTMLElement>('liveEventsBox')
const liveEventsHeight = ref(0)
const resizeObserver = new ResizeObserver(() => {
  liveEventsHeight.value = liveEventsBox.value?.offsetHeight ?? 0
})
watch(liveEventsBox, (box, previous) => {
  if (previous) {
    resizeObserver.unobserve(previous)
  }
  if (box) {
    resizeObserver.observe(box)
  } else {
    liveEventsHeight.value = 0
  }
})
onBeforeUnmount(() => {
  resizeObserver.disconnect()
  // Left for the login page (session expired): the next user starts without them
  liveEvents.clear()
})

const route = useRoute()

/**
 * Whether the open section covers the middle of the map: every section except the sensor list on its own, which leaves
 * the map usable next to it. The map gets no mouse events then, so scrolling next to the panels scrolls the content
 * instead of zooming the map behind it.
 */
const coversMap = computed(() => route.name !== 'home' && !(route.name === 'sensors' && !route.params.id))

// Opening / closing / switching sections works like the accordion of the old SBMI: Bootstrap's collapse animation,
// the old section shrinks while the new one grows, placed in sidebar order (above or below the old one).
// Vue's <Transition> only tells when a section appears or disappears.

/** Position in the sidebar, the home view (no section) comes first */
function sectionOrder(name: unknown): number {
  return SECTIONS.findIndex((section) => section.name === name)
}

function onEnter(el: Element, done: () => void): void {
  el.classList.add('collapse')
  el.addEventListener('shown.bs.collapse', done, { once: true })
  Collapse.getOrCreateInstance(el, { toggle: false }).show()
}

function onLeave(el: Element, done: () => void): void {
  // A section shown without animation (page load) has no collapse state yet
  el.classList.add('collapse', 'show')
  // Bootstrap ignores hide() while the section is still opening (fast clicking), then hidden.bs.collapse never
  // fires. The timeout removes the section anyway, a bit after the animation.
  let finished = false
  const finish = (): void => {
    if (!finished) {
      finished = true
      done()
    }
  }
  el.addEventListener('hidden.bs.collapse', finish, { once: true })
  window.setTimeout(finish, 600)
  Collapse.getOrCreateInstance(el, { toggle: false }).hide()
}
</script>

<template>
  <!-- Below lg the top bar above the main area, from lg on the sidebar next to it (AppSidebar.vue) -->
  <div class="d-flex flex-column flex-lg-row sbmi-shell">
    <AppSidebar />

    <main
      class="flex-grow-1 bg-body-tertiary sbmi-main"
      :style="{ '--sbmi-live-events-height': `${liveEventsHeight}px` }"
    >
      <!-- Map in the background, stays mounted while switching sections -->
      <MapView class="sbmi-map" />
      <!-- Dims the map while a section covers it, it can't be used then -->
      <div class="sbmi-map-dim" :class="{ 'sbmi-map-dim-shown': coversMap }"></div>

      <!-- The open section is shown on top of the map -->
      <div class="sbmi-content me-1 p-2" :class="{ 'sbmi-covers-map': coversMap }">
        <!-- Above all sections (their order starts at -1, the home view) -->
        <div v-if="liveEvents.sensorIds.length > 0" ref="liveEventsBox" class="sbmi-section" style="order: -2">
          <LiveEventsPanel />
        </div>
        <RouterView v-slot="{ Component, route }">
          <Transition :css="false" @enter="onEnter" @leave="onLeave">
            <!-- Views can have several root nodes (panel + dialogs), the transition needs one element -->
            <div :key="String(route.name)" class="sbmi-section" :style="{ order: sectionOrder(route.name) }">
              <component :is="Component" />
            </div>
          </Transition>
        </RouterView>
      </div>
    </main>
  </div>
</template>

<style scoped>
/*
 * Fixed layout: the main area fills the rest of the screen (below the top bar, if shown) and never scrolls, the map
 * never moves.
 * Sections scroll inside their panel instead (SectionPanel.vue).
 * Clicks go through to the map, except on elements that set pointer-events themselves (section panels), and except
 * while a section covers the map (.sbmi-covers-map).
 */

/* Below lg the top bar takes some of the screen (AppSidebar.vue).
   Keeps clear of the notch and the home indicator of phones (viewport-fit=cover in index.html), 0 on other devices. */
.sbmi-shell {
  --sbmi-top-bar-height: 3.5rem;
  padding: env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom) env(safe-area-inset-left);
}

@media (min-width: 992px) {
  .sbmi-shell {
    --sbmi-top-bar-height: 0px;
  }
}

.sbmi-main {
  /* dvh: on phones, vh includes the part covered by the browser's address bar, which would cut off the panels.
     Also used by the panels to limit their height (SectionPanel.vue). */
  --sbmi-main-height: calc(
    100dvh - var(--sbmi-top-bar-height) - env(safe-area-inset-top) - env(safe-area-inset-bottom)
  );
  position: relative;
  height: var(--sbmi-main-height);
  /* Lets it shrink next to the sidebar, its content is wider than the screen (e.g. the map) */
  min-width: 0;
  overflow: hidden;
  pointer-events: none;
}

.sbmi-map {
  position: absolute;
  inset: 0;
  z-index: 0;
  pointer-events: all;
}

/* Between map and content (in that order, no z-index needed). Only a hint: the content takes the mouse events. */
.sbmi-map-dim {
  position: absolute;
  inset: 0;
  background-color: rgba(var(--bs-black-rgb), 0.15);
  opacity: 0;
  transition: opacity 0.3s;
}

.sbmi-map-dim-shown {
  opacity: 1;
}

@media (prefers-reduced-motion: reduce) {
  .sbmi-map-dim {
    transition: none;
  }
}

/* Column, so the sections' "order" puts the entering one above or below the leaving one, like the old accordion */
.sbmi-content {
  position: absolute;
  inset: 0;
  display: flex;
  flex-direction: column;
}

/* The whole content area takes the mouse events, also between and next to the panels */
.sbmi-covers-map {
  pointer-events: auto;
}

/* Keeps the panel margins inside, so the height measured for the animation matches the final height. Never shrunk: the
   panels limit their height themselves. */
.sbmi-section {
  display: flow-root;
  flex-shrink: 0;
}
</style>
