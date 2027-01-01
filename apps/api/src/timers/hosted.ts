import { Hono } from "hono";
import { bodyLimit } from "hono/body-limit";
import { z } from "zod";

import type { Apple } from "./apple.js";
import { packet } from "./apple.js";
import type { Firebase } from "./fcm.js";

const androidHint = z.strictObject({
  appId: z.string().max(120),
  fid: z.string().regex(/^[A-Za-z0-9_-]{22}$/u),
  topic: z.uuid(),
});

// A hosted provider accepts only fixed-size routing information and encrypted
// activity packets. Never proxy arbitrary FCM notifications or APNs payloads.
export const hostedDelivery = (apple?: Apple, messaging?: Firebase) => {
  const app = new Hono();
  const android = messaging?.project.relay ? undefined : messaging;
  const ios = apple?.mode === "direct" ? apple : undefined;
  app.use("*", bodyLimit({ maxSize: 2048 }), async (c, next) => {
    const header = c.req.header("Authorization");
    const clients = c.req.path.endsWith("/apple")
      ? ios?.clients
      : android?.clients;
    if (!header?.startsWith("Bearer ") || !clients?.has(header.slice(7)))
      return c.body(null, 403);
    await next();
  });
  if (android?.clients.size) {
    app.get("/android", (c) => c.json(android.project));
    app.post("/android", async (c) => {
      const hint = androidHint.safeParse(await c.req.json().catch(() => null));
      if (!hint.success || hint.data.appId !== android.project.appId)
        return c.body(null, 400);
      try {
        const result = await android.send(hint.data.fid, hint.data.topic);
        return c.body(null, result === "expired" ? 410 : 204);
      } catch {
        return c.body(null, 503);
      }
    });
  }
  if (ios?.clients.size) {
    app.post("/apple", async (c) => {
      const message = packet.safeParse(await c.req.json().catch(() => null));
      if (!message.success) return c.body(null, 400);
      try {
        const result = await ios.send(message.data);
        return c.body(null, result === "expired" ? 410 : 204);
      } catch {
        return c.body(null, 503);
      }
    });
  }
  return app;
};
