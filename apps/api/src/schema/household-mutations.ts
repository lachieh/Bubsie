import { babies, events, households, users } from "@bubsie/db";
import { and, isNull, sql, notInArray, eq } from "drizzle-orm";

import { invitePartner } from "../auth/magic-link";
import type { Context } from "../context";
import { generateInviteCode } from "../utils/invite-code";
import { builder } from "./builder";
import { notAuthenticated, refuse } from "./errors";
import { isInstantEventType, normalizeEventEndTime } from "./event-times";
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

const requireAuth = (ctx: Context): string => {
  if (!ctx.currentUser) throw notAuthenticated();
  return ctx.currentUser.sub;
};

const requireHousehold = async (
  ctx: Context,
  store: Pick<Context["db"], "select"> = ctx.db
): Promise<{ userId: string; householdId: string }> => {
  const userId = requireAuth(ctx);
  const [user] = await store
    .select({ householdId: users.householdId })
    .from(users)
    .where(eq(users.id, userId))
    .limit(1);
  if (!user?.householdId) throw refuse("No household");
  return { householdId: user.householdId, userId };
};

const requireBabyAccess = async (
  ctx: Pick<Context, "currentUser"> & { db: Pick<Context["db"], "select"> },
  babyId: string,
  householdId: string
): Promise<void> => {
  const [baby] = await ctx.db
    .select({ id: babies.id })
    .from(babies)
    .where(
      and(
        isNull(babies.archivedAt),
        eq(babies.id, babyId),
        eq(babies.householdId, householdId)
      )
    )
    .limit(1)
    .for("update");
  if (!baby) throw refuse("Baby not found in household");
};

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
      rune: t.arg.boolean({ required: false }),
    },
    resolve: async (_root, args, ctx) => {
      const { householdId } = await requireHousehold(ctx);

      const [household] = await ctx.db
        .select({ inviteCode: households.inviteCode })
        .from(households)
        .where(eq(households.id, householdId))
        .limit(1);
      if (!household) throw refuse("Household not found");

      await invitePartner(args.email, household.inviteCode, args.rune ?? false);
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
        await requireBabyAccess({ ...ctx, db: tx }, args.id, householdId);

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
      sleepMeta: t.arg({ required: false, type: SleepMetadataInput }),
      startedAt: t.arg.string({ required: false }),
      type: t.arg({ required: true, type: EventTypeEnum }),
    },
    resolve: (_root, args, ctx) =>
      ctx.db.transaction(async (tx) => {
        if (args.id && !UUID.test(args.id)) {
          throw refuse("Event id must be a UUID");
        }
        const { householdId, userId } = await requireHousehold(ctx, tx);
        await requireBabyAccess({ ...ctx, db: tx }, args.babyId, householdId);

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

        const [created] = await tx
          .insert(events)
          .values({
            babyId: args.babyId,
            createdAt,
            endedAt,
            loggedById: userId,
            metadata,
            startedAt,
            type: args.type,
            ...(args.id ? { id: args.id } : {}),
          })
          .onConflictDoNothing({ target: events.id })
          .returning();
        if (created) return created;

        // The id is taken: a resend of this person's own create returns the
        // event as it is now, edits and all. Anything else is refused without
        // saying whose event it is or what it holds.
        const [existing] = await tx
          .select()
          .from(events)
          .where(eq(events.id, args.id as string))
          .limit(1);
        const ownResend =
          existing?.babyId === args.babyId && existing.loggedById === userId;
        if (!ownResend) throw refuse("Event could not be saved");
        return existing;
      }),
    type: BabyEventType,
  })
);

builder.mutationField("updateEvent", (t) =>
  t.field({
    args: {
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
      ctx.db.transaction(async (tx) => {
        const { householdId } = await requireHousehold(ctx, tx);

        // Fetch event and verify household access
        const [existing] = await tx
          .select()
          .from(events)
          .where(eq(events.id, args.id))
          .limit(1);
        if (!existing) throw refuse("Event not found");
        await requireBabyAccess(
          { ...ctx, db: tx },
          existing.babyId,
          householdId
        );

        const updates: Record<string, unknown> = {};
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

        if (Object.keys(updates).length === 0) {
          return existing;
        }

        const [updated] = await tx
          .update(events)
          .set(updates)
          .where(eq(events.id, args.id))
          .returning();

        return updated;
      }),
    type: BabyEventType,
  })
);

builder.mutationField("deleteEvent", (t) =>
  t.field({
    args: {
      id: t.arg.string({ required: true }),
    },
    resolve: (_root, args, ctx) =>
      ctx.db.transaction(async (tx) => {
        const { householdId } = await requireHousehold(ctx, tx);

        const [existing] = await tx
          .select()
          .from(events)
          .where(eq(events.id, args.id))
          .limit(1);
        // Already gone: a resent delete has nothing left to do.
        if (!existing) return true;
        await requireBabyAccess(
          { ...ctx, db: tx },
          existing.babyId,
          householdId
        );

        await tx.delete(events).where(eq(events.id, args.id));

        return true;
      }),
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
          await tx
            .update(events)
            .set({
              endedAt: sql`greatest(${events.startedAt}, ${now.toISOString()}::timestamptz)`,
            })
            .where(
              and(
                eq(events.babyId, baby.id),
                isNull(events.endedAt),
                notInArray(events.type, ["diaper", "note"])
              )
            );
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
