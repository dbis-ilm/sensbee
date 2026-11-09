<script setup lang="ts">
import { map as createMap, marker as createMarker, type LatLng, type Map as LeafletMap, type Marker } from 'leaflet'
import { onBeforeUnmount, onMounted, useTemplateRef, watch } from 'vue'

import { osmTileLayer, type MapSettings } from '@/shared/MapController'
import { roundCoordinate } from '@/shared/utils/coordinates'

// Latitude / longitude inputs with a small map. Clicking the map or dragging the marker sets the inputs, typed
// coordinates move the marker.

const props = withDefaults(
  defineProps<{
    /** Start position and zoom levels */
    settings: MapSettings
    /** Otherwise both coordinates may be empty, but not only one of them */
    required?: boolean
  }>(),
  { required: false },
)

/** Empty string while not set (the inputs are bound with v-model.number) */
const lat = defineModel<number | ''>('lat', { required: true })
const lng = defineModel<number | ''>('lng', { required: true })

const container = useTemplateRef<HTMLDivElement>('container')
// Leaflet objects are kept out of Vue's reactivity (see MapController)
let map: LeafletMap | null = null
let marker: Marker | null = null
let resizeObserver: ResizeObserver | null = null

/** Both coordinates set and in range, otherwise null */
function position(): [number, number] | null {
  const la = lat.value
  const ln = lng.value
  if (typeof la !== 'number' || typeof ln !== 'number' || Math.abs(la) > 90 || Math.abs(ln) > 180) {
    return null
  }
  return [la, ln]
}

function setFromMap(latLng: LatLng): void {
  // The map repeats horizontally, wrap() brings the longitude back into -180..180
  const { lat: la, lng: ln } = latLng.wrap()
  lat.value = roundCoordinate(la)
  lng.value = roundCoordinate(ln)
}

function showPosition(): void {
  if (!map) {
    return
  }
  const pos = position()
  if (!pos) {
    marker?.remove()
    marker = null
    return
  }
  if (marker) {
    marker.setLatLng(pos)
  } else {
    const newMarker = createMarker(pos, { draggable: true }).addTo(map)
    newMarker.on('dragend', () => setFromMap(newMarker.getLatLng()))
    marker = newMarker
  }
  // Typed coordinates outside the visible area: follow them
  if (!map.getBounds().contains(pos)) {
    map.panTo(pos)
  }
}

watch([lat, lng], showPosition)

function centerOnMarker(): void {
  const pos = position()
  if (pos) {
    map?.setView(pos, props.settings.sensorZoom)
  }
}

function clear(): void {
  lat.value = ''
  lng.value = ''
}

function resetView(): void {
  map?.setView(props.settings.startPos, props.settings.startZoom)
}

/** Centers on the marker, or shows the start position without one. E.g. after the coordinates were filled in. */
function showLocation(): void {
  if (position()) {
    centerOnMarker()
  } else {
    resetView()
  }
}

defineExpose({ showLocation })

onMounted(() => {
  const el = container.value!
  map = createMap(el)
  osmTileLayer().addTo(map)
  map.on('click', (event) => setFromMap(event.latlng))
  resetView()
  showPosition()

  // Inside a closed side panel or dialog the map has no size yet. Leaflet only measures on window resizes, so
  // tell it about every size change of its element (e.g. when the panel opens).
  resizeObserver = new ResizeObserver(() => map?.invalidateSize())
  resizeObserver.observe(el)
})

onBeforeUnmount(() => {
  resizeObserver?.disconnect()
  map?.remove()
  map = null
  marker = null
})
</script>

<template>
  <div role="group" aria-label="Location">
    <div class="input-group mb-1">
      <input
        v-model.number="lat"
        type="number"
        class="form-control sbmi-coordinate"
        placeholder="Latitude"
        aria-label="Latitude"
        min="-90"
        max="90"
        step="any"
        :required="required || lng !== ''"
      >
      <input
        v-model.number="lng"
        type="number"
        class="form-control sbmi-coordinate"
        placeholder="Longitude"
        aria-label="Longitude"
        min="-180"
        max="180"
        step="any"
        :required="required || lat !== ''"
      >
      <button
        type="button"
        class="btn btn-primary"
        title="Center on marker"
        aria-label="Center on marker"
        :disabled="!position()"
        @click="centerOnMarker"
      >
        <i class="bi bi-geo-alt-fill"></i>
      </button>
      <button type="button" class="btn btn-primary" title="Reset view" aria-label="Reset view" @click="resetView">
        <i class="bi bi-house-fill"></i>
      </button>
      <button
        v-if="!required"
        type="button"
        class="btn btn-outline-danger"
        title="Remove location"
        aria-label="Remove location"
        :disabled="lat === '' && lng === ''"
        @click="clear"
      >
        <i class="bi bi-x-circle"></i>
      </button>
    </div>
    <div ref="container" class="border rounded sbmi-location-map"></div>
  </div>
</template>

<style scoped>
.sbmi-location-map {
  height: 300px;
}

/* No up/down buttons: they change the value by a whole degree (about 111 km) */
.sbmi-coordinate {
  appearance: textfield;
  -moz-appearance: textfield;
}

.sbmi-coordinate::-webkit-inner-spin-button,
.sbmi-coordinate::-webkit-outer-spin-button {
  -webkit-appearance: none;
  margin: 0;
}
</style>
