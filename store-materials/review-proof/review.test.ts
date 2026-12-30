import { randomBytes, randomUUID } from "node:crypto";
import { readFileSync } from "node:fs";

import {
  babies,
  db,
  events,
  households,
  magicLinks,
  measurements,
  users,
} from "@bubsie/db";
import { runMigrations } from "@bubsie/db/migrate";
import { eq, sql } from "drizzle-orm";
import { z } from "zod";

import type { AuthTokens } from "./auth/session.js";
import type { createDemo } from "./review.js";
import type { createApiYoga } from "./yoga.js";

const mail = vi.hoisted(() =>
  vi.fn<(message: { to: string; text: string }) => Promise<void>>()
);
vi.mock(import("nodemailer"), () => ({
  createTransport: vi.fn().mockReturnValue({ sendMail: mail }),
}));

const database = process.env.REVIEW_PROOF_URL;
if (
  !database ||
  !/^postgres:\/\/postgres:[a-f0-9]{64}@127\.0\.0\.1:\d+\/bubsie_review_[a-f0-9]{16}$/u.test(
    database
  )
) {
  throw new Error(
    "Use the local proof runner with its own disposable database."
  );
}
const origin = "https://review.example.test";
const secret = () => randomBytes(32).toString("hex");
const legacyLink = randomUUID();
const apple: readonly [string, string] = ["apple@example.test", secret()];
const play: readonly [string, string] = ["play@example.test", secret()];
let yoga: ReturnType<typeof createApiYoga>;
let demo: ReturnType<typeof createDemo>;

describe("isolated store review and migration rehearsal", () => {
  beforeAll(async () => {
    for (const key of Object.keys(process.env)) {
      if (key.startsWith("BUBSIE_API_"))
        Reflect.deleteProperty(process.env, key);
    }
    Object.assign(process.env, {
      BUBSIE_API_DATABASE_URL: database,
      BUBSIE_API_JWT_SECRET: secret(),
      BUBSIE_API_WEB_URL: origin,
      BUBSIE_API_SMTP_HOST: "127.0.0.1",
      BUBSIE_API_SMTP_PORT: "1",
      BUBSIE_API_SMTP_FROM: "noreply@example.test",
    });
    await runMigrations(database, "previous");
    await db.execute(sql`insert into magic_links(email,token,expires_at)
             values ('before@example.test',${legacyLink}, now()+interval '15 minutes')`);
    await db.$client.end();
    // Run the same startup migration and session checks as the normal API.
    const { createContext } = await import("./context.js");
    const { createApiYoga } = await import("./yoga.js");
    yoga = createApiYoga(createContext);
  }, 30_000);

  beforeEach(async () => {
    const { createDemo } = await import("./review.js");
    demo = createDemo(apple[1], play[1]);
    mail.mockReset().mockImplementation(demo.acceptMail);
  });

  const operations = new Map(
    [
      ...readFileSync("operations.rs", "utf8").matchAll(
        /const (\w+): &str = "([^"]+)";/gu
      ),
    ].map(([, name, query]) => [name, query])
  );
  interface Result {
    data?: Record<string, unknown>;
    errors?: { extensions?: { code?: string } }[];
  }
  const request = async (
    name: string,
    variables: Record<string, unknown> = {},
    auth?: AuthTokens
  ): Promise<Result> => {
    const query = name === "ME" ? "query { me { id } }" : operations.get(name);
    if (!query) throw new Error(`Missing Rune operation ${name}`);
    const response = await yoga.fetch(`${origin}/graphql`, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        ...(auth ? { Authorization: `Bearer ${auth.token}` } : {}),
      },
      body: JSON.stringify({ query, variables }),
    });
    return response.json();
  };
  const data = async (
    name: string,
    variables: Record<string, unknown> = {},
    auth?: AuthTokens
  ) => {
    const response = await request(name, variables, auth);
    expect(response.errors).toBeUndefined();
    if (!response.data) throw new Error(`No GraphQL result for ${name}`);
    return response.data;
  };
  const family = async (auth: AuthTokens) => {
    const profile = await data("PROFILE", {}, auth);
    const [user] = await db
      .select()
      .from(users)
      .where(eq(users.id, auth.user.id));
    if (!user.householdId) throw new Error("Missing review family");
    const children = await db
      .select()
      .from(babies)
      .where(eq(babies.householdId, user.householdId));
    expect(children).toHaveLength(1);
    const [baby] = children;
    expect(profile).toMatchObject({
      canManageBabies: true,
      me: { id: user.id },
      myHousehold: { id: user.householdId },
      myBabies: [{ id: baby.id, name: baby.name }],
      householdMembers: [{ id: user.id }],
    });
    return { babyId: baby.id, home: user.householdId, userId: user.id };
  };

  it("upgrades a pending legacy link and lets it open exactly once", async () => {
    const [row] = await db
      .select()
      .from(magicLinks)
      .where(eq(magicLinks.email, "before@example.test"));
    expect(row.codeAttempts).toBe(0);
    expect(row.codeHash).toBeNull();
    await expect(data("VERIFY", { token: legacyLink })).resolves.toMatchObject({
      verifyMagicLink: { user: { email: row.email } },
    });
    await expect(data("VERIFY", { token: legacyLink })).resolves.toStrictEqual({
      verifyMagicLink: null,
    });
  });

  it("confines demo sign-in to the selected HTTPS review origin and the correct store", async () => {
    const prior = await db.select().from(households);
    for (const other of [
      "https://bubsie.app",
      "http://review.example.test",
      "https://review.example.test:8443",
      "https://another.example.test",
    ]) {
      await expect(demo.signIn(other, ...apple)).rejects.toThrow(
        "Select the review installation."
      );
    }
    await expect(demo.signIn(origin, play[0], apple[1])).rejects.toThrow(
      "Invalid demo login."
    );
    await expect(demo.inbox(origin, apple[0], play[1])).rejects.toThrow(
      "Invalid demo login."
    );
    await expect(db.select().from(households)).resolves.toHaveLength(
      prior.length
    );
  });

  it("handles simultaneous first logins, shows a week of care and keeps both stores separate", async () => {
    const [a, b, p] = await Promise.all([
      demo.signIn(origin, ...apple),
      demo.signIn(origin, ...apple),
      demo.signIn(origin, ...play),
    ]);
    const first = await family(a);
    const other = await family(p);
    await expect(family(b)).resolves.toStrictEqual(first);
    expect(first.home).not.toBe(other.home);
    await expect(db.select().from(households)).resolves.toHaveLength(2);
    expect(mail).not.toHaveBeenCalled();
    for (const [auth, own, sibling] of [
      [a, first, other],
      [p, other, first],
    ] as const) {
      const vars = { babyId: own.babyId, limit: 30 };
      const recent = await data("RECENT", vars, auth);
      const growth = await data("GROWTH", vars, auth);
      const otherRecent = await data(
        "RECENT",
        { ...vars, babyId: sibling.babyId },
        auth
      );
      const otherGrowth = await request(
        "GROWTH",
        { babyId: sibling.babyId },
        auth
      );
      expect(recent.recentEvents).toHaveLength(21);
      expect(growth.measurements).toHaveLength(3);
      expect(otherRecent.recentEvents).toStrictEqual([]);
      expect(otherGrowth.errors?.[0]?.extensions?.code).toBe("REFUSED");
    }
  });

  it.each(["Apple", "Play"])(
    "%s can delete, lose access on both sessions and start fresh independently",
    async (store) => {
      const [credentials, other] =
        store === "Apple" ? [apple, play] : [play, apple];
      const [first, second, otherSession] = await Promise.all([
        demo.signIn(origin, ...credentials),
        demo.signIn(origin, ...credentials),
        demo.signIn(origin, ...other),
      ]);
      const old = await family(first);
      const untouched = await family(otherSession);
      const [email] = credentials;
      const id = randomUUID();
      await expect(
        data(
          "CREATE",
          {
            babyId: old.babyId,
            id,
            type: "diaper",
            diaperMeta: { wet: true, soiled: false },
          },
          first
        )
      ).resolves.toMatchObject({ logEvent: { id } });
      const oldLog = await data(
        "RECENT",
        { babyId: old.babyId, limit: 30 },
        second
      );
      expect(oldLog.recentEvents).toHaveLength(22);
      await expect(
        data("SEND_DELETION_CODE", { email }, first)
      ).resolves.toStrictEqual({
        requestAccountDeletion: true,
      });
      await expect(demo.inbox(origin, ...other)).resolves.toHaveLength(0);
      const messages = await demo.inbox(origin, ...credentials);
      expect(messages).toHaveLength(1);
      const code = messages[0].match(/\b\d{8}\b/u)?.[0];
      if (!code)
        throw new Error("No deletion code in the private review inbox");
      await expect(
        data("DELETE_ACCOUNT", { code, email }, first)
      ).resolves.toStrictEqual({
        deleteAccount: old.userId,
      });
      await expect(
        db.select().from(events).where(eq(events.babyId, old.babyId))
      ).resolves.toHaveLength(0);
      await expect(
        db
          .select()
          .from(measurements)
          .where(eq(measurements.babyId, old.babyId))
      ).resolves.toHaveLength(0);
      await expect(
        db.select().from(households).where(eq(households.id, old.home))
      ).resolves.toHaveLength(0);
      const [next, again] = await Promise.all([
        demo.signIn(origin, ...credentials),
        demo.signIn(origin, ...credentials),
      ]);
      const fresh = await family(next);
      await expect(family(again)).resolves.toStrictEqual(fresh);
      expect(fresh.userId).not.toBe(old.userId);
      expect(fresh.home).not.toBe(old.home);
      expect(fresh.babyId).not.toBe(old.babyId);
      const freshLog = await data(
        "RECENT",
        { babyId: fresh.babyId, limit: 30 },
        next
      );
      expect(freshLog.recentEvents).toHaveLength(21);
      await expect(demo.inbox(origin, ...credentials)).resolves.toHaveLength(0);
      for (const oldSession of [first, second]) {
        await expect(data("ME", {}, oldSession)).resolves.toStrictEqual({
          me: null,
        });
        const reply = await request("REFRESH", {
          refresh: oldSession.refreshToken,
        });
        expect(reply.errors?.[0]?.extensions?.code).toBe("REFUSED");
      }
      await expect(family(otherSession)).resolves.toStrictEqual(untouched);
      await expect(db.select().from(households)).resolves.toHaveLength(2);
    }
  );

  it.each(["Apple", "Play"])(
    "%s can invite a second caregiver using its own private inbox",
    async (store) => {
      const [credentials, other] =
        store === "Apple" ? [apple, play] : [play, apple];
      const parent = await demo.signIn(origin, ...credentials);
      const initial = await family(parent);
      const email = await demo.guestAddress(origin, ...credentials);
      await expect(data("INVITE", { email }, parent)).resolves.toStrictEqual({
        invitePartner: true,
      });
      const messages = await demo.inbox(origin, ...credentials);
      expect(messages).toHaveLength(1);
      await expect(demo.inbox(origin, ...other)).resolves.toHaveLength(0);
      const url = new URL(
        messages[0].split(/\s+/u).find((word) => word.startsWith("https://")) ??
          ""
      );
      expect(url.origin).toBe(origin);
      expect(url.pathname).toBe("/auth/verify");
      const reply = await data("VERIFY", {
        token: url.searchParams.get("token"),
      });
      const guest = z
        .object({
          token: z.string(),
          refreshToken: z.string(),
          user: z.object({ id: z.uuid(), email: z.literal(email) }),
        })
        .parse(reply.verifyMagicLink);
      await expect(
        data("JOIN", { code: url.searchParams.get("join") }, guest)
      ).resolves.toStrictEqual({
        joinHousehold: { id: initial.home },
      });
      const vars = { babyId: initial.babyId, limit: 30 };
      const shared = await data("RECENT", vars, parent);
      expect(shared.recentEvents).toHaveLength(21);
      await expect(data("RECENT", vars, guest)).resolves.toStrictEqual(shared);
      await data("SEND_DELETION_CODE", { email }, guest);
      const inbox = await demo.inbox(origin, ...credentials);
      const code = inbox.at(-1)?.match(/\b\d{8}\b/u)?.[0];
      if (!code) throw new Error("No guest deletion confirmation.");
      await expect(
        data("DELETE_ACCOUNT", { email, code }, guest)
      ).resolves.toStrictEqual({
        deleteAccount: guest.user.id,
      });
      await expect(demo.inbox(origin, ...other)).resolves.toHaveLength(0);
      await expect(family(parent)).resolves.toStrictEqual(initial);
      await expect(data("RECENT", vars, parent)).resolves.toStrictEqual(shared);
    }
  );
});
