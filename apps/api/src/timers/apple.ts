import { createPrivateKey, randomUUID } from "node:crypto";
import { once } from "node:events";
import { connect } from "node:http2";

import { babies, db, events, timerPush } from "@bubsie/db";
import { and, eq, inArray, isNull, sql } from "drizzle-orm";
import { SignJWT } from "jose";
import { z } from "zod";

import type { Config } from "../config.gen.js";
import { durationEvent } from "../schema/event-times.js";
import { activityToken as token, grantActivity } from "./activity-return.js";
import { seal } from "./envelope.js";
export const appleRegistration = z.strictObject({
  key: z
    .base64()
    .length(44)
    .refine((s) => Buffer.from(s, "base64").length === 32),
  kinds: z
    .array(z.enum(["feed", "pump", "sleep"]))
    .min(1)
    .max(3),
  mode: z.enum(["direct", "relay"]),
  startToken: token,
  tokens: z.array(z.strictObject({ id: z.uuid(), token })).max(32),
});
const credentials = z.object({
  bundleId: z.string().regex(/^[a-zA-Z0-9.-]{3,150}$/u),
  keyId: z.string().regex(/^[A-Z0-9]{10}$/u),
  privateKey: z.string(),
  sandbox: z.boolean().default(false),
  teamId: z.string().regex(/^[A-Z0-9]{10}$/u),
});
export const packet = z.strictObject({
  event: z.enum(["start", "update", "end"]),
  sealed: z.base64().min(40).max(512),
  token,
});
type Packet = z.infer<typeof packet>;
type Result = "sent" | "expired";
export interface Apple {
  mode: "direct" | "relay";
  clients: Set<string>;
  send: (message: Packet) => Promise<Result>;
}

export const applePayload = ({ event, sealed }: Packet) => {
  const timestamp = Math.floor(Date.now() / 1000);
  const start =
    event === "start"
      ? {
          alert: { title: "Bubsie", body: "A partner started a timer." },
          attributes: { event: randomUUID() },
          "attributes-type": "CareTimer",
          "input-push-token": 1,
        }
      : {};
  const end = event === "end" ? { "dismissal-date": timestamp - 1 } : {};
  return {
    aps: { ...start, ...end, "content-state": { sealed }, event, timestamp },
  };
};

const transmit = async (
  origin: string,
  bundle: string,
  jwt: string,
  message: Packet
): Promise<Result> => {
  const session = connect(origin);
  const signal = AbortSignal.timeout(10_000);
  try {
    const request = session.request({
      ":method": "POST",
      ":path": `/3/device/${message.token}`,
      "apns-push-type": "liveactivity",
      "apns-topic": `${bundle}.push-type.liveactivity`,
      "apns-priority": "10",
      "apns-expiration": String(
        Math.floor(Date.now() / 1000) + (message.event === "start" ? 60 : 900)
      ),
      authorization: `bearer ${jwt}`,
    });
    session.on("error", () =>
      request.destroy(new Error("Apple delivery unavailable"))
    );
    const response = once(request, "response", { signal });
    request.end(JSON.stringify(applePayload(message)));
    const [headers] = await response;
    const code = headers[":status"];
    if (code === 200) return "sent";
    if (code === 410) return "expired";
    throw new Error("Apple delivery deferred");
  } finally {
    session.destroy();
  }
};

const relayKey = /^[\w-]{32,128}$/u;
const forward = async (key: string, message: Packet): Promise<Result> => {
  const response = await fetch("https://api.bubsie.app/timers/apple", {
    method: "POST",
    redirect: "error",
    signal: AbortSignal.timeout(12_000),
    headers: {
      Authorization: `Bearer ${key}`,
      "Content-Type": "application/json",
    },
    body: JSON.stringify(message),
  });
  await response.body?.cancel();
  if (response.status === 410) return "expired";
  if (response.status !== 204) throw new Error("Apple relay deferred");
  return "sent";
};

export const appleProvider = (
  settings: Pick<
    Config,
    | "apnsCredentials"
    | "apnsRelayToken"
    | "apnsRelayClients"
    | "timerPushEnabled"
  >
): Apple | undefined => {
  const {
    apnsCredentials,
    apnsRelayToken,
    apnsRelayClients,
    timerPushEnabled,
  } = settings;
  if (timerPushEnabled === false || !(apnsCredentials || apnsRelayToken))
    return;
  if (apnsRelayToken && !apnsCredentials && relayKey.test(apnsRelayToken)) {
    return {
      mode: "relay",
      clients: new Set(),
      send: (message) => forward(apnsRelayToken, message),
    };
  }
  try {
    if (apnsRelayToken) throw new Error("Ambiguous delivery settings");
    const options = credentials.parse(JSON.parse(apnsCredentials ?? ""));
    const key = createPrivateKey(options.privateKey);
    if (key.asymmetricKeyDetails?.namedCurve !== "prime256v1")
      throw new Error("Invalid APNs key");
    const origin = options.sandbox
      ? "https://api.sandbox.push.apple.com"
      : "https://api.push.apple.com";
    const clients = new Set(
      apnsRelayClients?.split(",").filter((value) => relayKey.test(value))
    );
    let jwt = "";
    let renewAt = 0;
    return {
      mode: "direct",
      clients,
      send: async (message) => {
        if (Date.now() >= renewAt) {
          jwt = await new SignJWT({})
            .setProtectedHeader({ alg: "ES256", kid: options.keyId })
            .setIssuer(options.teamId)
            .setIssuedAt()
            .sign(key);
          renewAt = Date.now() + 45 * 60_000;
        }
        return transmit(origin, options.bundleId, jwt, message);
      },
    };
  } catch {
    console.warn(
      "Apple timer delivery disabled. Check the APNs provider settings."
    );
  }
};

type Subscription = typeof timerPush.$inferSelect;

const nextEvent = (
  sub: Subscription,
  id: string,
  running: boolean,
  tokenKnown: boolean
) => {
  if (!running) return tokenKnown ? "end" : undefined;
  if (!sub.appleChanges.includes(id)) return;
  if (tokenKnown) return "update";
  if (!sub.appleStarted.includes(id)) return "start";
};

// Reconcile only partner changes and known activities. A stop that races the
// push-to-start token exchange is retried as soon as iOS registers that token.
export const sendActivities = async (sub: Subscription, provider: Apple) => {
  const registration = sub.apple;
  if (!registration || registration.mode !== provider.mode)
    throw new Error("Apple provider changed");
  const tokens = new Map(
    registration.tokens.map(({ id, token: target }) => [id, target])
  );
  const ids = [
    ...new Set([...sub.appleChanges, ...sub.appleStarted, ...tokens.keys()]),
  ];
  if (!ids.length) return "sent" as const;
  const rows = await db
    .select({ id: events.id, kind: events.type, start: events.startedAt })
    .from(events)
    .innerJoin(babies, eq(babies.id, events.babyId))
    .where(
      and(
        eq(babies.householdId, sub.householdId),
        isNull(babies.archivedAt),
        isNull(events.endedAt),
        durationEvent,
        inArray(events.type, registration.kinds),
        inArray(events.id, ids)
      )
    );
  const active = new Map(rows.map((row) => [row.id, row]));
  const started = new Set(sub.appleStarted.filter((id) => active.has(id)));
  for (const id of ids) {
    const row = active.get(id);
    const target = tokens.get(id);
    const event = nextEvent(sub, id, Boolean(row), Boolean(target));
    if (!event) continue;
    const sealed = seal(registration.key, {
      ...grantActivity(sub.topic, id),
      installation: sub.id,
      id,
      kind: row?.kind ?? "",
      start: row ? Math.floor(row.start.getTime() / 1000) : 0,
    });
    const result = await provider.send({
      event,
      token: target ?? registration.startToken,
      sealed,
    });
    if (event === "end" || result === "expired") tokens.delete(id);
    if (event === "start" && result === "expired") return "expired" as const;
    if (event === "start") {
      started.add(id);
      await db
        .update(timerPush)
        .set({
          appleStarted: sql`array_append(${timerPush.appleStarted}, ${id}::uuid)`,
        })
        .where(and(eq(timerPush.id, sub.id), eq(timerPush.topic, sub.topic)));
    }
  }
  if (sub.pending)
    await db
      .update(timerPush)
      .set({
        appleStarted: [...started],
        apple: {
          ...registration,
          tokens: registration.tokens.filter(({ id }) => tokens.has(id)),
        },
      })
      .where(
        and(
          eq(timerPush.id, sub.id),
          eq(timerPush.topic, sub.topic),
          eq(timerPush.pending, sub.pending),
          eq(timerPush.apple, registration)
        )
      );
  return "sent" as const;
};
