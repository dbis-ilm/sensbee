<script setup lang="ts">
import { onBeforeUnmount, onMounted, useTemplateRef, watch } from 'vue'
import { useRouter } from 'vue-router'

import type { MapMarker } from '@/shared/MapController'
import { map, sensors } from '@/state'

// Only provides the element, the map itself is handled by the MapController
const container = useTemplateRef<HTMLDivElement>('container')
const router = useRouter()

onMounted(() => {
  if (container.value) {
    map.mount(container.value)
  }
  // Opens the sensor info, also from other sections
  map.onMarkerClick((id) => void router.push({ name: 'sensors', params: { id } }))
  // The markers are shown whatever section is open, so the sensors are needed right away
  void sensors.load()
})

onBeforeUnmount(() => map.unmount())

// One marker per sensor with a position, updated whenever the list is (re)loaded
watch(
  () => sensors.list,
  (list) => {
    const markers: MapMarker[] = []
    for (const sensor of list) {
      if (sensor.latitude !== null && sensor.longitude !== null) {
        markers.push({ id: sensor.id, name: sensor.name, position: [sensor.latitude, sensor.longitude] })
      }
    }
    map.setMarkers(markers)
  },
  { immediate: true },
)
</script>

<template>
  <div ref="container"></div>
</template>
