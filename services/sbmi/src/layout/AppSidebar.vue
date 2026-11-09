<script setup lang="ts">
import { Offcanvas } from 'bootstrap'
import { computed, useTemplateRef } from 'vue'
import { useRoute, useRouter } from 'vue-router'

import AppName from '@/shared/components/AppName.vue'
import { type Section, visibleSections } from '@/router'
import { config } from '@/state'

import ThemeSwitcher from './ThemeSwitcher.vue'
import UserMenu from './UserMenu.vue'

// From lg on the sidebar is shown next to the map. Below, it is a drawer (Bootstrap's responsive offcanvas) opened from
// a top bar, so the map and the sections get the whole width of the screen.

const route = useRoute()
const router = useRouter()
const sidebar = useTemplateRef<HTMLElement>('sidebar')

function isActive(section: Section): boolean {
  return route.matched.some((r) => r.name === section.name)
}

/** Title of the open section, for the top bar */
const activeTitle = computed(() => visibleSections.value.find(isActive)?.title ?? 'SensBee')

/** Opens the section, or closes it (back to the map only) if it is already open */
function toggle(section: Section): void {
  void router.push({ name: isActive(section) ? 'home' : section.name })
  // The drawer would cover the section. Does nothing from lg on, the sidebar is no drawer there.
  if (sidebar.value) {
    Offcanvas.getInstance(sidebar.value)?.hide()
  }
}
</script>

<template>
  <!-- Only below lg -->
  <div class="d-flex d-lg-none align-items-center gap-2 px-2 border-bottom bg-body sbmi-top-bar">
    <button
      type="button"
      class="btn btn-link link-body-emphasis px-1"
      data-bs-toggle="offcanvas"
      data-bs-target="#sidebar"
      aria-controls="sidebar"
      title="Menu"
      aria-label="Open menu"
    >
      <i class="bi bi-list fs-3"></i>
    </button>
    <img src="/img/icon-512.png" width="28" height="28" alt="">
    <span class="fs-5 text-truncate">{{ activeTitle }}</span>
  </div>

  <div
    id="sidebar"
    ref="sidebar"
    class="offcanvas-lg offcanvas-start flex-shrink-0 border-end sbmi-sidebar"
    tabindex="-1"
    aria-label="Menu"
  >
    <!-- Bootstrap hides the header from lg on -->
    <div class="offcanvas-header justify-content-end pb-0">
      <button
        type="button"
        class="btn-close"
        data-bs-dismiss="offcanvas"
        data-bs-target="#sidebar"
        aria-label="Close menu"
      ></button>
    </div>

    <!-- The body is a flex row from lg on: a single child, so the content is laid out as in a normal block -->
    <div class="offcanvas-body p-0">
      <div>
        <div class="mx-auto px-2 pt-2 pb-1">
          <div class="mb-1">
            <img src="/img/icon-512.png" width="32" height="32" alt="">
            <AppName class="fs-5 ms-1" />
          </div>
          <span class="fw-light">v{{ config.appVersion }}</span>
        </div>

        <!-- UI Tools -->
        <div class="mx-auto px-2">
          <hr>

          <div class="w-100">
            <ThemeSwitcher />
          </div>
        </div>

        <hr>

        <div class="d-flex align-items-start flex-column p-3">
          <div class="w-100">
            <UserMenu />
            <hr>
          </div>

          <!-- Nav -->
          <div class="w-100">
            <ul class="nav nav-pills flex-column mb-auto">
              <li v-for="section in visibleSections" :key="section.name" class="nav-item m-2">
                <button
                  type="button"
                  class="accordion-button"
                  :class="{ collapsed: !isActive(section) }"
                  :aria-expanded="isActive(section)"
                  :title="section.title"
                  @click="toggle(section)"
                >
                  <i class="bi" :class="section.icon"></i>
                  <span>&nbsp;&nbsp;{{ section.title }}</span>
                </button>
              </li>
            </ul>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
/* Fixed height, the main area takes the rest of the screen (AppLayout.vue) */
.sbmi-top-bar {
  height: var(--sbmi-top-bar-height);
  flex-shrink: 0;
}

/* As a drawer: narrower than Bootstrap's 400px, never the whole phone screen */
.sbmi-sidebar {
  --bs-offcanvas-width: min(20rem, 85vw);
}

/* As a drawer it is outside of the layout's padding: keeps clear of the notch and the home indicator of phones itself
   (0 on other devices). From lg on it is part of the layout. */
@media (max-width: 991.98px) {
  .sbmi-sidebar {
    padding-top: env(safe-area-inset-top);
    padding-bottom: env(safe-area-inset-bottom);
    padding-left: env(safe-area-inset-left);
  }
}
</style>
