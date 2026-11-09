import type { HttpClient } from '@/shared/api/HttpClient'
import type { GenericUuidResponse } from '@/shared/api/types'

import type { DataTransformer, DataTransformerRequest } from './types'

export class TransformersApi {
  constructor(private readonly http: HttpClient) {}

  /**
   * GET /api/data_transformer/list
   *
   * All data transformers, without their scripts. Logged-in users only.
   */
  list(): Promise<DataTransformer[]> {
    return this.http.request('api/data_transformer/list')
  }

  /**
   * GET /api/data_transformer/{id}/load
   *
   * The data transformer including its script.
   */
  load(id: string): Promise<DataTransformer> {
    return this.http.request(`api/data_transformer/${encodeURIComponent(id)}/load`)
  }

  /**
   * POST /api/data_transformer/create
   *
   * @returns The id of the new data transformer
   */
  create(request: DataTransformerRequest): Promise<GenericUuidResponse> {
    return this.http.request('api/data_transformer/create', { method: 'POST', body: request })
  }

  /**
   * POST /api/data_transformer/{id}/update
   *
   * Every update gives the data transformer a NEW id (the transform service relies on it) and increments its version.
   *
   * @returns The new id
   */
  update(id: string, request: DataTransformerRequest): Promise<GenericUuidResponse> {
    return this.http.request(`api/data_transformer/${encodeURIComponent(id)}/update`, {
      method: 'POST',
      body: request,
    })
  }

  /**
   * DELETE /api/data_transformer/{id}/delete
   */
  delete(id: string): Promise<void> {
    return this.http.request(`api/data_transformer/${encodeURIComponent(id)}/delete`, { method: 'DELETE' })
  }
}
