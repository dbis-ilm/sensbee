import { ref } from 'vue'

import type { Role, UserInfo } from '@/features/users/types'
import type { UsersApi } from '@/features/users/UsersApi'
import type { ApiError } from '@/shared/api/HttpClient'
import type { NotifyManager } from '@/shared/state/NotifyManager'
import { parseJwt } from '@/shared/api/jwt.ts'

import type { AuthApi } from './AuthApi'
import type { IdentityProvider } from './types'

/**
 * - none:  not logged in, the login page is shown
 * - guest: public access without a token
 * - user:  logged in with a JWT (OpenID Connect or development access)
 */
export type SessionKind = 'none' | 'guest' | 'user'

/**
 * Who may use a part of the UI:
 * - all:   everybody, including guests
 * - user:  logged in with a token (no guests)
 * - admin: users with the Admin system role
 */
export type Access = 'all' | 'user' | 'admin'

/** The logged-in user. Guests only have a name and no roles. */
export type SessionUser = Pick<UserInfo, 'name' | 'roles'> & Partial<Omit<UserInfo, 'name' | 'roles'>>

interface Session {
  kind: SessionKind
  token: string | null
  user: SessionUser | null
}

const STORAGE_KEY = 'sbmi.session'
const NO_SESSION: Session = { kind: 'none', token: null, user: null }

/**
 * Login state of the current browser. Persisted in localStorage.
 */
export class SessionManager {
  private readonly _session = ref<Session>(loadSession())

  // Running token validation, shared by all requests that fail at the same time
  private validation: Promise<boolean> | null = null

  constructor(
    private readonly authApi: AuthApi,
    private readonly usersApi: UsersApi,
    private readonly notify: NotifyManager,
  ) {}

  // --- State ---

  get kind(): SessionKind {
    return this._session.value.kind
  }

  get isLoggedIn(): boolean {
    return this.kind !== 'none'
  }

  get isGuest(): boolean {
    return this.kind === 'guest'
  }

  /** Logged in with a token (not a guest) */
  get isUser(): boolean {
    return this.kind === 'user'
  }

  get user(): Readonly<SessionUser> | null {
    return this._session.value.user
  }

  get userId(): string | null {
    return this._session.value.user?.id ?? null
  }

  /** Token for the Authorization header. Guests send none. */
  get authToken(): string | null {
    return this.isUser ? this._session.value.token : null
  }

  get isAdmin(): boolean {
    return this.hasSystemRole('Admin')
  }

  get isRoot(): boolean {
    return this.hasSystemRole('Root')
  }

  isSelf(id: string | null | undefined): boolean {
    return !!id && id === this.userId
  }

  canAccess(access: Access = 'all'): boolean {
    switch (access) {
      case 'all':
        return this.isLoggedIn
      case 'user':
        return this.isUser
      case 'admin':
        return this.isAdmin
    }
  }

  // --- Login / logout ---

  /**
   * Called once on startup, before the app is mounted.
   *
   * Takes over the token from an OpenID Connect redirect (`?jwt=`), otherwise checks that a stored
   * token is still accepted by the backend (it forgets all tokens on restart) and drops the session if not.
   */
  async restore(): Promise<void> {
    const url = new URL(window.location.href)
    const token = url.searchParams.get('jwt')
    if (token) {
      // Remove the token from the address bar (and browser history)
      url.searchParams.delete('jwt')
      history.replaceState(history.state, '', url.toString())

      // Loading the user info with the new token validates it
      await this.loginWithToken(token)
      return
    }

    if (!this.isUser) {
      return
    }

    if (!(await this.isTokenValid())) {
      this.expire()
    }
  }

  /** Creates a session from a valid JWT and loads the user information for it. */
  async loginWithToken(token: string): Promise<boolean> {
    let userId: string | undefined
    try {
      userId = parseJwt(token).sub
    } catch {
      // handled below
    }
    if (!userId) {
      this.clear()
      this.notify.error('Received an invalid login token.')
      return false
    }

    try {
      // The session is not set yet, so the token is passed explicitly
      const user = await this.usersApi.info(userId, token)
      this.setSession({ kind: 'user', token, user })
      return true
    } catch {
      // The error was already reported by the HttpClient
      this.clear()
      return false
    }
  }

  /** Public access without a token. Only public data is shown. */
  loginAsGuest(): void {
    this.setSession({ kind: 'guest', token: null, user: { name: 'Guest', roles: [] } })
  }

  /** Logs in as root user via the development endpoint (only available in development mode). */
  async tryDevLogin(): Promise<boolean> {
    this.clear()
    try {
      const resp = await this.authApi.devLogin()
      return await this.loginWithToken(resp.jwt)
    } catch {
      return false
    }
  }

  /** Starts the OpenID Connect login. The backend redirects back with `?jwt=`, see restore(). */
  loginWithIdentityProvider(idp: IdentityProvider): void {
    window.location.assign(idp.final_url)
  }

  async logout(): Promise<void> {
    if (this.isUser) {
      try {
        await this.authApi.logout({ silent: true })
      } catch {
        // The local session is cleared anyway
      }
    }

    saveSession({ ...NO_SESSION })

    // Reload so every manager starts without data of the previous user
    window.location.assign(`${import.meta.env.BASE_URL}login`)
  }

  /** Ends the session because the token is no longer valid. */
  expire(): void {
    if (!this.isUser) {
      return
    }
    this.clear()
    this.notify.warning('Your session has expired, please log in again.', 'Session expired')
  }

  /**
   * Called by the HttpClient for every failed request.
   *
   * The backend answers with 401 if the login is missing or no longer valid (403 for missing permissions), so on a
   * 401 the token is checked via GET /auth/validate.
   *
   * @returns true if the error ended the session (the error itself does not need to be shown then).
   */
  async handleApiError(error: ApiError): Promise<boolean> {
    if (error.status !== 401 || !this.isUser) {
      return false
    }
    if (await this.isTokenValid()) {
      return false
    }
    this.expire()
    return true
  }

  /**
   * Asks the backend whether the current token is still valid.
   * Concurrent calls share one request. If the backend can not answer, the token is assumed to be valid.
   */
  private isTokenValid(): Promise<boolean> {
    this.validation ??= this.authApi
      .validateToken({ silent: true })
      .then(() => true)
      .catch((error: ApiError) => error.status !== 401)
      .finally(() => {
        this.validation = null
      })
    return this.validation
  }

  listIdentityProviders(): Promise<IdentityProvider[]> {
    return this.authApi.listIdentityProviders({ silent: true })
  }

  /**
   * The backend has no endpoint to ask whether development access is enabled, so we try it.
   */
  async isDevLoginAvailable(): Promise<boolean> {
    try {
      const resp = await this.authApi.devLogin({ silent: true })
      return typeof resp?.jwt === 'string'
    } catch {
      return false
    }
  }

  // --- Internal ---

  private hasSystemRole(name: string): boolean {
    if (!this.isUser) {
      return false
    }
    const roles: Role[] = this._session.value.user?.roles ?? []
    return roles.some((role) => role.system && role.name === name)
  }

  private setSession(session: Session): void {
    this._session.value = session
    saveSession(session)
  }

  private clear(): void {
    this.setSession({ ...NO_SESSION })
  }
}

function loadSession(): Session {
  try {
    const raw = localStorage.getItem(STORAGE_KEY)
    if (raw) {
      const session = JSON.parse(raw) as Session
      if (session.kind === 'guest' && session.user) {
        return session
      }
      if (session.kind === 'user' && typeof session.token === 'string' && session.user) {
        return session
      }
    }
  } catch {
    // Unreadable or corrupt, start without a session
  }
  return { ...NO_SESSION }
}

function saveSession(session: Session): void {
  try {
    if (session.kind === 'none') {
      localStorage.removeItem(STORAGE_KEY)
    } else {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(session))
    }
  } catch {
    // Storage not available (e.g. private mode), the session only lives until reload
  }
}
