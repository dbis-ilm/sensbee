// All system-wide managers are created here as singletons.

import { HttpClient } from '@/shared/api/HttpClient'
import { MapController } from '@/shared/MapController.ts'
import { ConfigManager } from '@/shared/state/ConfigManager'
import { NotifyManager } from '@/shared/state/NotifyManager'
import { ThemeManager } from '@/shared/state/ThemeManager'

import { AuthApi } from '@/features/auth/AuthApi'
import { SessionManager } from '@/features/auth/SessionManager'
import { GroupsApi } from '@/features/groups/GroupsApi'
import { GroupsManager } from '@/features/groups/GroupsManager'
import { LiveEventsManager } from '@/features/liveEvents/LiveEventsManager'
import { TransformersApi } from '@/features/transformers/TransformersApi.ts'
import { TransformersManager } from '@/features/transformers/TransformersManager.ts'
import { RolesApi } from '@/features/roles/RolesApi'
import { RolesManager } from '@/features/roles/RolesManager'
import { SensorsApi } from '@/features/sensors/SensorsApi'
import { SensorsManager } from '@/features/sensors/SensorsManager'
import { UsersApi } from '@/features/users/UsersApi'
import { UsersManager } from '@/features/users/UsersManager'

export const config = new ConfigManager()
export const notify = new NotifyManager()
// Applies the stored color mode right away
export const theme = new ThemeManager()
// The background map is shared by all sections (sensors and groups put their markers on it)
export const map = new MapController(config.map)

const http = new HttpClient({
  url: (path) => config.url(path),
  getToken: () => session.authToken,
  onError: async (error) => {
    // A rejected token ends the session with its own message instead of the error toast
    if (await session.handleApiError(error)) {
      return
    }
    notify.error(error.message)
  },
})

const authApi = new AuthApi(http)
const dataTransformersApi = new TransformersApi(http)
const groupsApi = new GroupsApi(http)
const rolesApi = new RolesApi(http)
const sensorsApi = new SensorsApi(http)
const usersApi = new UsersApi(http)

export const session: SessionManager = new SessionManager(authApi, usersApi, notify)

export const roles = new RolesManager(rolesApi, notify)
export const users = new UsersManager(usersApi, notify)
export const dataTransformers = new TransformersManager(dataTransformersApi, notify)
export const sensors = new SensorsManager(sensorsApi, notify)
export const groups = new GroupsManager(groupsApi, sensors, notify)
export const liveEvents = new LiveEventsManager(config, session)
