import { ref } from 'vue'

export type ToastVariant = 'success' | 'warning' | 'danger'

export interface Toast {
  id: number
  variant: ToastVariant
  title: string
  body: string
}

const SUCCESS_AUTOHIDE_MS: number | null = 2500
const WARNING_AUTOHIDE_MS: number | null = 2500
const ERROR_AUTOHIDE_MS: number | null = null // Errors not automatically hidden

/**
 * User feedback as toasts (rendered by ToastHost.vue).
 *
 * Success toasts hide automatically, warnings and errors stay until they are closed.
 */
export class NotifyManager {
  private readonly _toasts = ref<Toast[]>([])
  private nextId = 1

  get toasts(): readonly Toast[] {
    return this._toasts.value
  }

  success(body: string, title = 'Success Response'): void {
    const id = this.push('success', title, body)
    this.delayedDismiss(id, SUCCESS_AUTOHIDE_MS)
  }

  warning(body: string, title = 'Warning'): void {
    const id = this.push('warning', title, body)
    this.delayedDismiss(id, WARNING_AUTOHIDE_MS)
  }

  error(body: string, title = 'Error'): void {
    const id = this.push('danger', title, body)
    this.delayedDismiss(id, ERROR_AUTOHIDE_MS)
  }

  delayedDismiss(id: number, delay: number | null) : void {
    if (delay != null) window.setTimeout(() => this.dismiss(id), delay)
  }

  dismiss(id: number): void {
    this._toasts.value = this._toasts.value.filter((t) => t.id !== id)
  }

  private push(variant: ToastVariant, title: string, body: string): number {
    const id = this.nextId++
    this._toasts.value.push({ id, variant, title, body })
    return id
  }
}
