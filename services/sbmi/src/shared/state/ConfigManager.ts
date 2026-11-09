import { ref } from 'vue'

import type { MapSettings } from '@/shared/MapController.ts'

// Shape of public/config.json. docker-compose.yml mounts it into the container, so it can be changed without a rebuild.
interface RuntimeConfig {
  apiUrl: string
  map: Partial<MapSettings>
}

const DEFAULT_API_URL = 'http://localhost:8080'

/**
 * Holds the runtime configuration of SBMI.
 *
 * The config is fetched once at startup (see main.ts) so the backend URL and map settings can be
 * changed without rebuilding the app.
 */
export class ConfigManager {
  readonly appVersion = __APP_VERSION__

  // Defaults: TU Ilmenau.
  // Changed in place by load(): the map controller gets this object before the config is loaded (see state.ts).
  readonly map: MapSettings = {
    startPos: [50.681775, 10.940129],
    startZoom: 15,
    sensorZoom: 16,
  }

  private readonly _apiUrl = ref(DEFAULT_API_URL)

  /** Base URL of the SensBee backend. */
  get apiUrl(): string {
    return this._apiUrl.value
  }

  /**
   * Resolves an API path against the backend URL.
   * A path prefix of the backend URL is kept (e.g. https://host/sensbee/ + api/x → https://host/sensbee/api/x).
   * Always returns a new URL object so callers can modify it freely (e.g. switch to ws://).
   */
  url(path: string): URL {
    const base = this._apiUrl.value.endsWith('/') ? this._apiUrl.value : `${this._apiUrl.value}/`
    return new URL(path.replace(/^\/+/, ''), base)
  }

  /** Loads config.json. Falls back to the defaults for everything that is missing or invalid. */
  async load(): Promise<void> {
    let cfg: Partial<RuntimeConfig>
    try {
      const resp = await fetch(`${import.meta.env.BASE_URL}config.json`, { cache: 'no-store' })
      if (!resp.ok) {
        throw new Error(`${resp.status} ${resp.statusText}`)
      }
      cfg = (await resp.json()) as Partial<RuntimeConfig>
    } catch (error) {
      console.warn('[config] could not load config.json, using the defaults', error)
      return
    }

    if (typeof cfg.apiUrl === 'string' && cfg.apiUrl !== '') {
      try {
        this._apiUrl.value = new URL(cfg.apiUrl).toString()
      } catch (error) {
        console.warn(`[config] invalid apiUrl, using ${DEFAULT_API_URL}`, error)
      }
    }
    this.applyMap(cfg.map)
  }

  /** Takes over the valid values, the others keep their default. */
  private applyMap(map: Partial<MapSettings> | undefined): void {
    if (typeof map !== 'object' || map === null) {
      return
    }
    const { startPos, startZoom, sensorZoom } = map
    if (Array.isArray(startPos) && startPos.length === 2 && startPos.every(Number.isFinite)) {
      this.map.startPos = [startPos[0], startPos[1]]
    }
    if (Number.isFinite(startZoom)) {
      this.map.startZoom = startZoom as number
    }
    if (Number.isFinite(sensorZoom)) {
      this.map.sensorZoom = sensorZoom as number
    }
  }
}
