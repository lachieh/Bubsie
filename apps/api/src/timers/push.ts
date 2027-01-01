import { db, timerPush, users } from "@bubsie/db";
import type { Database } from "@bubsie/db";
import { and, eq, gt, isNull, lt, lte, ne, or, sql } from "drizzle-orm";
import webPush from "web-push";

import { sendActivities } from "./apple.js";
import type { Apple } from "./apple.js";
import { routeId } from "./fcm.js";
import type { Firebase } from "./fcm.js";

export const relay = "http://127.0.0.1:8091";
interface Providers {
  apple?: Apple;
  messaging?: Firebase;
  timerPushEnabled: boolean;
}
let providers: Providers = { timerPushEnabled: true };
export const configureDelivery = (settings: Providers) => {
  providers = settings;
};
export const enabled = () =>
  providers.timerPushEnabled && process.env.BUBSIE_TIMER_RELAY === "1";
const routes = () => {
  const { messaging, apple, timerPushEnabled } = providers;
  if (!timerPushEnabled) return;
  return or(
    enabled()
      ? and(isNull(timerPush.apple), isNull(timerPush.fcmAppId))
      : undefined,
    messaging && eq(timerPush.fcmAppId, routeId(messaging.project)),
    apple && sql`${timerPush.apple}->>'mode' = ${apple.mode}`
  );
};
const channel = "bubsie_timer_push";
type Transaction = Parameters<Parameters<Database["transaction"]>[0]>[0];
type Subscription = typeof timerPush.$inferSelect;

// Replace an outstanding hint in the same transaction as the timer. An
// aborted write or a replayed receipt must never produce a notification.
export const queueTimerPush = async (
  tx: Transaction,
  household: string,
  actor: string,
  eventId?: string
) => {
  const allowed = routes();
  if (!allowed) return;
  const queued = await tx
    .update(timerPush)
    .set({
      pending: sql`gen_random_uuid()`,
      sendAt: sql`now()`,
      appleChanges: eventId
        ? sql`CASE WHEN ${timerPush.apple} IS NULL OR ${eventId}::uuid = ANY(${timerPush.appleChanges}) THEN ${timerPush.appleChanges} ELSE array_append(${timerPush.appleChanges}, ${eventId}::uuid) END`
        : undefined,
    })
    .where(
      and(
        allowed,
        eq(timerPush.householdId, household),
        ne(timerPush.userId, actor),
        gt(timerPush.expiresAt, sql`now()`)
      )
    )
    .returning({ id: timerPush.id });
  if (queued.length) await tx.execute(sql`select pg_notify(${channel}, '')`);
};

export const encryptHint = (publicKey: string, auth: string) =>
  webPush.encrypt(publicKey, auth, "sync", "aes128gcm").cipherText;

type Send = (sub: Subscription) => Promise<void> | Promise<"expired" | "sent">;

export const publish = async (sub: Subscription) => {
  const { apple, messaging } = providers;
  if (sub.apple) {
    if (!apple) throw new Error("Apple provider unavailable");
    return sendActivities(sub, apple);
  }
  if (sub.fcmAppId) {
    if (
      !messaging ||
      routeId(messaging.project) !== sub.fcmAppId ||
      !sub.fcmFid
    )
      throw new Error("Firebase project unavailable");
    return messaging.send(sub.fcmFid, sub.topic);
  }
  if (!enabled() || !sub.publicKey || !sub.auth)
    throw new Error("Timer relay unavailable");
  const response = await fetch(`${relay}/${sub.topic}?up=1`, {
    body: new Uint8Array(encryptHint(sub.publicKey, sub.auth)),
    headers: { "Content-Type": "application/octet-stream", "X-Firebase": "no" },
    method: "POST",
    redirect: "error",
    signal: AbortSignal.timeout(5000),
  });
  await response.body?.cancel();
  if (!response.ok) throw new Error("Timer relay unavailable");
  return "sent" as const;
};

const deliver = async (sub: Subscription, send: Send) => {
  if (!sub.pending) return;
  // Lease just this revision. Neither a failed send nor an old receipt can
  // clear a stop that arrived while a previous send was in flight.
  const current = and(
    eq(timerPush.id, sub.id),
    eq(timerPush.pending, sub.pending)
  );
  const [claimed] = await db
    .update(timerPush)
    .set({ sendAt: sql`now() + interval '30 seconds'` })
    .where(and(current, lte(timerPush.sendAt, sql`now()`)))
    .returning();
  if (!claimed) return;
  if ((await send(claimed)) === "expired") {
    await db
      .delete(timerPush)
      .where(
        and(
          current,
          eq(timerPush.topic, claimed.topic),
          claimed.fcmFid ? eq(timerPush.fcmFid, claimed.fcmFid) : undefined
        )
      );
    return;
  }
  await db
    .update(timerPush)
    .set({ pending: null, sendAt: null, appleChanges: [] })
    .where(current);
};

export const drain = async (send: Send = publish) => {
  const allowed = routes();
  if (!allowed) return 0;
  const due = await db
    .select({ sub: timerPush })
    .from(timerPush)
    .innerJoin(
      users,
      and(
        eq(users.id, timerPush.userId),
        eq(users.householdId, timerPush.householdId)
      )
    )
    .where(
      and(
        allowed,
        lte(timerPush.sendAt, sql`now()`),
        gt(timerPush.expiresAt, sql`now()`)
      )
    )
    .orderBy(timerPush.sendAt)
    .limit(16);
  const results = await Promise.allSettled(
    due.map(({ sub }) => deliver(sub, send))
  );
  if (results.some((result) => result.status === "rejected"))
    console.warn("Timer relay delivery deferred");
  return due.length;
};

export const listenForTimers = async () => {
  setInterval(async () => {
    try {
      await db.delete(timerPush).where(lt(timerPush.expiresAt, sql`now()`));
    } catch {
      console.warn("Timer cleanup deferred");
    }
  }, 3_600_000).unref();
  if (!routes()) {
    await db
      .update(timerPush)
      .set({ pending: null, sendAt: null, appleChanges: [] })
      .where(sql`${timerPush.pending} IS NOT NULL`);
    return;
  }
  let busy = false;
  let again = false;
  const run = async () => {
    if (busy) {
      again = true;
      return;
    }
    busy = true;
    try {
      do {
        again = false;
        const count = await drain();
        if (count === 16) again = true;
      } while (again);
    } catch {
      console.warn("Timer delivery will retry");
    } finally {
      busy = false;
    }
  };
  const wake = () => {
    void run();
  };
  // LISTEN reduces latency. The durable queue also survives API restarts.
  setInterval(wake, 30_000).unref();
  try {
    await db.$client.listen(channel, wake, wake);
  } catch {
    console.warn("Timer listener unavailable, using retries");
  }
};

export const queueActivityCheck = async (tx: Transaction, id: string) => {
  await tx
    .update(timerPush)
    .set({ pending: sql`gen_random_uuid()`, sendAt: sql`now()` })
    .where(eq(timerPush.id, id));
  await tx.execute(sql`select pg_notify(${channel}, '')`);
};
