import { timerPush, users } from "@bubsie/db";
import { and, eq, sql } from "drizzle-orm";
import { z } from "zod";

import { enabled, encryptHint } from "../timers/push.js";
import { builder } from "./builder.js";
import { refuse } from "./errors.js";
import { requireAuth } from "./household-access.js";

const subscription = z.object({
  auth: z.string().regex(/^[A-Za-z0-9_-]{22}$/u),
  household: z.uuid(),
  publicKey: z.string().regex(/^[A-Za-z0-9_-]{87}$/u),
  topic: z.string().regex(/^up[A-Za-z0-9]{12}$/u),
});

builder.mutationField("setTimerPush", (t) =>
  t.boolean({
    args: {
      auth: t.arg.string(),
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
      if (!ctx.currentUser?.caregiver || !enabled())
        throw refuse("Timer delivery is unavailable");
      const parsed = subscription.safeParse(args);
      if (!parsed.success) throw refuse("Invalid timer subscription");
      const { household, topic, publicKey, auth } = parsed.data;
      try {
        encryptHint(publicKey, auth);
      } catch {
        throw refuse("Invalid timer subscription");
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
          auth,
          expiresAt: sql`now() + interval '30 days'`,
          householdId: household,
          publicKey,
          topic,
        };
        const [saved] = await tx
          .insert(timerPush)
          .values({ ...values, id, userId })
          .onConflictDoUpdate({
            target: timerPush.id,
            set: values,
            setWhere: eq(timerPush.userId, userId),
          })
          .returning({ id: timerPush.id });
        return Boolean(saved);
      });
    },
  })
);
