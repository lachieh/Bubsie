import {
  babies,
  babyArchivePeriods,
  events,
  households,
  users,
} from "@bubsie/db";
import { and, isNull, or, sql, eq } from "drizzle-orm";

import { invitePartner } from "../auth/magic-link";
import type { Context } from "../context";
import { queueTimerPush } from "../timers/push.js";
import { generateInviteCode } from "../utils/invite-code";
import { builder } from "./builder";
import { notAuthenticated, refuse } from "./errors";
import { writeEvent } from "./event-sync";
import {
  durationEvent,
  isInstantEventType,
  isTimer,
  normalizeEventEndTime,
} from "./event-times";
import {
  requireAuth,
  requireHousehold,
  requireBabyAccess,
} from "./household-access";
import {
  BabyEventType,
  BabyType,
  DiaperMetadataInput,
  GenderEnum,
  EventTypeEnum,
  FeedMetadataInput,
  HouseholdType,
  NoteMetadataInput,
  PumpMetadataInput,
  SleepMetadataInput,
} from "./household-types";

// --- Household ---

// The last caregiver deleting a family and a new caregiver joining it
// must agree on who still belongs to it and which invite code is valid.
const enterHousehold = (ctx: Context, inviteCode?: string) => {
  const userId = requireAuth(ctx);
  return ctx.db.transaction(async (tx) => {
    const [user] = await tx
      .select({ householdId: users.householdId })
      .from(users)
      .where(eq(users.id, userId))
      .for("update");
    if (!user) throw notAuthenticated();
    if (user.householdId) throw refuse("Already in a household");

    const [household] =
      inviteCode === undefined
        ? await tx
            .insert(households)
            .values({ inviteCode: generateInviteCode() })
            .returning()
        : await tx
            .select()
            .from(households)
            .where(eq(households.inviteCode, inviteCode))
            .for("update");
    if (!household) throw refuse("Invalid invite code");
    await tx
      .update(users)
      .set({ householdId: household.id })
      .where(eq(users.id, userId));
    return household;
  });
};

builder.mutationField("createHousehold", (t) =>
  t.field({
    resolve: (_root, _args, ctx) => enterHousehold(ctx),
    type: HouseholdType,
  })
);

builder.mutationField("joinHousehold", (t) =>
  t.field({
    args: {
      inviteCode: t.arg.string({ required: true }),
    },
    resolve: (_root, args, ctx) => enterHousehold(ctx, args.inviteCode),
    type: HouseholdType,
  })
);

builder.mutationField("invitePartner", (t) =>
  t.field({
    args: {
      email: t.arg.string({ required: true }),
    },
    resolve: async (_root, args, ctx) => {
      const { householdId } = await requireHousehold(ctx);

      const [household] = await ctx.db
        .select({ inviteCode: households.inviteCode })
        .from(households)
        .where(eq(households.id, householdId))
        .limit(1);
      if (!household) throw refuse("Household not found");

      await invitePartner(args.email, household.inviteCode);
      return true;
    },
    type: "Boolean",
  })
);

// --- Baby ---

builder.mutationField("addBaby", (t) =>
  t.field({
    args: {
      birthDate: t.arg.string({ required: true }),
      birthWeightG: t.arg.int({ required: false }),
      gender: t.arg({ required: false, type: GenderEnum }),
      name: t.arg.string({ required: true }),
    },
    resolve: async (_root, args, ctx) => {
      const { householdId } = await requireHousehold(ctx);

      const [baby] = await ctx.db
        .insert(babies)
        .values({
          birthDate: args.birthDate,
          birthWeightG: args.birthWeightG ?? null,
          gender: args.gender ?? null,
          householdId,
          name: args.name,
        })
        .returning();

      return baby;
    },
    type: BabyType,
  })
);

builder.mutationField("updateBaby", (t) =>
  t.field({
    args: {
      birthDate: t.arg.string({ required: false }),
      birthWeightG: t.arg.int({ required: false }),
      gender: t.arg({ required: false, type: GenderEnum }),
      id: t.arg.string({ required: true }),
      name: t.arg.string({ required: false }),
    },
    resolve: (_root, args, ctx) =>
      ctx.db.transaction(async (tx) => {
        const { householdId } = await requireHousehold(ctx, tx);
        await requireBabyAccess(tx, args.id, householdId);

        const updates: Record<string, unknown> = {};
        if (args.name !== undefined && args.name !== null)
          updates.name = args.name;
        if (args.birthDate !== undefined && args.birthDate !== null)
          updates.birthDate = args.birthDate;
        if (args.birthWeightG !== undefined)
          updates.birthWeightG = args.birthWeightG;
        if (args.gender !== undefined) updates.gender = args.gender;

        if (Object.keys(updates).length === 0) {
          const [existing] = await tx
            .select()
            .from(babies)
            .where(eq(babies.id, args.id))
            .limit(1);
          return existing;
        }

        const [updated] = await tx
          .update(babies)
          .set(updates)
          .where(eq(babies.id, args.id))
          .returning();

        return updated;
      }),
    type: BabyType,
  })
);

// --- Events ---

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

const buildMetadata = (
  type: string,
  args: {
    diaperMeta?: {
      color?: string | null;
      notes?: string | null;
      soiled: boolean;
      wet: boolean;
    } | null;
    feedMeta?: {
      amountMl?: number | null;
      foodDesc?: string | null;
      method: string;
      side?: string | null;
    } | null;
    noteMeta?: { text: string } | null;
    pumpMeta?: {
      amountMl?: number | null;
      side: string;
    } | null;
    sleepMeta?: { location?: string | null; quality?: string | null } | null;
  }
): Record<string, unknown> => {
  switch (type) {
    case "feed": {
      if (!args.feedMeta) throw refuse("feedMeta required for feed events");
      return { ...args.feedMeta };
    }
    case "sleep": {
      return { ...args.sleepMeta };
    }
    case "diaper": {
      if (!args.diaperMeta)
        throw refuse("diaperMeta required for diaper events");
      return { ...args.diaperMeta };
    }
    case "note": {
      if (!args.noteMeta) throw refuse("noteMeta required for note events");
      return { ...args.noteMeta };
    }
    case "pump": {
      if (!args.pumpMeta) throw refuse("pumpMeta required for pump events");
      return { ...args.pumpMeta };
    }
    default: {
      throw refuse(`Unknown event type: ${type}`);
    }
  }
};

builder.mutationField("logEvent", (t) =>
  t.field({
    args: {
      operationId: t.arg.id({ required: false }),
      babyId: t.arg.string({ required: true }),
      diaperMeta: t.arg({ required: false, type: DiaperMetadataInput }),
      endedAt: t.arg.string({ required: false }),
      feedMeta: t.arg({ required: false, type: FeedMetadataInput }),
      // Chosen by the client so a resent create is the same event. Optional
      // for clients (and queued requests) from before it existed.
      id: t.arg.string({ required: false }),
      noteMeta: t.arg({ required: false, type: NoteMetadataInput }),
      pumpMeta: t.arg({ required: false, type: PumpMetadataInput }),
      queuedMs: t.arg.float({ required: false }),
      sharedPauses: t.arg.boolean({
        description: "The client shows shared pauses and can resume them.",
        required: false,
      }),
      sleepMeta: t.arg({ required: false, type: SleepMetadataInput }),
      startedAt: t.arg.string({ required: false }),
      type: t.arg({ required: true, type: EventTypeEnum }),
    },
    resolve: (_root, args, ctx) => {
      if (args.id && !UUID.test(args.id)) {
        throw refuse("Event id must be a UUID");
      }
      const userId = requireAuth(ctx);
      const queuedMs = args.queuedMs ?? 0;
      const receivedAt = Date.now();
      if (
        !Number.isSafeInteger(queuedMs) ||
        queuedMs < 0 ||
        queuedMs > receivedAt
      ) {
        throw refuse("Invalid time waiting to sync");
      }
      const createdAt = new Date(receivedAt - queuedMs);
      const metadata = buildMetadata(args.type, args);
      const startedAt = args.startedAt ? new Date(args.startedAt) : createdAt;
      const endedAt = normalizeEventEndTime(
        args.type,
        startedAt,
        args.endedAt ? new Date(args.endedAt) : null
      );

      return writeEvent(ctx.db, userId, args, {
        kind: "create",
        values: {
          babyId: args.babyId,
          createdAt,
          endedAt,
          loggedById: userId,
          metadata,
          startedAt,
          type: args.type,
        },
      });
    },
    type: BabyEventType,
  })
);

const pausedAfter = (
  existing: typeof events.$inferSelect,
  updates: Partial<typeof events.$inferSelect>,
  args: {
    paused?: boolean | null;
    operationId?: string | null;
    expectedVersion?: number | null;
  }
) => {
  const timed = isTimer(existing.type, updates.metadata ?? existing.metadata);
  // A delayed, unversioned stop must not extend a pause into the break.
  if (
    existing.paused &&
    updates.endedAt &&
    updates.endedAt.getTime() !== existing.endedAt?.getTime() &&
    (typeof args.expectedVersion !== "number" || args.paused === false)
  ) {
    throw refuse("SYNC_CONFLICT Timer state has changed");
  }
  if (typeof args.paused !== "boolean") {
    return existing.paused && timed;
  }
  const canPause =
    timed &&
    !existing.endedAt &&
    updates.endedAt &&
    updates.endedAt >= (updates.startedAt ?? existing.startedAt);
  if (
    !args.operationId ||
    typeof args.expectedVersion !== "number" ||
    (args.paused ? !canPause : !existing.paused)
  ) {
    throw refuse("SYNC_CONFLICT Timer state has changed");
  }
  return args.paused;
};

builder.mutationField("updateEvent", (t) =>
  t.field({
    args: {
      operationId: t.arg.id({ required: false }),
      expectedVersion: t.arg.int({ required: false }),
      predecessorId: t.arg.id({ required: false }),
      paused: t.arg.boolean({ required: false }),
      diaperMeta: t.arg({ required: false, type: DiaperMetadataInput }),
      endedAt: t.arg.string({ required: false }),
      feedMeta: t.arg({ required: false, type: FeedMetadataInput }),
      id: t.arg.string({ required: true }),
      noteMeta: t.arg({ required: false, type: NoteMetadataInput }),
      pumpMeta: t.arg({ required: false, type: PumpMetadataInput }),
      sleepMeta: t.arg({ required: false, type: SleepMetadataInput }),
      startedAt: t.arg.string({ required: false }),
    },
    resolve: (_root, args, ctx) =>
      writeEvent(ctx.db, requireAuth(ctx), args, {
        kind: "update",
        patch: (existing) => {
          const updates: Partial<typeof events.$inferSelect> = {};
          const startedAt =
            args.startedAt !== undefined && args.startedAt !== null
              ? new Date(args.startedAt)
              : existing.startedAt;
          if (args.startedAt !== undefined && args.startedAt !== null) {
            updates.startedAt = startedAt;
          }
          if (isInstantEventType(existing.type)) {
            updates.endedAt = normalizeEventEndTime(
              existing.type,
              startedAt,
              null
            );
          } else if (args.endedAt !== undefined && args.endedAt !== null) {
            updates.endedAt = new Date(args.endedAt);
          }

          // If any metadata input is provided, rebuild metadata
          const hasMeta =
            args.feedMeta ||
            args.sleepMeta ||
            args.diaperMeta ||
            args.noteMeta ||
            args.pumpMeta;
          if (hasMeta) {
            updates.metadata = buildMetadata(existing.type, args);
          }
          updates.paused = pausedAfter(existing, updates, args);
          return updates;
        },
      }),
    type: BabyEventType,
  })
);

builder.mutationField("deleteEvent", (t) =>
  t.field({
    args: {
      operationId: t.arg.id({ required: false }),
      expectedVersion: t.arg.int({ required: false }),
      predecessorId: t.arg.id({ required: false }),
      id: t.arg.string({ required: true }),
    },
    resolve: async (_root, args, ctx) => {
      await writeEvent(ctx.db, requireAuth(ctx), args, { kind: "delete" });
      return true;
    },
    type: "Boolean",
  })
);

builder.mutationField("setBabyArchived", (t) =>
  t.boolean({
    args: {
      archived: t.arg.boolean({ required: true }),
      confirmedName: t.arg.string({ required: false }),
      id: t.arg.string({ required: true }),
      name: t.arg.string({ required: true }),
    },
    resolve: (_root, args, ctx) => {
      const userId = requireAuth(ctx);
      if (!ctx.currentUser?.caregiver)
        throw refuse("Sign in as a caregiver to manage children");
      return ctx.db.transaction(async (tx) => {
        const [user] = await tx
          .select()
          .from(users)
          .where(eq(users.id, userId))
          .for("share");
        if (!user?.householdId) throw refuse("No household");
        const [baby] = await tx
          .select()
          .from(babies)
          .where(
            and(
              eq(babies.id, args.id),
              eq(babies.householdId, user.householdId)
            )
          )
          .for("update");
        if (!baby || baby.name !== args.name)
          throw refuse("Child details changed. Refresh and try again.");
        if (
          args.archived &&
          (!args.confirmedName?.trim() ||
            args.confirmedName.trim() !== baby.name.trim())
        )
          throw refuse("Enter the current child name to remove");
        if (Boolean(baby.archivedAt) === args.archived) return true;
        const now = new Date();
        if (args.archived) {
          const stopped = await tx
            .update(events)
            .set({
              endedAt: sql`coalesce(${events.endedAt}, greatest(${events.startedAt}, ${now.toISOString()}::timestamptz))`,
              paused: false,
            })
            .where(
              and(
                eq(events.babyId, baby.id),
                or(isNull(events.endedAt), eq(events.paused, true)),
                durationEvent
              )
            )
            .returning({ id: events.id });
          if (stopped.length)
            await queueTimerPush(tx, user.householdId, userId);
        } else if (baby.archivedAt) {
          await tx.insert(babyArchivePeriods).values({
            archivedAt: baby.archivedAt,
            babyId: baby.id,
            restoredAt: now,
          });
        }
        await tx
          .update(babies)
          .set({ archivedAt: args.archived ? now : null })
          .where(eq(babies.id, baby.id));
        return true;
      });
    },
  })
);
