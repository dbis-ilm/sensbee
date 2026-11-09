// Types of the SensBee sensors API (see sensor_mgmt/src/database/models/sensor.rs, handler/models/requests.rs and
// features/sensor_data_storage.rs)

/** Reference to a sensor group (ShortGroupInfo) */
export interface SensorGroupOverview {
  id: string
  name: string
}

/** GET /api/sensors/list (ShortSensorInfo) */
export interface SensorOverview {
  id: string
  name: string
  latitude: number | null
  longitude: number | null
  /** null if the owner was deleted */
  owner_id: string | null
  /** null if the sensor is not in a group */
  group: SensorGroupOverview | null
}

export type ColumnType = 'INT' | 'FLOAT' | 'STRING'

/** LITERAL stores the value as sent, INCREMENTAL adds it to the last stored value */
export type ColumnIngest = 'LITERAL' | 'INCREMENTAL'

export interface SensorColumn {
  name: string
  val_type: ColumnType
  val_unit: string
  val_ingest: ColumnIngest
}

/**
 * - DEFAULT:            keeps all data, no params
 * - RINGBUFFERCOUNT:    keeps the last `count` entries
 * - RINGBUFFERINTERVAL: keeps the entries of the last `interval` minutes
 */
export type StorageType = 'DEFAULT' | 'RINGBUFFERCOUNT' | 'RINGBUFFERINTERVAL'

export interface StorageConfig {
  variant: StorageType
  params: Record<string, number> | null
}

export type SensorOperation = 'INFO' | 'READ' | 'WRITE'

/**
 * How the operations are named in the UI (the backend only knows the values above). Also used for API keys, whose
 * operations (ApiKeyOperation) are READ and WRITE.
 */
export const OPERATION_LABELS: Readonly<Record<SensorOperation, string>> = {
  INFO: 'View',
  READ: 'Read Data',
  WRITE: 'Write Data',
}

export interface SensorPermissionRequest {
  role_id: string
  operations: SensorOperation[]
}

/** POST /api/sensors/create */
export interface CreateSensorRequest {
  name: string
  description?: string
  /** [latitude, longitude] */
  position?: [number, number]
  permissions: SensorPermissionRequest[]
  /** At least one */
  columns: SensorColumn[]
  storage: StorageConfig
}

/**
 * A column of an edit request (EditSensorColumn). Existing columns are matched by `prev_name`, not by position:
 * existing columns no entry references are deleted with their data.
 */
export interface EditSensorColumn extends SensorColumn {
  /** Name of the existing column this one replaces, keeps its data. Absent for a new (empty) column. */
  prev_name?: string
  /**
   * For lossy type changes (FLOAT -> INT, STRING -> INT / FLOAT): stored values may change. FLOAT values are rounded,
   * texts normalized (e.g. "007" -> 7), values that can't be converted become NULL. Without it, the edit fails if any
   * value would change.
   */
  force_conversion?: boolean
}

/**
 * POST /api/sensors/{id}/edit
 *
 * Like the create request. Missing description or position remove them. Permissions are only changed for the listed
 * roles; a role with no operations loses its permissions. The columns are only changed if given, which is not allowed
 * for sensors in a group (they have the columns of the group).
 */
export type EditSensorRequest = Omit<CreateSensorRequest, 'columns'> & { columns?: EditSensorColumn[] }

/** Permissions of a role for a sensor (SensorPermission) */
export interface SensorPermission {
  sensor_id: string
  role_id: string
  allow_info: boolean
  allow_read: boolean
  allow_write: boolean
}

/** Part of GET /api/sensors/{id}/info (FullSensorInfo) */
export interface SensorInfo {
  id: string
  name: string
  /** [latitude, longitude] */
  position: [number, number] | null
  description: string | null
  /** null if the owner was deleted */
  owner: string | null
  group_id: string | null
  columns: SensorColumn[]
  /** Only filled for users who may edit the sensor */
  permissions: SensorPermission[]
  storage_type: StorageType
  storage_params: Record<string, number> | null
}

export type ApiKeyOperation = 'READ' | 'WRITE'

/** API key of a user for a sensor. The id is the key itself. */
export interface ApiKey {
  id: string
  user_id: string
  sensor_id: string
  name: string
  operation: ApiKeyOperation
}

/** POST /api/sensors/{id}/api_key/create */
export interface CreateApiKeyRequest {
  name: string
  operation: ApiKeyOperation
}

/** What the current user (or guest) may do with a sensor (UserSensorPerm) */
export type SensorAccess = 'Info' | 'Read' | 'Write' | 'Edit' | 'Delete' | 'ApiKeyRead' | 'ApiKeyWrite'

/** GET /api/sensors/{id}/info (SensorDetailResponse) */
export interface SensorDetailResponse {
  sensor_info: SensorInfo
  /** The SensorAccess values of the current user, comma separated (e.g. "Info, Read") */
  bit_set: string
  /** Only the keys of the current user */
  api_keys: ApiKey[]
}

/** An event handler the sensor's data is sent to, optionally transformed first */
export interface DataChainOutbound {
  event_handler_id: string
  data_transformer_id: string | null
}

/**
 * GET /api/sensors/{id}/data_chain/load, POST .../set (as `chain`)
 *
 * The data transformer ids follow updates and deletions of the transformers (ON UPDATE / DELETE CASCADE).
 */
export interface DataChain {
  /** Data transformer applied to incoming data before it is stored */
  inbound: string | null
  outbound: DataChainOutbound[] | null
}

/** SensorDetailResponse, prepared for the UI */
export interface SensorDetails {
  sensor: SensorInfo
  access: SensorAccess[]
  /** Sorted by name */
  apiKeys: ApiKey[]
}

// --- Data ---

/** The data endpoints: /api/sensors/{id}/data/<operation> */
export type DataOperation = 'load' | 'ingest' | 'delete'

/** Aggregation of a column for time grouped loads (DBAggregation) */
export type DataAggregation = 'MIN' | 'MAX' | 'SUM' | 'AVG' | 'COUNT'

/** Answer of a data endpoint, also of failed requests */
export interface DataResult {
  /** HTTP status, 0 if the backend could not be reached */
  status: number
  /** Error message, null on success */
  error: string | null
  /** Response body, undefined without one */
  body: unknown
  /** Duration of the request */
  ms: number
}

// --- Limits of the backend ---

/** varchar(50) */
export const SENSOR_NAME_MAX = 50
/** SENSOR_COL_NAME_MAX */
export const COLUMN_NAME_MAX = 50
/** SENSOR_COL_VAL_UNIT_MAX */
export const COLUMN_UNIT_MAX = 10
/** Used by the backend for its own columns (TIME_COL_NAME, TIME_COL_ALIAS, GROUPED_TIME_COL_NAME, GROUP_SENSOR_COL_NAME) */
export const RESERVED_COLUMN_NAMES: readonly string[] = ['created_at', 'timestamp', 'grouped_time', 'sensor_id']
