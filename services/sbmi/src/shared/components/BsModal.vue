<script setup lang="ts">
import { Modal } from 'bootstrap'
import { onBeforeUnmount, onMounted, useId, useTemplateRef, watch } from 'vue'

// Bootstrap modal, opened and closed with v-model:open. Bootstrap handles display, animation, Escape and backdrop.

defineProps<{
  title: string
}>()

const open = defineModel<boolean>('open', { required: true })

const titleId = useId()
const element = useTemplateRef<HTMLElement>('element')
let modal: Modal | null = null

onMounted(() => {
  const el = element.value!
  modal = new Modal(el)
  el.addEventListener('shown.bs.modal', () => {
    // Bootstrap focuses the dialog itself, the first form field is more useful
    el.querySelector<HTMLElement>('.modal-body :is(input, select, textarea, .sbmi-select)')?.focus()
  })
  // Closed by Bootstrap (X, Escape, click outside)
  el.addEventListener('hidden.bs.modal', () => (open.value = false))
  if (open.value) {
    modal.show()
  }
})

watch(open, (isOpen) => (isOpen ? modal?.show() : modal?.hide()))

onBeforeUnmount(() => modal?.dispose())
</script>

<template>
  <!-- Teleported: the main area has pointer-events: none -->
  <Teleport to="body">
    <div ref="element" class="modal fade" tabindex="-1" :aria-labelledby="titleId" aria-hidden="true">
      <div class="modal-dialog modal-dialog-centered">
        <div class="modal-content">
          <div class="modal-header">
            <h1 :id="titleId" class="modal-title fs-5">{{ title }}</h1>
            <button type="button" class="btn-close" data-bs-dismiss="modal" aria-label="Close"></button>
          </div>
          <div class="modal-body">
            <slot />
          </div>
        </div>
      </div>
    </div>
  </Teleport>
</template>
