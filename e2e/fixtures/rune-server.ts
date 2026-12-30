import { once } from "node:events";
import { createServer } from "node:http";
import { text } from "node:stream/consumers";

// WebKit's simulated offline mode rejects navigation before a service worker
// can respond. Disconnect an isolated loopback origin instead. No other test
// or local app loses its connection to the real web server or GraphQL API.
export async function runeServer(baseURL: string) {
  const config = await fetch(new URL("/.well-known/config", baseURL));
  if (!config.ok) throw new Error("Cannot read Bubsie web configuration");
  const { apiUrl } = (await config.json()) as { apiUrl: string };
  let connected = true;
  const server = createServer(async (request, response) => {
    if (!connected) {
      response.destroy();
      return;
    }
    const { pathname, search } = new URL(request.url ?? "/", origin);
    if (pathname === "/.well-known/config") {
      response.writeHead(200, { "content-type": "application/json" });
      response.end(JSON.stringify({ apiUrl: `${origin}/graphql` }));
      return;
    }
    const graphql = pathname === "/graphql";
    const headers = new Headers();
    if (graphql) {
      headers.set("Content-Type", "application/json");
      if (request.headers.authorization) {
        headers.set("Authorization", request.headers.authorization);
      }
    }
    const controller = new AbortController();
    response.once("close", () => {
      if (!response.writableFinished) controller.abort();
    });
    try {
      const web = new URL(baseURL);
      web.pathname = pathname;
      web.search = search;
      const upstream = await fetch(graphql ? apiUrl : web, {
        body: graphql ? await text(request) : undefined,
        headers,
        method: graphql ? "POST" : "GET",
        signal: controller.signal,
      });
      response.writeHead(upstream.status, {
        "cache-control": "no-store",
        "content-type":
          upstream.headers.get("content-type") ?? "application/octet-stream",
      });
      response.end(Buffer.from(await upstream.arrayBuffer()));
    } catch {
      response.destroy();
    }
  });
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  const address = server.address();
  if (!address || typeof address === "string")
    throw new Error("Missing test address");
  const origin = `http://localhost:${address.port}`;
  return {
    network: {
      get connected() {
        return connected;
      },
      set connected(value: boolean) {
        connected = value;
        if (!connected) server.closeAllConnections();
      },
    },
    origin,
    [Symbol.asyncDispose]() {
      // The page can still be waiting on a household update during teardown.
      const closing = server[Symbol.asyncDispose]();
      server.closeAllConnections();
      return closing;
    },
  };
}
