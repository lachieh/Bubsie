import { babies, events, households, users } from "@bubsie/db";
import {
  and,
  isNull,
  isNotNull,
  asc,
  desc,
  eq,
  gte,
  inArray,
  lt,
  or,
} from "drizzle-orm";

import { requireCurrentUser } from "../auth/require-auth";
import type { Context } from "../context";
import { builder } from "./builder";
import { durationEvent } from "./event-times";
import { BabyEventType, BabyType, HouseholdType } from "./household-types";
import { UserType } from "./types";

const getHouseholdId = async (ctx: Context): Promise<string | null> => {
  const currentUser = requireCurrentUser(ctx);
  const [user] = await ctx.db
    .select({ householdId: users.householdId })
    .from(users)
    .where(eq(users.id, currentUser.sub))
    .limit(1);
  return user?.householdId ?? null;
};

builder.queryField("myHousehold", (t) =>
  t.field({
    nullable: true,
    resolve: async (_root, _args, ctx) => {
      const householdId = await getHouseholdId(ctx);
      if (!householdId) return null;

      const [household] = await ctx.db
        .select()
        .from(households)
        .where(eq(households.id, householdId))
        .limit(1);

      return household ?? null;
    },
    type: HouseholdType,
  })
);

builder.queryField("householdMembers", (t) =>
  t.field({
    resolve: async (_root, _args, ctx) => {
      const householdId = await getHouseholdId(ctx);
      if (!householdId) return [];

      return ctx.db
        .select()
        .from(users)
        .where(eq(users.householdId, householdId));
    },
    type: [UserType],
  })
);

builder.queryField("myBabies", (t) =>
  t.field({
    resolve: async (_root, _args, ctx) => {
      const householdId = await getHouseholdId(ctx);
      if (!householdId) return [];

      return ctx.db
        .select()
        .from(babies)
        .where(
          and(isNull(babies.archivedAt), eq(babies.householdId, householdId))
        )
        .orderBy(asc(babies.createdAt), asc(babies.id));
    },
    type: [BabyType],
  })
);

builder.queryField("recentEvents", (t) =>
  t.field({
    args: {
      babyId: t.arg.string({ required: true }),
      includeRunning: t.arg.boolean({
        description:
          "Also return active timers started before the recent page.",
        required: false,
      }),
      includePaused: t.arg.boolean({
        description: "Also return paused timers outside the recent page.",
        required: false,
      }),
      limit: t.arg.int({ required: false }),
      type: t.arg.string({ required: false }),
    },
    resolve: (_root, args, ctx) => {
      // Check membership and archival in the same snapshot as the page and
      // timers. A previous profile read grants no access to a removed child.
      const accessible = ctx.db
        .select({ id: babies.id })
        .from(babies)
        .innerJoin(users, eq(users.householdId, babies.householdId))
        .where(
          and(
            isNull(babies.archivedAt),
            eq(babies.id, args.babyId),
            eq(users.id, requireCurrentUser(ctx).sub)
          )
        );

      const conditions = [inArray(events.babyId, accessible)];
      if (args.type) {
        conditions.push(eq(events.type, args.type));
      }

      const order = [desc(events.startedAt), desc(events.id)];
      const limit = args.limit ?? 20;
      if (!args.includeRunning && !args.includePaused) {
        return ctx.db
          .select()
          .from(events)
          .where(and(...conditions))
          .orderBy(...order)
          .limit(limit);
      }

      // Read the page and all active timers from the same database snapshot.
      const page = ctx.db
        .select({ id: events.id })
        .from(events)
        .where(and(...conditions))
        .orderBy(...order)
        .limit(limit);
      const running = and(
        or(
          args.includeRunning ? isNull(events.endedAt) : undefined,
          args.includePaused ? eq(events.paused, true) : undefined
        ),
        durationEvent
      );
      return ctx.db
        .select()
        .from(events)
        .where(and(...conditions, or(inArray(events.id, page), running)))
        .orderBy(...order);
    },
    type: [BabyEventType],
  })
);

builder.queryField("eventsInRange", (t) =>
  t.field({
    args: {
      babyId: t.arg.string({ required: true }),
      // ISO-8601 timestamps. Inclusive lower bound, exclusive upper bound.
      startedAfter: t.arg.string({ required: true }),
      startedBefore: t.arg.string({ required: true }),
    },
    resolve: async (_root, args, ctx) => {
      const householdId = await getHouseholdId(ctx);
      if (!householdId) return [];

      const [baby] = await ctx.db
        .select({ id: babies.id })
        .from(babies)
        .where(
          and(
            isNull(babies.archivedAt),
            eq(babies.id, args.babyId),
            eq(babies.householdId, householdId)
          )
        )
        .limit(1);
      if (!baby) return [];

      const after = new Date(args.startedAfter);
      const before = new Date(args.startedBefore);
      if (Number.isNaN(after.getTime()) || Number.isNaN(before.getTime())) {
        return [];
      }

      return ctx.db
        .select()
        .from(events)
        .where(
          and(
            eq(events.babyId, args.babyId),
            gte(events.startedAt, after),
            lt(events.startedAt, before)
          )
        )
        .orderBy(asc(events.startedAt));
    },
    type: [BabyEventType],
  })
);

builder.queryField("lastEvent", (t) =>
  t.field({
    args: {
      babyId: t.arg.string({ required: true }),
      type: t.arg.string({ required: false }),
    },
    nullable: true,
    resolve: async (_root, args, ctx) => {
      const householdId = await getHouseholdId(ctx);
      if (!householdId) return null;

      // Verify baby belongs to household
      const [baby] = await ctx.db
        .select({ id: babies.id })
        .from(babies)
        .where(
          and(
            isNull(babies.archivedAt),
            eq(babies.id, args.babyId),
            eq(babies.householdId, householdId)
          )
        )
        .limit(1);
      if (!baby) return null;

      const conditions = [eq(events.babyId, args.babyId)];
      if (args.type) {
        conditions.push(eq(events.type, args.type));
      }

      const [event] = await ctx.db
        .select()
        .from(events)
        .where(and(...conditions))
        .orderBy(desc(events.startedAt))
        .limit(1);

      return event ?? null;
    },
    type: BabyEventType,
  })
);

builder.queryField("archivedBabies", (t) =>
  t.field({
    type: [BabyType],
    resolve: async (_root, _args, ctx) => {
      const householdId = await getHouseholdId(ctx);
      if (!householdId || !ctx.currentUser?.caregiver) return [];
      return ctx.db
        .select()
        .from(babies)
        .where(
          and(eq(babies.householdId, householdId), isNotNull(babies.archivedAt))
        )
        .orderBy(asc(babies.name));
    },
  })
);
builder.queryField("canManageBabies", (t) =>
  t.boolean({
    resolve: (_root, _args, ctx) => ctx.currentUser?.caregiver === true,
  })
);
