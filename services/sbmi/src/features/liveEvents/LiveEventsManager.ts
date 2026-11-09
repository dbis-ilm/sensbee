import { ref, shallowReactive } from 'vue'

import type { SessionManager } from '@/features/auth/SessionManager'
import type { ConfigManager } from '@/shared/state/ConfigManager'

import { parseLogEvent } from './events'
import type { LiveEvent } from './types'

/** Waits before reconnecting, the last one is repeated */
const RECONNECT_DELAYS_MS = [1000, 2000, 5000, 10000, 30000]
/** Older events of a sensor are dropped beyond this */
const MAX_EVENTS_PER_SENSOR = 5000
/**
 * Incoming events are collected and added together after this time. Every change redraws the panel, sensors sending
 * many messages per second would otherwise redraw it for each of them.
 */
const FLUSH_DELAY_MS = 100
/** Close code (policy violation) the backend sends without a valid token, retrying won't help then */
const CLOSE_UNAUTHORIZED = 1008
/**
 * A connection open at least this long resets the reconnect delays. The backend may accept a connection and close it
 * right away (e.g. no event listener available), resetting already on open would retry that every second.
 */
const STABLE_CONNECTION_MS = 10000

/** waiting: the connection was lost or couldn't be opened, reconnecting after a delay */
export type ConnectionState = 'closed' | 'connecting' | 'open' | 'waiting'

/**
 * Live events (data ingested / deleted) of the sensors chosen in the sensor info, from the WebSocket of the backend's
 * logging & events service (sensor_mgmt/src/handler/live_events_hdl.rs).
 *
 * Protocol: sending {"sensor": "<id>"} subscribes to the sensor, sending it again unsubscribes. The backend confirms
 * nothing; subscribing also sends the last 10 events of the sensor. Sensors the user may not read are silently ignored,
 * so only readable sensors should be added.
 *
 * The socket is only open while sensors are shown. A new socket has no subscriptions, so after reconnecting all
 * shown sensors are subscribed again.
 */
export class LiveEventsManager {
  /** In the order they were added */
  private readonly _sensorIds = ref<string[]>([])
  // By sensor id, sorted by time. The arrays are replaced as a whole.
  private readonly _events = shallowReactive(new Map<string, readonly LiveEvent[]>())
  /** Keys of the known events by sensor id, the history is sent again on every subscribe */
  private readonly keys = new Map<string, Set<string>>()

  /** Received, not added yet (see FLUSH_DELAY_MS) */
  private pending: LiveEvent[] = []
  private flushTimer: number | null = null

  private socket: WebSocket | null = null
  private reconnectTimer: number | null = null
  private failedAttempts = 0

  private readonly _state = ref<ConnectionState>('closed')
  /** Events added so far, without the ones already known */
  private readonly _addedCount = ref(0)

  constructor(
    private readonly config: ConfigManager,
    private readonly session: SessionManager,
  ) {}

  get sensorIds(): readonly string[] {
    return this._sensorIds.value
  }

  get state(): ConnectionState {
    return this._state.value
  }

  /** Only grows, the difference of two values is the number of events added in between */
  get addedCount(): number {
    return this._addedCount.value
  }

  isShown(sensorId: string): boolean {
    return this._sensorIds.value.includes(sensorId)
  }

  /** Sorted by time */
  events(sensorId: string): readonly LiveEvent[] {
    return this._events.get(sensorId) ?? []
  }

  toggle(sensorId: string): void {
    if (this.isShown(sensorId)) {
      this.remove(sensorId)
    } else {
      this.add(sensorId)
    }
  }

  /** Only for logged-in users: the socket needs a token */
  add(sensorId: string): void {
    if (this.isShown(sensorId) || !this.session.isUser) {
      return
    }
    this._sensorIds.value.push(sensorId)
    this._events.set(sensorId, [])
    this.keys.set(sensorId, new Set())
    if (this.socket?.readyState === WebSocket.OPEN) {
      this.send(sensorId)
    } else {
      // Subscribes all shown sensors once open
      this.connect()
    }
  }

  remove(sensorId: string): void {
    if (!this.isShown(sensorId)) {
      return
    }
    this._sensorIds.value = this._sensorIds.value.filter((id) => id !== sensorId)
    this._events.delete(sensorId)
    this.keys.delete(sensorId)
    if (this._sensorIds.value.length === 0) {
      this.disconnect()
    } else if (this.socket?.readyState === WebSocket.OPEN) {
      // Sending the sensor again unsubscribes
      this.send(sensorId)
    }
  }

  /** Stops showing all sensors */
  clear(): void {
    this._sensorIds.value = []
    this._events.clear()
    this.keys.clear()
    this.pending = []
    if (this.flushTimer !== null) {
      window.clearTimeout(this.flushTimer)
      this.flushTimer = null
    }
    this.disconnect()
  }

  // --- Socket ---

  private connect(): void {
    // Already open or opening, or waiting to reconnect
    if (this.socket || this.reconnectTimer !== null) {
      return
    }
    const token = this.session.authToken
    if (!token) {
      this._state.value = 'closed'
      return
    }
    const url = this.config.url('api/les/v1/stream/ws')
    url.protocol = url.protocol === 'https:' ? 'wss:' : 'ws:'
    // Browsers can't send headers with a WebSocket, the backend also takes the token as query parameter
    url.searchParams.set('jwt', token)

    const socket = new WebSocket(url)
    this.socket = socket
    this._state.value = 'connecting'
    let openedAt: number | null = null
    socket.onopen = () => {
      openedAt = Date.now()
      this._state.value = 'open'
      for (const sensorId of this._sensorIds.value) {
        this.send(sensorId)
      }
    }
    socket.onmessage = (message: MessageEvent) => {
      // A socket closed by disconnect() can still deliver messages it already received
      if (this.socket === socket) {
        this.receive(message.data)
      }
    }
    socket.onclose = (event: CloseEvent) => {
      // Not closed by disconnect()
      if (this.socket !== socket) {
        return
      }
      this.socket = null
      if (event.code === CLOSE_UNAUTHORIZED) {
        this.clear()
        this.session.expire()
        return
      }
      if (openedAt !== null && Date.now() - openedAt >= STABLE_CONNECTION_MS) {
        this.failedAttempts = 0
      }
      this.scheduleReconnect()
    }
  }

  private scheduleReconnect(): void {
    if (this._sensorIds.value.length === 0 || !this.session.isUser) {
      this._state.value = 'closed'
      return
    }
    const delay = RECONNECT_DELAYS_MS[Math.min(this.failedAttempts, RECONNECT_DELAYS_MS.length - 1)]
    this.failedAttempts++
    console.debug(`[live events] connection lost, reconnecting in ${delay} ms`)
    this._state.value = 'waiting'
    this.reconnectTimer = window.setTimeout(() => {
      this.reconnectTimer = null
      this.connect()
    }, delay)
  }

  private disconnect(): void {
    if (this.reconnectTimer !== null) {
      window.clearTimeout(this.reconnectTimer)
      this.reconnectTimer = null
    }
    const socket = this.socket
    this.socket = null
    socket?.close()
    this.failedAttempts = 0
    this._state.value = 'closed'
  }

  private send(sensorId: string): void {
    this.socket?.send(JSON.stringify({ sensor: sensorId }))
  }

  private receive(data: unknown): void {
    if (typeof data !== 'string') {
      return
    }
    let message: unknown
    try {
      message = JSON.parse(data)
    } catch {
      console.warn('[live events] unreadable message', data)
      return
    }
    const event = parseLogEvent(message)
    if (!event) {
      return
    }
    this.pending.push(event)
    this.flushTimer ??= window.setTimeout(() => this.flush(), FLUSH_DELAY_MS)
  }

  /** Adds the received events, one change per sensor */
  private flush(): void {
    this.flushTimer = null
    const added = new Map<string, LiveEvent[]>()
    let count = 0
    for (const event of this.pending) {
      const keys = this.keys.get(event.sensorId)
      // Not shown (anymore), or already known from the history
      if (!keys || keys.has(event.key)) {
        continue
      }
      keys.add(event.key)
      count++
      const list = added.get(event.sensorId)
      if (list) {
        list.push(event)
      } else {
        added.set(event.sensorId, [event])
      }
    }
    this.pending = []
    this._addedCount.value += count

    for (const [sensorId, events] of added) {
      const list = [...this.events(sensorId), ...events]
      // Live events arrive in order, the history newest first
      if (list.some((event, index) => index > 0 && list[index - 1]!.time > event.time)) {
        list.sort((a, b) => a.time - b.time)
      }
      if (list.length > MAX_EVENTS_PER_SENSOR) {
        const keys = this.keys.get(sensorId)
        for (const dropped of list.splice(0, list.length - MAX_EVENTS_PER_SENSOR)) {
          keys?.delete(dropped.key)
        }
      }
      this._events.set(sensorId, list)
    }
  }
}
