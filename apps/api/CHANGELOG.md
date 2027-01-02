# @bubsie/api

## 0.11.0

### Minor Changes

- 1e2b34e: Connect Gemini on the web to Bubsie with the MCP URL alone. Sign in with a one-time email code, select one child and review access before returning to Google. Logging requires separate approval. Existing device-code clients still work.

## 0.10.1

### Patch Changes

- 32f6ad5: Allow the server to send Android timer updates with short-lived Google credentials when an organization blocks service account keys.

## 0.10.0

### Minor Changes

- 3120125: Configure partner timer updates on the server. Android can receive silent refresh signals through Firebase and iPhone can start and end Live Activities through Apple. Self-hosted users can opt in on each phone or keep background updates off.

### Patch Changes

- Updated dependencies [3120125]
  - @bubsie/db@0.2.4

## 0.9.0

### Minor Changes

- f9b2090: Android timers stay silent while running and disappear when finished.
  Use ntfy with your own Bubsie server for partner updates while the app sleeps.
  Show a sleep icon and elapsed time on supported phones, or keep timers in the
  notification area.

### Patch Changes

- Updated dependencies [f9b2090]
  - @bubsie/db@0.2.3

## 0.8.0

### Minor Changes

- 0d1290e: Sign in with a link or a six-digit code from the same email. On a phone,
  the link opens Bubsie where verified links are configured. If it opens a
  browser, you can still enter the code in the app. Operators can configure
  multiple Play app signing fingerprints for Android links and passkeys.
- c788e58: App store reviewers can sign in to a separate demo server with a reusable
  password and a fictional family. Other servers are unchanged.

### Patch Changes

- Updated dependencies [0d1290e]
  - @bubsie/db@0.2.2

## 0.7.1

### Patch Changes

- 61ce897: `BUBSIE_API_ANDROID_CERTIFICATE_SHA256` and
  `BUBSIE_WEB_ANDROID_CERTIFICATE_SHA256` accept several fingerprints separated
  by commas, because Google Play signs one app with more than one key.

## 0.7.0

### Minor Changes

- 336d035: Caregivers can connect an agent to one child on a self-hosted Bubsie server.
  Agents can read recent care and running timers. Logging requires explicit
  permission. The optional HTTP service uses a short-lived device sign-in.
  Local stdio clients can now set the API URL through the environment.
- 336d035: Caregivers can see and finish each other's timers while Bubsie is open
  and connected. Pauses, resumes and side changes sync across the browser,
  iOS and Android. Self-hosters should apply the shared caregiver timers
  migration and upgrade the API before updating the apps.

### Patch Changes

- Updated dependencies [336d035]
  - @bubsie/db@0.2.1

## 0.6.0

### Minor Changes

- 2f50c0c: The Rune app, already used on iOS and Android, is now Bubsie in the browser too. It replaces the original web app the next time you open it, at the same address and from the same home screen icon. Your sign-in, units, station mode and unsent entries carry over. Once opened, it also starts without a connection.

  An entry logged offline before 0.6.0 may not say which child it was for. If you have more than one, it shows as Not saved until you check it and tap Retry. A device that hasn't been used for 30 days needs to sign in again.

  The `/rune` address is gone. Sign-in links and invitations always open `/auth/verify`, and `requestMagicLink` and `invitePartner` no longer take a `rune` argument.

  Self-hosted servers should update the API and web images together.

## 0.5.0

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

### Patch Changes

- 4350697: Add shared Rune queries for caregiver handovers, feeds, timers and diapers.
  Keep the caregiver and creation time on log entries so undo can select the
  caller's latest entry for the chosen baby.
- Updated dependencies [4350697]
- Updated dependencies [4350697]
- Updated dependencies [4350697]
  - @bubsie/db@0.2.0

## 0.4.0

### Minor Changes

- d95914b: Send a pairing device to your own Bubsie server. On the approve page, "Using your own server?" checks the address you enter, moves the device's code there, and opens that server's approve page once the device has arrived. No account on this server is needed, and sign-in tokens never pass through it. The API adds `redirectDeviceCode`, `confirmDeviceCodeRedirect`, the `deviceCodeRedirect` query, a `redirected` poll status, and an optional `code` on `requestDeviceCode`. `/.well-known/config` is now readable from other origins.

### Patch Changes

- Updated dependencies [d95914b]
  - @bubsie/standard-config@0.1.2
  - @bubsie/vite-config@0.0.3

## 0.3.0

### Minor Changes

- 90d6c9e: Remove the AI and voice features (voice input, home-screen insights, pump hints) and the Tambo integration behind them. Logging, timers, history, growth, pumping, and station mode work as before.

  Breaking for self-hosters: the web app no longer reads `BUBSIE_WEB_TAMBO_URL` or `BUBSIE_WEB_TAMBO_API_KEY`. Remove them from your `.env` and compose file; if they stay set they are ignored. The API no longer exposes the `agentThread` query or `updateAgentThread` mutation. The `agent_threads` table is left in place.

### Patch Changes

- 90d6c9e: Keep unsaved changes across tab switches and reloads, and stop offline replays losing or duplicating entries.

  - Pending logs, edits, deletes, and discards are stored durably and resent after a reload.
  - The page now owns unsent changes and resends them when the app opens, comes back online, or becomes visible. The service worker no longer queues requests, so nothing is sent while the app is closed.
  - `logEvent` accepts an optional client-generated `id` and returns the existing event when that id is sent again, and `deleteEvent` succeeds when the event is already gone.
  - Editing or deleting an event from an older week is sent to the server again.
  - Growth measurements are stored as a calendar day, so they read the same in every timezone.
  - Editing a timed bottle feed keeps its duration, and a solid feed logs instantly from the sheet.
  - The API marks its own refusals with an error code and masks unexpected errors, so database error text no longer reaches clients. A request without a valid session now returns HTTP 401.
  - Temporary server errors are retried automatically, and signing out with unsent entries asks first.
  - A temporary failure while refreshing a session no longer signs the parent out, and a rejected refresh token is now an explicit refusal.

## 0.2.0

### Minor Changes

- fed6a29: Rename to Bubsie. Settings are now read from `BUBSIE_API_*` / `BUBSIE_WEB_*`, and every URL, domain, and secret must be set explicitly: the servers exit at startup if one is missing. Adds a self-hosting compose file and guide.

### Patch Changes

- Updated dependencies [fed6a29]
  - @bubsie/standard-config@0.1.1
  - @bubsie/vite-config@0.0.2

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

- b704a42: Initial release
  - Add `@bubsie/standard-config` package with schema-validated config loading, file discovery, env var overlay, code generation, unplugin bundler plugins, CLI, and `/.well-known/config` route handler
  - Replace raw `process.env` access in API and web apps with typed config via standard-config
  - Switch all library packages from tsc to Vite 8 library builds
  - Drop `.js` extensions from all imports (Bundler module resolution)

### Patch Changes

- Updated dependencies [762d745]
- Updated dependencies [b704a42]
  - @bubsie/standard-config@0.1.0
  - @bubsie/db@0.1.0
  - @bubsie/zpages@0.0.1
  - @bubsie/vite-config@0.0.1
