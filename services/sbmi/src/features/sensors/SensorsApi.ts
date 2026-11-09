import type { HttpClient } from '@/shared/api/HttpClient'
import type { GenericUuidResponse } from '@/shared/api/types'

import type {
  ApiKey,
  CreateApiKeyRequest,
  CreateSensorRequest,
  DataChain,
  DataOperation,
  EditSensorRequest,
  SensorDetailResponse,
  SensorOverview,
} from './types'

export const DATA_METHODS = { load: 'GET', ingest: 'POST', delete: 'DELETE' } as const

export class SensorsApi {
  constructor(private readonly http: HttpClient) {}

  /**
   * GET /api/sensors/list
   *
   * All sensors the current user (or guest) has the INFO permission for.
   */
  list(): Promise<SensorOverview[]> {
    return this.http.request('api/sensors/list')
  }

  /**
   * GET /api/sensors/{id}/info
   *
   * Needs the INFO permission. The role permissions are only included for users who may edit the sensor.
   */
  info(id: string): Promise<SensorDetailResponse> {
    return this.http.request(`api/sensors/${encodeURIComponent(id)}/info`)
  }

  /**
   * POST /api/sensors/create
   *
   * Logged-in users only. The creating user becomes the owner.
   *
   * @returns The id of the new sensor
   */
  create(request: CreateSensorRequest): Promise<GenericUuidResponse> {
    return this.http.request('api/sensors/create', { method: 'POST', body: request })
  }

  /**
   * POST /api/sensors/{id}/edit
   *
   * Owner and admins only. The columns of sensors in a group can't be changed here, only via the group.
   */
  edit(id: string, request: EditSensorRequest): Promise<void> {
    return this.http.request(`api/sensors/${encodeURIComponent(id)}/edit`, { method: 'POST', body: request })
  }

  /**
   * DELETE /api/sensors/{id}/delete
   *
   * Owner and admins only. Also deletes the sensor's data, permissions and all API keys for it.
   */
  delete(id: string): Promise<void> {
    return this.http.request(`api/sensors/${encodeURIComponent(id)}/delete`, { method: 'DELETE' })
  }

  /**
   * GET /api/sensors/{id}/data_chain/load
   *
   * Logged-in users only. null if it could not be loaded.
   */
  loadDataChain(id: string): Promise<DataChain | null> {
    return this.http.request(`api/sensors/${encodeURIComponent(id)}/data_chain/load`)
  }

  /**
   * POST /api/sensors/{id}/data_chain/set
   *
   * Replaces the whole chain (inbound and outbound). The backend only checks for a login.
   */
  setDataChain(id: string, chain: DataChain): Promise<void> {
    return this.http.request(`api/sensors/${encodeURIComponent(id)}/data_chain/set`, {
      method: 'POST',
      body: { chain },
    })
  }

  /**
   * Path of a data endpoint, with its query parameters
   *
   * The data endpoints don't use the login: without an API key (`key`), only what the Guest role may do is allowed.
   */
  dataPath(id: string, operation: DataOperation, query: URLSearchParams): string {
    const search = query.toString()
    return `api/sensors/${encodeURIComponent(id)}/data/${operation}${search ? `?${search}` : ''}`
  }

  /**
   * GET /api/sensors/{id}/data/load, POST .../data/ingest, DELETE .../data/delete (see dataPath())
   *
   * Silent: the caller shows the result, also failures.
   *
   * @param body For ingest: the entries to store
   * @returns The response body, undefined without one (e.g. 204 of ingest)
   */
  data(path: string, operation: DataOperation, body?: unknown): Promise<unknown> {
    return this.http.request(path, { method: DATA_METHODS[operation], body, silent: true })
  }

  /**
   * POST /api/sensors/{id}/api_key/create
   *
   * Needs the READ / WRITE permission of a role other than Guest (or owner / admin).
   */
  createApiKey(id: string, request: CreateApiKeyRequest): Promise<ApiKey> {
    return this.http.request(`api/sensors/${encodeURIComponent(id)}/api_key/create`, {
      method: 'POST',
      body: request,
    })
  }

  /**
   * DELETE /api/sensors/{id}/api_key/{key_id}/delete
   */
  deleteApiKey(id: string, keyId: string): Promise<void> {
    return this.http.request(
      `api/sensors/${encodeURIComponent(id)}/api_key/${encodeURIComponent(keyId)}/delete`,
      { method: 'DELETE' },
    )
  }
}
