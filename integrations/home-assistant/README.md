# Bubsie for Home Assistant

See when each baby last ate, slept, had a diaper change or had a pump
session. Use the running timers in automations. If you enable care actions,
you can log diapers and start or finish timers from Home Assistant.

## Install and pair

Use Home Assistant Core 2026.10.4 or newer and a Bubsie server with
versioned event writes and `includeRunning`.

1. In HACS, search for **Bubsie**, select **Download** and restart Home
   Assistant. If your catalog hasn't updated yet, follow the
   [custom repository instructions](https://github.com/lachieh/ha-bubsie#hacs).
   For a manual install or upgrade, copy only
   [custom_components/bubsie](custom_components/bubsie) into your Home
   Assistant configuration directory as `custom_components/bubsie` and restart.
2. In **Settings → Devices & services → Add integration**, search for
   **Bubsie**. Use `https://bubsie.app` or your own web origin, such as
   `https://family.example.org:8443`. Home Assistant needs to reach
   `/.well-known/config` and the absolute `apiUrl` it returns. Use HTTPS
   for family data. HTTP is supported for trusted local testing. Redirects
   and HTTPS-to-HTTP downgrades are refused.
3. Open the approval link in the setup dialog. Sign in to that Bubsie
   server, check the code and approve the station. Return to Home Assistant
   and submit. If the code expires after 15 minutes, start again. To pair
   with another server, enter its address at the first step.
4. Check the baby devices before building automations. To allow changes,
   open the integration’s **Configure** dialog and enable **Allow care
   actions**. This applies to all active babies on that server, including
   children added later. Turn it off to return to read-only use.

Each origin gets one station with its own rotating session. You never need
to paste a personal token. The read-only setting is enforced in Home
Assistant. The underlying station can write care events in Bubsie, so
protect the configuration directory and backups. Home Assistant can store
names, timer states and timestamps in history, logs and automation traces.
Bubsie’s phone lock-screen preferences do not control Home Assistant.
Review dashboard access, Recorder retention and voice exposure. This
integration does not request emails, notes, birth dates or feeding details.

## Devices and actions

Home Assistant checks the server every 30 seconds and refreshes after a
write. Each baby has three binary sensors (**Sleep timer**, **Feed timer**,
**Pump timer**) and four timestamp sensors (**Last sleep start**,
**Last feed**, **Last pump start**, **Last diaper**). Each timestamp is the
latest start of that kind, including a running event. It stays unknown until
an event exists. A single running interval has a `started_at` attribute.
A pause ends an interval. Multiple overlapping intervals turn the sensor on,
but you must resolve them in Bubsie before finishing one here.

In **Developer tools → Actions**, choose **one** Bubsie baby device. The
`baby` field takes its Home Assistant device ID. Use the selector or copy
the ID from the end of the device page URL. Names and the baby selected on
a phone never determine the target. Rename devices in Home Assistant if
two servers use the same names.

| Action                | Fields in addition to `baby`                                                                                                                         |
| --------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------- |
| `bubsie.log_diaper`   | `contents` is `wet`, `soiled` or `both`                                                                                                              |
| `bubsie.start_timer`  | `timer` is `sleep`, `breast`, `bottle`, `formula` or `pump`. Optional `side` for breast or pump is `left`, `right` or `both`. Pump defaults to both. |
| `bubsie.finish_timer` | `timer` is `sleep`, `feed` or `pump`. The action checks the running record and its version, preserving existing details.                             |

Direct calls require a Home Assistant administrator. Automations can also
run the actions. Bubsie timestamps new events on the server. Finishes use
Home Assistant’s clock, so keep both clocks accurate. Add amounts and edit
details in Bubsie.

For retries across separate runs, pass the same optional `request_id`
(1–128 characters) with the same fields. Use a unique ID per occurrence,
such as the originating button event’s context ID. Otherwise the action uses
its Home Assistant context. A new call with a new context is a new request.
A repeat may report an already-running or changed timer. It cannot reuse
the same receipt to finish a different timer.

## Local automation and Assist

For a local automation, replace the entity IDs with your own. Requiring an
off-to-on transition keeps a reconnect from turning off the light.

```yaml
alias: Turn off the nursery light when Fern starts sleeping
triggers:
  - trigger: state
    entity_id: binary_sensor.bubsie_fern_sleep_timer
    from: "off"
    to: "on"
actions:
  - action: light.turn_off
    target:
      entity_id: light.nursery
```

For Assist, save this as a script using **Edit in YAML**. Replace the
example device ID with Fern’s device ID. Under **Settings → Voice
assistants → Expose**, expose only the scripts and sensors you want to
use. Try “Turn on Fern wet diaper”. Anyone able to trigger an exposed
script may change the family log. Leave it private on shared speakers.

```yaml
alias: Fern wet diaper
mode: single
sequence:
  - action: bubsie.log_diaper
    data:
      baby: "0123456789abcdef0123456789abcdef"
      contents: wet
```

For separate sleep and wake scripts, replace that action with
`bubsie.start_timer` or `bubsie.finish_timer` and replace `contents: wet`
with `timer: sleep`. Each action requires a connection to the chosen Bubsie
server. A self-hosted server can keep these automations on your LAN.

## Recovery and limits

- Unreachable or invalid responses make sensors unavailable. Writes check
  current access and timer state again and are never queued offline. If a
  reply is lost, check the shared log before issuing a new request.
- Archived children become unavailable. Restoring the same child restores
  its sensors. Previously recorded history may remain in Home Assistant.
- Home Assistant serializes actions on a station. Starting a timer finishes
  a paused one of the same kind at the time it was paused. Older Bubsie
  servers can allow overlapping timers when two clients start one at the
  same time.
- An expired or revoked session prompts reauthentication with the original
  account. If only the refresh token was revoked, an existing access token
  may work until it expires (up to 15 minutes). If the API address moves,
  remove the integration and pair again. Removal clears local configuration.
  Bubsie has no station sign-out mutation for Home Assistant to call.

## Verify in a checkout

HACS installs [the standalone integration](https://github.com/lachieh/ha-bubsie).
Keep its `custom_components/bubsie` directory in sync with this copy when
preparing a release.

With [uv](https://docs.astral.sh/uv/), run these commands from
`integrations/home-assistant`. The pytest plugin pins Core 2026.10.4.
The tests disable network sockets and use synthetic HTTP responses.

```sh
uv venv --python 3.14
uv pip install -r requirements-test.txt
.venv/bin/ruff check .
.venv/bin/ruff format --check .
.venv/bin/python -m pytest -q
```

With Docker running and the monorepo dependencies installed, run the
following from the same directory. The live test starts a temporary Home
Assistant Core, a local config endpoint, the built Bubsie API and a fresh
PostgreSQL 17 container. It uses a synthetic caregiver and deletes the
container and temporary configuration on exit.

```sh
docker run --rm -v "$PWD:/github/workspace:ro" ghcr.io/home-assistant/hassfest
pnpm -C ../.. --filter "@bubsie/api..." --workspace-concurrency=3 run build
uv run --no-project --python 3.14 --with homeassistant==2026.12.4 python -m tests.live
```
