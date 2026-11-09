// Types of the SensBee sensor groups API (see sensor_mgmt/src/database/models/sensor_group.rs and
// handler/models/requests.rs)

import type { EditSensorColumn, EditSensorRequest, SensorColumn } from '@/features/sensors/types'

/** GET /api/sensor_groups/{id}/info (SensorGroupInfo) */
export interface SensorGroupInfo {
  id: string
  name: string
  description: string | null
  /** null if the owner was deleted */
  owner: string | null
  /** All members share them */
  columns: SensorColumn[]
  /** Ids of the member sensors */
  members: string[]
}

/** POST /api/sensor_groups/create */
export interface CreateSensorGroupRequest {
  name: string
  description?: string
  /** At least one */
  columns: SensorColumn[]
}

/**
 * POST /api/sensor_groups/{id}/edit. A missing description removes it. The columns are only changed if given, for all
 * members (see EditSensorColumn).
 */
export type EditSensorGroupRequest = Omit<CreateSensorGroupRequest, 'columns'> & { columns?: EditSensorColumn[] }

/**
 * POST /api/sensor_groups/{id}/members/create
 *
 * The sensor create request without the columns (they come from the group), with `sensor_name` instead of `name`.
 */
export type CreateGroupMemberRequest = Omit<EditSensorRequest, 'name' | 'columns'> & { sensor_name: string }

/**
 * What happens to the data a sensor already has when it is added to a group:
 * - PURGE:   it is deleted
 * - MIGRATE: it is moved into the group (the backend refuses it unless the column names and types match)
 * - none:    adding fails if the sensor has data
 */
export type DataMigration = 'PURGE' | 'MIGRATE'

/** POST /api/sensor_groups/{id}/members/add */
export interface AddGroupMemberRequest {
  sensor_id: string
  data_migration: DataMigration | null
}

// --- Limits of the backend ---

/** varchar(50) */
export const GROUP_NAME_MAX = 50
