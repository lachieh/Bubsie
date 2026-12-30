import { randomUUID } from "node:crypto";

import { babies, db, events, households, magicLinks, users } from "@bubsie/db";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { InMemoryTransport } from "@modelcontextprotocol/sdk/inMemory.js";
import { eq, inArray } from "drizzle-orm";

import type { createApiYoga as yogaFactory } from "../../api/src/yoga.js";
import { graphql } from "../src/graphql.js";
import { stdioTools } from "../src/server.js";
import { fixture, listen, result, jsonResponse } from "./fixture.js";
import type { Tokens } from "./fixture.js";

const email = vi.hoisted(() => vi.fn());
vi.mock(import("../../api/src/email/send.js"), () => ({
  sendMcpLoginEmail: email,
}));
const databaseUrl = process.env.DATABASE_URL;

// The MCP service and the production Yoga context communicate over loopback.
// Only email delivery is replaced. Each test login consumes a real magic link.
describe.runIf(databaseUrl)("bubsie GraphQL and PostgreSQL", () => {
  let api: Awaited<ReturnType<typeof listen>>;
  let service: Awaited<ReturnType<typeof fixture>>;
  let yoga: ReturnType<typeof yogaFactory>;
  const families: string[] = [];
  const addresses: string[] = [];
  const family = async () => {
    const address = `${randomUUID()}@example.test`;
    addresses.push(address);
    const [household] = await db
      .insert(households)
      .values({ inviteCode: randomUUID() })
      .returning();
    families.push(household.id);
    const [user] = await db
      .insert(users)
      .values({ email: address, householdId: household.id })
      .returning();
    const [child, sibling] = await db
      .insert(babies)
      .values(
        ["Test", "Sibling"].map((name) => ({
          name,
          birthDate: "2026-10-01",
          householdId: household.id,
        }))
      )
      .returning();
    return { address, user, child, sibling };
  };

  beforeAll(async () => {
    api = await listen((req) => yoga.fetch(req, {}));
    service = await fixture(`${api.origin}/graphql`);
    vi.stubEnv("SKIP_MIGRATIONS", "1");
    vi.stubEnv("BUBSIE_API_DATABASE_URL", databaseUrl);
    vi.stubEnv("BUBSIE_API_MCP_ORIGIN", service.origin);
    vi.stubEnv("BUBSIE_API_JWT_SECRET", randomUUID());
    vi.stubEnv("BUBSIE_API_WEB_URL", "https://bubsie.example.test");
    vi.stubEnv("BUBSIE_API_SMTP_HOST", "127.0.0.1");
    vi.stubEnv("BUBSIE_API_SMTP_FROM", "sender@example.test");
    const { createApiYoga } = await import("../../api/src/yoga.js");
    const { createContext } = await import("../../api/src/context.js");
    yoga = createApiYoga(createContext);
  });
  afterAll(async () => {
    await service.close();
    await api.close();
    await db.delete(magicLinks).where(inArray(magicLinks.email, addresses));
    const children = db
      .select({ id: babies.id })
      .from(babies)
      .where(inArray(babies.householdId, families));
    await db.delete(events).where(inArray(events.babyId, children));
    await db.delete(babies).where(inArray(babies.householdId, families));
    await db.delete(users).where(inArray(users.email, addresses));
    await db.delete(households).where(inArray(households.id, families));
    vi.unstubAllEnvs();
  });

  const connect = async (
    home: Awaited<ReturnType<typeof family>>,
    scope: string
  ) => {
    const flow = await service.authorize(scope);
    const response = await service.post("/device/email", {
      email: home.address,
    });
    if (!response.ok)
      throw new Error(`Email request failed ${response.status}`);
    const token = email.mock.calls.find(
      ([address]) => address === home.address
    )?.[1];
    const { ticket } = await flow.review(token);
    const approval = await service.post("/device/decision", {
      ticket,
      decision: "allow",
      baby: home.child.id,
    });
    if (!approval.ok) throw new Error("Failed approval");
    const tokens = (await jsonResponse(await flow.exchange())) as Tokens;
    return tokens.access_token;
  };

  it("sends a login only for this server and a known account, throttling repeats", async () => {
    const home = await family();
    const request = graphql(`${api.origin}/graphql`, undefined, true);
    await expect(
      request(
        `mutation Request($email:String!){requestMcpSignIn(email:$email,origin:"https://wrong.example")}`,
        { email: home.address }
      )
    ).rejects.toThrow("refused");
    await service.post("/device/email", { email: "unknown@example.test" });
    expect(email).not.toHaveBeenCalled();
    await service.post("/device/email", { email: home.address });
    await service.post("/device/email", { email: home.address });
    expect(email.mock.calls).toHaveLength(1);
    const [[, token]] = email.mock.calls;
    const verify = (origin: string, value: string) =>
      request(
        `mutation Verify($origin:String!, $token:String!) {
        verifyMcpSignIn(origin:$origin, token:$token) { user { id } }
      }`,
        { origin, token: value }
      );
    await expect(verify("https://wrong.example", token)).resolves.toMatchObject(
      { verifyMcpSignIn: null }
    );
    await expect(
      request(
        `mutation Verify($token:String!) { verifyMagicLink(token:$token) { token } }`,
        { token }
      )
    ).resolves.toMatchObject({ verifyMagicLink: null });
    const normal = randomUUID();
    await db.insert(magicLinks).values({
      email: home.address,
      token: normal,
      expiresAt: new Date(Date.now() + 60_000),
    });
    await expect(verify(service.origin, normal)).resolves.toMatchObject({
      verifyMcpSignIn: null,
    });
    await expect(verify(service.origin, token)).resolves.toMatchObject({
      verifyMcpSignIn: { user: { id: home.user.id } },
    });
    await expect(verify(service.origin, token)).resolves.toMatchObject({
      verifyMcpSignIn: null,
    });
  });

  const localClient = async () => {
    const address = `${randomUUID()}@example.test`;
    addresses.push(address);
    const [user] = await db
      .insert(users)
      .values({ email: address })
      .returning();
    const { signToken } = await import("../../api/src/auth/jwt.js");
    const jwt = await signToken(user.id, address);
    const server = await stdioTools({
      request: graphql(`${api.origin}/graphql`, jwt, true),
      writable: true,
    });
    const [clientSide, serverSide] = InMemoryTransport.createLinkedPair();
    const client = new Client({ name: "test", version: "1" });
    await server.connect(serverSide);
    await client.connect(clientSide);
    return {
      close: () => client.close(),
      call: async (name: string, args: Record<string, unknown> = {}) => {
        const reply = await client.callTool({ name, arguments: args });
        if (reply.isError) throw new Error("Tool refused");
        const [content] = reply.content as { text: string }[];
        return JSON.parse(content.text);
      },
    };
  };

  it("runs trusted stdio household setup, code mode and versioned edits against the live schema", async () => {
    const owner = await localClient();
    const partner = await localClient();
    try {
      const house = await owner.call("create_household");
      families.push(house.id);
      await expect(
        partner.call("join_household", { inviteCode: house.inviteCode })
      ).resolves.toMatchObject({ id: house.id });
      await expect(partner.call("get_household")).resolves.toMatchObject({
        id: house.id,
      });
      const baby = await owner.call("add_baby", {
        name: "Test",
        birthDate: "2026-01-01",
        birthWeightG: 3500,
      });
      const { result: entry } = await partner.call("execute_code", {
        code: `return (await bubsie.log_event({babyId:"${baby.id}", type:"note", text:"First"})).logEvent;`,
      });
      expect(entry).toMatchObject({ version: 1, babyId: baby.id });
      const updates = {
        id: entry.id,
        expectedVersion: entry.version,
        type: "note",
        text: "Edited",
      };
      await expect(owner.call("update_event", updates)).resolves.toMatchObject({
        version: 2,
      });
      await expect(partner.call("update_event", updates)).rejects.toThrow(
        "refused"
      );
      await expect(
        owner.call("delete_event", { id: entry.id, expectedVersion: 2 })
      ).resolves.toStrictEqual({ success: true });
    } finally {
      await owner.close();
      await partner.close();
    }
  });

  it("isolates families, attributes retries once, reads older timers, and refuses archived children", async () => {
    const home = await family();
    const neighbour = await family();
    const { child, user, sibling } = home;
    const token = await connect(home, "mcp mcp:write");
    const other = await connect(neighbour, "mcp mcp:write");
    const log = (fields: Record<string, unknown>) =>
      service.call(token, "log_event", {
        operationId: randomUUID(),
        babyId: child.id,
        ...fields,
      });
    await expect(
      result(await service.call(token, "list_babies"))
    ).resolves.toStrictEqual([{ id: child.id, name: child.name }]);
    const timer = await result(
      await log({
        type: "pump",
        side: "left",
        startTimer: true,
        startedAt: "2026-10-08T10:00:00Z",
      })
    );
    expect(timer).toMatchObject({
      type: "pump",
      loggedById: user.id,
      endedAt: null,
    });
    const diaper = { operationId: randomUUID(), type: "diaper", wet: true };
    const [a, b] = await Promise.all([
      log(diaper).then(result),
      log(diaper).then(result),
    ]);
    expect(a).toStrictEqual(b);
    expect(JSON.parse(a.metadata)).toStrictEqual({ wet: true, soiled: false });
    expect(a.endedAt).toStrictEqual(a.startedAt);
    await expect(
      jsonResponse(await log({ ...diaper, soiled: true }))
    ).resolves.toMatchObject({ result: { isError: true } });
    const bottle = await result(
      await log({
        type: "feed",
        method: "formula",
        amountMl: 90,
        startedAt: "2026-10-08T11:00:00+00:00",
      })
    );
    expect(bottle.startedAt).toStrictEqual(bottle.endedAt);
    expect(JSON.parse(bottle.metadata)).toMatchObject({
      method: "formula",
      amountMl: 90,
    });
    await result(
      await log({
        type: "sleep",
        startedAt: "2026-10-08T12:00:00Z",
        endedAt: "2026-10-08T12:45:00Z",
      })
    );
    await result(await log({ type: "note", text: "Synthetic entry" }));
    const read = (name: string, args: Record<string, unknown> = {}) =>
      service.call(token, name, { babyId: child.id, ...args }).then(result);
    await expect(read("get_active_timers")).resolves.toStrictEqual([timer]);
    await expect(
      read("get_last_event", { type: "feed" })
    ).resolves.toStrictEqual(bottle);
    await expect(
      read("get_recent_events", { type: "diaper", limit: 1 })
    ).resolves.toStrictEqual([a]);
    for (const fields of [
      { type: "note", text: "" },
      { type: "feed", method: "formula", amountMl: -1 },
      { type: "pump", startTimer: true },
      { type: "sleep" },
      { type: "diaper" },
      {
        type: "sleep",
        startedAt: "2026-10-08T12:00:00Z",
        endedAt: "2026-10-08T11:00:00Z",
      },
      { ...diaper, loggedById: neighbour.user.id },
      { ...diaper, babyId: sibling.id },
    ])
      await expect(jsonResponse(await log(fields))).resolves.toMatchObject({
        result: { isError: true },
      });
    for (const name of ["get_recent_events", "log_event"]) {
      const reply = await service.call(other, name, {
        babyId: child.id,
        ...(name === "log_event" ? diaper : {}),
      });
      await expect(reply.json()).resolves.toMatchObject({
        result: { isError: true },
      });
    }
    await expect(
      db.select().from(events).where(eq(events.babyId, child.id))
    ).resolves.toHaveLength(5);
    await db
      .update(babies)
      .set({ archivedAt: new Date() })
      .where(eq(babies.id, child.id));
    await expect(log(diaper)).resolves.toMatchObject({ status: 401 });
    await expect(service.tools(other)).resolves.toMatchObject({ status: 200 });
    await db.delete(users).where(eq(users.id, neighbour.user.id));
    await expect(service.tools(other)).resolves.toMatchObject({ status: 401 });
  });
});
