import { createHash, timingSafeEqual } from "node:crypto";

import {
  babies,
  db,
  events,
  households,
  measurements,
  users,
} from "@bubsie/db";
import { and, desc, eq, isNull, sql } from "drizzle-orm";

import { generateInviteCode } from "../utils/invite-code.js";
import type { AuthTokens } from "./session.js";
import { issueAuthTokens } from "./session.js";

const MINUTE = 60_000;
const DAY = 24 * 60 * MINUTE;
const WEEK = 7;

type Transaction = Parameters<Parameters<typeof db.transaction>[0]>[0];

const digest = (value: string) => createHash("sha256").update(value).digest();

/** Reads `email:password` pairs. The config schema has checked their shape. */
export const parseDemoLogins = (logins: string) =>
  new Map(
    logins.split(",").map((login) => {
      const split = login.indexOf(":");
      return [login.slice(0, split), digest(login.slice(split + 1))] as const;
    })
  );

// Minutes before this time of day, how long it lasted, and what happened.
const routine = [
  [30, 12, "feed", { amountMl: 110, method: "bottle" }],
  [55, 0, "diaper", { soiled: false, wet: true }],
  [140, 65, "sleep", { location: "crib" }],
  [225, 18, "feed", { method: "breast", side: "left" }],
  [250, 0, "diaper", { soiled: true, wet: true }],
  [395, 95, "sleep", { location: "crib" }],
  [450, 15, "pump", { amountMl: 95, side: "both" }],
  [520, 16, "feed", { method: "breast", side: "right" }],
  [545, 0, "diaper", { soiled: false, wet: true }],
  [990, 400, "sleep", { location: "crib" }],
  [1010, 14, "feed", { amountMl: 130, method: "bottle" }],
] as const;

const recentCare = (now: number, after: number) =>
  Array.from({ length: WEEK }, (_, day) =>
    routine.map(([ago, length, type, metadata], index) => {
      // Shift each day a little, so a week looks lived in.
      const shift = ((day * 17 + index * 5) % 25) - 12;
      const start = now - day * DAY - (ago + shift) * MINUTE;
      return {
        endedAt: new Date(start + length * MINUTE),
        metadata,
        startedAt: new Date(start),
        type,
      };
    })
  )
    .flat()
    .filter(({ startedAt }) => startedAt.getTime() > after);

const growth = [
  [0, 3280, 500, 345],
  [14, 3590, 515, 355],
  [30, 4160, 534, 367],
  [60, 4900, 561, 382],
  [78, 5480, 582, 392],
] as const;

const addBaby = async (
  tx: Transaction,
  householdId: string,
  loggedById: string,
  now: number
) => {
  const born = now - 81 * DAY;
  const [baby] = await tx
    .insert(babies)
    .values({
      birthDate: new Date(born).toISOString().slice(0, 10),
      birthWeightG: growth[0][1],
      gender: "female",
      householdId,
      name: "Olive",
    })
    .returning();
  await tx.insert(measurements).values(
    growth.slice(1).map(([day, weightG, lengthMm, headMm]) => ({
      babyId: baby.id,
      headMm,
      lengthMm,
      loggedById,
      measuredAt: new Date(born + day * DAY),
      weightG,
    }))
  );
  return baby;
};

/** Signs a store reviewer in to a fictional family with care up to today.
 * A deleted account comes back as a new one, with new IDs. */
export const signInToDemo = (
  logins: ReturnType<typeof parseDemoLogins>,
  email: string,
  password: string,
  now = Date.now()
): Promise<AuthTokens | null> => {
  const expected = logins.get(email);
  if (!expected || !timingSafeEqual(expected, digest(password)))
    return Promise.resolve(null);

  return db.transaction(async (tx) => {
    // Two reviewers can use one login at the same moment.
    await tx.execute(
      sql`select pg_advisory_xact_lock(hashtext('demo-sign-in'), hashtext(${email}))`
    );
    await tx
      .insert(users)
      .values({ email, name: "Sam" })
      .onConflictDoNothing({ target: users.email });
    const [user] = await tx
      .select()
      .from(users)
      .where(eq(users.email, email))
      .for("update");
    let { householdId } = user;
    if (!householdId) {
      const [home] = await tx
        .insert(households)
        .values({ inviteCode: generateInviteCode() })
        .returning();
      householdId = home.id;
      await tx.update(users).set({ householdId }).where(eq(users.id, user.id));
    }
    const [active] = await tx
      .select()
      .from(babies)
      .where(
        and(eq(babies.householdId, householdId), isNull(babies.archivedAt))
      )
      .limit(1);
    const baby = active ?? (await addBaby(tx, householdId, user.id, now));
    // A review can start weeks after the last one. Fill in the days since.
    const [latest] = await tx
      .select({ startedAt: events.startedAt })
      .from(events)
      .where(eq(events.babyId, baby.id))
      .orderBy(desc(events.startedAt))
      .limit(1);
    const logged = latest?.startedAt.getTime() ?? 0;
    if (now - logged > DAY)
      await tx.insert(events).values(
        recentCare(now, logged).map((care) => ({
          ...care,
          babyId: baby.id,
          loggedById: user.id,
        }))
      );
    return issueAuthTokens({ email, id: user.id }, tx);
  });
};
