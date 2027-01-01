# @bubsie/db

## 0.2.4

### Patch Changes

- 3120125: Configure partner timer updates on the server. Android can receive silent refresh signals through Firebase and iPhone can start and end Live Activities through Apple. Self-hosted users can opt in on each phone or keep background updates off.

## 0.2.3

### Patch Changes

- f9b2090: Android timers stay silent while running and disappear when finished.
  Use ntfy with your own Bubsie server for partner updates while the app sleeps.
  Show a sleep icon and elapsed time on supported phones, or keep timers in the
  notification area.

## 0.2.2

### Patch Changes

- 0d1290e: Sign in with a link or a six-digit code from the same email. On a phone,
  the link opens Bubsie where verified links are configured. If it opens a
  browser, you can still enter the code in the app. Operators can configure
  multiple Play app signing fingerprints for Android links and passkeys.

## 0.2.1

### Patch Changes

- 336d035: Caregivers can see and finish each other's timers while Bubsie is open
  and connected. Pauses, resumes and side changes sync across the browser,
  iOS and Android. Self-hosters should apply the shared caregiver timers
  migration and upgrade the API before updating the apps.

## 0.2.0

### Minor Changes

- 4350697: Add Bubsie for iOS, Android and the browser with Rune. Open `/rune` for the
  canvas app with accessible controls, shared family logs, offline entry,
  station pairing, history and growth charts. Servers can opt into verified
  app links and native passkeys. Existing web sign-in links still work.
  Choose a self-hosted server under Advanced on the sign-in screen. Bubsie
  remembers the URL even before the first login.

  Tap a log entry to edit it in a slide-up sheet. Your place in the log
  stays put, and Save and Delete remain visible while you type.

  Running timers stay visible even after 100 newer entries. Self-hosted
  installations should update the API before the web and mobile apps so
  the new clients can request older timers with `includeRunning`. An
  app that reaches an older API keeps new logs on the device until the
  server is updated.

  Add a shared privacy policy and email-confirmed account deletion in the
  apps and at `/privacy` and `/account/delete`. Deleting a caregiver removes
  their log entries, measurements and sign-in records. Deleting the last
  caregiver also removes the family. Apply the account deletion code
  migration when upgrading the API.

- 4350697: Expose event versions and support retryable, guarded event mutations. Preserve deletion markers so delayed creates cannot restore deleted events.
- 4350697: Caregivers can remove and restore children in Settings. Removing a child stops active timers and keeps the family's logs and measurements. Timers synced after restoration also stop at the removal time. Apply the database migrations and sign in again to enable these controls.

## 0.1.0

### Minor Changes

- 762d745: Code generation with type-safe env vars
  - Wire up standard-config unplugin in API (Vite) and web (webpack/Next.js)
  - Generate `.gen.ts` with `Config` and `PublicConfig` types
  - Generate `.env.d.ts` with type-safe `process.env` and `import.meta.env` declarations
  - Generate `.schema.json` for editor autocomplete in config files
  - JSDoc descriptions from `.describe()` propagate to all generated types
  - Use `bubsie_api` and `bubsie_web` prefixes for unique env var namespacing
  - Refactor db package to use `initDb()` factory, initialized from API config
  - Add `database_url` to API config schema

### Patch Changes

- b704a42: Initial release
  - Add `@bubsie/standard-config` package with schema-validated config loading, file discovery, env var overlay, code generation, unplugin bundler plugins, CLI, and `/.well-known/config` route handler
  - Replace raw `process.env` access in API and web apps with typed config via standard-config
  - Switch all library packages from tsc to Vite 8 library builds
  - Drop `.js` extensions from all imports (Bundler module resolution)
