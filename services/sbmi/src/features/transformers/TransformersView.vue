<script setup lang="ts">
import { computed, defineAsyncComponent, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'

import BsOffcanvas from '@/shared/components/BsOffcanvas.vue'
import ConfirmDeleteModal from '@/shared/components/ConfirmDeleteModal.vue'
import CopyableId from '@/shared/components/CopyableId.vue'
import SectionPanel from '@/shared/components/SectionPanel.vue'
import SearchInput from '@/shared/components/SearchInput.vue'
import { formatBackendTimestamp } from '@/shared/utils/date'
import { useSearch } from '@/shared/utils/search'
import { dataTransformers } from '@/state'

import { DEFAULT_INPUT, DEFAULT_SCRIPT, runTransform, SCRIPT_WRAPPER, type TransformResult } from './runTransform'
import type { DataTransformer } from './types'

// Ace is large, it is only loaded when an editor is shown
const CodeEditor = defineAsyncComponent(() => import('@/shared/components/CodeEditor.vue'))

onMounted(() => void dataTransformers.load())

// Matches name and id (other places refer to transformers by id)
const { query: search, results: shownTransformers } = useSearch(
  () => dataTransformers.list,
  (transformer) => [transformer.name, transformer.id],
)

// --- Editor (side panel) ---

const editorOpen = ref(false)
/** Id of the edited data transformer, null when creating a new one. Changes with every save. */
const editId = ref<string | null>(null)
const editName = ref('')
const editScript = ref('')
const exampleInput = ref(DEFAULT_INPUT)
const testResult = ref<TransformResult | null>(null)
const saving = ref(false)

/** From the list, so it shows the new version after saving */
const editVersion = computed(() => dataTransformers.list.find((t) => t.id === editId.value)?.version)
const nameValid = computed(() => editName.value.trim().length >= 3)

function openCreate(): void {
  editId.value = null
  editName.value = ''
  editScript.value = DEFAULT_SCRIPT
  testResult.value = null
  editorOpen.value = true
  // A new transformer has no id yet (editId is already null, so the route watcher keeps the editor open)
  if (routeId.value) {
    showInUrl(null, true)
  }
}

// --- Edit via URL ---
// /transformers/<id> opens that transformer in the editor, so it can be linked and the browser's back button closes
// it. The URL is the source: "Edit" only navigates, the watcher below loads and opens.

const route = useRoute()
const router = useRouter()

const routeId = computed(() => (typeof route.params.id === 'string' ? route.params.id : null))

function showInUrl(id: string | null, replace: boolean): void {
  const target = { name: 'transformers', params: id ? { id } : {} }
  void (replace ? router.replace(target) : router.push(target))
}

function openEdit(transformer: DataTransformer): void {
  showInUrl(transformer.id, false)
}

async function loadIntoEditor(id: string): Promise<void> {
  const loaded = await dataTransformers.get(id)
  // Navigated somewhere else while loading
  if (routeId.value !== id) {
    return
  }
  if (!loaded) {
    // Unknown id (deleted, typo); the error toast is shown by the HttpClient
    showInUrl(null, true)
    return
  }
  editId.value = loaded.id
  editName.value = loaded.name
  editScript.value = loaded.script
  testResult.value = null
  editorOpen.value = true
}

watch(
  routeId,
  (id) => {
    if (id) {
      // Already shown, e.g. after saving (the id changes with every save)
      if (!(editorOpen.value && editId.value === id)) {
        void loadIntoEditor(id)
      }
    } else if (editId.value !== null) {
      // Id removed from the URL (back button): close the editor. Creating a new one has no id in the URL.
      editorOpen.value = false
    }
  },
  { immediate: true },
)

// Closed by the user (X, Escape, click outside) or after deleting: remove the id from the URL
watch(editorOpen, (open) => {
  if (!open && routeId.value) {
    showInUrl(null, true)
  }
})

function test(): void {
  testResult.value = runTransform(editScript.value, exampleInput.value)
}

async function save(): Promise<void> {
  saving.value = true
  try {
    const request = { name: editName.value.trim(), script: editScript.value }
    const newId = editId.value
      ? await dataTransformers.update(editId.value, request)
      : await dataTransformers.create(request)
    if (newId) {
      // Stay in the editor; further saves update this data transformer. The URL follows the new id.
      editId.value = newId
      showInUrl(newId, true)
    }
  } finally {
    saving.value = false
  }
}

// --- Delete ---

// The target stays set after closing, so the content doesn't vanish during Bootstrap's closing animation
const deleteOpen = ref(false)
const deleteTarget = ref<DataTransformer | null>(null)
const deleting = ref(false)

function openDelete(transformer: DataTransformer): void {
  deleteTarget.value = transformer
  deleteOpen.value = true
}

async function confirmDelete(transformer: DataTransformer): Promise<void> {
  deleting.value = true
  try {
    if (await dataTransformers.delete(transformer)) {
      deleteOpen.value = false
      // The deleted one can't be saved anymore
      if (editId.value === transformer.id) {
        editorOpen.value = false
      }
    }
  } finally {
    deleting.value = false
  }
}
</script>

<template>
  <SectionPanel closable>
    <template #actions>
      <SearchInput v-model="search" placeholder="Search transformer..." label="Search transformer by name or id" />
      <button type="button" class="btn btn-sm btn-primary" @click="openCreate">
        <i class="bi bi-plus-square"></i> Create
      </button>
    </template>

    <!-- Below md only name and actions, the id is shown below the name then -->
    <table class="table table-striped-columns table-bordered mb-0 sbmi-transformers-table">
      <thead>
        <tr>
          <th class="sbmi-col-name">Name</th>
          <th class="d-none d-md-table-cell">ID</th>
          <th class="d-none d-md-table-cell sbmi-col-updated">Last update</th>
          <th class="d-none d-md-table-cell sbmi-col-version">Version</th>
          <th class="sbmi-col-actions">Actions</th>
        </tr>
      </thead>
      <tbody>
        <tr v-if="shownTransformers.length === 0">
          <td colspan="5" class="text-center fw-light">
            <template v-if="dataTransformers.loading">Loading ...</template>
            <template v-else-if="dataTransformers.list.length > 0">No transformers match "{{ search.trim() }}".</template>
            <template v-else>No data transformer found</template>
          </td>
        </tr>
        <tr v-for="transformer in shownTransformers" :key="transformer.id">
          <td class="text-break">
            {{ transformer.name }}
            <CopyableId :value="transformer.id" class="d-md-none fw-light" />
          </td>
          <td class="d-none d-md-table-cell"><CopyableId :value="transformer.id" class="fw-light" /></td>
          <td class="d-none d-md-table-cell">
            {{ formatBackendTimestamp(transformer.updated_at ?? transformer.created_at) }}
          </td>
          <td class="d-none d-md-table-cell">{{ transformer.version }}</td>
          <td class="text-nowrap">
            <button
              type="button"
              class="btn btn-sm btn-primary me-1"
              title="Edit"
              aria-label="Edit"
              @click="openEdit(transformer)"
            >
              <i class="bi bi-file-earmark-code"></i>
            </button>
            <button
              type="button"
              class="btn btn-sm btn-danger"
              title="Delete"
              aria-label="Delete"
              @click="openDelete(transformer)"
            >
              <i class="bi bi-x-circle"></i>
            </button>
          </td>
        </tr>
      </tbody>
    </table>
  </SectionPanel>

  <!-- Side panel, so the editor is visible however long the list is -->
  <BsOffcanvas
    v-model:open="editorOpen"
    :title="editId ? 'Edit data transformer' : 'Create data transformer'"
    wide
  >
    <div class="mb-3">
      <label for="transformerNameInput" class="form-label">Name</label>
      <input
        id="transformerNameInput"
        v-model="editName"
        type="text"
        class="form-control"
        aria-describedby="transformerNameHelp"
      >
      <div id="transformerNameHelp" class="form-text">
        At least 3 characters.<template v-if="editVersion !== undefined"> Version: {{ editVersion }}</template>
      </div>
    </div>

    <div class="mb-3">
      <h6>Example input data</h6>
      <!-- Box and editor form one block: no gap, no rounded corners where they meet -->
      <div class="alert alert-secondary mb-0 py-2 rounded-bottom-0" role="alert">
        The <code>data</code> the script receives, as JSON. Only used for testing, not saved.
      </div>
      <CodeEditor v-model="exampleInput" mode="json" :min-lines="5" :max-lines="15" class="rounded-top-0" />
    </div>

    <div class="mb-3">
      <h6>Data transform script</h6>
      <div class="alert alert-secondary mb-0 py-2 rounded-bottom-0" role="alert">
        <div class="d-flex justify-content-between align-items-center">
          <span>transform(data: array of objects) → output: anything JSON can represent</span>
          <button
            type="button"
            class="btn btn-sm"
            data-bs-toggle="collapse"
            data-bs-target="#transformerScriptInfo"
            aria-expanded="false"
            aria-controls="transformerScriptInfo"
            title="How the script is run"
            aria-label="How the script is run"
          >
            <i class="bi bi-info-circle"></i>
          </button>
        </div>
        <div id="transformerScriptInfo" class="collapse">
          <p class="mt-2 mb-1">
            The script is run as the body of a function, with the input as <code>data</code>. The returned value is
            converted to JSON:
          </p>
          <pre class="mb-1">{{ SCRIPT_WRAPPER }}</pre>
          <a href="https://github.com/laverdet/isolated-vm" target="_blank" rel="noopener">Runtime: isolated-vm</a>
        </div>
      </div>
      <CodeEditor v-model="editScript" mode="javascript" :min-lines="12" class="rounded-top-0" />
    </div>

    <h6>Output</h6>
    <div class="alert alert-secondary p-2 mb-3" role="alert">
      <span v-if="!testResult" class="fw-light">Press "Test" to run the script with the example input.</span>
      <pre v-else-if="testResult.ok" class="mb-0">{{ testResult.output }}</pre>
      <span v-else class="text-danger">{{ testResult.error }}</span>
    </div>

    <div class="d-flex gap-1">
      <button type="button" class="btn btn-secondary" @click="test">Test</button>
      <button type="button" class="btn btn-primary" :disabled="saving || !nameValid" @click="save">
        {{ editId ? 'Update' : 'Create' }}
      </button>
    </div>
  </BsOffcanvas>

  <ConfirmDeleteModal
    v-model:open="deleteOpen"
    :title="`Delete ${deleteTarget?.name ?? ''}`"
    :busy="deleting"
    @confirm="deleteTarget && confirmDelete(deleteTarget)"
  >
    <p>Are you sure you want to delete this data transformer?</p>
    <template v-if="deleteTarget" #item>
      {{ deleteTarget.name }}
      <br>
      {{ deleteTarget.id }}
    </template>
  </ConfirmDeleteModal>
</template>

<style scoped>
/* Column widths come from the header cells, not from the content. Not a <colgroup>: hidden cells (below md) don't
   remove its columns. */
.sbmi-transformers-table {
  table-layout: fixed;
}

.sbmi-col-updated {
  width: 12rem;
}

.sbmi-col-version {
  width: 5.5rem;
}

.sbmi-col-actions {
  width: 5.25rem;
}

/* Below md the name takes the room left, from md on the id does */
@media (min-width: 768px) {
  .sbmi-col-name {
    width: 25%;
  }
}
</style>
