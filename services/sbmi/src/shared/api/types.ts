// Types of the SensBee backend API used across features (see sensor_mgmt/src/database/models and handler/models).
// Types only used by one feature live in that feature's types.ts.

/** Response of endpoints that create something (handler/models/responses.rs) */
export interface GenericUuidResponse {
  uuid: string
}

/** Body of error responses (AppError in sensor_mgmt/src/utils.rs) */
export interface ErrorResponse {
  status: number
  message: string
  fields?: string[]
}
