// Types of the SensBee users API (see sensor_mgmt/src/database/models and handler/models)

export interface Role {
  id: string
  name: string
  system: boolean
}

/** POST /api/users/{id}/edit/info */
export interface EditUserInfoRequest {
  name: string
  email: string
}

/** GET /api/users/{id}/info */
export interface UserInfo {
  id: string
  name: string
  email: string
  verified: boolean
  roles: Role[]
}
