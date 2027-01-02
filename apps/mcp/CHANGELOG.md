# @bubsie/mcp

## 0.5.0

### Minor Changes

- c8f6f76: Connect public MCP clients using HTTPS, local or native app callbacks. Check the return address on Bubsie before approving access to one child. Logging still needs separate permission.

## 0.4.0

### Minor Changes

- 1e2b34e: Connect Gemini on the web to Bubsie with the MCP URL alone. Sign in with a one-time email code, select one child and review access before returning to Google. Logging requires separate approval. Existing device-code clients still work.

## 0.3.0

### Minor Changes

- 3de4e37: The MCP server is now published as a container image, `bubsie-mcp`. The
  self-hosting Compose file can run it with `--profile mcp`. It reports health at
  `/livez` and `/readyz`, and `BUBSIE_MCP_LISTEN_HOST` sets the address it
  listens on.

  An agent can discover the caregiver-approved service at `/mcp` through the
  API and AI catalogs, read its server card and download the care log skill.
  The public site offers a sitemap, Markdown pages and a public help search
  for HTTP and WebMCP clients.

## 0.2.0

### Minor Changes

- 336d035: Caregivers can connect an agent to one child on a self-hosted Bubsie server.
  Agents can read recent care and running timers. Logging requires explicit
  permission. The optional HTTP service uses a short-lived device sign-in.
  Local stdio clients can now set the API URL through the environment.

## 0.1.1

### Patch Changes

- Updated dependencies [d95914b]
  - @bubsie/standard-config@0.1.2
  - @bubsie/vite-config@0.0.3

## 0.1.0

### Minor Changes

- fed6a29: Rename to Bubsie. Settings are now read from `BUBSIE_API_*` / `BUBSIE_WEB_*`, and every URL, domain, and secret must be set explicitly: the servers exit at startup if one is missing. Adds a self-hosting compose file and guide.

### Patch Changes

- Updated dependencies [fed6a29]
  - @bubsie/standard-config@0.1.1
  - @bubsie/vite-config@0.0.2

## 0.0.1

### Patch Changes

- Updated dependencies [762d745]
- Updated dependencies [b704a42]
  - @bubsie/standard-config@0.1.0
  - @bubsie/vite-config@0.0.1
