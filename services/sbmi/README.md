# SBMI - SensBee Management Interface

A graphical management interface for SensBee, built with Vue 3, TypeScript and Bootstrap 5.

## Features

The interface shows all sensors on a map. The sections open as panels on top of it:

- **Login:** OpenID Connect providers configured in the backend, guest access and, if enabled, development login.
- **Sensors:** sensors as a tree of sensor groups, with search and a "Mine / All" filter. Create, edit and
  delete sensors and groups, see a sensor's details, permissions and API keys, and choose the data transformer
  for incoming data.
- **Data:** fetch, send and delete a sensor's data from its info panel, with the request shown for reuse.
- **Live events:** a timeline of the requests sensors receive (HTTP and MQTT), live over a WebSocket.
- **Data transformers:** write and test the scripts that transform incoming sensor data.
- **Users and roles** (admins): verify, edit and delete users, create roles and assign them.

## Running

With the other SensBee services: `docker compose up sb-service-sbmi` from the repository root, then open
http://localhost:8082. The backend URL is set in `public/config.json` (see Configuration).

## Development

Requires Node.js 22.12 or newer.

```
npm install
npm run dev         # dev server on http://localhost:5173
npm run type-check  # type check only
npm run build       # type check + production build into dist/
npm run preview     # serve dist/ locally
```

## Configuration

The backend URL and map settings are read at runtime from `config.json`:

```json
{
  "apiUrl": "http://localhost:8080",
  "map": {
    "startPos": [50.681775, 10.940129],
    "startZoom": 15,
    "sensorZoom": 16
  }
}
```

| Key              | Default                  | Meaning                                         |
|------------------|--------------------------|-------------------------------------------------|
| `apiUrl`         | `http://localhost:8080`  | Address of the backend as seen from the browser |
| `map.startPos`   | `[50.681775, 10.940129]` | Map center if no sensor is shown `[lat, lng]`   |
| `map.startZoom`  | `15`                     | Map zoom if no sensor is shown                  |
| `map.sensorZoom` | `16`                     | Map zoom when a sensor is shown                 |

All keys are optional, missing or invalid values keep their default.

The file is `public/config.json`. It is used by `npm run dev` and copied into the build.
`docker-compose.yml` also mounts it into the container, so changes apply after a page reload, without a rebuild.

## Docker

The image builds the app with Node and serves the result with nginx.

```
docker build -t sbmi .
docker run -p 8082:80 -v ./config.json:/usr/share/nginx/html/config.json:ro sbmi
```

`package-lock.json` must be committed, the build uses `npm ci`.

## Structure

The code is split by feature:

- `features/<name>/` holds everything that belongs to one section of the UI.
- `shared/` holds everything used by more than one feature.
- The files directly in `src/` plus `layout/` start the app and form the page frame.

```
src/
  main.ts           Starts the app.
  App.vue
  router.ts         Sidebar sections, routes and the login guard.
  state.ts          Creates all manager singletons and API classes (the only place that does).
  layout/           Main page frame: sidebar, user menu, theme switcher, toasts, map in the background.
  features/         One folder per section (auth, home, users, sensors, groups, ...).
    <feature>/
      *View.vue     Route components of the feature.
      *.vue         Components only used by this feature.
      *Api.ts       Typed calls to the SensBee backend. No Vue, no state.
      *Manager.ts   State of the feature. The only layer calling *Api.ts.
      *Form.ts      Form model classes (draft, validation, request conversion), one instance per form.
      types.ts      Request/response types only used by this feature.
  shared/           Used by more than one feature.
    api/            HttpClient (base URL, token and error reporting via hooks, wired in state.ts),
                    API types used by several features (e.g. error responses) and JWT decoding.
    components/     Reusable components (incl. the Ace code editor with v-model, CodeEditor.vue).
    state/          Managers for system-wide state (config, notifications, theme).
    MapController.ts  Wrapper for Leaflet (the background map).
    utils/          Pure helper functions.
    styles/         Global CSS.
```
