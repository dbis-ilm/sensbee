import { ref } from 'vue'

/** auto follows the operating system setting */
export type ThemeMode = 'auto' | 'light' | 'dark'

const STORAGE_KEY = 'sbmi.theme'
const MODES: readonly ThemeMode[] = ['auto', 'light', 'dark']

/**
 * Bootstrap color mode (light / dark), ported from Bootstrap's color mode toggler.
 * The theme is applied as soon as the manager is created, before the app is mounted.
 */
export class ThemeManager {
  private readonly _mode = ref<ThemeMode>(loadMode())
  private readonly systemDark = window.matchMedia('(prefers-color-scheme: dark)')

  constructor() {
    this.apply()
    this.systemDark.addEventListener('change', () => {
      if (this._mode.value === 'auto') {
        this.apply()
      }
    })
  }

  get mode(): ThemeMode {
    return this._mode.value
  }

  setMode(mode: ThemeMode): void {
    this._mode.value = mode
    try {
      localStorage.setItem(STORAGE_KEY, mode)
    } catch {
      // Storage not available, the choice only lives until reload
    }
    this.apply()
  }

  private apply(): void {
    const mode = this._mode.value
    const theme = mode === 'auto' ? (this.systemDark.matches ? 'dark' : 'light') : mode
    document.documentElement.setAttribute('data-bs-theme', theme)
  }
}

function loadMode(): ThemeMode {
  try {
    const stored = localStorage.getItem(STORAGE_KEY)
    if (stored && (MODES as readonly string[]).includes(stored)) {
      return stored as ThemeMode
    }
  } catch {
    // Storage not available
  }
  return 'auto'
}
