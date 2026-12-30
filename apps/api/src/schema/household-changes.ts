import { once } from "node:events";

import { households, users } from "@bubsie/db";
import { eq } from "drizzle-orm";

import { verifyToken } from "../auth/jwt.js";
import type { Context } from "../context.js";
import { builder } from "./builder.js";
import { notAuthenticated, refuse } from "./errors.js";
import { requireAuth } from "./household-access.js";

const waitMs = 20_000;
const maxWaitsPerUser = 12;
const waiting = new Map<string, Set<AbortController>>();
const counts = new Map<string, number>();
let listening: Promise<void> | undefined;

const wake = (household: string) => {
  for (const waiter of waiting.get(household) ?? []) waiter.abort();
};

// postgres.js shares one dedicated connection and repeats LISTEN after a
// disconnect. Recheck outstanding waits then, including commits in the gap.
const listen = async ({ db }: Context) => {
  try {
    await db.$client.listen("bubsie_household_change", wake, () => {
      for (const household of waiting.keys()) wake(household);
    });
  } catch (error) {
    listening = undefined;
    throw error;
  }
};

const membership = async ({ db }: Context, user: string) => {
  const [row] = await db
    .select({ change: households.changeId, household: households.id })
    .from(users)
    .leftJoin(households, eq(households.id, users.householdId))
    .where(eq(users.id, user));
  if (!row) throw notAuthenticated();
  return row;
};

const waitForChange = async (
  ctx: Context,
  user: string,
  household: string,
  after: string
) => {
  const count = counts.get(user) ?? 0;
  if (count >= maxWaitsPerUser) throw refuse("Too many open change requests");
  counts.set(user, count + 1);

  const waiter = new AbortController();
  const resume = () => waiter.abort();
  const group = waiting.get(household) ?? new Set();
  waiting.set(household, group);
  group.add(waiter);
  const signal = ctx.request?.signal;
  const timeout = setTimeout(resume, waitMs);
  signal?.addEventListener("abort", resume, { once: true });
  try {
    // Register first, then close the gap between the first SELECT and LISTEN.
    // Never hold a transaction or a pool connection while a client waits.
    const current = await membership(ctx, user);
    if (
      current.change === after &&
      !signal?.aborted &&
      !waiter.signal.aborted
    ) {
      await once(waiter.signal, "abort");
    }
    const header = ctx.request?.headers.get("authorization");
    if (header?.startsWith("Bearer ") && !(await verifyToken(header.slice(7))))
      throw notAuthenticated();
    const next = await membership(ctx, user);
    return next.household === household ? next.change : null;
  } finally {
    clearTimeout(timeout);
    signal?.removeEventListener("abort", resume);
    group.delete(waiter);
    if (!group.size) waiting.delete(household);
    const remaining = (counts.get(user) ?? 1) - 1;
    if (remaining) counts.set(user, remaining);
    else counts.delete(user);
  }
};

builder.queryField("householdChanges", (t) =>
  t.string({
    args: { after: t.arg.string({ required: false }) },
    description: "Current household revision. Wait briefly if unchanged.",
    nullable: true,
    resolve: async (_root, { after }, ctx) => {
      const user = requireAuth(ctx);
      const { change, household } = await membership(ctx, user);
      if (!after || !household || change !== after) return change;
      listening ??= listen(ctx);
      await listening;
      return waitForChange(ctx, user, household, after);
    },
  })
);
