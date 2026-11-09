<script setup lang="ts">
// Search field with a reset button (Escape resets too, a second Escape leaves the field). The filtering is done by useSearch() in shared/utils/search.ts.

withDefaults(
  defineProps<{
    placeholder?: string
    /** For screen readers, defaults to the placeholder */
    label?: string
  }>(),
  { placeholder: 'Search...' },
)

const query = defineModel<string>({ required: true })

/** The first Escape clears the search, the next one leaves the field */
function onEscape(event: KeyboardEvent): void {
  if (query.value !== '') {
    query.value = ''
  } else {
    const input = event.currentTarget as HTMLInputElement
    input.blur()
  }
}
</script>

<template>
  <div class="input-group input-group-sm sbmi-search">
    <input
      v-model="query"
      type="text"
      class="form-control"
      :placeholder="placeholder"
      :aria-label="label ?? placeholder"
      @keydown.esc="onEscape"
    >
    <button
      type="button"
      class="btn btn-danger"
      title="Reset search"
      aria-label="Reset search"
      :disabled="query === ''"
      @click="query = ''"
    >
      <i class="bi bi-x-circle"></i>
    </button>
  </div>
</template>

<style scoped>
/* input-group is 100% wide by default. Narrower on phones, e.g. in a section header (SectionPanel.vue). */
.sbmi-search {
  width: 18rem;
  max-width: 100%;
  /* Otherwise it doesn't shrink below the default width of the input (about 20 characters) and overflows */
  min-width: 0;
}

/* Focus ring around the whole group instead of the input: the input's own ring ends at the reset button */
.sbmi-search:focus-within {
  border-radius: var(--bs-border-radius);
  box-shadow: 0 0 0 var(--bs-focus-ring-width) var(--bs-focus-ring-color);
}

.sbmi-search .form-control:focus {
  box-shadow: none;
}
</style>
