import { getConfig } from "@/lib/env";

export const dynamic = "force-dynamic";

export const GET = async () => {
  const { origin, mcpOrigin } = await getConfig();
  const rules = [
    "User-agent: *",
    "User-agent: OAI-SearchBot",
    "User-agent: Claude-SearchBot",
    "User-agent: PerplexityBot",
    "Content-Signal: search=yes, ai-input=yes, ai-train=no",
    "Allow: /",
    "Disallow: /auth/",
    "Disallow: /api/auth/",
    "Disallow: /dashboard",
    "Disallow: /history",
    "Disallow: /station",
    "Disallow: /device",
    "Disallow: /rune/",
    "Disallow: /mcp$",
    "",
    "User-agent: GPTBot",
    "User-agent: ClaudeBot",
    "Disallow: /",
    "",
  ];
  if (origin) rules.push(`Sitemap: ${origin}/sitemap.xml`);
  if (mcpOrigin)
    rules.push(`Agentmap: ${mcpOrigin}/.well-known/ai-catalog.json`);
  return new Response(`${rules.join("\n")}\n`, {
    headers: { "Content-Type": "text/plain; charset=utf-8" },
  });
};
