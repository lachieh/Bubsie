import {
  createHash,
  createHmac,
  randomInt,
  randomUUID,
  timingSafeEqual,
} from "node:crypto";

import { db, magicLinks, users } from "@bubsie/db";
import {
  and,
  eq,
  gt,
  inArray,
  isNotNull,
  isNull,
  notLike,
  sql,
} from "drizzle-orm";
import { z } from "zod";

import { sendMagicLinkEmail, sendPartnerInviteEmail } from "../email/send.js";
import { config } from "../env.js";
import { refuse } from "../schema/errors.js";
import type { AuthTokens } from "./session.js";
import { issueAuthTokens } from "./session.js";

const LIFETIME = 15 * 60_000;
const RESEND_DELAY = 30_000;
const MAX_EMAILS = 5;
const MAX_ATTEMPTS = 5;
const CODE = /^\d{6}$/u;
const uuid = z.uuid();
const codeDigest = (id: string, code: string) =>
  createHmac("sha256", config.jwtSecret)
    .update(`sign-in:${id}:${code}`)
    .digest();
const tokenDigest = (token: string) =>
  createHash("sha256").update(token).digest("hex");

export const emailChallenge = () => {
  const id = randomUUID();
  const code = randomInt(1_000_000).toString().padStart(6, "0");
  return { id, code, codeHash: codeDigest(id, code).toString("hex") };
};

// Older apps only understand a link. They keep their original URL and Boolean reply.
export const requestMagicLink = async (email: string): Promise<boolean> => {
  const token = randomUUID();
  await db.insert(magicLinks).values({
    email,
    expiresAt: new Date(Date.now() + LIFETIME),
    token: tokenDigest(token),
  });
  await sendMagicLinkEmail(email, token);
  return true;
};

export const requestEmailSignIn = async (email: string, native: boolean) => {
  const { id, code, codeHash } = emailChallenge();
  const token = randomUUID();
  await db.transaction(async (tx) => {
    // First-time caregivers have no user row to lock during simultaneous requests.
    await tx.execute(
      sql`select pg_advisory_xact_lock(hashtext('email-sign-in'), hashtext(${email}))`
    );
    const now = Date.now();
    const recent = await tx
      .select({ createdAt: magicLinks.createdAt, usedAt: magicLinks.usedAt })
      .from(magicLinks)
      .where(
        and(
          eq(magicLinks.email, email),
          notLike(magicLinks.token, "mcp:%"),
          isNotNull(magicLinks.codeHash),
          gt(magicLinks.createdAt, new Date(now - LIFETIME))
        )
      )
      .limit(MAX_EMAILS);
    if (recent.length >= MAX_EMAILS)
      throw refuse("Too many sign-in emails. Try again in 15 minutes.");
    if (
      recent.some(
        (row) => !row.usedAt && now - row.createdAt.getTime() < RESEND_DELAY
      )
    )
      throw refuse(
        "Check your email or wait 30 seconds before requesting another code."
      );
    await tx.insert(magicLinks).values({
      codeHash,
      createdAt: new Date(now),
      email,
      expiresAt: new Date(now + LIFETIME),
      id,
      token: tokenDigest(token),
    });
  });

  try {
    await sendMagicLinkEmail(email, token, { code, native });
  } catch {
    await db.delete(magicLinks).where(eq(magicLinks.id, id));
    throw refuse("Couldn’t send your sign-in email. Please try again.");
  }
  return id;
};

export const invitePartner = async (
  email: string,
  inviteCode: string
): Promise<boolean> => {
  const token = randomUUID();
  await db.insert(magicLinks).values({
    email: email.toLowerCase(),
    expiresAt: new Date(Date.now() + 24 * 60 * 60 * 1000),
    token: tokenDigest(token),
  });
  await sendPartnerInviteEmail(email.toLowerCase(), token, inviteCode);
  return true;
};

export const mcpLinkKey = (origin: string, token: string) =>
  `mcp:${origin}:${token}`;
export const mcpCodeKey = (origin: string, id: string) =>
  `mcp:${origin}:code:${id}`;

type Proof =
  | { token: string }
  | { mcpOrigin: string; token: string }
  | { code: string; requestId: string; mcpOrigin: string }
  | { code: string; requestId: string };

const lookup = (proof: Proof) => {
  if ("code" in proof)
    return and(
      eq(magicLinks.id, proof.requestId),
      "mcpOrigin" in proof
        ? eq(magicLinks.token, mcpCodeKey(proof.mcpOrigin, proof.requestId))
        : notLike(magicLinks.token, "mcp:%")
    );
  if ("mcpOrigin" in proof)
    return eq(magicLinks.token, mcpLinkKey(proof.mcpOrigin, proof.token));
  // Links sent before the migration stored the UUID itself.
  return inArray(magicLinks.token, [tokenDigest(proof.token), proof.token]);
};

const redeem = (proof: Proof): Promise<AuthTokens | null> =>
  db.transaction(async (tx) => {
    const [link] = await tx
      .select({ email: magicLinks.email, id: magicLinks.id })
      .from(magicLinks)
      .where(lookup(proof));
    if (!link) return null;

    // Account deletion locks the user first. Re-read the request under lock
    // so concurrent taps, codes and deletion all agree on one outcome.
    const findAccount = () =>
      tx
        .select({ email: users.email, id: users.id })
        .from(users)
        .where(eq(users.email, link.email))
        .for("update");
    const [existing] = await findAccount();
    if ("mcpOrigin" in proof && !existing) return null;
    const target = eq(magicLinks.id, link.id);
    const [challenge] = await tx
      .select()
      .from(magicLinks)
      .where(and(target, isNull(magicLinks.usedAt)))
      .for("update");
    const now = new Date();
    if (!challenge || challenge.expiresAt <= now) return null;
    if ("code" in proof) {
      if (!challenge.codeHash || challenge.codeAttempts >= MAX_ATTEMPTS)
        return null;
      if (
        !timingSafeEqual(
          codeDigest(link.id, proof.code),
          Buffer.from(challenge.codeHash, "hex")
        )
      ) {
        await tx
          .update(magicLinks)
          .set({ codeAttempts: challenge.codeAttempts + 1 })
          .where(target);
        return null;
      }
    }
    await tx.update(magicLinks).set({ usedAt: now }).where(target);
    if (existing) return issueAuthTokens(existing, tx);

    await tx
      .insert(users)
      .values({ email: link.email })
      .onConflictDoNothing({ target: users.email });
    const [created] = await findAccount();
    return issueAuthTokens(created, tx);
  });

export const verifyMagicLink = (token: string) =>
  uuid.safeParse(token).success ? redeem({ token }) : null;

export const verifyMcpLink = (token: string, mcpOrigin: string) =>
  redeem({ mcpOrigin, token });

export const verifyMcpCode = (
  requestId: string,
  code: string,
  mcpOrigin: string
) =>
  uuid.safeParse(requestId).success && CODE.test(code)
    ? redeem({ code, requestId, mcpOrigin })
    : null;

export const verifySignInCode = (requestId: string, code: string) =>
  uuid.safeParse(requestId).success && CODE.test(code)
    ? redeem({ code, requestId })
    : null;
