import type { Role } from '@/features/users/types'
import { LoadedList } from '@/shared/state/LoadedList'
import type { NotifyManager } from '@/shared/state/NotifyManager'
import { byName } from '@/shared/utils/sort'

import type { RolesApi } from './RolesApi'

/**
 * The list of all roles, including the system roles.
 */
export class RolesManager {
  // The backend returns them unordered
  private readonly _list = new LoadedList(async () => (await this.rolesApi.list()).sort(byName))

  constructor(
    private readonly rolesApi: RolesApi,
    private readonly notify: NotifyManager,
  ) {}

  /** Sorted by name */
  get list(): readonly Role[] {
    return this._list.items
  }

  /** Roles that can be edited (no system roles) */
  get customRoles(): Role[] {
    return this._list.items.filter((role) => !role.system)
  }

  get loading(): boolean {
    return this._list.loading
  }

  /** Loads the list from the backend, see LoadedList.load() */
  load(): Promise<void> {
    return this._list.load()
  }

  /** @returns Whether the role was created */
  async create(name: string): Promise<boolean> {
    try {
      const role = await this.rolesApi.create(name)
      this.notify.success(`Created role ${role.name}`)
    } catch {
      // Already reported by the HttpClient
      return false
    }
    await this._list.reloadAfterChange()
    return true
  }

  /** @returns Whether the role was deleted */
  async delete(role: Role): Promise<boolean> {
    try {
      await this.rolesApi.delete(role.id)
      this.notify.success(`Deleted role ${role.name}`)
    } catch {
      // Already reported by the HttpClient
      return false
    }
    await this._list.reloadAfterChange()
    return true
  }
}
