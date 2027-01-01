import { createServer } from "node:http";
import type { IncomingMessage, RequestListener } from "node:http";
import { Socket } from "node:net";

import { createProxyServer } from "http-proxy-3";

import { enabled, relay } from "./push.js";

// The ntfy Android distributor can combine subscriptions on one connection.
// Never expose the publisher, user management, file uploads or forwarded
// credentials. In particular, ntfy can publish via GET on some routes.
const stream =
  /^\/(?:up[A-Za-z0-9]{12},){0,11}up[A-Za-z0-9]{12}\/(json|auth|ws)$/u;
const since = /^[a-zA-Z0-9_-]{1,32}$/u;

export const subscriptionPath = (raw: string, websocket: boolean) => {
  const [path, query] = raw.split("?");
  const match = stream.exec(path);
  if (!match || (match[1] === "ws") !== websocket) return;
  const params = new URLSearchParams(query);
  const cursor = params.get("since");
  const safe = new URLSearchParams();
  if (cursor && since.test(cursor)) safe.set("since", cursor);
  if (params.get("poll") === "1") safe.set("poll", "1");
  return safe.size ? `${path}?${safe}` : path;
};

const prepare = (req: IncomingMessage, ws: boolean) => {
  if (
    req.method !== "GET" ||
    !req.url ||
    req.headers["transfer-encoding"] ||
    req.headers["content-length"]
  )
    return false;
  const path = subscriptionPath(req.url, ws);
  if (!path) return false;
  req.url = path;
  const { headers } = req;
  req.headers = { host: "127.0.0.1:8091" };
  if (ws) {
    if (
      headers.upgrade?.toLowerCase() !== "websocket" ||
      !headers["sec-websocket-key"] ||
      !headers["sec-websocket-version"]
    )
      return false;
    req.headers.connection = "Upgrade";
    req.headers.upgrade = "websocket";
    req.headers["sec-websocket-key"] = headers["sec-websocket-key"];
    req.headers["sec-websocket-version"] = headers["sec-websocket-version"];
  }
  return true;
};

export const timerServer = (api: RequestListener, allow = true) => {
  if (!allow || !enabled()) return createServer(api);
  const proxy = createProxyServer({ target: relay, changeOrigin: true });
  proxy.on("error", (_error, _request, connection) => connection.destroy());
  const server = createServer((req, res) => {
    if (prepare(req, false)) {
      proxy.web(req, res);
    } else {
      api(req, res);
    }
  });
  server.on("upgrade", (req, socket, head) => {
    if (socket instanceof Socket && prepare(req, true))
      proxy.ws(req, socket, head);
    else socket.destroy();
  });
  return server;
};
