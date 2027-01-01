import { timerPush, users } from "@bubsie/db";
import { and, eq, gt, sql } from "drizzle-orm";
import { z } from "zod";

import { config, messaging, apple } from "../env.js";
import { allowsActivity, handoff } from "../timers/activity-return.js";
import { appleRegistration } from "../timers/apple.js";
import { routeId } from "../timers/fcm.js";
import type { AndroidProject } from "../timers/fcm.js";
import { enabled, encryptHint, queueActivityCheck } from "../timers/push.js";
import { builder } from "./builder.js";
import { refuse } from "./errors.js";
import { requireAuth } from "./household-access.js";

const androidProject = builder
  .objectRef<AndroidProject>("AndroidMessagingProject")
  .implement({
    fields: (t) => ({
      apiKey: t.exposeString("apiKey"),
      appId: t.exposeString("appId"),
      projectId: t.exposeString("projectId"),
      relay: t.exposeBoolean("relay"),
    }),
  });

const delivery = builder
  .objectRef<{ apple?: string; fcm?: AndroidProject; ntfy: boolean }>(
    "TimerDelivery"
  )
  .implement({
    fields: (t) => ({
      apple: t.exposeString("apple", { nullable: true }),
      fcm: t.field({
        type: androidProject,
        nullable: true,
        resolve: (value) => value.fcm,
      }),
      ntfy: t.exposeBoolean("ntfy"),
    }),
  });

builder.queryField("timerDelivery", (t) =>
  t.field({
    type: delivery,
    resolve: (_root, _args, ctx) => {
      requireAuth(ctx);
      if (!config.timerPushEnabled || !ctx.currentUser?.caregiver)
        return { ntfy: false };
      return { apple: apple?.mode, fcm: messaging?.project, ntfy: enabled() };
    },
  })
);

const ntfy = z.object({
  apple: z.nullish(z.never()),
  fid: z.nullish(z.never()),
  appId: z.nullish(z.never()),
  auth: z.string().regex(/^[A-Za-z0-9_-]{22}$/u),
  household: z.uuid(),
  publicKey: z.string().regex(/^[A-Za-z0-9_-]{87}$/u),
  topic: z.string().regex(/^up[A-Za-z0-9]{12}$/u),
});

const fcm = z.object({
  apple: z.nullish(z.never()),
  appId: z.string(),
  auth: z.nullish(z.never()),
  fid: z.string().regex(/^[A-Za-z0-9_-]{22}$/u),
  household: z.uuid(),
  publicKey: z.nullish(z.never()),
  topic: z.uuid(),
});

const activity = z.object({
  apple: z
    .string()
    .max(24_000)
    .transform((raw, ctx) => {
      try {
        return JSON.parse(raw) as unknown;
      } catch {
        ctx.addIssue({
          code: "custom",
          message: "Invalid activity registration",
        });
        return z.NEVER;
      }
    })
    .pipe(appleRegistration),
  fid: z.nullish(z.never()),
  appId: z.nullish(z.never()),
  auth: z.nullish(z.never()),
  household: z.uuid(),
  publicKey: z.nullish(z.never()),
  topic: z.uuid(),
});
const subscription = z.union([ntfy, fcm, activity]);

builder.mutationField("setTimerPush", (t) =>
  t.boolean({
    args: {
      apple: t.arg.string(),
      appId: t.arg.string(),
      auth: t.arg.string(),
      fid: t.arg.string(),
      household: t.arg.string(),
      installation: t.arg.string({ required: true }),
      publicKey: t.arg.string(),
      topic: t.arg.string(),
    },
    resolve: async (_root, args, ctx) => {
      const userId = requireAuth(ctx);
      const id = args.installation;
      if (!z.uuid().safeParse(id).success) throw refuse("Invalid installation");
      if (args.topic === null || args.topic === undefined) {
        await ctx.db
          .delete(timerPush)
          .where(and(eq(timerPush.id, id), eq(timerPush.userId, userId)));
        return true;
      }
      if (!ctx.currentUser?.caregiver || !config.timerPushEnabled)
        throw refuse("Timer delivery is unavailable");
      const parsed = subscription.safeParse(args);
      if (!parsed.success) throw refuse("Invalid timer subscription");
      const { household, topic, publicKey, auth, appId, fid } = parsed.data;
      const registration = parsed.data.apple;
      if (registration) {
        if (!apple || registration.mode !== apple.mode)
          throw refuse("Apple provider unavailable");
      } else if (fid) {
        if (!messaging || routeId(messaging.project) !== appId)
          throw refuse("Firebase project unavailable");
      } else {
        if (!enabled() || !publicKey || !auth)
          throw refuse("Timer relay unavailable");
        try {
          encryptHint(publicKey, auth);
        } catch {
          throw refuse("Invalid timer subscription");
        }
      }
      return ctx.db.transaction(async (tx) => {
        const [member] = await tx
          .select({ id: users.id })
          .from(users)
          .where(and(eq(users.householdId, household), eq(users.id, userId)))
          .for("update");
        if (!member) throw refuse("Household changed");
        const existing = await tx
          .select({ id: timerPush.id })
          .from(timerPush)
          .where(eq(timerPush.userId, userId));
        if (existing.length >= 12 && !existing.some((item) => item.id === id))
          throw refuse("Too many timer subscriptions");
        const values = {
          apple: registration ?? null,
          auth: auth ?? null,
          fcmAppId: appId ?? null,
          fcmFid: fid ?? null,
          expiresAt: sql`now() + interval '30 days'`,
          householdId: household,
          publicKey: publicKey ?? null,
          topic,
        };
        const [saved] = await tx
          .insert(timerPush)
          .values({ ...values, id, userId })
          .onConflictDoUpdate({
            target: timerPush.id,
            set: {
              ...values,
              appleChanges: sql`CASE WHEN ${timerPush.topic}=${topic} THEN ${timerPush.appleChanges} ELSE '{}'::uuid[] END`,
              appleStarted: sql`CASE WHEN ${timerPush.topic}=${topic} THEN ${timerPush.appleStarted} ELSE '{}'::uuid[] END`,
              pending: sql`CASE WHEN ${timerPush.topic}=${topic} THEN ${timerPush.pending} ELSE NULL END`,
              sendAt: sql`CASE WHEN ${timerPush.topic}=${topic} THEN ${timerPush.sendAt} ELSE NULL END`,
            },
            setWhere: eq(timerPush.userId, userId),
          })
          .returning({ id: timerPush.id });
        if (saved && registration?.tokens.length)
          await queueActivityCheck(tx, id);
        return Boolean(saved);
      });
    },
  })
);

// This capability confers no read access, journal writes or renewal. Only the
// selected API can associate an activity token with a live registration.
builder.mutationField("returnTimerActivityToken", (t) =>
  t.boolean({
    args: {
      installation: t.arg.string({ required: true }),
      id: t.arg.string({ required: true }),
      token: t.arg.string({ required: true }),
      proof: t.arg.string({ required: true }),
      until: t.arg.int({ required: true }),
    },
    resolve: (_root, args, ctx) => {
      const parsed = handoff.safeParse(args);
      if (!apple || !parsed.success) return false;
      return ctx.db.transaction(async (tx) => {
        const [row] = await tx
          .select({
            id: timerPush.id,
            registration: timerPush.apple,
            topic: timerPush.topic,
          })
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
              eq(timerPush.id, args.installation),
              gt(timerPush.expiresAt, sql`now()`)
            )
          )
          .for("update", { of: timerPush });
        const registration = row?.registration;
        if (
          !registration ||
          registration.mode !== apple?.mode ||
          !allowsActivity(row.topic, parsed.data)
        )
          return false;
        if (
          registration.tokens.some(
            (item) => item.id === args.id && item.token === args.token
          )
        )
          return true;
        const tokens = registration.tokens.filter(
          (item) => item.id !== args.id
        );
        if (tokens.length >= 32) return false;
        tokens.push({ id: args.id, token: args.token });
        await tx
          .update(timerPush)
          .set({ apple: { ...registration, tokens } })
          .where(eq(timerPush.id, row.id));
        await queueActivityCheck(tx, row.id);
        return true;
      });
    },
  })
);
