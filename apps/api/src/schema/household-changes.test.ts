/// <reference types="vitest/globals" />

import {
  createECDH,
  generateKeyPairSync,
  randomBytes,
  randomUUID,
} from "node:crypto";
import { setTimeout as delay } from "node:timers/promises";

import { babies, db, events, households, timerPush, users } from "@bubsie/db";
import { eq, inArray } from "drizzle-orm";

import { grantActivity } from "../timers/activity-return.js";
import { drain, queueTimerPush } from "../timers/push.js";
import type { createApiYoga as Yoga } from "../yoga.js";

const url = process.env.DATABASE_URL;
const changes = "query($after:String){householdChanges(after:$after)}";
const start = `mutation($baby:String!, $op:ID!, $id:String!){
  logEvent(babyId:$baby,operationId:$op,id:$id,type:sleep){id version paused endedAt}
}`;
const update = `mutation($id:String!, $op:ID!, $version:Int!, $paused:Boolean, $end:String){
  updateEvent(id:$id,operationId:$op,expectedVersion:$version,paused:$paused,endedAt:$end){
    id version paused endedAt
  }
}`;

describe.skipIf(!url)("shared caregiver updates", () => {
  let yoga: ReturnType<typeof Yoga>;
  let first: string;
  let second: string;
  let neighbour: string;
  let secondId: string;
  const homes = [randomUUID(), randomUUID()];
  const children = [randomUUID(), randomUUID()];
  const [baby, other] = children;

  beforeAll(async () => {
    process.env.SKIP_MIGRATIONS = "1";
    process.env.BUBSIE_API_DATABASE_URL = url;
    process.env.BUBSIE_API_JWT_SECRET = randomUUID();
    process.env.BUBSIE_API_WEB_URL = "http://localhost:3000";
    process.env.BUBSIE_API_SMTP_HOST = "localhost";
    process.env.BUBSIE_API_SMTP_FROM = "test@bubsie.test";
    process.env.BUBSIE_API_APNS_RELAY_TOKEN = randomBytes(32).toString("hex");
    process.env.BUBSIE_API_FCM_APP_ID = "1:123456789:android:0123456789abcdef";
    process.env.BUBSIE_API_FCM_API_KEY = `AIza${"a".repeat(35)}`;
    const { privateKey } = generateKeyPairSync("rsa", { modulusLength: 2048 });
    process.env.BUBSIE_API_FCM_SERVICE_ACCOUNT = JSON.stringify({
      type: "service_account",
      client_email: "test@example.test",
      project_id: "demo-bubsie",
      private_key: privateKey.export({ type: "pkcs8", format: "pem" }),
    });
    const { createApiYoga } = await import("../yoga.js");
    const { createContext } = await import("../context.js");
    const { signToken } = await import("../auth/jwt.js");
    yoga = createApiYoga(createContext);
    await db
      .insert(households)
      .values(homes.map((id) => ({ id, inviteCode: randomUUID() })));
    const caregivers = await db
      .insert(users)
      .values(
        [homes[0], homes[0], homes[1]].map((householdId) => ({
          email: `${randomUUID()}@example.test`,
          householdId,
        }))
      )
      .returning();
    secondId = caregivers[1].id;
    [first, second, neighbour] = await Promise.all(
      caregivers.map(({ id, email }) => signToken(id, email))
    );
    await db.insert(babies).values(
      children.map((id, index) => ({
        birthDate: "2026-01-01",
        householdId: homes[index],
        id,
        name: "Sample",
      }))
    );
  });

  afterAll(async () => {
    await db.delete(events).where(inArray(events.babyId, children));
    await db.delete(babies).where(inArray(babies.id, children));
    await db.delete(users).where(eq(users.id, secondId));
    await db.delete(users).where(inArray(users.householdId, homes));
    await db.delete(households).where(inArray(households.id, homes));
  });

  const request = async (
    token: string,
    query: string,
    variables: Record<string, unknown> = {}
  ) => {
    const response = await yoga.fetch("http://localhost/graphql", {
      body: JSON.stringify({ query, variables }),
      headers: {
        Authorization: `Bearer ${token}`,
        "Content-Type": "application/json",
      },
      method: "POST",
    });
    const result = await response.json();
    if (result.errors) throw new Error(result.errors[0].message);
    return result.data;
  };

  it("wakes the other caregiver on commit, ignores neighbouring and rolled-back changes and catches up after a gap", async () => {
    await expect(request("invalid", changes)).rejects.toThrow(
      "Not authenticated"
    );
    const { householdChanges: after } = await request(second, changes);
    expect(after).toMatch(/^[0-9a-f-]{36}$/);
    const waiting = request(second, changes, { after });
    await request(neighbour, start, {
      baby: other,
      op: randomUUID(),
      id: randomUUID(),
    });
    await expect(
      db.transaction(async (tx) => {
        await tx
          .update(babies)
          .set({ name: "Rolled back" })
          .where(eq(babies.id, baby));
        throw new Error("abort");
      })
    ).rejects.toThrow("abort");
    await expect(Promise.race([waiting, delay(125, "waiting")])).resolves.toBe(
      "waiting"
    );
    await expect(request(first, changes)).resolves.toStrictEqual({
      householdChanges: after,
    });

    const id = randomUUID();
    const op = randomUUID();
    await request(first, start, { baby, id, op });
    const next = await waiting;
    expect(next).toStrictEqual({ householdChanges: expect.any(String) });
    expect(next.householdChanges).not.toBe(after);
    await request(first, start, { baby, id, op });
    await expect(request(second, changes)).resolves.toStrictEqual(next);
    const stopped = request(first, changes, { after: next.householdChanges });
    const end = new Date().toISOString();
    await request(second, update, { id, op: randomUUID(), version: 1, end });
    const finished = await stopped;
    expect(finished).not.toStrictEqual(next);
    await expect(request(second, changes, { after })).resolves.toStrictEqual(
      finished
    );
    await expect(
      request(
        first,
        "query($baby:String!){recentEvents(babyId:$baby){id endedAt version}}",
        { baby }
      )
    ).resolves.toStrictEqual({
      recentEvents: [{ id, endedAt: end, version: 2 }],
    });
  });

  it("serializes competing starts, shares pauses by opt-in and preserves elapsed time on finish", async () => {
    const one = { baby, id: randomUUID(), op: randomUUID() };
    const two = { baby, id: randomUUID(), op: randomUUID() };
    const results = await Promise.allSettled([
      request(first, start, one),
      request(second, start, two),
    ]);
    expect(results.filter((x) => x.status === "fulfilled")).toHaveLength(1);
    const [actor, lost, id] =
      results[0].status === "fulfilled"
        ? ([second, two, one.id] as const)
        : ([first, one, two.id] as const);
    const end = new Date().toISOString();
    const pause = { id, op: randomUUID(), version: 1, paused: true, end };
    const result = await request(actor, update, pause);
    expect(result.updateEvent).toStrictEqual({
      id,
      version: 2,
      paused: true,
      endedAt: end,
    });
    const read = `query($baby:String!){
      original: recentEvents(babyId:$baby,limit:0,includeRunning:true){id}
      allTimers: recentEvents(babyId:$baby,limit:0,includeRunning:true,includePaused:true){id paused}
    }`;
    await expect(request(first, read, { baby })).resolves.toStrictEqual({
      original: [],
      allTimers: [{ id, paused: true }],
    });
    for (const mutation of [
      'updateEvent(id:$id,endedAt:"2030-01-01T12:00:00Z"){id}',
      "deleteEvent(id:$id)",
    ]) {
      await expect(
        request(first, `mutation($id:String!){${mutation}}`, { id })
      ).rejects.toThrow("SYNC_CONFLICT");
    }
    await expect(
      request(first, start.replace("type:", "sharedPauses:true,type:"), {
        baby,
        id: randomUUID(),
        op: randomUUID(),
      })
    ).rejects.toThrow("SYNC_CONFLICT");
    await expect(
      request(second, update, { ...pause, op: randomUUID() })
    ).rejects.toThrow("SYNC_CONFLICT");
    await expect(
      request(first, update, {
        id,
        op: randomUUID(),
        version: 2,
        paused: false,
      })
    ).resolves.toMatchObject({
      updateEvent: { id, version: 3, endedAt: end, paused: false },
    });
    await expect(request(actor, update, pause)).resolves.toStrictEqual(result);
    await expect(
      request(
        actor,
        update.replace("id version", "id version superseded"),
        pause
      )
    ).resolves.toMatchObject({ updateEvent: { version: 2, superseded: true } });
    await expect(request(actor, start, lost)).rejects.toThrow("SYNC_CONFLICT");
    await expect(request(second, read, { baby })).resolves.toStrictEqual({
      original: [],
      allTimers: [],
    });
  });

  const pauseNap = async () => {
    const id = randomUUID();
    await request(first, start, { baby, id, op: randomUUID() });
    const end = new Date().toISOString();
    const pause = { id, op: randomUUID(), version: 1, paused: true, end };
    await request(first, update, pause);
    return { id, version: 3, paused: false, endedAt: end };
  };
  const discard = (id: string) =>
    request(second, "mutation($id:String!){deleteEvent(id:$id)}", { id });

  it.each([
    ["a released app", start],
    [
      "a client without operation IDs",
      "mutation($baby:String!,$id:String!){logEvent(babyId:$baby,id:$id,type:sleep){id}}",
    ],
  ])("lets %s start a timer by finishing a shared pause", async (_, query) => {
    const finished = await pauseNap();
    const id = randomUUID();
    await request(second, query, { baby, id, op: randomUUID() });
    const { recentEvents } = await request(
      first,
      `query($baby:String!){recentEvents(babyId:$baby,limit:50,includeRunning:true,includePaused:true){
        id version paused endedAt
      }}`,
      { baby }
    );
    expect(recentEvents).toStrictEqual(
      expect.arrayContaining([
        finished,
        { id, version: 1, paused: false, endedAt: null },
      ])
    );
    const resume = { id: finished.id, op: randomUUID(), version: 2 };
    await expect(
      request(first, update, { ...resume, paused: false })
    ).rejects.toThrow("SYNC_CONFLICT");
    await Promise.all([finished.id, id].map(discard));
  });

  it("recognizes a start resent after the app learned about shared pauses", async () => {
    const command = { baby, id: randomUUID(), op: randomUUID() };
    const started = await request(second, start, command);
    const updated = start.replace("type:", "sharedPauses:true,type:");
    await expect(request(second, updated, command)).resolves.toStrictEqual(
      started
    );
    const another = { baby, id: randomUUID(), op: randomUUID() };
    await expect(request(first, start, another)).rejects.toThrow(
      "SYNC_CONFLICT"
    );
    await discard(command.id);
  });

  it("flags old receipts without recreating a discarded interval", async () => {
    const command = { baby, id: randomUUID(), op: randomUUID() };
    const receipt = start.replace("id version", "id version superseded");
    await expect(request(first, receipt, command)).resolves.toMatchObject({
      logEvent: { version: 1, superseded: false },
    });
    await request(second, "mutation($id:String!){deleteEvent(id:$id)}", {
      id: command.id,
    });
    await expect(request(first, receipt, command)).resolves.toMatchObject({
      logEvent: { version: 1, superseded: true },
    });
    await expect(
      request(
        first,
        "query($baby:String!){recentEvents(babyId:$baby,limit:0,includeRunning:true){id}}",
        { baby }
      )
    ).resolves.toStrictEqual({ recentEvents: [] });
  });

  const registerPush = `mutation($installation:String!,$household:String,$topic:String,$apple:String,$appId:String,$fid:String){
      setTimerPush(installation:$installation,household:$household,topic:$topic,apple:$apple,appId:$appId,fid:$fid)
    }`;

  it("authenticates capability discovery and confines registration to the server project and family", async () => {
    const { messaging } = await import("../env.js");
    if (!messaging) throw new Error("Missing test project");
    const delivery =
      "query {timerDelivery {ntfy apple fcm {appId apiKey projectId relay}}}";
    await expect(request("invalid", delivery)).rejects.toThrow(
      "Not authenticated"
    );
    await expect(request(second, delivery)).resolves.toMatchObject({
      timerDelivery: { apple: "relay", fcm: messaging.project },
    });
    const phone = {
      installation: randomUUID(),
      household: homes[0],
      appId: messaging.project.appId,
      fid: randomBytes(16).toString("base64url"),
      topic: randomUUID(),
    };
    const send = vi.spyOn(messaging, "send").mockResolvedValue("sent");
    const id = randomUUID();
    try {
      await expect(
        request(second, registerPush, { ...phone, appId: "other" })
      ).rejects.toThrow("project unavailable");
      await expect(request(neighbour, registerPush, phone)).rejects.toThrow(
        "Household changed"
      );
      await request(second, registerPush, phone);
      await request(first, start, { baby, id, op: randomUUID() });
      await expect(drain()).resolves.toBe(1);
      expect(send).toHaveBeenCalledWith(phone.fid, phone.topic);
      send.mockResolvedValue("expired");
      await request(first, update, {
        id,
        op: randomUUID(),
        version: 1,
        end: new Date().toISOString(),
      });
      await expect(drain()).resolves.toBe(1);
      expect(send).toHaveBeenCalledTimes(2);
      await expect(
        db.select().from(timerPush).where(eq(timerPush.id, phone.installation))
      ).resolves.toHaveLength(0);
    } finally {
      send.mockRestore();
      await request(second, registerPush, { installation: phone.installation });
      await discard(id);
    }
  });

  const returnActivityToken = async (
    phone: { topic: string; installation: string },
    id: string,
    token: string
  ) => {
    const mutation = `mutation($installation:String!,$id:String!,$token:String!,$proof:String!,$until:Int!) {
          returnTimerActivityToken(installation:$installation,id:$id,token:$token,proof:$proof,until:$until)
        }`;
    const variables = {
      ...grantActivity(phone.topic, id),
      installation: phone.installation,
      id,
      token,
    };
    for (const wrong of [
      { id: randomUUID() },
      { until: 1 },
      { installation: randomUUID() },
      { proof: "a".repeat(43) },
    ]) {
      await expect(
        request("invalid", mutation, { ...variables, ...wrong })
      ).resolves.toStrictEqual({ returnTimerActivityToken: false });
    }
    await expect(
      request("invalid", mutation, variables)
    ).resolves.toStrictEqual({ returnTimerActivityToken: true });
  };

  it.each(["locked", "unlocked"])(
    "ends the right activity when a %s phone returns its token after a stop",
    async (screen) => {
      const { apple } = await import("../env.js");
      if (!apple) throw new Error("Missing test provider");
      const send = vi.spyOn(apple, "send").mockResolvedValue("sent");
      const phone = {
        installation: randomUUID(),
        topic: randomUUID(),
        household: homes[0],
      };
      const settings = {
        key: randomBytes(32).toString("base64"),
        kinds: ["sleep"],
        mode: "relay",
        startToken: randomBytes(64).toString("hex"),
        tokens: [],
      };
      const id = randomUUID();
      try {
        await request(second, registerPush, {
          ...phone,
          apple: JSON.stringify(settings),
        });
        await request(first, start, { baby, id, op: randomUUID() });
        await expect(drain()).resolves.toBe(1);
        expect(send).toHaveBeenCalledWith({
          event: "start",
          token: settings.startToken,
          sealed: expect.any(String),
        });
        await request(first, update, {
          id,
          op: randomUUID(),
          version: 1,
          end: new Date().toISOString(),
        });
        await drain();
        expect(send.mock.calls).toHaveLength(1);
        const token = randomBytes(64).toString("hex");
        await (screen === "locked"
          ? returnActivityToken(phone, id, token)
          : request(second, registerPush, {
              ...phone,
              apple: JSON.stringify({ ...settings, tokens: [{ id, token }] }),
            }));
        await expect(drain()).resolves.toBe(1);
        expect(send).toHaveBeenLastCalledWith({
          event: "end",
          token,
          sealed: expect.any(String),
        });
        expect(JSON.stringify(send.mock.calls)).not.toContain(id);
        const [after] = await db
          .select({ apple: timerPush.apple })
          .from(timerPush)
          .where(eq(timerPush.id, phone.installation));
        expect(after.apple?.tokens).toStrictEqual([]);
        await db.transaction((tx) =>
          queueTimerPush(tx, homes[0], randomUUID(), id)
        );
        await drain();
        expect(send.mock.calls).toHaveLength(2);
      } finally {
        send.mockRestore();
        await request(second, registerPush, {
          installation: phone.installation,
        });
        await discard(id);
      }
    }
  );

  it("coalesces partner wakes and keeps a stop committed during delivery", async () => {
    vi.stubEnv("BUBSIE_TIMER_RELAY", "1");
    const register = `mutation($installation:String!,$household:String,$auth:String,$publicKey:String,$topic:String){
      setTimerPush(installation:$installation,household:$household,auth:$auth,publicKey:$publicKey,topic:$topic)
    }`;
    const device = (household: string) => ({
      installation: randomUUID(),
      household,
      auth: randomBytes(16).toString("base64url"),
      publicKey: createECDH("prime256v1").generateKeys().toString("base64url"),
      topic: `up${randomBytes(6).toString("hex")}`,
    });
    const phone = device(homes[0]);
    const sender = device(homes[0]);
    const otherPhone = device(homes[1]);
    const pending = async () => {
      const [row] = await db
        .select()
        .from(timerPush)
        .where(eq(timerPush.id, phone.installation));
      return row?.pending;
    };
    const signOff = (token: string, installation: string) =>
      request(token, register, { installation });
    try {
      await expect(request("invalid", register, phone)).rejects.toThrow(
        "Not authenticated"
      );
      await expect(request(neighbour, register, phone)).rejects.toThrow(
        "Household changed"
      );
      await expect(
        request(second, register, {
          ...phone,
          topic: "https://other.example/upAbcd12345678",
        })
      ).rejects.toThrow("Invalid timer subscription");
      await request(second, register, phone);
      await request(second, register, phone);
      await request(first, register, sender);
      await request(neighbour, register, otherPhone);
      await signOff(first, phone.installation);
      await expect(pending()).resolves.toBeNull();
      await expect(
        db.transaction(async (tx) => {
          await queueTimerPush(tx, homes[0], randomUUID());
          throw new Error("rollback");
        })
      ).rejects.toThrow("rollback");
      await expect(pending()).resolves.toBeNull();
      const cmd = { id: randomUUID(), baby, op: randomUUID() };
      await request(first, start, cmd);
      const wake = await pending();
      expect(wake).toBeTruthy();
      await request(first, start, cmd);
      await expect(pending()).resolves.toBe(wake);
      const seen: string[] = [];
      const count = await drain(async (sub) => {
        seen.push(sub.id);
        await request(first, update, {
          id: cmd.id,
          op: randomUUID(),
          end: new Date().toISOString(),
          version: 1,
        });
      });
      expect(count).toBe(1);
      expect(seen).toStrictEqual([phone.installation]);
      await expect(pending()).resolves.toBeTruthy();
      await expect(pending()).resolves.not.toBe(wake);
      await drain((sub) => {
        seen.push(sub.id);
        return Promise.resolve();
      });
      expect(seen).toStrictEqual([phone.installation, phone.installation]);
      await expect(pending()).resolves.toBeNull();
      await signOff(second, phone.installation);
      await expect(pending()).resolves.toBeUndefined();
    } finally {
      vi.unstubAllEnvs();
      await db.delete(timerPush).where(inArray(timerPush.householdId, homes));
    }
  });

  it("rechecks membership before delivering a revision and after reconnect", async () => {
    const { householdChanges: after } = await request(second, changes);
    const waiting = request(second, changes, { after });
    await expect(Promise.race([waiting, delay(100, "waiting")])).resolves.toBe(
      "waiting"
    );
    await db
      .update(users)
      .set({ householdId: null })
      .where(eq(users.id, secondId));
    await expect(waiting).resolves.toStrictEqual({ householdChanges: null });
    await expect(request(second, changes, { after })).resolves.toStrictEqual({
      householdChanges: null,
    });
    await expect(
      request(second, "query($baby:String!){recentEvents(babyId:$baby){id}}", {
        baby,
      })
    ).resolves.toStrictEqual({ recentEvents: [] });
  });
});
