import { getConfig } from "@/lib/env";
import { searchMarkdown } from "@/lib/public-pages";

export const GET = async (request: Request) => {
  const query = new URL(request.url).searchParams.get("q") ?? "";
  if (query.length > 256)
    return new Response("Query too long", { status: 400 });
  return new Response(searchMarkdown(await getConfig(), query), {
    headers: {
      "Accept-Query": "q",
      "Cache-Control": "no-store",
      "Content-Type": "text/markdown; charset=utf-8",
      "X-Content-Type-Options": "nosniff",
      "X-Robots-Tag": "noindex",
    },
  });
};
