import { babies, users } from "@bubsie/db";
import { and, eq, isNull } from "drizzle-orm";

import type { Context } from "../context";
import { notAuthenticated, refuse } from "./errors";

export const requireAuth = (ctx: Context): string => {
  if (!ctx.currentUser) throw notAuthenticated();
  return ctx.currentUser.sub;
};

export const requireHousehold = async (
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

export const requireBabyAccess = async (
  store: Pick<Context["db"], "select">,
  babyId: string,
  householdId: string
): Promise<void> => {
  const [baby] = await store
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
