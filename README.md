# Bubsie

**Log every feed in a single tap.**

Bubsie keeps a clear, shared record of feeds, sleep, diapers, and pumping. So no one has to remember what happened at 3am.

Open source and [easy to run on your own server](#self-hosting).

![Bubsie homepage with a sample daily log](docs/screenshots/home-hero.png)

## How it works

Tap once. It stays remembered.

1. **Tap what happened.** Feed, sleep, or diaper. Your usual bottle, side, or
   nap spot is already picked, so one tap is enough.
2. **Fix the details later.** Adjust a time or amount afterwards, or add the
   feed you forgot to log. No forms to finish.
3. **Everyone stays caught up.** Feeds, sleep, diapers, and pumping stay in one
   timeline your household can check.

## Why Bubsie

Less admin. More knowing.

### When your hands are full: one thumb is enough

Big buttons, sensible defaults, and nothing to type. Log a feed, start a nap,
or record a change without putting the baby down.

![A one-tap left breast feed, logged now](docs/screenshots/home-hands-full.png)

### When your brain is tired: see the answer, not a spreadsheet

Today's totals, the most recent event, and a clear timeline answer the
questions that come up most. The history is there when you need it.

![Last sleep, fed today, and diapers today at a glance](docs/screenshots/home-tired-brain.png)

### When someone else takes over: no handover meeting

Everyone in the family sees the same record, so the next person knows what
happened and what may be coming next.

![“While you were asleep” summary of feeds, diapers, and naps](docs/screenshots/home-handover.png)

## The app

<table>
  <tr>
    <td width="33%" valign="top">
      <img src="docs/screenshots/app-dashboard.png" alt="Home dashboard with today's feed, sleep, and diaper totals" />
      <p><strong>Today at a glance.</strong> Totals, time since the last feed,
      sleep, and change, plus one-tap logging and the last 24 hours.</p>
    </td>
    <td width="33%" valign="top">
      <img src="docs/screenshots/app-week.png" alt="Week view charting sleep, feeds, and diapers by hour" />
      <p><strong>See the rhythm.</strong> The week view lays out every sleep,
      feed, and diaper by hour so patterns show up on their own.</p>
    </td>
    <td width="33%" valign="top">
      <img src="docs/screenshots/app-averages.png" alt="Monthly averages for feeds, volume, sleep, naps, and changes" />
      <p><strong>Monthly averages.</strong> Feeds and volume per day, daytime
      and nighttime sleep, naps, and changes.</p>
    </td>
  </tr>
  <tr>
    <td width="33%" valign="top">
      <img src="docs/screenshots/app-growth.png" alt="Growth chart plotting weight, height, and head circumference against WHO percentiles" />
      <p><strong>Growth.</strong> Weight, length, and head circumference plotted
      against WHO percentiles, in metric or imperial.</p>
    </td>
    <td width="33%" valign="top">
      <img src="docs/screenshots/app-pump.png" alt="Pump view with left, right, and both timers and today's sessions" />
      <p><strong>Pumping.</strong> Start a left, right, or both-sides session
      with one tap and keep a running daily total.</p>
    </td>
    <td width="33%" valign="top">
      <img src="docs/screenshots/app-dashboard-dark.png" alt="Home dashboard in low-light dark mode" />
      <p><strong>Gentle at night.</strong> The app dims itself automatically in
      the evening so a 3am check doesn't wake anyone up.</p>
    </td>
  </tr>
</table>

<table>
  <tr>
    <td width="33%" valign="top">
      <img src="docs/screenshots/app-station.png" alt="Station mode with large Feed, Diaper, and Sleep buttons" />
    </td>
    <td valign="top">
      <p><strong>Station mode.</strong> A big-button view for a tablet or a
      dedicated device by the cot or change table. Pick a default under each button
      (bottle, wet, bassinet) and logging is a single tap.</p>
    </td>
  </tr>
</table>

No password required. Sign in by email magic link or passkey.

## In the browser, on iOS and on Android

One app runs in all three places. In a browser it draws on a canvas with Rune
and exposes its headings, forms, controls and live updates to assistive
technology. Each device has its own sign-in and shares the family's records.

To use your own installation, open **Advanced** on the sign-in screen,
enter its web address in **Server URL** and select **Save server**. The
choice survives restarts and sign-out. In a browser, choose **Open server**
to continue on the selected site.

See the [Rune build guide](apps/rune/README.md) for local development,
Android APKs, Xcode archives, TestFlight, passkeys and verified links.

### Sharing care across devices

One caregiver can start a nap and another can pause, resume or finish it.
Sign in with separate accounts and join the same family. Changes appear
while the app is visible and connected. After a device has been offline,
let it sync before relying on its timers. See
[sharing timers](apps/rune/README.md#sharing-timers-with-another-caregiver)
for self-hosting requirements and offline behavior.

- [Android](apps/rune/README.md#android) has timer notifications, Live
  Updates on supported devices, Quick Settings tiles and Home Screen widgets.
- [iPhone](apps/rune/README.md#ios) has interactive widgets, Live Activities,
  Lock Screen controls and Shortcuts for the [Action button](apps/rune/README.md#iphone-action-button)
  and [HomePod](apps/rune/ios/HomePod.md).
- [Home Assistant](integrations/home-assistant/README.md) can follow timers
  for each child. Enable writes only if your automations should log care.
- [MCP](apps/mcp/README.md) lets you authorize an assistant to read one
  child’s records over HTTP. Logging care requires a separate permission.
  HTTP access is off by default.

### Updating from 0.6.0 or earlier

Update the API and web images together. The app replaces the earlier web app
the next time someone opens it, at the same address and from the same home
screen icon. It keeps their sign-in, units, station mode and unsent entries.
Sign in again on a device that hasn't been used for 30 days.

## Privacy and account deletion

Read the policy at `/privacy` on your Bubsie server, or open **Privacy
policy** in the app. To delete your account, open **Settings → Account** and
choose **Delete account**. You can also visit `/account/delete` after
uninstalling the app. Enter the eight-digit code sent to your account
email and confirm. The code expires after 15 minutes.

Deletion removes your sign-in details, entries and measurements. Other
caregivers keep the baby profiles and their own entries. Share the new
invitation code if someone else needs to join. When the last caregiver
deletes their account, Bubsie also removes the family and baby profiles.
Clear local copies on other devices, including saved passkeys.

## Self-hosting

![Self-hosting section of the Bubsie homepage](docs/screenshots/home-self-host.png)

Bubsie is built to run on your own server. Your family's records stay in a
Postgres database you own, and every setting is an environment variable, so the
same images run anywhere.

You need Docker, two public URLs behind a reverse proxy (one for the web app,
one for the API), and an SMTP account for sign-in emails.

1. Download [`docker-compose.selfhost.yml`](docker-compose.selfhost.yml).
2. Create a `.env` file next to it:

   ```sh
   POSTGRES_PASSWORD=change-me
   BUBSIE_API_JWT_SECRET=a-long-random-string    # openssl rand -hex 32

   # Public URLs
   BUBSIE_API_WEB_URL=https://bubsie.example.com
   BUBSIE_WEB_API_URL=https://api.bubsie.example.com/graphql

   # Sign-in emails
   BUBSIE_API_SMTP_HOST=smtp.example.com
   BUBSIE_API_SMTP_PORT=587
   BUBSIE_API_SMTP_USER=...
   BUBSIE_API_SMTP_PASS=...
   BUBSIE_API_SMTP_FROM=hello@example.com
   ```

3. Start it:

   ```sh
   docker compose -f docker-compose.selfhost.yml up -d
   ```

4. Point your proxy at the web app on port `3000` and the API on port `4000`.

[Partner timer delivery](apps/rune/README.md#background-updates-for-partner-timers)
is optional. Configure it on the API or set `BUBSIE_API_TIMER_PUSH_ENABLED=false`
to turn off all background push, including the bundled ntfy receiver. Timers
still sync when you open Bubsie. Starts and stops may arrive late while it is closed.

The API runs database migrations when it starts. Both servers refuse to start
if a required URL or setting is missing, and print which one.

| Variable                | Required | Purpose                                            |
| ----------------------- | -------- | -------------------------------------------------- |
| `BUBSIE_API_WEB_URL`    | yes      | Public web URL, used for CORS, passkeys, and email |
| `BUBSIE_API_JWT_SECRET` | yes      | Signs sessions (16+ characters)                    |
| `BUBSIE_API_SMTP_HOST`  | yes      | Mail server                                        |
| `BUBSIE_API_SMTP_FROM`  | yes      | Sender address for sign-in emails                  |
| `BUBSIE_API_SMTP_PORT`  | no       | Mail server port                                   |
| `BUBSIE_API_SMTP_USER`  | no       | SMTP username                                      |
| `BUBSIE_API_SMTP_PASS`  | no       | SMTP password                                      |
| `BUBSIE_API_RP_NAME`    | no       | Name shown in passkey prompts                      |
| `BUBSIE_WEB_API_URL`    | yes      | Public GraphQL URL, ending in `/graphql`           |
| `BUBSIE_WEB_SOURCE_URL` | no       | Shows a source link on the homepage                |

Images are published to GHCR: `latest` follows releases and `nightly` follows
`main`. Set `BUBSIE_IMAGE_TAG` to pin a version.

### Android timer delivery with a workload certificate

If your organization blocks Google service account keys, the API can use
[X.509 Workload Identity Federation](https://cloud.google.com/iam/docs/workload-identity-federation-with-x509-certificates).
The Android app and the two public Firebase client settings stay the same.

1. Give a dedicated service account `cloudmessaging.messages.create` on the
   Firebase project. Use a dedicated workload identity pool and an X.509
   provider that trusts your issuing CA. The client certificate must be
   signed directly by a trust anchor and valid for client authentication.
2. Map `google.subject` to the unique workload identity on the certificate,
   constrain the provider to that identity, and grant only that subject
   Workload Identity User on the sender account.
3. Set `BUBSIE_API_FCM_SERVICE_ACCOUNT` to one JSON object with
   `"type": "x509"`, the Firebase `project_id`, the service account
   `client_email`, and the provider `audience` in the form
   `//iam.googleapis.com/projects/NUMBER/locations/global/workloadIdentityPools/POOL/providers/PROVIDER`.
   Include the client PEM `certificate` and its matching PEM `private_key`
   as JSON strings. Keep the CA private key off the server.
4. Restart the API. Google issues short-lived tokens as needed. Replace the
   client certificate and key and restart the API before the certificate expires.

## Development

Bubsie is a pnpm monorepo: a GraphQL API (`apps/api`), the app for browsers and
phones (`apps/rune`), a Next.js site that serves it (`apps/web`), and a
Drizzle/PostgreSQL schema (`packages/db`). See [AGENTS.md](AGENTS.md) for
architecture and conventions.

Install the [Rust and WebAssembly prerequisites](apps/rune/README.md#browser)
first.

```sh
pnpm install
pnpm rune:web
docker compose up -d postgres mailpit
cp .config/bubsie_api.example.yaml .config/bubsie_api.local.yaml
cp .config/bubsie_web.example.yaml .config/bubsie_web.local.yaml
DATABASE_URL=postgresql://bubsie:bubsie@localhost:5432/bubsie pnpm db:migrate
pnpm turbo build --filter=@bubsie/api^... --filter=@bubsie/web^...

# in separate terminals
(cd apps/api && SKIP_MIGRATIONS=1 pnpm dev)
(cd apps/web && pnpm dev)
```

- Web app: http://localhost:3000
- GraphQL API: http://localhost:4000/graphql
- Mailpit (magic-link emails): http://localhost:8025

Run `pnpm rune:web` again after changing the app. `pnpm dev` and `pnpm build`
run it for you.

### Mobile signing access

Local development and unsigned builds work without 1Password. For a release,
install the 1Password CLI, sign in to the desktop app and run `mise install`.
Set `OP_ACCOUNT` to the account address shown by `op account list`.

The vault owner runs `bash scripts/setup-1password.sh` once in their own
terminal. It reuses or creates `project-bubsie` and configures this machine.
On another machine, run `bash scripts/bootstrap-fnox.sh` in your terminal.
Both scripts use the account selected by `OP_ACCOUNT`.

The service token is encrypted with age in the main checkout's ignored
`fnox.local.toml`. Linked worktrees use the same file. The setup scripts
don't create Apple or Google credentials. [fnox.toml](fnox.toml) lists the
signing items. Read them with `fnox get` only in the signing step and keep
key files outside the checkout. See the [mobile build guide](apps/rune/README.md#testflight).

## License

[MIT](LICENSE)

### Removing and restoring a child

Open **Settings → Family** and choose **Remove** with the child's name. Read
the warning, choose **Continue** and enter the name exactly, including
capitalization. Outer whitespace is ignored. Cancel to clear the entry. Choose **Remove** to
stop running timers and hide the child for both caregivers. Restore from
**Removed children** in the same place, or from setup after removing the last child.
Restoration keeps the original ID, logs and measurements. Stopped timers stay
stopped. Account deletion still follows its separate retention rules.

Deploy the database migration and API before the clients. Both household
members have equal rights. Magic-link and passkey sign-ins grant management
access. Device-code sessions and sessions issued before the migration lack
that grant even after refresh. Sign in again as a caregiver to enable it.
Switching a signed-in caregiver's display to station mode hides controls but
does not change their credential. Pair shared devices with a device code.

Clients refresh household membership on foreground and periodic refresh.
Offline devices may show stale data until reconnecting. Child-bound queued
writes stay on the device while a child is absent. Review failed entries after
restoring. Sync before signing out or clearing app data. An entry logged offline before version 0.6.0 may not say which child it was for. With more than one child, it shows as Not saved until you check it and tap Retry.

MCP summaries and assistant tools use the active child list and the same
server-side access checks. Widgets, notifications, Live Activities and voice
shortcuts must reconcile against that list on refresh, clear removed IDs and
stop displaying timers. Never redirect a saved action to another child.
There is no push invalidation for disconnected devices in this release.
