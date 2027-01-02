---
"@bubsie/mcp": minor
---

The MCP server is now published as a container image, `bubsie-mcp`. The
self-hosting Compose file can run it with `--profile mcp`. It reports health at
`/livez` and `/readyz`, and `BUBSIE_MCP_LISTEN_HOST` sets the address it
listens on.
