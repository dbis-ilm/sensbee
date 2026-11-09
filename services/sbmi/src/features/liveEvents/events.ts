import { parseBackendTimestamp } from '@/shared/utils/date'

import type { EventOperation, LiveEvent, LogEventMessage, StatusClass } from './types'

const SENSOR_PATH = '/api/sensors/'
const UUID_LENGTH = 36
/** Shown instead of the API key in MQTT topics */
const HIDDEN_KEY = '•••'

function isLogEventMessage(value: unknown): value is LogEventMessage {
  const message = value as Partial<LogEventMessage> | null
  return (
    typeof message === 'object' &&
    message !== null &&
    typeof message.path === 'string' &&
    typeof message.t === 'string' &&
    typeof message.status === 'number'
  )
}

/**
 * Reads a message of the WebSocket. Like the old SBMI (pathToSymbols()), the sensor id and the operation are taken
 * from the path: /api/sensors/<id>/data/ingest, /data/delete, or for MQTT the topic /api/sensors/<id>[/<api key>].
 *
 * @returns null for messages that aren't events of a sensor
 */
export function parseLogEvent(value: unknown): LiveEvent | null {
  if (!isLogEventMessage(value) || !value.path.startsWith(SENSOR_PATH)) {
    return null
  }
  const time = parseBackendTimestamp(value.t)
  if (Number.isNaN(time)) {
    return null
  }

  const idEnd = SENSOR_PATH.length + UUID_LENGTH
  const sensorId = value.path.substring(SENSOR_PATH.length, idEnd)
  const rest = value.path.substring(idEnd)
  const protocol = value.proto === 'MQTT' ? 'MQTT' : 'HTTP'
  const operation: EventOperation = rest.startsWith('/data/delete') ? 'delete' : 'ingest'
  // The rest of an MQTT topic is the API key
  const path = protocol === 'MQTT' && rest.replace(/\/$/, '') !== '' ? `${SENSOR_PATH}${sensorId}/${HIDDEN_KEY}` : value.path
  const traceparent = value.otel?.context?.traceparent

  return {
    key: `${value.t}|${path}|${value.status}`,
    sensorId,
    protocol,
    operation,
    status: value.status,
    statusClass: statusClass(value.status),
    time,
    durationMs: (value.dur?.secs ?? 0) * 1000 + (value.dur?.nanos ?? 0) / 1e6,
    path,
    payload: typeof value.payload === 'string' ? value.payload : null,
    traceId: typeof traceparent === 'string' ? (traceparent.split('-')[1] ?? null) : null,
    raw: { ...value, path },
  }
}

export const OPERATION_LABELS: Record<EventOperation, string> = {
  ingest: 'Ingest',
  delete: 'Delete',
}

// --- Status ---

/** Least to most severe */
export const STATUS_ORDER: readonly StatusClass[] = ['ok', 'rejected', 'failed']

export const STATUS_LABELS: Record<StatusClass, string> = {
  ok: 'Success (2xx)',
  rejected: 'Rejected (4xx)',
  failed: 'Server error (5xx)',
}

export function statusClass(status: number): StatusClass {
  if (status >= 500) {
    return 'failed'
  }
  return status >= 400 ? 'rejected' : 'ok'
}

/** The most severe status of the events */
export function worstStatus(events: readonly LiveEvent[]): StatusClass {
  let worst = 0
  for (const event of events) {
    worst = Math.max(worst, STATUS_ORDER.indexOf(event.statusClass))
  }
  return STATUS_ORDER[worst] ?? 'ok'
}

const STATUS_TEXTS: Record<number, string> = {
  400: 'Bad request',
  401: 'Unauthorized',
  403: 'Forbidden',
  404: 'Sensor not found',
  413: 'Too much data',
  500: 'Server error',
}

/** Short meaning of the status code, e.g. "Data stored" */
export function statusText(event: Pick<LiveEvent, 'status' | 'operation'>): string {
  if (event.status >= 200 && event.status < 300) {
    if (event.operation === 'delete') {
      return 'Data deleted'
    }
    // Ingest: 204 if nothing was stored
    return event.status === 204 ? 'Nothing stored' : 'Data stored'
  }
  return STATUS_TEXTS[event.status] ?? (event.status >= 500 ? 'Server error' : 'Rejected')
}

/** Explanation of statuses that need one, null otherwise */
export function statusHint(event: Pick<LiveEvent, 'status' | 'protocol' | 'operation'>): string | null {
  if (event.status === 204 && event.operation === 'ingest') {
    return 'The data was received, but nothing was stored, e.g. because the data transformer returned no entries.'
  }
  if (event.protocol === 'MQTT' && event.status >= 500) {
    return (
      "MQTT reports every failure as 500, also a wrong API key or data that doesn't match the columns. The " +
      'backend log has the reason.'
    )
  }
  return null
}
