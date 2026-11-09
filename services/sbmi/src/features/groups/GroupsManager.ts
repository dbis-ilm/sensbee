import type { SensorsManager } from '@/features/sensors/SensorsManager'
import type { EditSensorRequest, SensorGroupOverview } from '@/features/sensors/types'
import { LoadedList } from '@/shared/state/LoadedList'
import type { NotifyManager } from '@/shared/state/NotifyManager'
import { byName } from '@/shared/utils/sort'

import type { GroupsApi } from './GroupsApi'
import type { CreateSensorGroupRequest, DataMigration, EditSensorGroupRequest, SensorGroupInfo } from './types'

/**
 * The sensor groups the current user manages (own groups, for admins all). Logged-in users only.
 *
 * The sensor list has the groups of all visible sensors as well (SensorOverview.group), but not the empty ones and not
 * whether the user may manage them.
 */
export class GroupsManager {
  // The backend returns them unordered
  private readonly _list = new LoadedList(async () => (await this.api.list()).sort(byName))

  constructor(
    private readonly api: GroupsApi,
    /** Has the group names of the sensors, reloaded when a group is renamed */
    private readonly sensors: SensorsManager,
    private readonly notify: NotifyManager,
  ) {}

  /** Sorted by name */
  get list(): readonly SensorGroupOverview[] {
    return this._list.items
  }

  get loading(): boolean {
    return this._list.loading
  }

  /** Whether the current user may see the info of the group and manage it */
  canManage(groupId: string): boolean {
    return this._list.items.some((group) => group.id === groupId)
  }

  /** Loads the list from the backend, see LoadedList.load() */
  load(): Promise<void> {
    return this._list.load()
  }

  /** @returns The details of the group, null on failure (e.g. unknown id, no access) */
  async info(id: string): Promise<SensorGroupInfo | null> {
    try {
      return await this.api.info(id)
    } catch {
      // Already reported by the HttpClient
      return null
    }
  }

  /** @returns The id of the new group, null on failure */
  async create(request: CreateSensorGroupRequest): Promise<string | null> {
    try {
      const { uuid } = await this.api.create(request)
      this.notify.success(`Created sensor group ${request.name}`)
      // Shown in the sensor list as an empty group
      await this._list.reloadAfterChange()
      return uuid
    } catch {
      // Already reported by the HttpClient
      return null
    }
  }

  /** @returns Whether the group was saved */
  async edit(id: string, request: EditSensorGroupRequest): Promise<boolean> {
    try {
      await this.api.edit(id, request)
      this.notify.success(`Saved sensor group ${request.name}`)
    } catch {
      // Already reported by the HttpClient
      return false
    }
    // The name is shown in the sensor list, which takes it from both lists
    await Promise.all([this._list.reloadAfterChange(), this.sensors.reloadAfterChange()])
    return true
  }

  /**
   * Creates a new sensor in the group, with the columns of the group.
   *
   * @returns The id of the new sensor, null on failure
   */
  async createMember(group: { id: string; name: string }, request: EditSensorRequest): Promise<string | null> {
    try {
      const { uuid } = await this.api.createMember(group.id, request)
      this.notify.success(`Created sensor ${request.name} in ${group.name}`)
      // Shown in the sensor list and on the map
      await this.sensors.reloadAfterChange()
      return uuid
    } catch {
      // Already reported by the HttpClient
      return null
    }
  }

  /**
   * Adds an existing sensor without group to the group.
   *
   * @param migration What happens to the sensor's data, null: fails if it has data
   * @returns Whether the sensor was added
   */
  async addMember(
    group: { id: string; name: string },
    sensor: { id: string; name: string },
    migration: DataMigration | null,
  ): Promise<boolean> {
    try {
      await this.api.addMember(group.id, { sensor_id: sensor.id, data_migration: migration })
      this.notify.success(`Added sensor ${sensor.name} to ${group.name}`)
    } catch {
      // Already reported by the HttpClient
      return false
    }
    // The sensor list shows it in the group now
    await this.sensors.reloadAfterChange()
    return true
  }

  /** @returns Whether the group was deleted */
  async delete(group: { id: string; name: string }): Promise<boolean> {
    try {
      await this.api.delete(group.id)
      this.notify.success(`Deleted sensor group ${group.name}`)
    } catch {
      // Already reported by the HttpClient
      return false
    }
    await this._list.reloadAfterChange()
    return true
  }
}
