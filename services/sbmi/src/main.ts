import '@fontsource-variable/noto-sans'
import 'bootstrap/dist/css/bootstrap.min.css'
import 'bootstrap-icons/font/bootstrap-icons.min.css'
// Bootstrap's JS (with Popper): enables the data-bs-* attributes (e.g. dropdowns) and provides Modal, Offcanvas, ...
import 'bootstrap'
import 'leaflet/dist/leaflet.css'
import './shared/styles/theme.css'
import './shared/styles/utilities.css'
import './shared/styles/info-panel.css'

import { createApp } from 'vue'

import App from './App.vue'
import { router } from './router'
import { fitDropdownMenus } from './shared/utils/dropdownHeight'
import { config, session } from './state'

// Dropdown menus as high as the room next to their button allows
fitDropdownMenus()

async function start(): Promise<void> {
  // The backend URL must be known before anything talks to the API
  await config.load()

  // Pick up an OpenID Connect login (?jwt=) and drop invalid sessions before the router decides where to go
  await session.restore()

  createApp(App).use(router).mount('#app')
}

void start()