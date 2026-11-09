import { LoadedList } from '@/shared/state/LoadedList'
import type { NotifyManager } from '@/shared/state/NotifyManager'
import { byName } from '@/shared/utils/sort'

import type { EditUserInfoRequest, UserInfo } from './types'
import type { UsersApi } from './UsersApi'

/**
 * The list of all users (admins only).
 */
export class UsersManager {
  // The backend returns them unordered, and the order changes when a user is updated
  private readonly _list = new LoadedList(async () => (await this.usersApi.list()).sort(byName))

  constructor(
    private readonly usersApi: UsersApi,
    private readonly notify: NotifyManager,
  ) {}

  /** Sorted by name */
  get list(): readonly UserInfo[] {
    return this._list.items
  }

  get loading(): boolean {
    return this._list.loading
  }

  /** Loads the list from the backend, see LoadedList.load() */
  load(): Promise<void> {
    return this._list.load()
  }

  /** Verifies the user and reloads the list to show it. */
  async verify(user: UserInfo): Promise<void> {
    try {
      await this.usersApi.verify(user.id)
      this.notify.success(`Verified ${user.name}`)
    } catch {
      // Already reported by the HttpClient
      return
    }
    await this._list.reloadAfterChange()
  }

  /** @returns Whether the information was saved */
  async editInfo(userId: string, info: EditUserInfoRequest): Promise<boolean> {
    try {
      await this.usersApi.editInfo(userId, info)
      this.notify.success(`Saved ${info.name}`)
    } catch {
      // Already reported by the HttpClient
      return false
    }
    await this._list.reloadAfterChange()
    return true
  }

  /** @returns Whether the user was deleted */
  async delete(user: UserInfo): Promise<boolean> {
    try {
      await this.usersApi.delete(user.id)
      this.notify.success(`Deleted ${user.name}`)
    } catch {
      // Already reported by the HttpClient
      return false
    }
    await this._list.reloadAfterChange()
    return true
  }

  /** Assigns the role and reloads the list to show it. */
  async assignRole(userId: string, roleId: string): Promise<void> {
    try {
      await this.usersApi.assignRole(userId, roleId)
    } catch {
      // Already reported by the HttpClient
      return
    }
    await this._list.reloadAfterChange()
  }

  /** Revokes the role and reloads the list to show it. */
  async revokeRole(userId: string, roleId: string): Promise<void> {
    try {
      await this.usersApi.revokeRole(userId, roleId)
    } catch {
      // Already reported by the HttpClient
      return
    }
    await this._list.reloadAfterChange()
  }
}
