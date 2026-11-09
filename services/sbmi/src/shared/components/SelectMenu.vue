<script lang="ts">
/** An entry of SelectMenu */
export interface SelectOption<V> {
  value: V
  label: string
  /** Tooltip of the entry, also shown on the closed select while it is chosen */
  title?: string
  /** Entries with the same group follow each other, the group name is shown above them (like <optgroup>) */
  group?: string
}
</script>

<script setup lang="ts" generic="T">
import { computed, onBeforeUnmount, onMounted, useTemplateRef } from 'vue'

// Replacement for a native <select>: closed it looks like one (Bootstrap's .form-select), the open list is a Bootstrap
// dropdown menu. Native lists are drawn by the browser (Firefox on Windows: translucent and blurred), this one has
// the theme's colours like every other menu.
//
//   <SelectMenu v-model="storage" :options="STORAGE_OPTIONS" aria-label="Storage" />
//
// Attributes (id, class, aria-label, title, disabled) go to the button, so a <label for> and the classes of a select
// (form-select-sm, w-auto) work. Button and menu are siblings without a wrapper, so it also works inside an
// .input-group (rounded corners like a select there).

defineOptions({ inheritAttrs: false })

const props = defineProps<{
  options: readonly SelectOption<T>[]
  /** Shown while no entry is chosen, e.g. if there are none */
  placeholder?: string
}>()

const value = defineModel<T>({ required: true })

const button = useTemplateRef('button')

const selected = computed(() => props.options.find((option) => option.value === value.value))

function select(option: SelectOption<T>): void {
  value.value = option.value
  // The clicked entry is hidden with the menu, focus goes back to where it was before opening
  button.value?.focus()
}

/** Whether the group name has to be shown above this entry */
function startsGroup(index: number): boolean {
  const group = props.options[index]!.group
  return group !== undefined && props.options[index - 1]?.group !== group
}

// At least as wide as the closed select, like a native list
function onShow(): void {
  const menu = button.value?.nextElementSibling as HTMLElement | null
  if (button.value && menu) {
    menu.style.minWidth = `${button.value.offsetWidth}px`
  }
}

// The chosen entry is visible when opening a long list
function onShown(): void {
  const menu = button.value?.nextElementSibling as HTMLElement | null
  menu?.querySelector('.active')?.scrollIntoView({ block: 'nearest' })
}

// Bootstrap's events have dots in their names, which Vue's template syntax reads as modifiers
onMounted(() => {
  button.value?.addEventListener('show.bs.dropdown', onShow)
  button.value?.addEventListener('shown.bs.dropdown', onShown)
})
onBeforeUnmount(() => {
  button.value?.removeEventListener('show.bs.dropdown', onShow)
  button.value?.removeEventListener('shown.bs.dropdown', onShown)
})
</script>

<template>
  <!-- dropdown-toggle: Bootstrap's input group rounds the corners of a toggle followed by its menu like the last
       element. Its caret is hidden, .form-select has its own arrow. Fixed positioning: the scrolling panel bodies
       would cut off an absolutely positioned menu. -->
  <button
    ref="button"
    type="button"
    class="form-select dropdown-toggle sbmi-select"
    data-bs-toggle="dropdown"
    data-bs-popper-config='{"strategy":"fixed"}'
    aria-expanded="false"
    :title="selected?.title"
    v-bind="$attrs"
  >
    <!-- All labels on top of each other, only the chosen one visible: as wide as the widest entry, like a native
         select, so the width doesn't change with the choice (w-auto) -->
    <span class="sbmi-select-labels">
      <span
        v-for="option in options"
        :key="String(option.value)"
        :class="{ invisible: option !== selected }"
        :aria-hidden="option !== selected"
      >
        {{ option.label }}
      </span>
      <span :class="{ invisible: selected !== undefined }" :aria-hidden="selected !== undefined">
        <!-- Non-breaking space without placeholder: keeps the height of a line -->
        {{ placeholder ?? ' ' }}
      </span>
    </span>
  </button>
  <ul class="dropdown-menu sbmi-select-menu">
    <template v-for="(option, index) in options" :key="String(option.value)">
      <li v-if="startsGroup(index)"><h6 class="dropdown-header">{{ option.group }}</h6></li>
      <li>
        <button
          type="button"
          class="dropdown-item"
          :class="{ active: option === selected }"
          :title="option.title"
          :aria-current="option === selected"
          @click="select(option)"
        >
          <!-- Label right after the icon: a line break would add a space -->
          <i class="bi bi-check2 sbmi-select-check" :class="{ invisible: option !== selected }"></i>{{ option.label }}
        </button>
      </li>
    </template>
  </ul>
</template>

<style scoped>
/* A button with the look of .form-select: text on the left, Bootstrap's toggle caret hidden (the select arrow is the
   background image of .form-select) */
.sbmi-select {
  text-align: start;
}

.sbmi-select::after {
  display: none;
}

/* Long labels end with "..." like in a native select. minmax(0, 1fr): may get narrower than the label. */
.sbmi-select-labels {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
}

.sbmi-select-labels > * {
  grid-area: 1 / 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

/* Like the "Assign role" menu: fits above or below the select (Popper flips it), long lists scroll */
.sbmi-select-menu {
  /* Set to the room next to the select when it opens (dropdownHeight.ts), this is the fallback. dvh: vh includes the
     part covered by the browser's address bar on phones. */
  max-height: 50dvh;
  max-width: 90vw;
  overflow-y: auto;
}

/* The chosen entry is marked with the check, not with Bootstrap's coloured background of .active */
.sbmi-select-menu .dropdown-item.active:not(:hover, :focus) {
  color: var(--bs-dropdown-link-color);
  background-color: transparent;
}

.sbmi-select-menu .dropdown-item.active:is(:hover, :focus) {
  color: var(--bs-dropdown-link-hover-color);
  background-color: var(--bs-dropdown-link-hover-bg);
}

.sbmi-select-check {
  margin-right: 0.375rem;
}
</style>
