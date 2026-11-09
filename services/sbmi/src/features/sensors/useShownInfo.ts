import { ref, watch } from 'vue'

import type { SensorGroupInfo } from '@/features/groups/types'
import { groups, sensors, session } from '@/state'

import type { SensorDetails } from './types'

/** The sensor or sensor group whose info should be shown */
export interface InfoTarget {
  kind: 'sensor' | 'group'
  id: string
}

/** The loaded info, what the info column shows */
export type ShownInfo =
  | {
      kind: 'sensor'
      details: SensorDetails
      /** Id of the data transformer for incoming data, null without one, undefined if unknown (guests, failed to load) */
      inboundTransformerId: string | null | undefined
    }
  | { kind: 'group'; group: SensorGroupInfo }

function shownId(shown: ShownInfo): string {
  return shown.kind === 'sensor' ? shown.details.sensor.id : shown.group.id
}

/**
 * Loads the info of the sensor or group next to the sensor list (SensorsView.vue). The shown info only changes once
 * the next one is loaded, also between a sensor and a group, so the panel doesn't collapse to "Loading ..." while
 * clicking through the list.
 *
 * @param target What should be shown, null for nothing
 * @param onFailed Called if the target can't be loaded and isn't shown already (unknown id, no access)
 */
export function useShownInfo(target: () => InfoTarget | null, onFailed: () => void) {
  const shown = ref<ShownInfo | null>(null)

  function isTarget(other: InfoTarget): boolean {
    const current = target()
    return current?.kind === other.kind && current.id === other.id
  }

  async function fetchInfo(loadTarget: InfoTarget): Promise<ShownInfo | null> {
    if (loadTarget.kind === 'group') {
      const group = await groups.info(loadTarget.id)
      return group && { kind: 'group', group }
    }
    const details = await sensors.info(loadTarget.id)
    if (!details) {
      return null
    }
    // Shown to logged-in users (editable only with Edit access), not to guests. Loaded before showing anything, so the
    // content changes at once. Not if something else was clicked meanwhile.
    const inboundTransformerId =
      session.isUser && isTarget(loadTarget) ? await sensors.inboundTransformer(loadTarget.id) : undefined
    return { kind: 'sensor', details, inboundTransformerId }
  }

  /** Loads the target (again, e.g. after it was edited) */
  async function reload(): Promise<void> {
    const loadTarget = target()
    if (!loadTarget) {
      // Closed: when opened again, the previous info isn't shown until the next one is loaded
      shown.value = null
      return
    }
    const loaded = await fetchInfo(loadTarget)
    // Switched to something else meanwhile (clicking through the list): its own load shows it
    if (!isTarget(loadTarget)) {
      return
    }
    if (loaded) {
      shown.value = loaded
    } else if (!shown.value || shown.value.kind !== loadTarget.kind || shownId(shown.value) !== loadTarget.id) {
      // Nothing to show (the error toast is shown by the HttpClient)
      onFailed()
    }
  }

  // As a string: the target is a new object on every call
  watch(
    () => {
      const current = target()
      return current ? `${current.kind}/${current.id}` : null
    },
    reload,
    { immediate: true },
  )

  return { shown, reload }
}
