# Connect an agent to Bubsie

HTTP access is off by default. A caregiver can let an agent read **one
child’s** name, recent care entries (including notes, times and caregiver
IDs) and running timers. Grant logging only if the agent should also record
new care or start timers as that caregiver. Pick an agent you trust with your
family’s information. It may keep a copy of what it reads.

On [Bubsie](https://bubsie.app), use `https://bubsie.app/mcp` as the
Streamable HTTP endpoint and `https://bubsie.app` as the login origin.
See [Approve a connection](#approve-a-connection) for the login helper.

## Connect a public MCP client

Add the endpoint to a client that supports OAuth dynamic registration and
let it open Bubsie in your browser. You don’t need to supply a client ID or
secret. Check the return address before entering your email and again before
approving. Any app can register, so only continue if you started the connection
and recognize the destination. A desktop app may return to a local address
such as `http://localhost:8787/callback`.

Enter your email code on Bubsie, choose one child and review access. Leave
logging unchecked for read-only access. Cancel or deny to share nothing.

## Connect Gemini on the web

1. In [Gemini](https://gemini.google.com/), open **Settings → Connected Apps**
   and choose **Add a custom app**. If the option is missing, check
   [Google’s account requirements](https://support.google.com/gemini/answer/17209137?hl=en&co=GENIE.Platform%3DDesktop).
2. Enter `https://bubsie.app/mcp`, or the equivalent
   URL on your server. Leave the advanced client ID and secret fields blank.
   Gemini registers its own OAuth client.
3. In the Bubsie window, check the server and enter your caregiver email.
   Enter the six-digit code there within ten minutes. Keep the code out of
   chat. Request at most one email a minute.
4. Check the account and return address, then choose one child. If Gemini
   requests logging, leave it unchecked for read-only access. Approve to
   return to Google, or deny to share nothing.

Access tokens last 15 minutes. With renewal, the connection can last up to
eight hours. Disconnect the app in Gemini when finished. Bubsie ends the
grant when it receives a revocation request. A server restart clears grants
and client registrations. If reconnecting fails after a restart, remove the
custom app in Gemini and add it again.

## Run the service

With the [self-hosted Compose file](../../docker-compose.selfhost.yml), add
`BUBSIE_API_MCP_ORIGIN=https://mcp.example.org` to its `.env`, then run:

```sh
docker compose --profile mcp -f docker-compose.selfhost.yml up -d
```

This recreates the API with that origin and starts `ghcr.io/lachieh/bubsie-mcp`
on port `8262`. Then follow step 3 below for the proxy. Set
`BUBSIE_MCP_IMAGE_TAG` to pin its version. Block port `8262` from the internet
so that agents can only reach it over HTTPS.

To run it without Docker, use Node.js 24 and pnpm from the repository root.
Build the service on a machine you trust with Bubsie sign-in credentials.

```sh
pnpm install --frozen-lockfile
pnpm --filter @bubsie/mcp... build
```

1. Use a Bubsie API with MCP support, working SMTP and an existing caregiver
   account. Set `BUBSIE_API_MCP_ORIGIN=https://mcp.example.org` **on the API**
   and restart it. With the [self-hosted Compose file](../../docker-compose.selfhost.yml),
   set it in the Compose `.env` and recreate the API service. This is the only
   destination allowed for agent sign-in links.
2. On the MCP host set the same public origin, with no path or trailing slash,
   and select that installation’s GraphQL endpoint. Run one process.

   ```sh
   export BUBSIE_MCP_MODE=http
   export BUBSIE_MCP_ORIGIN=https://mcp.example.org
   export BUBSIE_MCP_API_URL=https://api.example.org/graphql
   node apps/mcp/dist/index.js
   ```

3. Proxy a dedicated origin over HTTPS to `127.0.0.1:8262`, or
   [share the web origin](#share-the-web-origin).
   Preserve the original `Host` (including any non-default port), `Origin`
   and `Authorization` headers. Disable caching and request body, token and
   response logging. Rate limit sign-in and OAuth routes at the proxy.
   `BUBSIE_MCP_PORT` changes the port. Outside the container image the
   service listens on loopback unless you set `BUBSIE_MCP_LISTEN_HOST`.
   `/livez` and `/readyz` report health. For local testing you
   can use HTTP loopback URLs for both the API and the MCP service.
4. Same-origin browsers and clients without an Origin header are supported.
   For browser access to `/mcp` only, add exact trusted origins as a JSON
   array in `BUBSIE_MCP_ALLOWED_ORIGINS`, for example
   `'["https://agent.example.org"]'`. Avoid wildcards.

The MCP service requires no shared Bubsie token. It signs in each caregiver
separately and keeps their GraphQL session and the OAuth keys in memory.
Restarting it ends all connections. To disable it, stop the service and
remove the API’s MCP origin. There is no multi-replica or persistent grant
store. Node 24 may print an experimental SQLite warning on startup.

## Share the web origin

Set `BUBSIE_API_MCP_ORIGIN` on the API, `BUBSIE_MCP_ORIGIN` on the MCP server
and both `BUBSIE_WEB_ORIGIN` and `BUBSIE_WEB_MCP_ORIGIN` on the web app to
the same public origin, for example `https://example.org`. The Compose profile
copies the API setting to MCP. Only advertise the service once it is reachable.

Route these paths to the MCP container, preserving the path and Host.
Send everything else to the web app, including `/auth/*`, `/.well-known/config`,
`/.well-known/search`, native app associations, `/livez` and `/readyz`.

- `/mcp` and `/mcp/*`
- `/device` and `/device/*`
- `/api/auth/*` and `/auth.md`
- `/.well-known/oauth-protected-resource` and `/.well-known/oauth-protected-resource/mcp`
- `/.well-known/oauth-authorization-server/api/auth`
- `/.well-known/ai-catalog.json`, `/.well-known/api-catalog`, `/.well-known/agent-skills/*`
  and `/.well-known/mcp/server-card.json`

On the three public web pages (`/`, `/privacy` and `/account/delete`), add
`Accept` to the response's `Vary` fields at the reverse proxy. Next.js resets
the HTML header to its own routing fields. Keep those fields and
`Accept-Encoding` intact. Cache only public discovery documents. Requests for
the care log, sign-in pages and token exchanges must bypass caches.

Check that `/mcp/readyz` reports the MCP process, unauthenticated
`POST /mcp` responds with HTTP 401 and the sign-in guide at `/auth.md`
uses this origin. Hosted deployments use the GitHub environment variable
`COOLIFY_UUID_MCP` to roll the MCP container between the API and web app.

## Approve a connection

Run the built login helper on the agent’s trusted host. It writes instructions
to stderr and a short-lived access token to stdout. Capture it privately.

```sh
BUBSIE_MCP_ACCESS_TOKEN="$(node apps/mcp/dist/index.js login https://mcp.example.org)"
export BUBSIE_MCP_ACCESS_TOKEN
```

Add `--write` to the login command to request logging. Open the printed
`/device` URL and enter your caregiver email. Open the one-time email link
in a browser with JavaScript enabled. Enter the code **from your own agent**.
Check the account, server, code and permissions, choose one active child and
approve or deny. Never send the email link to an agent. Codes and links last
10 minutes. Request at most one email per minute.

Configure a Streamable HTTP client with `https://mcp.example.org/mcp` and
send `Authorization: Bearer <access_token>` on every request. For example,
a Codex MCP client can read the token from its environment.

```toml
[mcp_servers.bubsie]
url = "https://mcp.example.org/mcp"
bearer_token_env_var = "BUBSIE_MCP_ACCESS_TOKEN"
```

Launch the client with that environment. Run the login helper again when
the 15-minute grant expires, or to switch child, server or permissions.
Clear the variable with `unset BUBSIE_MCP_ACCESS_TOKEN` when finished.
Signing out of Rune does not end an independent agent grant. Access ends
if the account, caregiver rights or selected child become unavailable when
checked. The agent never switches to another child automatically.

## Tools and retries

- `mcp` allows `list_babies`, `get_last_event`, `get_recent_events` (up to
  100, newest first) and `get_active_timers`, including timers older than
  the recent page. Use the exact `babyId` from `list_babies`.
- `mcp:write` additionally allows `log_event` for a feed, sleep, diaper,
  pump or note. Confirm the child and details before logging. Generate a
  fresh UUID for `operationId` per action. For example, a wet diaper needs
  `{ "babyId": "<child UUID>", "type": "diaper", "wet": true, "operationId": "<new UUID>" }`.
  Set `startTimer: true` explicitly for a running timer. Use zoned ISO
  timestamps for completed durations. Stop or edit timers in Bubsie.
- Requests go directly to the selected GraphQL server. There is no offline
  outbox or local cache. After a timeout or uncertain result, retry with
  the **same** operation ID and fields. Review refused actions in Bubsie.
  HTTP offers no family invitations, edits, deletion, arbitrary GraphQL or
  code execution.

## OAuth discovery for client authors

Follow the server card link in `/.well-known/ai-catalog.json` to
`/mcp/server-card`. The API catalog at `/.well-known/api-catalog` links to
the card, guide and readiness check. The skill index at
`/.well-known/agent-skills/index.json` includes a digest of the served file.
The older `/.well-known/mcp/server-card.json` still lists tools and scopes.
A missing token returns HTTP 401 with a Bearer challenge pointing to
`/.well-known/oauth-protected-resource/mcp` (also served at the RFC 9728
root path). The issuer is `<origin>/api/auth`. Its metadata is at
`/.well-known/oauth-authorization-server/api/auth`, with keys at
`/api/auth/jwks`. Gemini also reads the same metadata from
`/api/auth/.well-known/oauth-authorization-server`.

### Browser authorization

Use `POST /api/auth/oauth2/register` for dynamic registration (RFC 7591).
Public clients should send `token_endpoint_auth_method: "none"`. For example,

```json
{
  "redirect_uris": ["http://localhost:8787/callback"],
  "grant_types": ["authorization_code", "refresh_token"],
  "response_types": ["code"],
  "token_endpoint_auth_method": "none"
}
```

Register each complete callback, including its port, path and query. Bubsie
matches the exact string at authorization and exchange. Register the port
your listener actually bound. The server accepts HTTPS, loopback HTTP on
`localhost`, `127.0.0.1` or `[::1]` and native private-use redirects such as
`com.example.app:/oauth2redirect` ([RFC 8252](https://www.rfc-editor.org/rfc/rfc8252#section-7)).
Do not include credentials, fragments or OAuth response parameters. Registration
is limited to five requests per minute. If throttled, respect `Retry-After`.
Clients that use `client_secret_post` or `client_secret_basic` (the default)
must keep their generated secret private.

The pinned Better Auth patch allows HTTPS loopback redirects for MCP without
OpenID Connect. When updating the provider, check whether its registration
policy still needs the patch. The callback tests cover both loopback transports.

Open `/api/auth/oauth2/authorize` with `response_type=code`, `client_id`,
the registered `redirect_uri`, `state` and an S256 PKCE challenge. Request
`mcp` for reading, `mcp:write` for optional logging and `offline_access` for
renewal. Without a scope, only reading is requested. Check the returned
state, issuer and granted scopes. Redeem the single-use code within 90
seconds at `/api/auth/oauth2/token` using the original redirect URI and
`code_verifier`. The only resource is `<origin>/mcp`. Browser requests may
omit it. Send the access or refresh token as `token` with the registered
client authentication to `/api/auth/oauth2/revoke` to end that connection.

### Device authorization

Use form-encoded POSTs with `client_id=bubsie-mcp` and
`resource=<origin>/mcp` on **each** request.

1. Request `/api/auth/device/code` with `scope=mcp`. Optionally include
   `mcp:write` or `offline_access` in the space-separated scope list.
2. Display `verification_uri` and `user_code`. Poll `/api/auth/oauth2/token`
   with `grant_type=urn:ietf:params:oauth:grant-type:device_code` and the
   private `device_code`. Respect `interval`, `authorization_pending` and
   `slow_down` per RFC 8628. Stop on denial or expiry.
3. Send only the returned `access_token` to `/mcp`. A 403
   `insufficient_scope` challenge means another approval is required.
   If the caregiver approved renewal, exchange `grant_type=refresh_token`
   and the latest `refresh_token` at the same token endpoint. Replace the
   stored refresh token on every use. Renewal lasts up to eight hours from
   approval.

## Trusted local stdio clients

For compatibility, configure a trusted local client to run `node` with the
absolute path to `apps/mcp/dist/index.js`. Set `BUBSIE_MCP_MODE=stdio`
(the default), `BUBSIE_MCP_API_URL` and `BUBSIE_MCP_TOKEN` in its environment.
This mode uses an existing Bubsie GraphQL access token and its permissions.
Replace it when it expires. The [example YAML](../../.config/bubsie_mcp.example.yaml)
also works, including the older `api_url` spelling.

Stdio retains household setup and invites, edits, deletion, the summary
resource, the logging prompt and local JavaScript tools. Only use it with
trusted code and a trusted agent. Node’s VM is not a security boundary.

## Tests

Run `pnpm --filter @bubsie/mcp test`. For the live GraphQL tests, first
migrate an isolated PostgreSQL database with `pnpm --filter @bubsie/db db:migrate`
and set `DATABASE_URL` for both commands. The tests use synthetic households.
