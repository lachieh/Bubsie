import { createHmac, randomInt, timingSafeEqual } from "node:crypto";

import {
  accountDeletionCodes,
  agentThreads,
  babies,
  deviceCodes,
  events,
  households,
  magicLinks,
  measurements,
  users,
  webauthnChallenges,
} from "@bubsie/db";
import type { Database } from "@bubsie/db";
import { and, eq, inArray, ne, or, sql } from "drizzle-orm";

import { sendDeletionCode } from "../email/send.js";
import { config } from "../env.js";
import { queueTimerPush } from "../timers/push.js";
import { generateInviteCode } from "../utils/invite-code.js";

const LIFETIME = 15 * 60_000;
const RESEND_DELAY = 60_000;
const MAX_ATTEMPTS = 5;
const CODE = /^\d{8}$/u;
type Transaction = Parameters<Parameters<Database["transaction"]>[0]>[0];

const digest = (userId: string, code: string) =>
  createHmac("sha256", config.jwtSecret)
    .update(`delete-account:${userId}:${code}`)
    .digest();

export const requestAccountDeletion = async (db: Database, email: string) => {
  const code = randomInt(100_000_000).toString().padStart(8, "0");
  const issued = await db.transaction(async (tx) => {
    const [user] = await tx
      .select({ id: users.id })
      .from(users)
      .where(eq(users.email, email))
      .for("update");
    if (!user) return;
    const [previous] = await tx
      .select({ createdAt: accountDeletionCodes.createdAt })
      .from(accountDeletionCodes)
      .where(eq(accountDeletionCodes.userId, user.id));
    const now = Date.now();
    if (previous && now - previous.createdAt.getTime() < RESEND_DELAY) return;
    const entry = {
      attempts: 0,
      codeHash: digest(user.id, code).toString("hex"),
      createdAt: new Date(now),
      expiresAt: new Date(now + LIFETIME),
    };
    await tx
      .insert(accountDeletionCodes)
      .values({ ...entry, userId: user.id })
      .onConflictDoUpdate({ set: entry, target: accountDeletionCodes.userId });
    return { hash: entry.codeHash, userId: user.id };
  });
  if (issued) {
    try {
      await sendDeletionCode(email, code);
    } catch {
      // An undelivered code must not prevent a retry or revoke a newer code.
      await db
        .delete(accountDeletionCodes)
        .where(
          and(
            eq(accountDeletionCodes.userId, issued.userId),
            eq(accountDeletionCodes.codeHash, issued.hash)
          )
        );
      console.error("Account deletion email delivery failed");
    }
  }
  // Do not disclose whether an account exists or a message was sent.
  return true;
};

const removeFamilyData = async (
  tx: Transaction,
  userId: string,
  householdId: string | null
) => {
  if (householdId) {
    // Serialize membership changes before deciding who is the last caregiver.
    await tx
      .select({ id: households.id })
      .from(households)
      .where(eq(households.id, householdId))
      .for("update");
    const [other] = await tx
      .select({ id: users.id })
      .from(users)
      .where(and(eq(users.householdId, householdId), ne(users.id, userId)))
      .limit(1);
    if (!other) {
      const children = await tx
        .select({ id: babies.id })
        .from(babies)
        .where(eq(babies.householdId, householdId))
        .for("update");
      const ids = children.map(({ id }) => id);
      if (ids.length) {
        await tx.delete(agentThreads).where(inArray(agentThreads.babyId, ids));
        await tx.delete(events).where(inArray(events.babyId, ids));
        await tx.delete(measurements).where(inArray(measurements.babyId, ids));
        await tx.delete(babies).where(inArray(babies.id, ids));
      }
      return householdId;
    }
    await tx
      .update(households)
      .set({ inviteCode: generateInviteCode() })
      .where(eq(households.id, householdId));
  }
  await tx.delete(events).where(eq(events.loggedById, userId));
  if (householdId) await queueTimerPush(tx, householdId, userId);
  await tx.delete(measurements).where(eq(measurements.loggedById, userId));
  return null;
};

const verifyCode = async (tx: Transaction, userId: string, code: string) => {
  const target = eq(accountDeletionCodes.userId, userId);
  const [challenge] = await tx
    .select()
    .from(accountDeletionCodes)
    .where(target);
  if (
    !challenge ||
    challenge.expiresAt.getTime() <= Date.now() ||
    challenge.attempts >= MAX_ATTEMPTS
  )
    return false;
  if (
    timingSafeEqual(
      digest(userId, code),
      Buffer.from(challenge.codeHash, "hex")
    )
  )
    return true;
  await tx
    .update(accountDeletionCodes)
    .set({ attempts: sql`${accountDeletionCodes.attempts} + 1` })
    .where(target);
  return false;
};

export const deleteAccount = (db: Database, email: string, code: string) => {
  if (!CODE.test(code)) return null;
  return db.transaction(async (tx) => {
    // A request, a failed attempt and a confirmation all take this lock first.
    const [user] = await tx
      .select({ householdId: users.householdId, id: users.id })
      .from(users)
      .where(eq(users.email, email))
      .for("update");
    if (!user || !(await verifyCode(tx, user.id, code))) return null;

    const emptyHousehold = await removeFamilyData(
      tx,
      user.id,
      user.householdId
    );
    await tx.delete(deviceCodes).where(eq(deviceCodes.userId, user.id));
    await tx.delete(magicLinks).where(eq(magicLinks.email, email));
    await tx
      .delete(webauthnChallenges)
      .where(
        or(
          eq(webauthnChallenges.userId, user.id),
          eq(webauthnChallenges.email, email)
        )
      );
    // Passkeys, refresh sessions and the confirmation code cascade from users.
    await tx.delete(users).where(eq(users.id, user.id));
    if (emptyHousehold)
      await tx.delete(households).where(eq(households.id, emptyHousehold));
    return user.id;
  });
};
