// Types of the SensBee auth API (see sensor_mgmt/src/handler/models)

/** GET /auth/openid/list_idps */
export interface IdentityProvider {
  name: string
  /** Where the browser has to go to start the OpenID Connect login */
  final_url: string
}

/** POST /auth/dev/login */
export interface LoginResponse {
  jwt: string
}

/** GET /auth/validate */
export interface TokenValidationResponse {
  user_id: string
}
