import Negotiator from "negotiator";
import { NextResponse } from "next/server";
import type { NextRequest } from "next/server";

import { getConfig } from "@/lib/env";
import { pageMarkdown } from "@/lib/public-pages";

export const config = { matcher: ["/", "/privacy", "/account/delete"] };

export const proxy = async (request: NextRequest) => {
  if (request.method !== "GET" && request.method !== "HEAD")
    return NextResponse.next();
  const site = await getConfig();
  const { pathname } = request.nextUrl;
  const accept = request.headers.get("accept") ?? "*/*";
  const format = new Negotiator({ headers: { accept } }).mediaType([
    "text/html",
    "text/markdown",
  ]);
  const markdown = format === "text/markdown" && !request.headers.has("rsc");
  const response = markdown
    ? new NextResponse(
        request.method === "HEAD" ? null : pageMarkdown(site, pathname),
        {
          headers: {
            "Content-Type": "text/markdown; charset=utf-8",
            "X-Content-Type-Options": "nosniff",
          },
        }
      )
    : NextResponse.next();
  const links = ['</.well-known/search>; rel="search"; type="text/markdown"'];
  if (site.origin) links.push(`<${site.origin}${pathname}>; rel="canonical"`);
  if (site.mcpOrigin) {
    links.push(
      `<${site.mcpOrigin}/.well-known/api-catalog>; rel="api-catalog"; type="application/linkset+json"`,
      `<${site.mcpOrigin}/.well-known/ai-catalog.json>; rel="ai-catalog"; type="application/ai-catalog+json"`,
      `<${site.mcpOrigin}/auth.md>; rel="service-doc"; type="text/markdown"`
    );
  }
  response.headers.set("Link", links.join(", "));
  response.headers.set("Vary", "Accept");
  return response;
};
