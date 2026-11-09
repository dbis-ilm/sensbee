export type EventProtocol = 'HTTP' | 'MQTT'

/** What the event did with the sensor's data */
export type EventOperation = 'ingest' | 'delete'

/**
 * Outcome of an event by its status code, shown as colour:
 * - ok:       2xx
 * - rejected: 4xx (HTTP only)
 * - failed:   5xx (MQTT reports every failure as 500)
 */
export type StatusClass = 'ok' | 'rejected' | 'failed'

/**
 * A log event as sent by the backend's WebSocket (LogEvent in sensor_mgmt/src/database/models/events.rs), live and as
 * history after subscribing.
 */
export interface LogEventMessage {
  /** OpenTelemetry propagation context, e.g. { traceparent: "00-<trace id>-<span id>-01" } */
  otel?: { context?: Record<string, string> }
  /** UTC without timezone (chrono NaiveDateTime) */
  t: string
  /** Rust Duration */
  dur?: { secs: number; nanos: number }
  proto: EventProtocol
  /** /api/sensors/<id>/data/ingest or /data/delete (HTTP), the MQTT topic /api/sensors/<id>/<api key> */
  path: string
  status: number
  /** The sent data, only for MQTT messages that were valid JSON */
  payload?: string | null
}

/** A log event of a sensor, as shown in the live events panel */
export interface LiveEvent {
  /** Unique per sensor: the backend sends the history again when subscribing again */
  key: string
  sensorId: string
  protocol: EventProtocol
  operation: EventOperation
  status: number
  statusClass: StatusClass
  /** Milliseconds since the epoch */
  time: number
  durationMs: number
  /** Without the API key of MQTT topics */
  path: string
  payload: string | null
  traceId: string | null
  /** The message as sent, with the path above */
  raw: LogEventMessage
}
