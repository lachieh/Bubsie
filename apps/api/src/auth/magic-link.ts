import { randomUUID } from "node:crypto";

import { db, magicLinks, users } from "@bubsie/db";
import { and, eq, gt, isNull } from "drizzle-orm";

import { sendMagicLinkEmail, sendPartnerInviteEmail } from "../email/send";
import type { AuthTokens } from "./session";
import { issueAuthTokens } from "./session";

export const requestMagicLink = async (
  email: string,
  rune = false
): Promise<boolean> => {
  const token = randomUUID();
  const expiresAt = new Date(Date.now() + 15 * 60 * 1000);

  await db.insert(magicLinks).values({
    email: email.toLowerCase(),
    expiresAt,
    token,
  });

  await sendMagicLinkEmail(email.toLowerCase(), token, rune);
  return true;
};

export const invitePartner = async (
  email: string,
  inviteCode: string,
  rune = false
): Promise<boolean> => {
  const token = randomUUID();
  const expiresAt = new Date(Date.now() + 24 * 60 * 60 * 1000);

  await db.insert(magicLinks).values({
    email: email.toLowerCase(),
    expiresAt,
    token,
  });

  await sendPartnerInviteEmail(email.toLowerCase(), token, inviteCode, rune);
  return true;
};

export const verifyMagicLink = (token: string): Promise<AuthTokens | null> =>
  db.transaction(async (tx) => {
    const [link] = await tx
      .select({ email: magicLinks.email, id: magicLinks.id })
      .from(magicLinks)
      .where(eq(magicLinks.token, token));
    if (!link) return null;

    // Take locks in the same order as account deletion. An in-flight link
    // must still exist after the user lock is acquired to create a session.
    const findAccount = () =>
      tx
        .select({ email: users.email, id: users.id })
        .from(users)
        .where(eq(users.email, link.email))
        .for("update");
    const [existing] = await findAccount();
    const now = new Date();
    const [consumed] = await tx
      .update(magicLinks)
      .set({ usedAt: now })
      .where(
        and(
          eq(magicLinks.id, link.id),
          isNull(magicLinks.usedAt),
          gt(magicLinks.expiresAt, now)
        )
      )
      .returning({ id: magicLinks.id });
    if (!consumed) return null;
    if (existing) return issueAuthTokens(existing, tx);

    await tx
      .insert(users)
      .values({ email: link.email })
      .onConflictDoNothing({ target: users.email });
    const [created] = await findAccount();
    return issueAuthTokens(created, tx);
  });
