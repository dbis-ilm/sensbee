import { computed, watch } from 'vue'
import { createRouter, createWebHistory, type RouteRecordSingleView } from 'vue-router'

import type { Access } from '@/features/auth/SessionManager'
import HomeView from '@/features/home/HomeView.vue'
import AppLayout from '@/layout/AppLayout.vue'
import { session } from '@/state'

// Adds our fields to the type of route.meta (vue-router's RouteMeta). Not referenced by name, so IDEs report it as unused.
declare module 'vue-router' {
  interface RouteMeta {
    /** Reachable without being logged in */
    public?: boolean
    /** Who may open the route, see SessionManager.canAccess() */
    access?: Access
    title?: string
    /** Bootstrap icon class */
    icon?: string
  }
}

// --- Sections ---

/** A section of the main page, listed in the sidebar and reachable under its own URL. */
export interface Section {
  /** Route name */
  name: string
  /** URL path, may end with route params (e.g. an optional `:id?`) */
  path: string
  title: string
  /** Bootstrap icon class */
  icon: string
  access: Access
  /** Loaded when the section is opened the first time, so the app starts without the code of all sections */
  component: RouteRecordSingleView['component']
}

// Sidebar order
export const SECTIONS: readonly Section[] = [
  {
    name: 'users',
    path: 'users',
    title: 'Users',
    icon: 'bi-people-fill',
    access: 'admin',
    component: () => import('@/features/users/UsersView.vue'),
  },
  {
    name: 'roles',
    path: 'roles',
    title: 'Roles',
    icon: 'bi-tags-fill',
    access: 'admin',
    component: () => import('@/features/roles/RolesView.vue'),
  },
  {
    name: 'sensors',
    // Optional id: /sensors/<id> shows the info of that sensor, /sensors/group/<id> the info of that sensor group.
    // One route for both, so switching between them doesn't close and reopen the section.
    path: 'sensors/:kind(group)?/:id?',
    title: 'Sensors',
    icon: 'bi-broadcast',
    access: 'all',
    component: () => import('@/features/sensors/SensorsView.vue'),
  },
  {
    name: 'transformers',
    // Optional id: /transformers/<id> opens that transformer in the editor
    path: 'transformers/:id?',
    title: 'Data Transformer',
    icon: 'bi-envelope-paper',
    access: 'user',
    component: () => import('@/features/transformers/TransformersView.vue'),
  },
]

/** Sections the current user may open */
export const visibleSections = computed(() => SECTIONS.filter((section) => session.canAccess(section.access)))

// --- Routes ---

export const router = createRouter({
  history: createWebHistory(import.meta.env.BASE_URL),
  routes: [
    { path: '/login', name: 'login', component: () => import('@/features/auth/LoginView.vue'), meta: { public: true } },
    {
      // Main page: sidebar + map, the sections are shown on top of the map. Not loaded lazily: it is what logged-in
      // users see first.
      path: '/',
      component: AppLayout,
      children: [
        { path: '', name: 'home', component: HomeView },
        ...SECTIONS.map((section) => ({
          path: section.path,
          name: section.name,
          component: section.component,
          meta: { access: section.access, title: section.title, icon: section.icon },
        })),
      ],
    },
    { path: '/:pathMatch(.*)*', redirect: '/' },
  ],
})

/** Where to go after login. Only internal paths are accepted. */
function redirectTarget(value: unknown): string {
  return typeof value === 'string' && value.startsWith('/') && !value.startsWith('//') ? value : '/'
}

function loginRoute(from: string) {
  return { name: 'login', query: from !== '/' ? { redirect: from } : {} }
}

router.beforeEach((to) => {
  if (!session.isLoggedIn) {
    return to.meta.public ? true : loginRoute(to.fullPath)
  }

  // --- Logged in from here on ---

  if (to.name === 'login') {
    return redirectTarget(to.query.redirect)
  }
  // Not allowed to open this section (e.g. a guest opening /users)
  if (to.meta.access && !session.canAccess(to.meta.access)) {
    return { name: 'home' }
  }
  return true
})

// Follow login / session expiry while the app is open, so views never have to navigate themselves
watch(
  () => session.isLoggedIn,
  (loggedIn) => {
    const current = router.currentRoute.value
    if (loggedIn && current.name === 'login') {
      void router.replace(redirectTarget(current.query.redirect))
    } else if (!loggedIn && !current.meta.public) {
      void router.replace(loginRoute(current.fullPath))
    }
  },
)
