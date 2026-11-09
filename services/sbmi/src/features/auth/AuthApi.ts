import type { CallOptions, HttpClient } from '@/shared/api/HttpClient'

import type { IdentityProvider, LoginResponse, TokenValidationResponse } from './types'

export class AuthApi {
  constructor(private readonly http: HttpClient) {}

  /**
   * POST /auth/dev/login
   *
   * Returns a token for the root user. Only available if the backend runs in development mode.
   */
  devLogin(options: CallOptions = {}): Promise<LoginResponse> {
    return this.http.request('auth/dev/login', { method: 'POST', ...options })
  }

  /**
   * GET /auth/logout
   *
   * Invalidates the token of the current user.
   */
  logout(options: CallOptions = {}): Promise<void> {
    return this.http.request('auth/logout', options)
  }

  /**
   * GET /auth/validate
   *
   * Succeeds if the token of the current user is still valid (and its user exists and is verified),
   * fails with 401 otherwise.
   */
  validateToken(options: CallOptions = {}): Promise<TokenValidationResponse> {
    return this.http.request('auth/validate', options)
  }

  /**
   * GET /auth/openid/list_idps
   *
   * Lists all configured OpenID Connect identity providers.
   */
  listIdentityProviders(options: CallOptions = {}): Promise<IdentityProvider[]> {
    return this.http.request('auth/openid/list_idps', options)
  }
}
