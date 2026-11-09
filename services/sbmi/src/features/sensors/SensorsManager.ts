import { ApiError } from '@/shared/api/HttpClient'
import { LoadedList } from '@/shared/state/LoadedList'
import type { NotifyManager } from '@/shared/state/NotifyManager'
import { byName } from '@/shared/utils/sort'

import type { SensorsApi } from './SensorsApi'
import type {
  ApiKey,
  CreateApiKeyRequest,
  CreateSensorRequest,
  DataOperation,
  DataResult,
  EditSensorRequest,
  SensorAccess,
  SensorDetails,
  SensorOverview,
} from './types'

/**
 * The list of all sensors the current user can see.
 */
export class SensorsManager {
  // The backend returns them unordered
  private readonly _list = new LoadedList(async () => (await this.api.list()).sort(byName))

  constructor(
    private readonly api: SensorsApi,
    private readonly notify: NotifyManager,
  ) {}

  /** Sorted by name */
  get list(): readonly SensorOverview[] {
    return this._list.items
  }

  get loading(): boolean {
    return this._list.loading
  }

  /** Loads the list from the backend, see LoadedList.load() (e.g. map and section on page load share one) */
  load(): Promise<void> {
    return this._list.load()
  }

  /** @returns The details of the sensor, null on failure (e.g. unknown id) */
  async info(id: string): Promise<SensorDetails | null> {
    try {
      const response = await this.api.info(id)
      return {
        sensor: response.sensor_info,
        // "Info, Read", or "" without any access
        access: response.bit_set
          .split(',')
          .map((part) => part.trim())
          .filter((part) => part !== '') as SensorAccess[],
        apiKeys: response.api_keys.sort(byName),
      }
    } catch {
      // Already reported by the HttpClient
      return null
    }
  }

  /** @returns The id of the new sensor, null on failure */
  async create(request: CreateSensorRequest): Promise<string | null> {
    try {
      const { uuid } = await this.api.create(request)
      this.notify.success(`Created sensor ${request.name}`)
      await this.reloadAfterChange()
      return uuid
    } catch {
      // Already reported by the HttpClient
      return null
    }
  }

  /** @returns Whether the sensor was saved */
  async edit(id: string, request: EditSensorRequest): Promise<boolean> {
    try {
      await this.api.edit(id, request)
      this.notify.success(`Saved sensor ${request.name}`)
    } catch {
      // Already reported by the HttpClient
      return false
    }
    // Name and position are shown in the list and on the map
    await this.reloadAfterChange()
    return true
  }

  /** @returns Whether the sensor was deleted */
  async delete(sensor: { id: string; name: string }): Promise<boolean> {
    try {
      await this.api.delete(sensor.id)
      this.notify.success(`Deleted sensor ${sensor.name}`)
    } catch {
      // Already reported by the HttpClient
      return false
    }
    // Removes it from the list and the map
    await this.reloadAfterChange()
    return true
  }

  /**
   * The data transformer applied to the sensor's incoming data.
   *
   * @returns Its id, null without one, undefined on failure
   */
  async inboundTransformer(sensorId: string): Promise<string | null | undefined> {
    try {
      const chain = await this.api.loadDataChain(sensorId)
      return chain?.inbound ?? null
    } catch {
      // Already reported by the HttpClient
      return undefined
    }
  }

  /**
   * Sets or removes (null) the data transformer for the sensor's incoming data.
   *
   * @returns Whether it was saved
   */
  async setInboundTransformer(sensorId: string, transformerId: string | null): Promise<boolean> {
    try {
      // The backend replaces the whole chain, the event handlers (outbound) have to be sent again
      const chain = await this.api.loadDataChain(sensorId)
      await this.api.setDataChain(sensorId, { inbound: transformerId, outbound: chain?.outbound ?? [] })
      this.notify.success(transformerId ? 'Data transformer set' : 'Data transformer removed')
      return true
    } catch {
      // Already reported by the HttpClient
      return false
    }
  }

  /** @returns The new API key, null on failure */
  async createApiKey(sensorId: string, request: CreateApiKeyRequest): Promise<ApiKey | null> {
    try {
      const key = await this.api.createApiKey(sensorId, request)
      this.notify.success(`Created API key ${key.name}`)
      return key
    } catch {
      // Already reported by the HttpClient
      return null
    }
  }

  /** @returns Whether the API key was deleted */
  async deleteApiKey(key: ApiKey): Promise<boolean> {
    try {
      await this.api.deleteApiKey(key.sensor_id, key.id)
      this.notify.success(`Deleted API key ${key.name}`)
      return true
    } catch {
      // Already reported by the HttpClient
      return false
    }
  }

  /** Path of a data request, see SensorsApi.dataPath() */
  dataPath(sensorId: string, operation: DataOperation, query: URLSearchParams): string {
    return this.api.dataPath(sensorId, operation, query)
  }

  /**
   * Runs a data request (path from dataPath()). Failures are returned, not shown as toast: the caller shows the
   * result either way.
   */
  async runData(path: string, operation: DataOperation, body?: unknown): Promise<DataResult> {
    const start = performance.now()
    try {
      const response = await this.api.data(path, operation, body)
      const ms = Math.round(performance.now() - start)
      return { status: response === undefined ? 204 : 200, error: null, body: response, ms }
    } catch (error) {
      const ms = Math.round(performance.now() - start)
      if (error instanceof ApiError) {
        return { status: error.status, error: error.message, body: error.body, ms }
      }
      return { status: 0, error: String(error), body: undefined, ms }
    }
  }

  /** Loads the list after a change, also used by the GroupsManager (group members are sensors) */
  reloadAfterChange(): Promise<void> {
    return this._list.reloadAfterChange()
  }
}
