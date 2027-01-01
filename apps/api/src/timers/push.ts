import { db, timerPush, users } from "@bubsie/db";
import type { Database } from "@bubsie/db";
import { and, eq, gt, lt, lte, ne, sql } from "drizzle-orm";
import webPush from "web-push";

export const relay = "http://127.0.0.1:8091";
export const enabled = () => process.env.BUBSIE_TIMER_RELAY === "1";
const channel = "bubsie_timer_push";
type Transaction = Parameters<Parameters<Database["transaction"]>[0]>[0];
type Subscription = typeof timerPush.$inferSelect;

// Replace an outstanding hint in the same transaction as the timer. An
// aborted write or a replayed receipt must never produce a notification.
export const queueTimerPush = async (
  tx: Transaction,
  household: string,
  actor: string
) => {
  const queued = await tx
    .update(timerPush)
    .set({ pending: sql`gen_random_uuid()`, sendAt: sql`now()` })
    .where(
      and(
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

const publish = async (sub: Subscription) => {
  const response = await fetch(`${relay}/${sub.topic}?up=1`, {
    body: new Uint8Array(encryptHint(sub.publicKey, sub.auth)),
    headers: { "Content-Type": "application/octet-stream", "X-Firebase": "no" },
    method: "POST",
    redirect: "error",
    signal: AbortSignal.timeout(5000),
  });
  await response.body?.cancel();
  if (!response.ok) throw new Error("Timer relay unavailable");
};

const deliver = async (sub: Subscription, send: typeof publish) => {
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
  await send(claimed);
  await db
    .update(timerPush)
    .set({ pending: null, sendAt: null })
    .where(current);
};

export const drain = async (send = publish) => {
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
  setInterval(async () => {
    try {
      await db.delete(timerPush).where(lt(timerPush.expiresAt, sql`now()`));
    } catch {
      console.warn("Timer cleanup deferred");
    }
  }, 3_600_000).unref();
  try {
    await db.$client.listen(channel, wake, wake);
  } catch {
    console.warn("Timer listener unavailable, using retries");
  }
};
