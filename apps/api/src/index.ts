import { registerZPages } from "@bubsie/zpages/hono";
import { getRequestListener } from "@hono/node-server";
import { Hono } from "hono";
import { cors } from "hono/cors";

import { createContext } from "./context";
import { apple, config, messaging } from "./env";
import { hostedDelivery } from "./timers/hosted.js";
import { listenForTimers } from "./timers/push.js";
import { timerServer } from "./timers/relay.js";
import { createApiYoga } from "./yoga";
import { zpages } from "./zpages";

const app = new Hono();

if (apple?.clients.size || messaging?.clients.size)
  app.route("/timers", hostedDelivery(apple, messaging));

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

timerServer(getRequestListener(app.fetch), config.timerPushEnabled).listen(
  config.port,
  async () => {
    try {
      if (!process.env.SKIP_MIGRATIONS) await listenForTimers();
    } catch {
      console.warn("Timer delivery unavailable");
    }
    console.log(`API listening on port ${config.port}`);
  }
);
