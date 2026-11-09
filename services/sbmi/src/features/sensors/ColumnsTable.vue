<script setup lang="ts">
import type { SensorColumn } from './types'

// The columns of a sensor or sensor group, read-only

defineProps<{
  columns: readonly SensorColumn[]
}>()
</script>

<template>
  <!-- Below sm each column is a block of its own: the name, then the other values with their header as label (see the
       styles). The labels are data-label, so they match the headers. -->
  <table class="table table-sm table-bordered mb-0 sbmi-columns-table">
    <thead>
      <tr>
        <th>Name</th>
        <th>Type</th>
        <th>Unit</th>
        <th>Ingest</th>
      </tr>
    </thead>
    <tbody>
      <tr v-for="column in columns" :key="column.name">
        <td class="text-break sbmi-column-name">{{ column.name }}</td>
        <td data-label="Type">{{ column.val_type }}</td>
        <td class="text-break" data-label="Unit">{{ column.val_unit }}</td>
        <td data-label="Ingest">{{ column.val_ingest }}</td>
      </tr>
    </tbody>
  </table>
</template>

<style scoped>
/* Below sm the type, unit and ingest columns would leave the name only a few characters */
@media (max-width: 575.98px) {
  .sbmi-columns-table {
    display: block;
    border: var(--bs-border-width) solid var(--bs-border-color);
    border-radius: var(--bs-border-radius);
  }

  .sbmi-columns-table > thead {
    display: none;
  }

  .sbmi-columns-table > tbody {
    display: block;
    border: 0;
  }

  .sbmi-columns-table > tbody > tr {
    display: block;
    padding: 0.25rem 0.5rem;
    border: 0;
  }

  .sbmi-columns-table > tbody > tr + tr {
    border-top: var(--bs-border-width) solid var(--bs-border-color);
  }

  /* Label (the header) and value side by side. Fixed label width (room for "Ingest"), so the values line up. */
  .sbmi-columns-table > tbody > tr > td {
    display: grid;
    grid-template-columns: 3.5rem minmax(0, 1fr);
    column-gap: 0.5rem;
    padding: 0;
    border: 0;
    background-color: transparent;
  }

  .sbmi-columns-table > tbody > tr > td::before {
    content: attr(data-label);
    font-weight: 300;
  }

  /* The name has no label, it heads the block */
  .sbmi-columns-table > tbody > tr > td.sbmi-column-name {
    display: block;
    font-weight: 600;
  }
}
</style>
