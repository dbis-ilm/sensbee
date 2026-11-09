<script setup lang="ts">
import { theme } from '@/state'
import type { ThemeMode } from '@/shared/state/ThemeManager'

const options: { mode: ThemeMode; icon: string; label: string }[] = [
  { mode: 'auto', icon: 'bi-gear-fill', label: 'System theme' },
  { mode: 'light', icon: 'bi-brightness-high-fill', label: 'Light theme' },
  { mode: 'dark', icon: 'bi-moon-fill', label: 'Dark theme' },
]
</script>

<template>
  <div class="ms-auto btn-group w-100" role="group" aria-label="Theme switcher">
    <button
      v-for="option in options"
      :key="option.mode"
      type="button"
      class="btn btn-primary"
      :class="{ active: theme.mode === option.mode }"
      :aria-pressed="theme.mode === option.mode"
      :title="option.label"
      @click="theme.setMode(option.mode)"
    >
      <i class="bi" :class="option.icon"></i>
    </button>
  </div>
</template>
