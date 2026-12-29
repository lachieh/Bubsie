/// <reference types="vitest/globals" />

import { randomUUID } from "node:crypto";

import {
  babies,
  db,
  events,
  households,
  measurements,
  users,
} from "@bubsie/db";
import { eq, inArray, sql } from "drizzle-orm";

/* Runs the real resolvers against Postgres. Needs DATABASE_URL pointing at a
 * migrated database (CI's test job provides one). */

const databaseUrl = process.env.DATABASE_URL;

const eventIds = (rows: { id: string }[]) => rows.map(({ id }) => ({ id }));

const LOG_EVENT = `
  mutation LogEvent(
    $id: String
    $babyId: String!
    $queuedMs: Float
    $startedAt: String
    $feedMeta: FeedMetadataInput
  ) {
    logEvent(
      id: $id
      babyId: $babyId
      queuedMs: $queuedMs
      type: feed
      startedAt: $startedAt
      feedMeta: $feedMeta
    ) {
      id createdAt startedAt endedAt metadata
    }
  }
`;

const UPDATE_EVENT = `
  mutation UpdateEvent($id: String!, $endedAt: String) {
    updateEvent(id: $id, endedAt: $endedAt) { id }
  }
`;

const DELETE_EVENT = `
  mutation DeleteEvent($id: String!) { deleteEvent(id: $id) }
`;

interface Family {
  babyId: string;
  householdId: string;
  parent: string;
  partner: string;
}

describe.skipIf(!databaseUrl)("event mutations", () => {
  let post: (body: string, user: string) => Promise<Response> | Response;
  const families: Family[] = [];
  let home: Family;
  let neighbours: Family;

  const createFamily = async (tag: string): Promise<Family> => {
    const [household] = await db
      .insert(households)
      .values({ inviteCode: `test-${tag}` })
      .returning();
    const [parent, partner] = await db
      .insert(users)
      .values([
        { email: `parent-${tag}@bubsie.test`, householdId: household.id },
        { email: `partner-${tag}@bubsie.test`, householdId: household.id },
      ])
      .returning();
    const [baby] = await db
      .insert(babies)
      .values({
        birthDate: "2026-10-01",
        householdId: household.id,
        name: "Test",
      })
      .returning();
    const family = {
      babyId: baby.id,
      householdId: household.id,
      parent: parent.id,
      partner: partner.id,
    };
    families.push(family);
    return family;
  };

  beforeAll(async () => {
    process.env.SKIP_MIGRATIONS = "1";
    process.env.BUBSIE_API_DATABASE_URL ??= databaseUrl;
    process.env.BUBSIE_API_JWT_SECRET ??= "test-secret-test-secret";
    process.env.BUBSIE_API_WEB_URL ??= "http://localhost:3000";
    process.env.BUBSIE_API_SMTP_HOST ??= "localhost";
    process.env.BUBSIE_API_SMTP_FROM ??= "test@bubsie.test";
    // The server's own Yoga setup, with the session taken from a test header.
    const { createApiYoga } = await import("../yoga");
    const yoga = createApiYoga(({ request }) => {
      const sub = request.headers.get("x-user");
      return Promise.resolve({
        currentUser: sub
          ? {
              caregiver: !sub.startsWith("station-"),
              email: "",
              sub: sub.replace("station-", ""),
            }
          : null,
        db,
      });
    });
    post = (body, user) =>
      yoga.fetch("http://test/graphql", {
        body,
        headers: { "Content-Type": "application/json", "x-user": user },
        method: "POST",
      });

    const tag = randomUUID().slice(0, 8);
    home = await createFamily(`${tag}-home`);
    neighbours = await createFamily(`${tag}-next-door`);
  });

  afterAll(async () => {
    for (const family of families) {
      await db
        .delete(measurements)
        .where(eq(measurements.babyId, family.babyId));
      await db.delete(events).where(eq(events.babyId, family.babyId));
      await db.delete(babies).where(eq(babies.id, family.babyId));
      await db
        .delete(users)
        .where(inArray(users.id, [family.parent, family.partner]));
      await db.delete(households).where(eq(households.id, family.householdId));
    }
  });

  const errorsOf = async (
    source: string,
    variables: Record<string, unknown>,
    user: string | null = home.parent
  ) => {
    const response = await post(
      JSON.stringify({ query: source, variables }),
      user ?? ""
    );
    const result = (await response.json()) as {
      errors?: { message: string; extensions?: { code?: string } }[];
    };
    return { errors: result.errors ?? [], status: response.status };
  };

  const run = async (
    source: string,
    variables: Record<string, unknown>,
    user = home.parent
  ) => {
    const response = await post(
      JSON.stringify({ query: source, variables }),
      user
    );
    const result = (await response.json()) as {
      data?: Record<string, unknown>;
      errors?: { message: string }[];
    };
    if (result.errors) throw new Error(result.errors[0].message);
    return result.data as Record<string, unknown>;
  };

  const logFeed = ({
    babyId = home.babyId,
    id,
    side = "left",
    user = home.parent,
  }: {
    babyId?: string;
    id?: string;
    side?: string;
    user?: string;
  }) =>
    run(
      LOG_EVENT,
      {
        babyId,
        feedMeta: { method: "breast", side },
        id,
        startedAt: "2026-11-21T03:00:00.123Z",
      },
      user
    ).then(
      (data) =>
        data.logEvent as {
          endedAt: string | null;
          id: string;
          metadata: string;
        }
    );

  const rowsWithId = (id: string) =>
    db.select().from(events).where(eq(events.id, id));

  it("keeps older timers visible without widening the recent history page", async () => {
    const { babyId, parent, partner } = await createFamily(randomUUID());
    const entry = (minute: number, type: string, metadata = {}) => ({
      babyId,
      id: randomUUID(),
      loggedById: parent,
      metadata,
      startedAt: new Date(Date.UTC(2026, 10, 21, 0, minute)),
      type,
    });
    const sleep = entry(1, "sleep");
    const pump = entry(2, "pump");
    const feed = entry(3, "feed", { method: "breast" });
    const timers = [feed, pump, sleep];
    const page = [
      entry(110, "feed", { method: "bottle" }),
      ...Array.from({ length: 99 }, (_, i) => ({
        ...entry(109 - i, "sleep"),
        endedAt: new Date(Date.UTC(2026, 10, 21, 0, 110 - i)),
      })),
    ];
    await db
      .insert(events)
      .values([
        ...timers,
        entry(4, "feed", { method: "solid" }),
        entry(5, "diaper"),
        entry(6, "note"),
        ...page,
      ]);
    const query = `query Recent($babyId: String!) {
      recent: recentEvents(babyId: $babyId, limit: 100) { id }
      visible: recentEvents(babyId: $babyId, limit: 100, includeRunning: true) { id }
      sleep: recentEvents(babyId: $babyId, type: "sleep", limit: 1, includeRunning: true) { id }
    }`;
    await expect(run(query, { babyId }, partner)).resolves.toStrictEqual({
      recent: eventIds(page),
      sleep: eventIds([page[1], sleep]),
      visible: eventIds([...page, ...timers]),
    });
    const nextDay = `query NextDay($babyId: String!) {
      eventsOverlappingRange(babyId: $babyId, rangeStart: "2026-11-22T00:00:00Z", rangeEnd: "2026-11-23T00:00:00Z") { id }
    }`;
    await expect(run(nextDay, { babyId }, partner)).resolves.toStrictEqual({
      eventsOverlappingRange: eventIds([sleep, pump, feed, page[0]]),
    });
    const hidden = { recent: [], sleep: [], visible: [] };
    await expect(
      run(query, { babyId }, neighbours.parent)
    ).resolves.toStrictEqual(hidden);
    await db
      .update(babies)
      .set({ archivedAt: new Date() })
      .where(eq(babies.id, babyId));
    await expect(run(query, { babyId }, parent)).resolves.toStrictEqual(hidden);
  });

  it("dates a quick log from the server clock minus its time offline", async () => {
    const queuedMs = 4 * 60 * 60 * 1000;
    const variables = {
      babyId: home.babyId,
      feedMeta: { method: "breast", side: "left" },
      id: randomUUID(),
      queuedMs,
    };
    const earliest = Date.now() - queuedMs;
    const first = await run(LOG_EVENT, variables);
    const latest = Date.now() - queuedMs;
    const [row] = await rowsWithId(variables.id);
    expect(row.createdAt.getTime()).toBeGreaterThanOrEqual(earliest);
    expect(row.createdAt.getTime()).toBeLessThanOrEqual(latest);
    expect(row.startedAt).toStrictEqual(row.createdAt);
    await expect(
      run(LOG_EVENT, { ...variables, queuedMs: 0 })
    ).resolves.toStrictEqual(first);
  });

  it("keeps an explicit feed time separate from when it was logged", async () => {
    const startedAt = "2025-01-01T01:00:00.000Z";
    const variables = {
      babyId: home.babyId,
      feedMeta: { method: "breast", side: "left" },
      id: randomUUID(),
      queuedMs: 0,
      startedAt,
    };
    await expect(run(LOG_EVENT, variables)).resolves.toMatchObject({
      logEvent: { startedAt },
    });
    const { errors } = await errorsOf(LOG_EVENT, {
      ...variables,
      queuedMs: -1,
    });
    expect(errors).toHaveLength(1);
  });

  it("stores a create under the id the client chose", async () => {
    const id = randomUUID();
    await expect(logFeed({ id })).resolves.toMatchObject({ id });
    await expect(rowsWithId(id)).resolves.toHaveLength(1);
  });

  it("returns the stored event when a create is resent after someone edited it", async () => {
    const id = randomUUID();
    await logFeed({ id });
    const endedAt = "2026-11-21T03:20:00.000Z";
    await run(UPDATE_EVENT, { endedAt, id }, home.partner);

    const resent = await logFeed({ id });
    expect(resent.id).toBe(id);
    expect(Date.parse(resent.endedAt ?? "")).toBe(Date.parse(endedAt));
    await expect(rowsWithId(id)).resolves.toHaveLength(1);
  });

  it("stores one event when two copies of a create race", async () => {
    const id = randomUUID();
    const copies = await Promise.all([logFeed({ id }), logFeed({ id })]);
    expect(copies.map((c) => c.id)).toStrictEqual([id, id]);
    await expect(rowsWithId(id)).resolves.toHaveLength(1);
  });

  it("keeps two separate creates with the same details apart", async () => {
    const first = await logFeed({ id: randomUUID() });
    const second = await logFeed({ id: randomUUID() });
    expect(second.id).not.toBe(first.id);
  });

  it("still stores a create from a client that sends no id", async () => {
    const a = await logFeed({});
    const b = await logFeed({});
    expect(a.id).not.toBe(b.id);
  });

  it("refuses another household's id without revealing that event", async () => {
    const id = randomUUID();
    await logFeed({ id, side: "right" });
    const attempt = logFeed({
      babyId: neighbours.babyId,
      id,
      user: neighbours.parent,
    });
    await expect(attempt).rejects.toThrow("Event could not be saved");
    const [row] = await rowsWithId(id);
    expect(row.babyId).toBe(home.babyId);
  });

  it("refuses an id logged by someone else, even in the same household", async () => {
    const id = randomUUID();
    await logFeed({ id });
    await expect(logFeed({ id, user: home.partner })).rejects.toThrow(
      "Event could not be saved"
    );
  });

  it("refuses an id that is not a UUID", async () => {
    await expect(logFeed({ id: "local-123" })).rejects.toThrow(
      "Event id must be a UUID"
    );
  });

  it("treats deleting an event that is already gone as done", async () => {
    const { id } = await logFeed({ id: randomUUID() });
    await run(DELETE_EVENT, { id });
    await expect(run(DELETE_EVENT, { id })).resolves.toStrictEqual({
      deleteEvent: true,
    });
  });

  const create = `mutation($id:String!, $babyId:String!, $operationId:ID!, $queuedMs:Float){
    logEvent(id:$id,babyId:$babyId,operationId:$operationId,queuedMs:$queuedMs,type:sleep){id version createdAt endedAt}
  }`;
  const edit = `mutation($id:String!, $operationId:ID!, $expectedVersion:Int, $predecessorId:ID, $endedAt:String){
    updateEvent(id:$id,operationId:$operationId,expectedVersion:$expectedVersion,predecessorId:$predecessorId,endedAt:$endedAt){id version endedAt}
  }`;
  const remove = `mutation($id:String!, $operationId:ID!, $expectedVersion:Int){
    deleteEvent(id:$id,operationId:$operationId,expectedVersion:$expectedVersion)
  }`;
  const end = "2026-12-30T10:00:00.000Z";

  it("ends a delayed timer at the first removal, even after two restorations", async () => {
    const { babyId, parent, partner } = await createFamily(randomUUID());
    const change =
      'mutation($id:String!, $archived:Boolean!){setBabyArchived(id:$id,name:"Test",confirmedName:"Test",archived:$archived)}';
    const toggle = (archived: boolean) =>
      run(change, { id: babyId, archived }, partner);
    await toggle(true);
    const [removed] = await db
      .select()
      .from(babies)
      .where(eq(babies.id, babyId));
    const stopped = removed.archivedAt?.toISOString();
    expect(stopped).toBeTruthy();
    await toggle(false);
    await toggle(true);
    await toggle(false);

    const delayed = { babyId, id: randomUUID(), operationId: randomUUID() };
    const receipt = await run(
      create,
      { ...delayed, queuedMs: 86_400_000 },
      parent
    );
    expect(receipt.logEvent).toMatchObject({ endedAt: stopped });
    await expect(run(create, delayed, parent)).resolves.toStrictEqual(receipt);
    const [stored] = await rowsWithId(delayed.id);
    expect(stored.endedAt?.toISOString()).toBe(stopped);

    // Older browsers supply a start time but no operation id or queue age.
    const legacy = await run(
      LOG_EVENT,
      {
        babyId,
        feedMeta: { method: "breast", side: "left" },
        startedAt: new Date(Date.now() - 86_400_000).toISOString(),
      },
      parent
    );
    expect(legacy.logEvent).toMatchObject({ endedAt: stopped });
    const fresh = await run(
      create,
      { ...delayed, id: randomUUID(), operationId: randomUUID() },
      parent
    );
    expect(fresh.logEvent).toMatchObject({ endedAt: null });
  });

  it("preserves completed offline entries and never gives a delayed timer a negative duration", async () => {
    const { babyId, parent, partner } = await createFamily(randomUUID());
    const change =
      'mutation($id:String!, $archived:Boolean!){setBabyArchived(id:$id,name:"Test",confirmedName:"Test",archived:$archived)}';
    await run(change, { id: babyId, archived: true }, partner);
    await run(change, { id: babyId, archived: false }, partner);
    const log = `mutation($babyId:String!, $startedAt:String!, $endedAt:String){
      logEvent(babyId:$babyId,type:sleep,startedAt:$startedAt,endedAt:$endedAt,queuedMs:3600000){startedAt endedAt}
    }`;
    const startedAt = new Date(Date.now() - 3_600_000).toISOString();
    const endedAt = new Date(Date.now() - 1_800_000).toISOString();
    await expect(
      run(log, { babyId, startedAt, endedAt }, parent)
    ).resolves.toStrictEqual({
      logEvent: { startedAt, endedAt },
    });
    const ahead = new Date(Date.now() + 60_000).toISOString();
    await expect(
      run(log, { babyId, startedAt: ahead }, parent)
    ).resolves.toStrictEqual({
      logEvent: { startedAt: ahead, endedAt: ahead },
    });
  });

  it("serializes simultaneous duplicates and replays immutable results after deletion", async () => {
    const id = randomUUID();
    const start = { babyId: home.babyId, id, operationId: randomUUID() };
    const [first, second] = await Promise.all([
      run(create, start),
      run(create, start),
    ]);
    expect(first).toStrictEqual(second);
    expect(first.logEvent).toMatchObject({ id, version: 1 });
    const stop = {
      id,
      endedAt: end,
      operationId: randomUUID(),
      expectedVersion: 1,
      predecessorId: start.operationId,
    };
    const [a, b] = await Promise.all([run(edit, stop), run(edit, stop)]);
    expect(a).toStrictEqual(b);
    expect(a.updateEvent).toMatchObject({ endedAt: end, version: 2 });
    await expect(run(edit, { ...stop, endedAt: null })).rejects.toThrow(
      "SYNC_CONFLICT"
    );
    await expect(run(edit, stop, home.partner)).rejects.toThrow(
      "SYNC_CONFLICT"
    );
    const deletion = { id, operationId: randomUUID(), expectedVersion: 2 };
    await run(remove, deletion);
    await expect(run(remove, deletion)).resolves.toStrictEqual({
      deleteEvent: true,
    });
    await expect(
      run(create, { ...start, queuedMs: 500 })
    ).resolves.toStrictEqual(first);
    await expect(run(edit, stop)).resolves.toStrictEqual(a);
    await expect(logFeed({ id })).rejects.toThrow("SYNC_CONFLICT");
    await expect(
      run(create, { ...start, operationId: randomUUID() })
    ).rejects.toThrow("SYNC_CONFLICT");
    await expect(
      db.select().from(events).where(eq(events.id, id))
    ).resolves.toHaveLength(0);
  });

  it("allows one caregiver to win a revision and counts legacy writes", async () => {
    const id = randomUUID();
    await logFeed({ id });
    const change = {
      id,
      endedAt: end,
      expectedVersion: 1,
      operationId: randomUUID(),
    };
    const results = await Promise.all([
      errorsOf(edit, change),
      errorsOf(edit, { ...change, operationId: randomUUID() }, home.partner),
    ]);
    expect(results.flatMap((result) => result.errors)).toMatchObject([
      { message: expect.stringContaining("SYNC_CONFLICT") },
    ]);
    await run(UPDATE_EVENT, { id, endedAt: end });
    const [row] = await db.select().from(events).where(eq(events.id, id));
    expect(row.version).toBe(3);
    await expect(
      run(remove, { id, expectedVersion: 2, operationId: randomUUID() })
    ).rejects.toThrow("SYNC_CONFLICT");
    await expect(
      run(edit, { id, operationId: randomUUID(), endedAt: end })
    ).rejects.toThrow("SYNC_CONFLICT");
  });

  it("keeps early conflicts terminal even after creation or a missing dependency arrives", async () => {
    const id = randomUUID();
    const start = { babyId: home.babyId, id, operationId: randomUUID() };
    const change = {
      id,
      endedAt: end,
      expectedVersion: 1,
      operationId: randomUUID(),
      predecessorId: start.operationId,
    };
    await expect(run(edit, change)).rejects.toThrow("SYNC_CONFLICT");
    await run(create, start);
    await expect(run(edit, change)).rejects.toThrow("SYNC_CONFLICT");
    await expect(
      run(edit, {
        ...change,
        operationId: randomUUID(),
        predecessorId: randomUUID(),
      })
    ).rejects.toThrow("SYNC_CONFLICT");
    await expect(
      run(edit, { ...change, operationId: randomUUID() }, home.partner)
    ).rejects.toThrow("SYNC_CONFLICT");
    await expect(
      run(edit, { ...change, operationId: randomUUID() }, neighbours.parent)
    ).rejects.toThrow("SYNC_REMOVED");
  });

  it("waits for a concurrent child change and checks the committed archive state", async () => {
    const start = {
      babyId: home.babyId,
      id: randomUUID(),
      operationId: randomUUID(),
    };
    let result: ReturnType<typeof errorsOf> | undefined;
    const archived = await db.transaction(async (tx) => {
      const [child] = await tx.execute(
        sql`select to_jsonb(babies) ? 'archived_at' as supported from babies where id=${home.babyId} for update`
      );
      if (child.supported)
        await tx.execute(
          sql`update babies set archived_at=now() where id=${home.babyId}`
        );
      result = errorsOf(create, start);
      for (let attempt = 0; attempt < 100; attempt += 1) {
        const [row] = await tx.execute(
          sql`select exists(select from pg_locks where not granted and pg_backend_pid() = any(pg_blocking_pids(pid))) as waiting`
        );
        if (row.waiting) return child.supported;
        await tx.execute(sql`select pg_sleep(0.01)`);
      }
      throw new Error("write did not wait for child lock");
    });
    const response = await result;
    if (archived)
      await db.execute(
        sql`update babies set archived_at=null where id=${home.babyId}`
      );
    const retry = await errorsOf(create, start);
    const removal = { message: expect.stringContaining("SYNC_REMOVED") };
    const expected = archived ? [removal] : [];
    expect(response?.errors).toMatchObject(expected);
    expect(retry.errors).toMatchObject(expected);
    await expect(
      db.select().from(events).where(eq(events.id, start.id))
    ).resolves.toHaveLength(archived ? 0 : 1);
  });
  describe("how a client can tell a refusal from a failure", () => {
    it("marks a refusal, so the client knows a resend will not help", async () => {
      const { errors } = await errorsOf(LOG_EVENT, {
        babyId: home.babyId,
        feedMeta: { method: "breast", side: "left" },
        id: "local-123",
      });
      expect(errors[0]).toMatchObject({
        extensions: { code: "REFUSED" },
        message: "Event id must be a UUID",
      });
    });

    it("marks a missing session, so the client refreshes it", async () => {
      const { errors } = await errorsOf(
        DELETE_EVENT,
        { id: randomUUID() },
        null
      );
      expect(errors[0]?.extensions?.code).toBe("UNAUTHENTICATED");
    });

    it("marks a malformed request as a refusal", async () => {
      const { errors } = await errorsOf(
        "mutation { logEvent(babyId: 1) { id } }",
        {}
      );
      expect(errors[0]?.extensions?.code).toBe("GRAPHQL_VALIDATION_FAILED");
    });

    it("refuses a refresh token it does not recognise, explicitly", async () => {
      const { errors } = await errorsOf(
        "mutation($t: String!) { refreshToken(refreshToken: $t) { token } }",
        { t: "not-a-real-refresh-token" },
        null
      );
      expect(errors[0]?.extensions?.code).toBe("REFUSED");
    });

    it("hides an unexpected error's details and does not call it a refusal", async () => {
      const { errors } = await errorsOf(DELETE_EVENT, { id: "not-a-uuid" });
      expect(errors[0]?.message).toBe("Unexpected error.");
      expect(errors[0]?.extensions?.code).toBe("INTERNAL_SERVER_ERROR");
    });
  });

  it("archives for both caregivers, stops timers and protects history until restored", async () => {
    const family = await createFamily(randomUUID().slice(0, 8));
    const { babyId: id, parent, partner } = family;
    const mutation =
      'mutation($id:String!,$archived:Boolean!,$confirmedName:String){setBabyArchived(id:$id,name:"Test",archived:$archived,confirmedName:$confirmedName)}';
    const variables = { id, archived: true, confirmedName: "  Test  " };
    for (const confirmedName of [undefined, null, "", "  ", "test", "Other"]) {
      const denied = await errorsOf(
        mutation,
        { ...variables, confirmedName },
        parent
      );
      expect(denied.errors[0]?.extensions?.code).toBe("REFUSED");
    }
    const stale = await errorsOf(
      mutation.replace('name:"Test"', 'name:"Old"'),
      variables,
      parent
    );
    expect(stale.errors[0]?.extensions?.code).toBe("REFUSED");
    const queued = { babyId: id, id: randomUUID(), operationId: randomUUID() };
    const receipt = await run(create, queued, parent);
    const timer = await logFeed({ babyId: id, user: parent });
    const [weight] = await db
      .insert(measurements)
      .values({
        babyId: id,
        loggedById: parent,
        weightG: 3500,
        measuredAt: new Date(),
      })
      .returning();
    for (const user of [null, neighbours.parent, `station-${parent}`]) {
      const denied = await errorsOf(mutation, variables, user);
      expect(denied.errors).toHaveLength(1);
    }
    await Promise.allSettled([
      logFeed({ babyId: id, user: parent }),
      run(mutation, variables, partner),
    ]);
    const list = "query {myBabies{id} archivedBabies{id}}";
    await expect(run(list, {}, parent)).resolves.toStrictEqual({
      myBabies: [],
      archivedBabies: [{ id }],
    });
    for (const query of [
      "mutation($id:String!){updateMeasurement(id:$id,weightG:3800){id}}",
      "mutation($id:String!){deleteMeasurement(id:$id)}",
    ]) {
      const denied = await errorsOf(query, { id: weight.id }, partner);
      expect(denied.errors[0]?.extensions?.code).toBe("REFUSED");
    }
    await expect(run(create, queued, parent)).rejects.toThrow("SYNC_REMOVED");
    const logs = await db.select().from(events).where(eq(events.babyId, id));
    expect(logs.every((e) => e.endedAt !== null)).toBeTruthy();
    for (const query of [UPDATE_EVENT, DELETE_EVENT]) {
      const blocked = await errorsOf(query, { id: timer.id }, parent);
      expect(blocked.errors[0]?.extensions?.code).toBe("REFUSED");
    }
    await expect(logFeed({ babyId: id, user: parent })).rejects.toThrow(
      "Baby not found in household"
    );
    await run(mutation, { id, archived: false }, parent);
    await expect(run(create, queued, parent)).resolves.toStrictEqual(receipt);
    await expect(
      run(
        edit,
        { id: queued.id, operationId: randomUUID(), expectedVersion: 1 },
        parent
      )
    ).rejects.toThrow("SYNC_CONFLICT");
    await expect(run(list, {}, partner)).resolves.toStrictEqual({
      myBabies: [{ id }],
      archivedBabies: [],
    });
    await expect(
      run(
        "query($id:String!){measurements(babyId:$id){weightG}}",
        { id },
        partner
      )
    ).resolves.toStrictEqual({ measurements: [{ weightG: 3500 }] });
    const [restored] = await db
      .select()
      .from(events)
      .where(eq(events.id, timer.id));
    expect(restored.endedAt).toBeTruthy();
  });
});
