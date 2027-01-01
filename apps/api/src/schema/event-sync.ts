import { createHash, randomUUID } from "node:crypto";

import {
  babies,
  babyArchivePeriods,
  eventReceipts,
  events,
  eventTombstones,
  users,
} from "@bubsie/db";
import type { Database } from "@bubsie/db";
import { and, asc, eq, gt, isNull, sql } from "drizzle-orm";
import type { SQL } from "drizzle-orm";

import { queueTimerPush } from "../timers/push.js";
import { notAuthenticated, refuse } from "./errors";
import { durationEvent, isTimer } from "./event-times.js";

type Transaction = Parameters<Parameters<Database["transaction"]>[0]>[0];
type EventRow = typeof events.$inferSelect;
type NewEvent = typeof events.$inferInsert &
  Pick<EventRow, "createdAt" | "endedAt" | "startedAt">;
type Receipt = typeof eventReceipts.$inferSelect;
interface Command {
  id?: string | null;
  operationId?: string | null;
  predecessorId?: string | null;
  expectedVersion?: number | null;
  babyId?: string | null;
  queuedMs?: number | null;
  sharedPauses?: boolean | null;
}
type Write =
  | { kind: "create"; values: NewEvent }
  | { kind: "update"; patch: (existing: EventRow) => Partial<EventRow> }
  | { kind: "delete" };

const uuid = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;
const conflict = "SYNC_CONFLICT Event or dependency has changed";
const removed = "SYNC_REMOVED Child has been removed";

const fingerprint = (kind: Write["kind"], args: Command) => {
  // Transit time can grow between attempts, and an app can be updated between
  // them. Neither is part of the command.
  const payload = JSON.stringify(
    { ...args, kind, queuedMs: undefined, sharedPauses: undefined },
    (_key, value: unknown) => {
      if (!value || typeof value !== "object" || Array.isArray(value))
        return value;
      const entries = Object.entries(value);
      entries.sort(([a], [b]) => a.localeCompare(b));
      return Object.fromEntries(entries);
    }
  );
  return createHash("sha256").update(payload).digest("hex");
};

const lock = async (tx: Transaction, namespace: number, id: string) => {
  await tx.execute(
    sql`select pg_advisory_xact_lock(${namespace}::integer, hashtext(${id}::uuid::text))`
  );
};

const receiptFor = async (tx: Transaction, id: string) => {
  const [receipt] = await tx
    .select()
    .from(eventReceipts)
    .where(eq(eventReceipts.id, id));
  return receipt;
};

const replay = (receipt: Receipt, current?: EventRow) => {
  const row = receipt.snapshot;
  if (!row) return { error: receipt.error };
  return {
    event: {
      ...row,
      superseded: current?.version !== receipt.version,
      createdAt: new Date(row.createdAt),
      startedAt: new Date(row.startedAt),
      endedAt: row.endedAt && new Date(row.endedAt),
    },
  };
};

const guardCreate = (
  args: Command,
  userId: string,
  existing: EventRow | undefined,
  deleted: boolean
) => {
  if (deleted || (existing && args.operationId)) return conflict;
  if (
    existing &&
    (existing.loggedById !== userId || existing.babyId !== args.babyId)
  )
    return "Event could not be saved";
  return null;
};

// The child is locked for this write. A timer first delivered after a restore
// must stop at the same removal as one already on the server. Older clients
// only have startedAt, while queue age also covers clocks running ahead.
const timerEnd = async (tx: Transaction, event: NewEvent) => {
  if (event.endedAt) return event.endedAt;
  const since =
    event.startedAt < event.createdAt ? event.startedAt : event.createdAt;
  const [period] = await tx
    .select({ stopped: babyArchivePeriods.archivedAt })
    .from(babyArchivePeriods)
    .where(
      and(
        eq(babyArchivePeriods.babyId, event.babyId),
        gt(babyArchivePeriods.restoredAt, since)
      )
    )
    .orderBy(asc(babyArchivePeriods.restoredAt))
    .limit(1);
  if (!period) return null;
  return period.stopped < event.startedAt ? event.startedAt : period.stopped;
};

const guardStart = async (tx: Transaction, args: Command, event: NewEvent) => {
  event.endedAt = await timerEnd(tx, event);
  if (!event.endedAt && isTimer(event.type, event.metadata)) {
    await lock(tx, 3, event.babyId);
    const timers = (state: SQL) =>
      and(
        eq(events.babyId, event.babyId),
        eq(events.type, event.type),
        durationEvent,
        state
      );
    const has = async (state: SQL) => {
      const rows = await tx
        .select({ id: events.id })
        .from(events)
        .where(timers(state))
        .limit(1);
      return rows.length > 0;
    };
    // Legacy loggers may record concurrent intervals.
    if (args.operationId && (await has(isNull(events.endedAt))))
      return conflict;
    const paused = eq(events.paused, true);
    if (args.sharedPauses) return (await has(paused)) ? conflict : null;
    // Apps from before shared pauses show this timer as finished and have no
    // way to resume or clear it. Agree with them instead of refusing a start.
    await tx.update(events).set({ paused: false }).where(timers(paused));
  }
  return null;
};

const guard = async (
  tx: Transaction,
  args: Command,
  write: Write,
  userId: string,
  id: string,
  existing: EventRow | undefined,
  deleted: boolean
) => {
  if (write.kind === "create") {
    const error = guardCreate(args, userId, existing, deleted);
    if (error || existing) return error;
    return guardStart(tx, args, write.values);
  }
  if (
    args.operationId ||
    args.predecessorId ||
    typeof args.expectedVersion === "number"
  ) {
    if (!existing || existing.version !== args.expectedVersion) return conflict;
    if (args.predecessorId) {
      const prior = await receiptFor(tx, args.predecessorId);
      if (
        !prior?.snapshot ||
        prior.userId !== userId ||
        prior.eventId !== id ||
        prior.version !== existing.version
      )
        return conflict;
    }
  } else if (existing?.paused && write.kind === "delete") return conflict;
  else if (!existing && write.kind === "update") return "Event not found";
  return null;
};

const applyWrite = async (
  tx: Transaction,
  write: Write,
  id: string,
  existing?: EventRow
) => {
  if (write.kind === "create") {
    if (existing) return existing;
    const [created] = await tx
      .insert(events)
      .values({ ...write.values, id })
      .returning();
    return created;
  }
  if (!existing) return;
  if (write.kind === "delete") {
    await tx.delete(events).where(eq(events.id, id));
    return;
  }
  const patch = write.patch(existing);
  // Even an empty edit consumes the expected revision via the database trigger.
  if (!Object.keys(patch).length) patch.version = existing.version;
  const [updated] = await tx
    .update(events)
    .set(patch)
    .where(eq(events.id, id))
    .returning();
  return updated;
};

const authorize = async (
  tx: Transaction,
  userId: string,
  operationId: string | undefined,
  command: string
) => {
  const [actor] = await tx
    .select({ householdId: users.householdId })
    .from(users)
    .where(eq(users.id, userId))
    .for("share");
  if (!actor) throw notAuthenticated();
  if (!actor.householdId) throw refuse("No household");
  if (operationId) await lock(tx, 1, operationId);
  const prior = operationId ? await receiptFor(tx, operationId) : undefined;
  if (prior && (prior.userId !== userId || prior.command !== command))
    throw refuse(conflict);
  return { householdId: actor.householdId, prior };
};

const checkArchive = async (
  tx: Transaction,
  babyId: string | undefined,
  householdId: string,
  operationId: string | undefined
) => {
  if (babyId) {
    // Lock the child before the event, in the same order as timer shutdown.
    const [baby] = await tx
      .select({
        archived: babies.archivedAt,
      })
      .from(babies)
      .where(and(eq(babies.id, babyId), eq(babies.householdId, householdId)))
      .for("share");
    if (!baby)
      throw refuse(operationId ? removed : "Baby not found in household");
    return baby.archived !== null;
  }
  return false;
};

const lockEvent = async (
  tx: Transaction,
  args: Command,
  prior: Receipt | undefined,
  householdId: string
) => {
  const id = args.id?.toLowerCase() ?? prior?.eventId ?? randomUUID();
  // An absent event still needs a lock against concurrent create and delete.
  await lock(tx, 2, id);
  const [target] = await tx
    .select({ babyId: events.babyId })
    .from(events)
    .where(eq(events.id, id));
  const [tombstone] = await tx
    .select()
    .from(eventTombstones)
    .where(eq(eventTombstones.id, id));
  const babyId =
    prior?.babyId ?? args.babyId ?? target?.babyId ?? tombstone?.babyId;
  const archived = await checkArchive(
    tx,
    babyId,
    householdId,
    args.operationId ?? undefined
  );
  const [existing] = await tx
    .select()
    .from(events)
    .where(eq(events.id, id))
    .for("update");
  return { id, existing, tombstone, babyId, archived };
};

const activeTimer = (row?: EventRow) =>
  row && (!row.endedAt || row.paused) && isTimer(row.type, row.metadata);

interface Outcome {
  error?: string | null;
  event?: EventRow & { superseded?: boolean };
}
export const writeEvent = async (
  db: Database,
  userId: string,
  args: Command,
  write: Write
) => {
  const operationId = args.operationId?.toLowerCase();
  for (const key of [operationId, args.predecessorId]) {
    if (typeof key === "string" && !uuid.test(key))
      throw refuse("SYNC_CONFLICT Invalid operation UUID");
  }
  const command = fingerprint(write.kind, args);
  const outcome = await db.transaction(async (tx): Promise<Outcome> => {
    const { householdId, prior } = await authorize(
      tx,
      userId,
      operationId,
      command
    );
    const { id, existing, tombstone, babyId, archived } = await lockEvent(
      tx,
      args,
      prior,
      householdId
    );
    if (archived && !operationId) throw refuse("Baby not found in household");
    if (prior) return archived ? { error: removed } : replay(prior, existing);
    const error = archived
      ? removed
      : await guard(tx, args, write, userId, id, existing, Boolean(tombstone));
    const event = error ? undefined : await applyWrite(tx, write, id, existing);
    if (!error && (activeTimer(existing) || activeTimer(event))) {
      await queueTimerPush(tx, householdId, userId, id);
    }
    if (operationId) {
      await tx.insert(eventReceipts).values({
        babyId,
        command,
        error,
        eventId: id,
        id: operationId,
        loggedById: error ? null : (existing?.loggedById ?? event?.loggedById),
        snapshot: event,
        userId,
        version: error
          ? null
          : (event?.version ?? (existing?.version ?? 0) + 1),
      });
    }
    return { error, event };
  });
  // Throw only after committing terminal outcomes so retries cannot change them.
  if (outcome.error) throw refuse(outcome.error);
  return outcome.event;
};
