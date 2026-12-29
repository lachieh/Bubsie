import { randomUUID } from "node:crypto";

import {
  accountDeletionCodes,
  agentThreads,
  babies,
  babyArchivePeriods,
  db,
  deviceCodes,
  eventReceipts,
  events,
  eventTombstones,
  households,
  magicLinks,
  measurements,
  refreshSessions,
  userCredentials,
  users,
  webauthnChallenges,
} from "@bubsie/db";
import { eq, inArray } from "drizzle-orm";

const mail = vi.hoisted(() => vi.fn());
vi.mock(import("nodemailer"), () => ({
  createTransport: vi.fn().mockReturnValue({ sendMail: mail }),
}));

const REQUEST = `mutation($email: String!) {
  requestAccountDeletion(email: $email)
}`;
const DELETE = `mutation($email: String!, $code: String!, $confirmed: Boolean!) {
  deleteAccount(email: $email, code: $code, confirmed: $confirmed)
}`;
const CODE = /\b\d{8}\b/u;
const databaseUrl = process.env.DATABASE_URL;
const future = () => new Date(Date.now() + 60_000);
const past = () => new Date(Date.now() - 120_000);
interface Result {
  data?: Record<string, unknown>;
  errors?: { extensions?: { code: string } }[];
}

describe.runIf(databaseUrl)("account deletion", () => {
  let request: (
    query: string,
    variables?: Record<string, unknown>,
    token?: string
  ) => Promise<Result>;
  let sign: (id: string, email: string) => Promise<string>;
  const emails: string[] = [];
  const householdIds: string[] = [];
  const babyIds: string[] = [];
  const userIds: string[] = [];

  beforeAll(async () => {
    process.env.SKIP_MIGRATIONS = "1";
    process.env.BUBSIE_API_DATABASE_URL ??= databaseUrl;
    process.env.BUBSIE_API_JWT_SECRET ??= "test-secret-test-secret";
    process.env.BUBSIE_API_WEB_URL ??= "http://localhost:3000";
    process.env.BUBSIE_API_SMTP_HOST ??= "localhost";
    process.env.BUBSIE_API_SMTP_FROM ??= "test@bubsie.test";
    const { createApiYoga } = await import("../yoga.js");
    const { createContext } = await import("../context.js");
    const { signToken } = await import("../auth/jwt.js");
    sign = signToken;
    const yoga = createApiYoga(createContext);
    request = async (query, variables, token) => {
      const result = await yoga.fetch("http://test/graphql", {
        body: JSON.stringify({ query, variables }),
        headers: {
          "Content-Type": "application/json",
          ...(token ? { Authorization: `Bearer ${token}` } : {}),
        },
        method: "POST",
      });
      return (await result.json()) as Result;
    };
  });

  afterEach(async () => {
    mail.mockReset();
    await db.delete(magicLinks).where(inArray(magicLinks.email, emails));
    await db
      .delete(webauthnChallenges)
      .where(inArray(webauthnChallenges.email, emails));
    await db.delete(deviceCodes).where(inArray(deviceCodes.userId, userIds));
    await db.delete(agentThreads).where(inArray(agentThreads.babyId, babyIds));
    await db.delete(events).where(inArray(events.babyId, babyIds));
    await db.delete(measurements).where(inArray(measurements.babyId, babyIds));
    await db.delete(babies).where(inArray(babies.id, babyIds));
    await db.delete(users).where(inArray(users.id, userIds));
    await db.delete(households).where(inArray(households.id, householdIds));
    emails.length = 0;
    babyIds.length = 0;
    householdIds.length = 0;
    userIds.length = 0;
  });

  const caregiver = async (
    householdId?: string,
    email = `delete-${randomUUID()}@example.test`
  ) => {
    emails.push(email);
    const [person] = await db
      .insert(users)
      .values({ email, householdId })
      .returning();
    userIds.push(person.id);
    return person;
  };

  const family = async () => {
    const [household] = await db
      .insert(households)
      .values({ inviteCode: randomUUID() })
      .returning();
    householdIds.push(household.id);
    const [baby] = await db
      .insert(babies)
      .values({
        birthDate: "2026-01-01",
        householdId: household.id,
        name: "Test baby",
      })
      .returning();
    babyIds.push(baby.id);
    await db
      .insert(agentThreads)
      .values({ activityKey: "test", babyId: baby.id });
    return { baby, household };
  };

  const record = async (babyId: string, loggedById: string) => {
    await db.insert(events).values({ babyId, loggedById, type: "diaper" });
    await db.insert(measurements).values({ babyId, loggedById, weightG: 3500 });
  };

  const codeFor = async (email: string) => {
    const start = mail.mock.calls.length;
    const res = await request(REQUEST, { email });
    if (res.data?.requestAccountDeletion !== true)
      throw new Error("Code request failed");
    const sent = mail.mock.calls.slice(start).find(([msg]) => msg.to === email);
    const code = String(sent?.[0]?.text).match(CODE)?.[0];
    if (!code) throw new Error("Missing account deletion code");
    return code;
  };
  const confirm = (
    email: string,
    code: string,
    confirmed?: boolean,
    token?: string
  ) => request(DELETE, { code, confirmed: confirmed ?? true, email }, token);
  const findUser = (id: string) =>
    db.select().from(users).where(eq(users.id, id));

  it("sends no mail or account details for an unknown address", async () => {
    const email = `absent-${randomUUID()}@example.test`;
    const res = await request(REQUEST, { email });
    expect(res.data).toStrictEqual({ requestAccountDeletion: true });
    expect(mail).not.toHaveBeenCalled();
    const attempt = await confirm(email, "00000000");
    expect(attempt.errors?.[0].extensions?.code).toBe("REFUSED");
    await expect(
      db.select().from(users).where(eq(users.email, email))
    ).resolves.toHaveLength(0);
  });

  it.each(["élise", "parent+🍼"])(
    "can delete a native account with an international address for %s",
    async (mailbox) => {
      const email = `${mailbox}-${randomUUID()}@bücher.test`;
      const user = await caregiver(undefined, email);
      const token = await sign(user.id, email);
      const code = await codeFor(email);
      await expect(
        confirm(email.toUpperCase(), code, true, token)
      ).resolves.toMatchObject({
        data: { deleteAccount: user.id },
      });
      await expect(findUser(user.id)).resolves.toHaveLength(0);
    }
  );

  it.each([
    "caregiver,other@bücher.test",
    "caregiver<parent@bücher.test>",
    "parent@bücher.test/other",
    "parent\nother@bücher.test",
    "parent@bücher..test",
    "parent@-example.test",
  ])("refuses an invalid recipient %s", async (email) => {
    const response = await request(REQUEST, { email });
    expect(response.errors?.[0].extensions?.code).toBe("REFUSED");
    expect(mail).not.toHaveBeenCalled();
  });

  it("keeps edits on a partner’s records and removes sync copies of the deleted caregiver’s entries", async () => {
    const { baby, household } = await family();
    const parent = await caregiver(household.id);
    const partner = await caregiver(household.id);
    const [measurement] = await db
      .insert(measurements)
      .values({ babyId: baby.id, loggedById: partner.id, weightG: 3500 })
      .returning();
    const note = "Measured before feeding";
    const result = await request(
      "mutation($id:String!, $notes:String!){updateMeasurement(id:$id,notes:$notes){notes}}",
      { id: measurement.id, notes: note },
      await sign(parent.id, parent.email)
    );
    expect(result.data?.updateMeasurement).toStrictEqual({ notes: note });
    const [entry] = await db
      .insert(events)
      .values({ babyId: baby.id, loggedById: parent.id, type: "diaper" })
      .returning();
    const edit =
      "mutation($id:String!,$op:ID!){updateEvent(id:$id,operationId:$op,expectedVersion:1){id}}";
    const reply = await request(
      edit,
      { id: entry.id, op: randomUUID() },
      await sign(partner.id, partner.email)
    );
    expect(reply.data?.updateEvent).toStrictEqual({ id: entry.id });
    const receipts = () =>
      db.select().from(eventReceipts).where(eq(eventReceipts.babyId, baby.id));
    await expect(receipts()).resolves.toMatchObject([
      { loggedById: parent.id, userId: partner.id },
    ]);
    await expect(
      confirm(parent.email, await codeFor(parent.email))
    ).resolves.toMatchObject({
      data: { deleteAccount: parent.id },
    });
    await expect(receipts()).resolves.toHaveLength(0);
    await expect(
      db.select().from(measurements).where(eq(measurements.id, measurement.id))
    ).resolves.toMatchObject([{ loggedById: partner.id, notes: note }]);
    const markers = () =>
      db
        .select()
        .from(eventTombstones)
        .where(eq(eventTombstones.babyId, baby.id));
    await expect(markers()).resolves.toMatchObject([
      { id: entry.id, version: 3 },
    ]);
    await expect(
      confirm(partner.email, await codeFor(partner.email))
    ).resolves.toMatchObject({
      data: { deleteAccount: partner.id },
    });
    await expect(markers()).resolves.toHaveLength(0);
  });

  it("requires an explicit confirmation and the code for this account, even from a signed-in device", async () => {
    const a = await caregiver();
    const b = await caregiver();
    const token = await sign(a.id, a.email);
    const code = await codeFor(a.email);
    const refused = { errors: [{ extensions: { code: "REFUSED" } }] };
    await expect(confirm(a.email, code, false, token)).resolves.toMatchObject(
      refused
    );
    await expect(confirm(b.email, code)).resolves.toMatchObject(refused);
    const partner = await sign(b.id, b.email);
    await expect(confirm(a.email, code, true, partner)).resolves.toMatchObject(
      refused
    );
    await expect(
      confirm(a.email, randomUUID(), true, token)
    ).resolves.toMatchObject(refused);
    await expect(findUser(a.id)).resolves.toHaveLength(1);
    await expect(
      confirm(a.email.toUpperCase(), code, true, token)
    ).resolves.toMatchObject({ data: { deleteAccount: a.id } });
    await expect(findUser(b.id)).resolves.toHaveLength(1);
    await expect(confirm(a.email, code)).resolves.toMatchObject(refused);
    const after = await request("query { myPasskeys { id } }", {}, token);
    expect(after.errors?.[0].extensions?.code).toBe("UNAUTHENTICATED");
  });

  it("throttles resends, limits guesses and rejects expired codes", async () => {
    const { id, email } = await caregiver();
    const code = await codeFor(email);
    await request(REQUEST, { email });
    expect(mail.mock.calls).toHaveLength(1);
    const filter = eq(accountDeletionCodes.userId, id);
    const [row] = await db.select().from(accountDeletionCodes).where(filter);
    expect(row.codeHash).toHaveLength(64);
    const wrong = code === "00000000" ? "11111111" : "00000000";
    await Promise.all(Array.from({ length: 5 }, () => confirm(email, wrong)));
    await expect(confirm(email, code)).resolves.toHaveProperty("errors");
    await db
      .update(accountDeletionCodes)
      .set({ createdAt: past() })
      .where(filter);
    const next = await codeFor(email);
    expect(mail).toHaveBeenCalledTimes(2);
    await db
      .update(accountDeletionCodes)
      .set({ expiresAt: past() })
      .where(filter);
    await expect(confirm(email, next)).resolves.toHaveProperty("errors");
    await expect(findUser(id)).resolves.toHaveLength(1);
  });

  it("leaves the other caregiver's data intact, rotates invites and revokes all access", async () => {
    const { baby, household } = await family();
    const { id, email } = await caregiver(household.id);
    const partner = await caregiver(household.id);
    await record(baby.id, id);
    await record(baby.id, partner.id);
    await db
      .insert(refreshSessions)
      .values({ expiresAt: future(), tokenHash: randomUUID(), userId: id });
    await db.insert(userCredentials).values({
      credentialId: randomUUID(),
      deviceType: "singleDevice",
      publicKey: "test",
      userId: id,
    });
    await db.insert(webauthnChallenges).values([
      {
        challenge: randomUUID(),
        email,
        expiresAt: future(),
        type: "authentication",
      },
      {
        challenge: randomUUID(),
        expiresAt: future(),
        type: "registration",
        userId: id,
      },
    ]);
    const oldLink = randomUUID();
    await db
      .insert(magicLinks)
      .values({ email, expiresAt: future(), token: oldLink });
    await db
      .insert(deviceCodes)
      .values({ code: randomUUID(), expiresAt: future(), userId: id });
    const code = await codeFor(email);
    const results = await Promise.all([
      confirm(email, code),
      confirm(email, code),
    ]);
    expect(results.filter((r) => r.data?.deleteAccount === id)).toHaveLength(1);
    await expect(findUser(id)).resolves.toHaveLength(0);
    await expect(findUser(partner.id)).resolves.toHaveLength(1);
    await expect(
      db.select().from(events).where(eq(events.babyId, baby.id))
    ).resolves.toMatchObject([{ loggedById: partner.id }]);
    await expect(
      db.select().from(measurements).where(eq(measurements.babyId, baby.id))
    ).resolves.toMatchObject([{ loggedById: partner.id }]);
    const [remaining] = await db
      .select()
      .from(households)
      .where(eq(households.id, household.id));
    expect(remaining.inviteCode).not.toBe(household.inviteCode);
    for (const table of [
      refreshSessions,
      userCredentials,
      deviceCodes,
      webauthnChallenges,
      accountDeletionCodes,
    ]) {
      await expect(
        db.select().from(table).where(eq(table.userId, id))
      ).resolves.toHaveLength(0);
    }
    await expect(
      db
        .select()
        .from(webauthnChallenges)
        .where(eq(webauthnChallenges.email, email))
    ).resolves.toHaveLength(0);
    await expect(
      db.select().from(magicLinks).where(eq(magicLinks.email, email))
    ).resolves.toHaveLength(0);
    const verify = await request(
      "mutation($token: String!) { verifyMagicLink(token: $token) { token } }",
      { token: oldLink }
    );
    expect(verify.data?.verifyMagicLink).toBeNull();
  });

  it("removes the last household and its dependent data when both caregivers confirm together", async () => {
    const { baby, household } = await family();
    await db.insert(babyArchivePeriods).values({
      archivedAt: new Date(),
      babyId: baby.id,
      restoredAt: new Date(),
    });
    const people = await Promise.all([
      caregiver(household.id),
      caregiver(household.id),
    ]);
    const deletions = await Promise.all(
      people.map(async ({ email, id }) => {
        await record(baby.id, id);
        return { code: await codeFor(email), email, id };
      })
    );
    const results = await Promise.all(
      deletions.map(({ email, code }) => confirm(email, code))
    );
    expect(results.map((r) => r.data?.deleteAccount)).toStrictEqual(
      people.map((p) => p.id)
    );
    for (const table of [
      events,
      measurements,
      agentThreads,
      babyArchivePeriods,
    ]) {
      await expect(
        db.select().from(table).where(eq(table.babyId, baby.id))
      ).resolves.toHaveLength(0);
    }
    await expect(
      db.select().from(babies).where(eq(babies.id, baby.id))
    ).resolves.toHaveLength(0);
    await expect(
      db.select().from(households).where(eq(households.id, household.id))
    ).resolves.toHaveLength(0);
  });

  it("cannot use an old invitation once one of the caregivers has deleted their account", async () => {
    const { household } = await family();
    const parent = await caregiver(household.id);
    await caregiver(household.id);
    const newcomer = await caregiver();
    const code = await codeFor(parent.email);
    await expect(confirm(parent.email, code)).resolves.toMatchObject({
      data: { deleteAccount: parent.id },
    });
    const result = await request(
      "mutation($code:String!) { joinHousehold(inviteCode:$code) {id} }",
      { code: household.inviteCode },
      await sign(newcomer.id, newcomer.email)
    );
    expect(result.errors?.[0].extensions?.code).toBe("REFUSED");
    await expect(findUser(newcomer.id)).resolves.toMatchObject([
      { householdId: null },
    ]);
  });

  it("keeps the family exactly when a concurrent invitation was accepted before deletion", async () => {
    const { household } = await family();
    const parent = await caregiver(household.id);
    const newcomer = await caregiver();
    const code = await codeFor(parent.email);
    const token = await sign(newcomer.id, newcomer.email);
    const [removed, joined] = await Promise.all([
      confirm(parent.email, code),
      request(
        "mutation($code:String!) { joinHousehold(inviteCode:$code) {id} }",
        { code: household.inviteCode },
        token
      ),
    ]);
    expect(removed.data?.deleteAccount).toBe(parent.id);
    expect(joined.errors?.[0].extensions?.code).toBe(
      joined.errors ? "REFUSED" : undefined
    );
    const [member] = await findUser(newcomer.id);
    expect(member.householdId).toBe(joined.errors ? null : household.id);
    await expect(
      db.select().from(households).where(eq(households.id, household.id))
    ).resolves.toHaveLength(joined.errors ? 0 : 1);
  });

  it("does not let a pending sign-in recreate the account, or consume the same link twice", async () => {
    const { id, email } = await caregiver();
    const token = randomUUID();
    await db.insert(magicLinks).values({ email, expiresAt: future(), token });
    const code = await codeFor(email);
    const verify = () =>
      request(
        "mutation($token:String!) { verifyMagicLink(token:$token){user{id}} }",
        { token }
      );
    const [first, second, deletion] = await Promise.all([
      verify(),
      verify(),
      confirm(email, code),
    ]);
    expect(deletion.data?.deleteAccount).toBe(id);
    expect(first.errors).toBeUndefined();
    expect(second.errors).toBeUndefined();
    const accepted = [first, second].filter(
      (reply) => reply.data?.verifyMagicLink
    );
    expect(accepted.length).toBeLessThanOrEqual(1);
    await expect(
      db.select().from(users).where(eq(users.email, email))
    ).resolves.toHaveLength(0);
    await expect(
      db.select().from(refreshSessions).where(eq(refreshSessions.userId, id))
    ).resolves.toHaveLength(0);
  });

  it("allows a fresh request after a delivery failure without exposing account status", async () => {
    const { email, id } = await caregiver();
    const log = vi.spyOn(console, "error").mockImplementation(() => {});
    mail.mockRejectedValueOnce(new Error("mail unavailable"));
    try {
      await expect(request(REQUEST, { email })).resolves.toMatchObject({
        data: { requestAccountDeletion: true },
      });
      await expect(
        db
          .select()
          .from(accountDeletionCodes)
          .where(eq(accountDeletionCodes.userId, id))
      ).resolves.toHaveLength(0);
      const code = await codeFor(email);
      await expect(confirm(email, code)).resolves.toMatchObject({
        data: { deleteAccount: id },
      });
    } finally {
      log.mockRestore();
    }
  });
});
