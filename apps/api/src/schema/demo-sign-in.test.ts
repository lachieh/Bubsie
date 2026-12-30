import { randomUUID } from "node:crypto";

import { babies, events, households, measurements, users } from "@bubsie/db";
import type { db as Db } from "@bubsie/db";
import { eq, inArray, sql } from "drizzle-orm";

const sendMail = vi.hoisted(() =>
  vi.fn<(message: { text: string }) => Promise<void>>()
);
vi.mock(import("nodemailer"), () => ({
  createTransport: vi.fn().mockReturnValue({ sendMail }),
}));

const SIGN_IN = `mutation($email:String!, $password:String!) {
  demoSignIn(email:$email, password:$password) { token user { id } }
}`;
const FAMILY = `{ my_babies: myBabies { id name } myHousehold { id } }`;
const DAY = 24 * 60 * 60_000;
const databaseUrl = process.env.DATABASE_URL;

interface Reply {
  data?: {
    demoSignIn?: { token: string; user: { id: string } };
    deleteAccount?: string;
    my_babies?: { id: string; name: string }[];
    myHousehold?: { id: string };
  };
  errors?: { message: string }[];
}

describe.runIf(databaseUrl)("store review demo", () => {
  const run = randomUUID();
  const play = { email: `play-${run}@review.test`, password: `play-${run}` };
  const apple = { email: `apple-${run}@review.test`, password: `apple-${run}` };
  // Each server loads its own modules, so each has its own connection.
  let db: typeof Db;
  let request: (
    query: string,
    variables?: Record<string, unknown>,
    token?: string
  ) => Promise<Reply>;

  const connect = async () => {
    vi.resetModules();
    const { createApiYoga } = await import("../yoga.js");
    const { createContext } = await import("../context.js");
    ({ db } = await import("@bubsie/db"));
    const yoga = createApiYoga(createContext);
    request = async (query, variables = {}, token = "") => {
      const response = await yoga.fetch("http://test/graphql", {
        body: JSON.stringify({ query, variables }),
        headers: {
          "Content-Type": "application/json",
          ...(token && { Authorization: `Bearer ${token}` }),
        },
        method: "POST",
      });
      return response.json();
    };
  };

  const enter = async (login: typeof play) => {
    const { data } = await request(SIGN_IN, login);
    if (!data?.demoSignIn) throw new Error("The demo login was refused");
    const { token, user } = data.demoSignIn;
    const family = await request(FAMILY, {}, token);
    const [baby] = family.data?.my_babies ?? [];
    return { baby, home: family.data?.myHousehold?.id, token, user: user.id };
  };

  const care = (babyId: string) =>
    db.select().from(events).where(eq(events.babyId, babyId));

  beforeAll(() => {
    process.env.SKIP_MIGRATIONS = "1";
    process.env.BUBSIE_API_DATABASE_URL ??= databaseUrl;
    process.env.BUBSIE_API_JWT_SECRET ??= "test-secret-test-secret";
    process.env.BUBSIE_API_WEB_URL ??= "http://localhost:3000";
    process.env.BUBSIE_API_SMTP_HOST ??= "localhost";
    process.env.BUBSIE_API_SMTP_FROM ??= "test@bubsie.test";
  });

  beforeEach(async () => {
    process.env.BUBSIE_API_DEMO_LOGINS = [play, apple]
      .map(({ email, password }) => `${email}:${password}`)
      .join(",");
    await connect();
  });

  afterEach(async () => {
    delete process.env.BUBSIE_API_DEMO_LOGINS;
    const people = await db
      .select()
      .from(users)
      .where(inArray(users.email, [play.email, apple.email]));
    const homes = people.flatMap(({ householdId }) => householdId ?? []);
    if (homes.length === 0) return;
    const children = db
      .select({ id: babies.id })
      .from(babies)
      .where(inArray(babies.householdId, homes));
    await db.delete(events).where(inArray(events.babyId, children));
    await db.delete(measurements).where(inArray(measurements.babyId, children));
    await db.delete(babies).where(inArray(babies.householdId, homes));
    await db.delete(users).where(inArray(users.householdId, homes));
    await db.delete(households).where(inArray(households.id, homes));
  });

  it("does not exist on a server without demo logins", async () => {
    delete process.env.BUBSIE_API_DEMO_LOGINS;
    await connect();
    const { data, errors } = await request(SIGN_IN, play);
    expect(data).toBeUndefined();
    expect(errors?.[0].message).toContain("Cannot query field");
  });

  it("refuses a wrong password and another store's password", async () => {
    for (const password of ["", "wrong", apple.password]) {
      const { data, errors } = await request(SIGN_IN, { ...play, password });
      expect(data?.demoSignIn).toBeFalsy();
      expect(errors).toHaveLength(1);
    }
  });

  it("opens a separate family with a week of care for each store, by password alone", async () => {
    const [first, again] = await Promise.all([enter(play), enter(play)]);
    const other = await enter(apple);
    expect(again.home).toBe(first.home);
    expect(again.baby).toStrictEqual(first.baby);
    expect(other.home).not.toBe(first.home);
    expect(sendMail).not.toHaveBeenCalled();

    const entries = await care(first.baby.id);
    const days = new Set(
      entries.map(({ startedAt }) =>
        Math.floor((Date.now() - startedAt.getTime()) / DAY)
      )
    );
    expect(days.size).toBeGreaterThanOrEqual(7);
    expect(new Set(entries.map(({ type }) => type))).toStrictEqual(
      new Set(["diaper", "feed", "pump", "sleep"])
    );
    expect(
      entries.every(({ endedAt }) => endedAt && endedAt.getTime() <= Date.now())
    ).toBeTruthy();
  });

  it("fills in recent days when a review starts weeks later, and keeps edits", async () => {
    const { baby } = await enter(play);
    const before = await care(baby.id);
    await db
      .update(events)
      .set({
        endedAt: sql`${events.endedAt} - interval '30 days'`,
        startedAt: sql`${events.startedAt} - interval '30 days'`,
      })
      .where(eq(events.babyId, baby.id));
    await enter(play);
    const after = await care(baby.id);
    expect(after).toHaveLength(before.length * 2);
    await enter(play);
    await expect(care(baby.id)).resolves.toHaveLength(after.length);
  });

  it("gives a deleted account a new family", async () => {
    const first = await enter(play);
    await request(
      "mutation($email:String!){requestAccountDeletion(email:$email)}",
      { email: play.email },
      first.token
    );
    const code = sendMail.mock.calls.at(-1)?.[0].text.match(/\d{8}/u)?.[0];
    const { data } = await request(
      "mutation($email:String!,$code:String!){deleteAccount(email:$email,code:$code,confirmed:true)}",
      { code, email: play.email },
      first.token
    );
    expect(data?.deleteAccount).toBe(first.user);
    const next = await enter(play);
    expect(next.user).not.toBe(first.user);
    expect(next.home).not.toBe(first.home);
    await expect(
      db.select().from(babies).where(eq(babies.id, first.baby.id))
    ).resolves.toHaveLength(0);
  });
});
