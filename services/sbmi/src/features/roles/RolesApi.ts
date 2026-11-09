import type { Role } from '@/features/users/types'
import type { HttpClient } from '@/shared/api/HttpClient'

export class RolesApi {
  constructor(private readonly http: HttpClient) {}

  /**
   * GET /api/roles/list
   *
   * All roles, including the system roles. Every logged-in user may list them.
   */
  list(): Promise<Role[]> {
    return this.http.request('api/roles/list')
  }

  /**
   * POST /api/roles/create
   *
   * Admins only.
   *
   * @returns The new role
   */
  create(name: string): Promise<Role> {
    return this.http.request('api/roles/create', { method: 'POST', body: { name } })
  }

  /**
   * DELETE /api/roles/{id}/delete
   *
   * Admins only. System roles can't be deleted. The role is also removed from all users and sensor permissions.
   */
  delete(id: string): Promise<void> {
    return this.http.request(`api/roles/${encodeURIComponent(id)}/delete`, { method: 'DELETE' })
  }
}
