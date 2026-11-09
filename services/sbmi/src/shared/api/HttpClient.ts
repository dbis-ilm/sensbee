import type { ErrorResponse } from './types'

/** Error of a failed backend request. `status` is 0 if the backend could not be reached. */
export class ApiError extends Error {
  constructor(
    readonly status: number,
    message: string,
    readonly body?: unknown,
  ) {
    super(message)
    this.name = 'ApiError'
  }
}

export interface RequestOptions {
  method?: 'GET' | 'POST' | 'DELETE'
  /** Sent as JSON */
  body?: unknown
  /** The caller handles errors itself: the onError hook is not called (no toast, no session check) */
  silent?: boolean
  /** Use this token instead of the one of the current session */
  token?: string
}

/** Options the API classes pass through from the managers. */
export type CallOptions = Pick<RequestOptions, 'silent'>

export interface HttpClientHooks {
  /** Base URL resolution, see ConfigManager.url() */
  url: (path: string) => URL
  /** Token for the Authorization header, null to send none (e.g. guests) */
  getToken: () => string | null
  /** Called for every failed, non-silent request. The error is thrown after the hook has finished. */
  onError: (error: ApiError) => void | Promise<void>
}

/**
 * Makes requests against the SensBee backend.
 *
 * Kept free of app state: base URL, token and error reporting are provided via hooks,
 * which are wired up in state.ts.
 */
export class HttpClient {
  constructor(private readonly hooks: HttpClientHooks) {}

  /**
   * @returns The parsed JSON body for status 200, undefined for other 2xx responses.
   * @throws ApiError
   */
  async request<T>(path: string, options: RequestOptions = {}): Promise<T> {
    const { method = 'GET', body, silent = false } = options

    const headers: Record<string, string> = {}
    // Only with a body: requests without it (and without a token) don't need a CORS preflight then
    if (body !== undefined) {
      headers['Content-Type'] = 'application/json'
    }
    const token = options.token ?? this.hooks.getToken()
    if (token) {
      headers['Authorization'] = token
    }

    try {
      let response: Response
      try {
        response = await fetch(this.hooks.url(path), {
          method,
          headers,
          body: body !== undefined ? JSON.stringify(body) : undefined,
        })
      } catch (error) {
        throw new ApiError(0, `Backend not reachable (${String(error)})`)
      }

      if (response.status === 200) {
        return (await response.json()) as T
      }
      if (response.ok) {
        return undefined as T
      }

      const errorBody: unknown = await response.json().catch(() => undefined)
      throw new ApiError(response.status, `${response.status} ${describeErrorBody(errorBody)}`, errorBody)
    } catch (error) {
      const apiError = error instanceof ApiError ? error : new ApiError(0, String(error))
      if (silent) {
        // Expected by the caller, only visible with verbose logging
        console.debug(`[api] ${method} ${path} failed`, apiError)
      } else {
        console.error(`[api] ${method} ${path} failed`, apiError)
        await this.hooks.onError(apiError)
      }
      throw apiError
    }
  }
}

/**
 * The message of the backend's ErrorResponse. Errors not created by SensBee itself (e.g. invalid path or query
 * parameters, a proxy) have none, their body is still part of the logged ApiError.
 */
function describeErrorBody(body: unknown): string {
  const message = (body as Partial<ErrorResponse> | null | undefined)?.message
  return typeof message === 'string' ? message : '(No error message)'
}
