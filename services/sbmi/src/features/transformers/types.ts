// Types of the SensBee data transformer API (see sensor_mgmt/src/database/models/data_transformer.rs)

/** GET /api/data_transformer/list (without script) and /{id}/load */
export interface DataTransformer {
  id: string
  name: string
  /** Empty in the list, only filled by load */
  script: string
  /** Timestamps without timezone, in UTC */
  created_at: string
  updated_at: string | null
  /** Incremented on every update */
  version: number
}

/** POST /api/data_transformer/create and /{id}/update */
export interface DataTransformerRequest {
  name: string
  script: string
}
