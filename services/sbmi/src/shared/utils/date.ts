/**
 * Parses a backend timestamp (chrono NaiveDateTime, UTC without timezone, e.g. "2025-10-01T12:34:56.123456").
 *
 * @returns Milliseconds since the epoch, NaN if it isn't a valid timestamp
 */
export function parseBackendTimestamp(timestamp: string): number {
  const hasTimezone = /([zZ]|[+-]\d\d:?\d\d)$/.test(timestamp)
  return new Date(hasTimezone ? timestamp : `${timestamp}Z`).getTime()
}

/** Formats a backend timestamp (see parseBackendTimestamp()) in the browser's locale and timezone. */
export function formatBackendTimestamp(timestamp: string): string {
  const time = parseBackendTimestamp(timestamp)
  return Number.isNaN(time) ? timestamp : new Date(time).toLocaleString()
}
