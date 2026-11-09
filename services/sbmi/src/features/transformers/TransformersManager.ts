import { LoadedList } from '@/shared/state/LoadedList'
import type { NotifyManager } from '@/shared/state/NotifyManager'
import { byName } from '@/shared/utils/sort'

import type { TransformersApi } from './TransformersApi.ts'
import type { DataTransformer, DataTransformerRequest } from './types'

/**
 * The list of all data transformers (without scripts).
 */
export class TransformersManager {
  // The backend returns them unordered
  private readonly _list = new LoadedList(async () => (await this.api.list()).sort(byName))

  constructor(
    private readonly api: TransformersApi,
    private readonly notify: NotifyManager,
  ) {}

  /** Sorted by name */
  get list(): readonly DataTransformer[] {
    return this._list.items
  }

  get loading(): boolean {
    return this._list.loading
  }

  /** Loads the list from the backend, see LoadedList.load() */
  load(): Promise<void> {
    return this._list.load()
  }

  /** @returns The data transformer including its script, null on failure */
  async get(id: string): Promise<DataTransformer | null> {
    try {
      return await this.api.load(id)
    } catch {
      // Already reported by the HttpClient
      return null
    }
  }

  /** @returns The id of the new data transformer, null on failure */
  async create(request: DataTransformerRequest): Promise<string | null> {
    try {
      const { uuid } = await this.api.create(request)
      this.notify.success(`Created data transformer ${request.name}`)
      await this._list.reloadAfterChange()
      return uuid
    } catch {
      // Already reported by the HttpClient
      return null
    }
  }

  /** @returns The NEW id of the data transformer (every update changes it), null on failure */
  async update(id: string, request: DataTransformerRequest): Promise<string | null> {
    try {
      const { uuid } = await this.api.update(id, request)
      this.notify.success(`Saved data transformer ${request.name}`)
      await this._list.reloadAfterChange()
      return uuid
    } catch {
      // Already reported by the HttpClient
      return null
    }
  }

  /** @returns Whether the data transformer was deleted */
  async delete(transformer: DataTransformer): Promise<boolean> {
    try {
      await this.api.delete(transformer.id)
      this.notify.success(`Deleted data transformer ${transformer.name}`)
    } catch {
      // Already reported by the HttpClient
      return false
    }
    await this._list.reloadAfterChange()
    return true
  }
}
