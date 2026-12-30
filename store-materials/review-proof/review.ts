// In-process fixture only. No public route or listener is registered.
import { randomBytes, scrypt, scryptSync, timingSafeEqual } from "node:crypto";
import { promisify } from "node:util";

import {
  babies,
  db,
  events,
  households,
  measurements,
  users,
} from "@bubsie/db";
import { eq, sql } from "drizzle-orm";

import { issueAuthTokens } from "./auth/session.js";
import { config } from "./env.js";
import { generateInviteCode } from "./utils/invite-code.js";

export const reviewOrigin = "https://review.example.test";
if (
  !process.env.VITEST ||
  config.databaseUrl !== process.env.REVIEW_PROOF_URL ||
  config.webUrl !== reviewOrigin
) {
  throw new Error("Only the isolated review rehearsal may use this fixture.");
}

const derive = promisify(scrypt);
const createAccount = (store: "apple" | "play", password: string) => {
  const salt = randomBytes(16);
  const digest = scryptSync(password, salt, 32);
  return {
    email: `${store}@example.test`,
    matches: async (value: string) =>
      timingSafeEqual(digest, (await derive(value, salt, 32)) as Buffer),
    name: store === "apple" ? "Olive" : "Robin",
  };
};

type Account = ReturnType<typeof createAccount>;
type Transaction = Parameters<Parameters<typeof db.transaction>[0]>[0];

const seed = async (tx: Transaction, account: Account) => {
  const [home] = await tx
    .insert(households)
    .values({ inviteCode: generateInviteCode() })
    .returning();
  const [user] = await tx
    .insert(users)
    .values({
      email: account.email,
      householdId: home.id,
      name: "Sam",
    })
    .returning();
  const now = Date.now();
  const ago = (days: number, minutes = 0) =>
    new Date(now - (days * 1440 + minutes) * 60_000);
  const [baby] = await tx
    .insert(babies)
    .values({
      birthDate: ago(81).toISOString().slice(0, 10),
      birthWeightG: 3280,
      householdId: home.id,
      name: account.name,
    })
    .returning();
  const owner = { babyId: baby.id, loggedById: user.id };
  const week = Array.from({ length: 7 }, (_, day) => day);
  await tx.insert(events).values(
    week.flatMap((day) => [
      {
        ...owner,
        type: "feed",
        startedAt: ago(day, 20),
        endedAt: ago(day, 10),
        metadata: { method: "bottle", amountMl: 90 },
      },
      {
        ...owner,
        type: "diaper",
        startedAt: ago(day, 50),
        endedAt: ago(day, 50),
        metadata: { wet: true, soiled: false },
      },
      {
        ...owner,
        type: "sleep",
        startedAt: ago(day, 145),
        endedAt: ago(day, 75),
        metadata: { location: "crib" },
      },
    ])
  );
  await tx.insert(measurements).values(
    [0, 1, 2].map((i) => ({
      ...owner,
      measuredAt: ago(i * 21, 90),
      weightG: 5500 - i * 550,
      lengthMm: 585 - i * 15,
      headMm: 391 - i * 9,
    }))
  );
  return user;
};

export const createDemo = (apple: string, play: string) => {
  const accounts = [createAccount("apple", apple), createAccount("play", play)];
  const authenticate = async (
    origin: string,
    email: string,
    password: string
  ) => {
    if (origin !== reviewOrigin)
      throw new Error("Select the review installation.");
    const account = accounts.find((entry) => entry.email === email);
    if (!account || !(await account.matches(password)))
      throw new Error("Invalid demo login.");
    return account;
  };
  const messages = new Map<string, string[]>();
  const guestAddresses = new Map<string, string>();
  const mailbox = async (origin: string, email: string, password: string) => {
    const account = await authenticate(origin, email, password);
    const [user] = await db
      .select({ id: users.id })
      .from(users)
      .where(eq(users.email, account.email));
    return user?.id;
  };
  return {
    async signIn(origin: string, email: string, password: string) {
      const account = await authenticate(origin, email, password);
      return db.transaction(async (tx) => {
        // Two reviewers may sign in at the same time, including after deletion.
        await tx.execute(
          sql`select pg_advisory_xact_lock(hashtext('review-provision'),hashtext(${account.email}))`
        );
        const [existing] = await tx
          .select()
          .from(users)
          .where(eq(users.email, account.email))
          .for("update");
        const user = existing ?? (await seed(tx, account));
        return issueAuthTokens({ email: user.email, id: user.id }, tx);
      });
    },
    async guestAddress(origin: string, email: string, password: string) {
      const id = await mailbox(origin, email, password);
      if (!id) throw new Error("Sign in before inviting a caregiver.");
      const address = `guest-${id}@example.test`;
      guestAddresses.set(address, id);
      return address;
    },
    async acceptMail({ to, text }: { to: string; text: string }) {
      let owner = guestAddresses.get(to);
      if (!owner && accounts.some((entry) => entry.email === to)) {
        const [user] = await db
          .select({ id: users.id })
          .from(users)
          .where(eq(users.email, to));
        owner = user?.id;
      }
      if (owner) messages.set(owner, [...(messages.get(owner) ?? []), text]);
    },
    async inbox(origin: string, email: string, password: string) {
      const owner = await mailbox(origin, email, password);
      return owner ? [...(messages.get(owner) ?? [])] : [];
    },
  };
};
