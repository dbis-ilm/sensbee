import type { EditSensorRequest, SensorGroupOverview } from '@/features/sensors/types'
import type { HttpClient } from '@/shared/api/HttpClient'
import type { GenericUuidResponse } from '@/shared/api/types'

import type {
  AddGroupMemberRequest,
  CreateGroupMemberRequest,
  CreateSensorGroupRequest,
  EditSensorGroupRequest,
  SensorGroupInfo,
} from './types'

// Groups are never public: only their owner and admins can see and manage them

export class GroupsApi {
  constructor(private readonly http: HttpClient) {}

  /**
   * GET /api/sensor_groups/list
   *
   * Logged-in users only. The groups of the current user, for admins all groups.
   */
  list(): Promise<SensorGroupOverview[]> {
    return this.http.request('api/sensor_groups/list')
  }

  /**
   * GET /api/sensor_groups/{id}/info
   *
   * Owner and admins only.
   */
  info(id: string): Promise<SensorGroupInfo> {
    return this.http.request(`api/sensor_groups/${encodeURIComponent(id)}/info`)
  }

  /**
   * POST /api/sensor_groups/create
   *
   * Logged-in users only. The creating user becomes the owner. The group starts without sensors.
   *
   * @returns The id of the new group
   */
  create(request: CreateSensorGroupRequest): Promise<GenericUuidResponse> {
    return this.http.request('api/sensor_groups/create', { method: 'POST', body: request })
  }

  /**
   * POST /api/sensor_groups/{id}/edit
   *
   * Owner and admins only. Changed columns apply to all sensors of the group.
   */
  edit(id: string, request: EditSensorGroupRequest): Promise<void> {
    return this.http.request(`api/sensor_groups/${encodeURIComponent(id)}/edit`, { method: 'POST', body: request })
  }

  /**
   * POST /api/sensor_groups/{id}/members/create
   *
   * Owner and admins of the group only. Creates a sensor with the columns of the group and adds it to the group. The
   * creating user becomes the owner of the sensor.
   *
   * @param request The sensor as for editing a sensor (everything except the columns)
   * @returns The id of the new sensor
   */
  createMember(id: string, request: EditSensorRequest): Promise<GenericUuidResponse> {
    // The columns come from the group
    const { name, columns: _columns, ...rest } = request
    const body: CreateGroupMemberRequest = { ...rest, sensor_name: name }
    return this.http.request(`api/sensor_groups/${encodeURIComponent(id)}/members/create`, {
      method: 'POST',
      body,
    })
  }

  /**
   * POST /api/sensor_groups/{id}/members/add
   *
   * Owner and admins of the group only, who may also edit the sensor. The sensor must not be in a group yet. It gets
   * the columns of the group; its data is handled as given by `data_migration`. Can't be undone.
   */
  addMember(id: string, request: AddGroupMemberRequest): Promise<void> {
    return this.http.request(`api/sensor_groups/${encodeURIComponent(id)}/members/add`, {
      method: 'POST',
      body: request,
    })
  }

  /**
   * DELETE /api/sensor_groups/{id}/delete
   *
   * Owner and admins only. Fails while the group has members.
   */
  delete(id: string): Promise<void> {
    return this.http.request(`api/sensor_groups/${encodeURIComponent(id)}/delete`, { method: 'DELETE' })
  }
}
