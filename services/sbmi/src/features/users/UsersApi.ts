import type { HttpClient } from '@/shared/api/HttpClient'

import type { EditUserInfoRequest, UserInfo } from './types'

export class UsersApi {
  constructor(private readonly http: HttpClient) {}

  /**
   * GET /api/users/list
   *
   * All registered users. Admins only.
   */
  list(): Promise<UserInfo[]> {
    return this.http.request('api/users/list')
  }

  /**
   * POST /api/users/{id}/edit/verify
   *
   * Admins only.
   */
  verify(id: string): Promise<void> {
    return this.http.request(`api/users/${encodeURIComponent(id)}/edit/verify`, { method: 'POST' })
  }

  /**
   * POST /api/users/{id}/edit/info
   *
   * Admins, or the user themselves. Name and email must not be empty.
   */
  editInfo(id: string, info: EditUserInfoRequest): Promise<void> {
    return this.http.request(`api/users/${encodeURIComponent(id)}/edit/info`, { method: 'POST', body: info })
  }

  /**
   * DELETE /api/users/{id}/delete
   *
   * Admins, or the user themselves. Root users can't be deleted, admins only by root users.
   * Also deletes the user's API keys; their sensors are kept without an owner.
   */
  delete(id: string): Promise<void> {
    return this.http.request(`api/users/${encodeURIComponent(id)}/delete`, { method: 'DELETE' })
  }

  /**
   * POST /api/users/{id}/role/{role_id}/assign
   *
   * Admins only. System roles can't be assigned, except Admin by root users.
   */
  assignRole(id: string, roleId: string): Promise<void> {
    return this.http.request(`api/users/${encodeURIComponent(id)}/role/${encodeURIComponent(roleId)}/assign`, {
      method: 'POST',
    })
  }

  /**
   * DELETE /api/users/{id}/role/{role_id}/revoke
   *
   * Admins only. System roles can't be revoked, except Admin by root users.
   */
  revokeRole(id: string, roleId: string): Promise<void> {
    return this.http.request(`api/users/${encodeURIComponent(id)}/role/${encodeURIComponent(roleId)}/revoke`, {
      method: 'DELETE',
    })
  }

  /**
   * GET /api/users/{id}/info
   *
   * Detailed information of the given user.
   *
   * @param id The UUID of the user
   * @param token Token to authorize with, if the request is made before the session is set up.
   */
  info(id: string, token?: string): Promise<UserInfo> {
    return this.http.request(`api/users/${encodeURIComponent(id)}/info`, { token })
  }
}
