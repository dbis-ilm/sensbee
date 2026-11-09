import { ref, type Ref } from 'vue'

/**
 * A list loaded from the backend, as held by the managers.
 *
 * Loads are shared: while one is running, further calls wait for it instead of starting another one (e.g. map and
 * section on page load).
 */
export class LoadedList<T> {
  // Deep, so changes to the items show up as well. Cast: Vue's UnwrapRef<T[]> can't be resolved for a generic T.
  private readonly _items = ref<T[]>([]) as Ref<T[]>
  private readonly _loading = ref(false)

  // Running load, shared by everyone who asks at the same time
  private request: Promise<void> | null = null

  /** @param fetch Loads the list, failures are reported by the HttpClient */
  constructor(private readonly fetch: () => Promise<T[]>) {}

  get items(): readonly T[] {
    return this._items.value
  }

  get loading(): boolean {
    return this._loading.value
  }

  /** Loads the list. On failure the previous list is kept. */
  load(): Promise<void> {
    this.request ??= this.fetchItems().finally(() => {
      this.request = null
    })
    return this.request
  }

  /** Loads the list after a change, so it is included (load() could return a load that started before the change) */
  async reloadAfterChange(): Promise<void> {
    // A load that is still running started before the change, so load again after it
    await this.request
    await this.load()
  }

  private async fetchItems(): Promise<void> {
    this._loading.value = true
    try {
      this._items.value = await this.fetch()
    } catch {
      // Already reported by the HttpClient
    } finally {
      this._loading.value = false
    }
  }
}
