import { registerZPages } from "@bubsie/zpages/hono";
import { getRequestListener } from "@hono/node-server";
import { Hono } from "hono";
import { cors } from "hono/cors";

import { createContext } from "./context";
import { config } from "./env";
import { enabled, listenForTimers } from "./timers/push.js";
import { timerServer } from "./timers/relay.js";
import { createApiYoga } from "./yoga";
import { zpages } from "./zpages";

const app = new Hono();

app.use(
  "/graphql",
  cors({
    credentials: true,
    exposeHeaders: ["Date"],
    origin: (origin) => {
      if (origin === config.webUrl) return origin;
      return null;
    },
  })
);

registerZPages(app, zpages);

const yoga = createApiYoga(createContext);

app.on(["GET", "POST"], "/graphql", async (c) => {
  const response = await yoga.fetch(c.req.raw, {});
  response.headers.set("Date", new Date().toUTCString());
  return new Response(response.body, {
    headers: response.headers,
    status: response.status,
  });
});

timerServer(getRequestListener(app.fetch)).listen(config.port, () => {
  if (enabled() && !process.env.SKIP_MIGRATIONS) void listenForTimers();
  console.log(`API listening on port ${config.port}`);
});
