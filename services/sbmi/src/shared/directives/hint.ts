import { Popover } from 'bootstrap'
import type { Directive } from 'vue'

// Explanation of a badge, label or icon (v-hint="text"): tooltip of the browser (title) on desktop, popover when
// tapped on touch screens. Touch screens have no hover, so they never show title tooltips. The popover opens with the
// focus (tap) and closes when the focus leaves, e.g. by tapping somewhere else.

/** Touch screens (no mouse). Checked when an element is mounted. */
const touchScreen = window.matchMedia('(pointer: coarse)')

/** Whether the element shows its hint as popover (touch screens), not as tooltip */
export function hasPopoverHint(el: Element): boolean {
  return Popover.getInstance(el) !== null
}

export const vHint: Directive<HTMLElement, string> = {
  mounted(el, binding) {
    if (!touchScreen.matches) {
      el.title = binding.value
      return
    }
    // Focusable, so a tap or click gives it the focus
    el.tabIndex = 0
    new Popover(el, { content: binding.value, trigger: 'focus', placement: 'top' })
  },

  updated(el, binding) {
    if (binding.value === binding.oldValue) {
      return
    }
    const popover = Popover.getInstance(el)
    if (popover) {
      popover.setContent({ '.popover-body': binding.value })
    } else {
      el.title = binding.value
    }
  },

  beforeUnmount(el) {
    Popover.getInstance(el)?.dispose()
  },
}
