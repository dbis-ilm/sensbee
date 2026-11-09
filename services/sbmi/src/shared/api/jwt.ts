export interface JwtPayload {
  /** User id */
  sub?: string
  /** Expiry as unix timestamp in seconds */
  exp?: number
  [claim: string]: unknown
}

/**
 * Decodes the payload of a JWT without verifying it.
 *
 * from https://stackoverflow.com/questions/38552003/how-to-decode-jwt-token-in-javascript-without-using-a-library
 */
export function parseJwt(token: string): JwtPayload {
  const base64Url = token.split('.')[1]
  if (!base64Url) {
    throw new Error('Invalid JWT')
  }
  const base64 = base64Url.replace(/-/g, '+').replace(/_/g, '/')
  const jsonPayload = decodeURIComponent(
    window
      .atob(base64)
      .split('')
      .map((c) => '%' + ('00' + c.charCodeAt(0).toString(16)).slice(-2))
      .join(''),
  )
  return JSON.parse(jsonPayload) as JwtPayload
}
