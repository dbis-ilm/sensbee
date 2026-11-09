// Height of all Bootstrap dropdown menus (also SelectMenu.vue). CSS only knows the screen, not where the button is,
// and Popper only chooses the side (below the button, or above if there is more room there), it never changes the
// size: a long menu would overflow the screen. Before a menu opens, its maximum height is set to the larger room above
// or below its button, so it fits on the side Popper takes and scrolls inside if needed. Shorter menus are not
// affected. The max-height in the CSS of the menus stays as fallback.

/** Distance to the screen edge, including the gap Bootstrap leaves between button and menu */
const MARGIN = 8

/** Like Bootstrap: the menu is the next .dropdown-menu after the toggle (an input group can contain several) */
function menuOf(toggle: Element): HTMLElement | null {
  for (let next = toggle.nextElementSibling; next; next = next.nextElementSibling) {
    if (next instanceof HTMLElement && next.classList.contains('dropdown-menu')) {
      return next
    }
  }
  return null
}

function fitMenu(event: Event): void {
  if (!(event.target instanceof Element)) {
    return
  }
  const menu = menuOf(event.target)
  if (!menu) {
    return
  }
  const button = event.target.getBoundingClientRect()
  const room = Math.max(window.innerHeight - button.bottom, button.top) - MARGIN
  menu.style.maxHeight = `${Math.max(room, 0)}px`
}

/** Once at startup. Bootstrap's dropdown events bubble, so one listener covers all menus. */
export function fitDropdownMenus(): void {
  document.addEventListener('show.bs.dropdown', fitMenu)
}
