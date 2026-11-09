<script setup lang="ts">
import ace, { type Ace } from 'ace-builds'
import 'ace-builds/src-noconflict/mode-javascript'
import 'ace-builds/src-noconflict/mode-json'
import 'ace-builds/src-noconflict/theme-monokai'
import jsonWorkerUrl from 'ace-builds/src-noconflict/worker-json?url'
import javascriptWorkerUrl from 'ace-builds/src-noconflict/worker-javascript?url'
import { onBeforeUnmount, onMounted, useTemplateRef, watch } from 'vue'

// Ace code editor (as in the old SBMI) with v-model. The workers mark syntax errors; Vite serves them as files.
ace.config.setModuleUrl('ace/mode/javascript_worker', javascriptWorkerUrl)
ace.config.setModuleUrl('ace/mode/json_worker', jsonWorkerUrl)

const props = withDefaults(
  defineProps<{
    mode: 'javascript' | 'json'
    /** The editor grows with its content between these line counts, then scrolls. Until its height is dragged. */
    minLines?: number
    maxLines?: number
  }>(),
  { minLines: 8, maxLines: 30 },
)

/** Smallest height when dragging */
const MIN_DRAG_LINES = 3

const value = defineModel<string>({ required: true })

const container = useTemplateRef<HTMLElement>('container')
// Plain field, not reactive: Vue's proxy would break Ace
let editor: Ace.Editor | null = null

onMounted(() => {
  editor = ace.edit(container.value!, {
    mode: `ace/mode/${props.mode}`,
    theme: 'ace/theme/monokai',
    value: value.value,
    minLines: props.minLines,
    maxLines: props.maxLines,
    fontSize: 14,
    tabSize: 2,
    useSoftTabs: true,
    showPrintMargin: false,
  })
  // Ace places the cursor at the end after setting the value
  editor.clearSelection()
  editor.session.on('change', () => {
    value.value = editor!.getValue()
  })
})

// Changes from outside (e.g. another transformer loaded into the form)
watch(value, (newValue) => {
  if (editor && newValue !== editor.getValue()) {
    editor.setValue(newValue, -1)
  }
})

onBeforeUnmount(() => {
  editor?.destroy()
  editor = null
})

// --- Height: drag the bar below the editor (mouse and touch). Not CSS resize: Ace sets the height itself, and iOS
// Safari has no resize handle. ---

let drag: { pointerId: number; y: number; height: number } | null = null

function onDragStart(event: PointerEvent): void {
  if (!editor || !container.value) {
    return
  }
  drag = { pointerId: event.pointerId, y: event.clientY, height: container.value.offsetHeight }
  // Keeps the pointer events coming while the pointer is outside of the bar
  ;(event.currentTarget as HTMLElement).setPointerCapture(event.pointerId)
}

function onDragMove(event: PointerEvent): void {
  if (!editor || !drag || event.pointerId !== drag.pointerId) {
    return
  }
  const height = drag.height + event.clientY - drag.y
  const lines = Math.max(MIN_DRAG_LINES, Math.round(height / editor.renderer.lineHeight))
  // A fixed height from now on: the editor no longer grows with its content, it scrolls
  editor.setOptions({ minLines: lines, maxLines: lines })
}

function onDragEnd(event: PointerEvent): void {
  if (drag?.pointerId === event.pointerId) {
    drag = null
  }
}
</script>

<template>
  <!-- Border on a wrapper: Ace sets the height of its container to fit the lines, a border on it would cut off the
       last line (box-sizing: border-box) -->
  <div class="border rounded overflow-hidden">
    <div ref="container"></div>
    <div
      class="sbmi-code-resize"
      role="separator"
      aria-orientation="horizontal"
      title="Drag to change the height"
      @pointerdown="onDragStart"
      @pointermove="onDragMove"
      @pointerup="onDragEnd"
      @pointercancel="onDragEnd"
    ></div>
  </div>
</template>

<style scoped>
/* Bar with a grip in the middle */
.sbmi-code-resize {
  position: relative;
  height: 0.75rem;
  background-color: var(--bs-tertiary-bg);
  border-top: var(--bs-border-width) solid var(--bs-border-color);
  cursor: ns-resize;
  /* Dragging changes the height instead of scrolling the page */
  touch-action: none;
}

.sbmi-code-resize::after {
  content: '';
  position: absolute;
  top: 50%;
  left: 50%;
  width: 2rem;
  height: 3px;
  border-top: 1px solid var(--bs-secondary-color);
  border-bottom: 1px solid var(--bs-secondary-color);
  transform: translate(-50%, -50%);
}

/* Larger to hit on touch screens (no mouse) */
@media (pointer: coarse) {
  .sbmi-code-resize {
    height: 1.25rem;
  }
}
</style>
