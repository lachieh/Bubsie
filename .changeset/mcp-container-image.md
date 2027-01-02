---
"@bubsie/mcp": minor
"@bubsie/web": minor
---

The MCP server is now published as a container image, `bubsie-mcp`. The
self-hosting Compose file can run it with `--profile mcp`. It reports health at
`/livez` and `/readyz`, and `BUBSIE_MCP_LISTEN_HOST` sets the address it
listens on.

An agent can discover the caregiver-approved service at `/mcp` through the
API and AI catalogs, read its server card and download the care log skill.
The public site offers a sitemap, Markdown pages and a public help search
for HTTP and WebMCP clients.
