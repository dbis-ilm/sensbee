import {
  control,
  Control,
  DomEvent,
  DomUtil,
  Icon,
  latLngBounds,
  layerGroup,
  map as createMap,
  marker as createMarker,
  tileLayer,
  type LayerGroup,
  type Map as LeafletMap,
  type Marker,
  type TileLayer,
} from 'leaflet'
import markerIcon2x from 'leaflet/dist/images/marker-icon-2x.png'
import markerIcon from 'leaflet/dist/images/marker-icon.png'
import markerShadow from 'leaflet/dist/images/marker-shadow.png'

// Leaflet guesses the marker image URLs from its CSS, which breaks with bundlers. Use the bundled images instead.
delete (Icon.Default.prototype as unknown as { _getIconUrl?: unknown })._getIconUrl
Icon.Default.mergeOptions({
  iconRetinaUrl: markerIcon2x,
  iconUrl: markerIcon,
  shadowUrl: markerShadow,
})

/** OpenStreetMap tiles, used by every map of the app */
export function osmTileLayer(): TileLayer {
  return tileLayer('https://tile.openstreetmap.org/{z}/{x}/{y}.png', {
    attribution: '© OpenStreetMap contributors',
  })
}

export interface MapSettings {
  /** Center if no sensor is focused */
  startPos: [number, number]
  startZoom: number
  /** Zoom level when a sensor is shown on the map */
  sensorZoom: number
}

/** A marker on the map, e.g. a sensor */
export interface MapMarker {
  /** For focusMarker() */
  id: string
  /** Shown when hovering the marker */
  name: string
  /** [latitude, longitude] */
  position: [number, number]
}

/**
 * The map in the background of the main page (Leaflet).
 *
 * Leaflet objects are kept in plain fields on purpose: wrapping them in Vue refs would proxy them and break Leaflet.
 */
export class MapController {
  private map: LeafletMap | null = null
  private markerLayer: LayerGroup | null = null
  // Kept, so markers set before the map is mounted are shown once it is
  private markers: readonly MapMarker[] = []
  private markersById = new Map<string, Marker>()
  private markerClickHandler: ((id: string) => void) | null = null

  constructor(private readonly settings: MapSettings) {}

  /** Called with the marker's id when a marker is clicked. */
  onMarkerClick(handler: (id: string) => void): void {
    this.markerClickHandler = handler
  }

  /** Creates the map inside the given element (called by MapView.vue). */
  mount(element: HTMLElement): void {
    this.unmount()

    const map = createMap(element, { zoomControl: false })
    osmTileLayer().addTo(map)
    control.zoom({ position: 'bottomleft' }).addTo(map)
    // Added after the zoom control, so it is shown above it
    this.resetControl().addTo(map)

    this.map = map
    this.markerLayer = layerGroup().addTo(map)
    this.resetView()
    this.renderMarkers()
  }

  /** Replaces all markers on the map. */
  setMarkers(markers: readonly MapMarker[]): void {
    this.markers = markers
    this.renderMarkers()
  }

  private renderMarkers(): void {
    const layer = this.markerLayer
    if (!layer) {
      return
    }
    layer.clearLayers()
    this.markersById.clear()
    for (const { id, name, position } of this.markers) {
      // Leaflet treats string content as HTML, an element keeps the name plain text
      const label = document.createElement('span')
      label.textContent = name
      const marker = createMarker(position)
        .bindTooltip(label)
        .on('click', () => this.markerClickHandler?.(id))
        .addTo(layer)
      this.markersById.set(id, marker)
    }
  }

  /**
   * Flies to a marker.
   *
   * @param coveredRight Width in pixels covered on the right side (e.g. by a panel), the marker is centered in the
   *   rest of the map. Ignored if hardly anything would be left.
   * @returns false if there is no such marker
   */
  focusMarker(id: string, coveredRight = 0): boolean {
    const map = this.map
    const marker = this.markersById.get(id)
    if (!map || !marker) {
      return false
    }
    const position = marker.getLatLng()
    const padding = coveredRight < map.getSize().x * 0.75 ? coveredRight : 0
    // Bounds of a single point: centered in the padded area, at maxZoom
    map.flyToBounds(latLngBounds(position, position), {
      paddingBottomRight: [padding, 0],
      maxZoom: this.settings.sensorZoom,
    })
    return true
  }

  /** Moves the map back to the start position and zoom. */
  resetView(): void {
    this.map?.setView(this.settings.startPos, this.settings.startZoom)
  }

  unmount(): void {
    this.map?.remove()
    this.map = null
    this.markerLayer = null
    this.markersById.clear()
  }

  /** Button in the style of the zoom control that calls resetView(). */
  private resetControl(): Control {
    const reset = new Control({ position: 'bottomleft' })
    reset.onAdd = () => {
      const bar = DomUtil.create('div', 'leaflet-bar')
      const button = DomUtil.create('a', 'sbmi-map-reset', bar)
      button.href = '#'
      button.role = 'button'
      button.title = 'Reset view'
      button.setAttribute('aria-label', 'Reset view')
      DomUtil.create('i', 'bi bi-house-fill', button)

      // Clicks on the button must not reach the map (e.g. double click zoom)
      DomEvent.disableClickPropagation(bar)
      DomEvent.on(button, 'click', (event) => {
        DomEvent.preventDefault(event)
        this.resetView()
      })
      return bar
    }
    return reset
  }
}
