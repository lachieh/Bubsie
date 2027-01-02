import { randomUUID } from "node:crypto";

import { babies, db, events, households, magicLinks, users } from "@bubsie/db";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { InMemoryTransport } from "@modelcontextprotocol/sdk/inMemory.js";
import { OAuthError } from "@modelcontextprotocol/sdk/server/auth/errors.js";
import { eq, inArray } from "drizzle-orm";

import type { createApiYoga as yogaFactory } from "../../api/src/yoga.js";
import { graphql } from "../src/graphql.js";
import { stdioTools } from "../src/server.js";
import {
  browserClient,
  callback,
  fixture,
  listen,
  result,
  jsonResponse,
  ticketFrom,
} from "./fixture.js";
import type { Tokens } from "./fixture.js";

const email = vi.hoisted(() => vi.fn());
const codeEmail = vi.hoisted(() => vi.fn());
vi.mock(import("../../api/src/email/send.js"), () => ({
  sendMcpCodeEmail: codeEmail,
  sendMcpLoginEmail: email,
}));
const databaseUrl = process.env.DATABASE_URL;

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

  describe("browser approvals", () => {
    beforeAll(() => {
      vi.useFakeTimers({ toFake: ["Date"] });
    });
    beforeEach(() => {
      vi.advanceTimersByTime(61_000);
    });
    afterAll(() => {
      vi.useRealTimers();
    });
    const browserReview = async (
      method = "none",
      scope?: string,
      redirect = callback
    ) => {
      const home = await family();
      const flow = await browserClient(
        service.resource,
        method,
        scope,
        redirect
      );
      const start = await fetch(flow.authorizationUrl, { redirect: "manual" });
      expect(start.status).toBe(200);
      const body = await start.text();
      const destination = new URL(redirect);
      expect(body).toContain(destination.href);
      expect(body).not.toContain("code_challenge");
      const send = await service.post("/device/send-code", {
        ticket: ticketFrom(body),
        email: home.address,
      });
      const ticket = ticketFrom(await send.text());
      const code = codeEmail.mock.calls.find(
        ([address]) => address === home.address
      )?.[1];
      expect(code).toBeTypeOf("string");
      const wrong = await service.post("/device/code", {
        ticket,
        code: code === "123456" ? "000000" : "123456",
      });
      expect(wrong.status).toBe(400);
      const retry = ticketFrom(await wrong.text());
      const review = await service.post("/device/code", {
        ticket: retry,
        code,
      });
      expect(review.status).toBe(200);
      const target =
        destination.origin === "null"
          ? destination.protocol
          : destination.origin;
      const ipLiteral = ["[::1]", "192.0.2.3"].includes(destination.hostname);
      for (const page of [start, send, wrong, review]) {
        expect(
          page.headers.get("content-security-policy")?.split("form-action ")[1]
        ).toBe(ipLiteral ? "'self'" : `'self' ${target}`);
      }
      const consent = await review.text();
      expect(consent).toContain(destination.href);
      expect(consent).toContain(home.address);
      expect(consent).not.toContain("checked");
      expect(consent).not.toContain("refreshToken");
      const decide = (decision: string, logging = "no", baby = home.child.id) =>
        service.post("/device/decision", {
          ticket: ticketFrom(consent),
          decision,
          baby,
          logging,
        });
      return { home, flow, consent, decide, ipLiteral };
    };

    it.each([
      "http://localhost:8787/callback",
      "http://127.0.0.1:4444/oauth",
      "http://[::1]:5173/cb",
      "https://192.0.2.3:9443/oauth",
      "https://example.com/cb?source=desktop%20client",
      "https://例え.test/戻る?source=desktop%20client",
      "https://localhost:9666/callback",
      "com.example.reader:/oauth2redirect",
      "cursor://anysphere.cursor-mcp/oauth/callback",
    ])(
      "connects a public client at %s and lists tools after approval",
      async (redirect) => {
        const { flow, consent, decide, ipLiteral } = await browserReview(
          "none",
          "mcp",
          redirect
        );
        expect(consent).not.toMatch(/Google|Gemini/u);
        expect(flow.clientInformation.client_secret).toBeUndefined();
        const approved = await decide("allow");
        expect(approved.status).toBe(ipLiteral ? 200 : 303);
        expect(approved.headers.get("referrer-policy")).toBe("no-referrer");
        const location =
          (ipLiteral
            ? approved.headers.get("refresh")?.replace(/^0; url=/u, "")
            : approved.headers.get("location")) ?? "";
        expect(
          location.startsWith(
            new URL(redirect).href + (redirect.includes("?") ? "&" : "?")
          )
        ).toBeTruthy();
        const params = new URL(location).searchParams;
        expect(params.get("iss")).toBe(`${service.origin}/api/auth`);
        expect(params.get("state")).toBe(flow.state);
        const token = await flow.exchange(params.get("code") ?? "");
        expect(token.scope).toBe("mcp");
        const tools = await service.tools(token.access_token);
        expect(tools.status).toBe(200);
        const list = await tools.json();
        expect(list.result.tools).toHaveLength(5);
        await expect(flow.revoke(token.access_token)).resolves.toMatchObject({
          status: 200,
        });
        await expect(service.tools(token.access_token)).resolves.toMatchObject({
          status: 401,
        });
      }
    );

    it("binds a public client's authorization code to its original loopback port", async () => {
      const { flow, decide } = await browserReview(
        "none",
        "mcp",
        "http://localhost:8787/callback"
      );
      const response = await decide("allow");
      const url = new URL(response.headers.get("location") ?? "");
      const code = url.searchParams.get("code");
      if (!code) throw new Error("No authorization code");
      await expect(
        flow.exchange(code, { redirectUri: "http://localhost:8788/callback" })
      ).rejects.toThrow(OAuthError);
    });

    it.each(["none", "client_secret_basic", "client_secret_post"])(
      "links a single child through SDK registration and PKCE with %s",
      async (method) => {
        const { home, flow, consent, decide } = await browserReview(method);
        expect(consent).toContain('name="logging"');
        const decision = await decide("allow");
        expect(decision.status).toBe(303);
        expect(decision.headers.has("set-cookie")).toBeFalsy();
        const url = new URL(decision.headers.get("location") ?? "");
        expect(url.origin + url.pathname).toBe(callback);
        expect(url.searchParams.get("state")).toBe(flow.state);
        expect(url.searchParams.get("iss")).toBe(`${service.origin}/api/auth`);
        const code = url.searchParams.get("code") ?? "";
        const tokens = await flow.exchange(code);
        expect(tokens.scope).toBe("mcp offline_access");
        expect(tokens.refresh_token).toBeTruthy();
        const selected = await result(
          await service.call(tokens.access_token, "list_babies")
        );
        expect(selected).toStrictEqual([{ id: home.child.id, name: "Test" }]);
        await expect(
          service.call(tokens.access_token, "log_event")
        ).resolves.toMatchObject({ status: 403 });
        const renewed = await flow.refresh(tokens.refresh_token ?? "");
        expect(renewed.refresh_token).not.toBe(tokens.refresh_token);
        await expect(
          service.tools(renewed.access_token)
        ).resolves.toMatchObject({ status: 200 });
        await expect(
          service.call(renewed.access_token, "log_event")
        ).resolves.toMatchObject({ status: 403 });
        await expect(
          decide("allow", "yes", home.sibling.id)
        ).resolves.toMatchObject({ status: 400 });
        await expect(flow.exchange(code)).rejects.toThrow(OAuthError);
      }
    );
    it("redirects a denial to the registered callback with no code", async () => {
      const { flow, decide } = await browserReview();
      const response = await decide("deny");
      expect(response.status).toBe(303);
      const url = new URL(response.headers.get("location") ?? "");
      expect(url.origin + url.pathname).toBe(callback);
      expect(url.searchParams.get("state")).toBe(flow.state);
      expect(url.searchParams.get("error")).toBe("access_denied");
      expect(url.searchParams.has("code")).toBeFalsy();
      await expect(decide("allow")).resolves.toMatchObject({ status: 400 });
    });
    const approvedCode = async (method = "none", scope?: string) => {
      const { flow, home, consent, decide } = await browserReview(
        method,
        scope
      );
      const response = await decide("allow", "yes");
      expect(response.status).toBe(303);
      const url = new URL(response.headers.get("location") ?? "");
      const code = url.searchParams.get("code");
      if (!code) throw new Error("No authorization code");
      return { flow, code, home, consent };
    };

    it("allows an opted-in write for only the chosen child and only once per operation", async () => {
      const { flow, code, home } = await approvedCode("none", "mcp mcp:write");
      const tokens = await flow.exchange(code, {
        resource: new URL(service.resource),
      });
      expect(tokens.scope).toBe("mcp mcp:write");
      expect(tokens.refresh_token).toBeUndefined();
      const args = {
        babyId: home.child.id,
        type: "diaper",
        wet: true,
        operationId: randomUUID(),
      };
      const log = () => service.call(tokens.access_token, "log_event", args);
      const entry = await result(await log());
      expect(entry).toMatchObject({
        babyId: home.child.id,
        loggedById: home.user.id,
      });
      await expect(result(await log())).resolves.toStrictEqual(entry);
      await expect(
        jsonResponse(
          await service.call(tokens.access_token, "log_event", {
            ...args,
            babyId: home.sibling.id,
          })
        )
      ).resolves.toMatchObject({ result: { isError: true } });
    });

    it("cannot grant more access than the original request", async () => {
      const { flow, code, consent } = await approvedCode("none", "mcp");
      expect(consent).not.toContain('name="logging"');
      const tokens = await flow.exchange(code);
      expect(tokens.scope).toBe("mcp");
      expect(tokens.refresh_token).toBeUndefined();
      await expect(
        service.call(tokens.access_token, "log_event")
      ).resolves.toMatchObject({ status: 403 });
    });

    it("expires unused authorization codes and never accepts another registered client", async () => {
      const { flow, code } = await approvedCode("client_secret_post");
      const other = await browserClient(service.resource);
      await expect(other.exchange(code)).rejects.toThrow(OAuthError);
      const second = await approvedCode("none");
      vi.advanceTimersByTime(91_000);
      await expect(second.flow.exchange(second.code)).rejects.toThrow(
        OAuthError
      );
      await expect(flow.exchange(code)).rejects.toThrow(OAuthError);
    });

    it.each([
      { codeVerifier: "x".repeat(43) },
      { redirectUri: `${callback}-another` },
      { resource: new URL("https://other.example.test/mcp") },
    ])(
      "refuses an exchange with a mismatched proof, callback or resource",
      async (overrides) => {
        const { flow, code } = await approvedCode("client_secret_basic");
        await expect(flow.exchange(code, overrides)).rejects.toThrow(
          OAuthError
        );
      }
    );

    it.each(["client_secret_basic", "client_secret_post"])(
      "requires %s credentials when disconnecting",
      async (method) => {
        const { flow, code } = await approvedCode(method);
        const { access_token: token } = await flow.exchange(code);
        await expect(
          service.post("/api/auth/oauth2/revoke", {
            client_id: flow.clientInformation.client_id,
            token,
          })
        ).resolves.toMatchObject({ status: 401 });
        await expect(service.tools(token)).resolves.toMatchObject({
          status: 200,
        });
      }
    );

    it.each(["none", "client_secret_basic", "client_secret_post"])(
      "unlinks only the authorized connection using an access or refresh token with %s",
      async (method) => {
        const { flow, code } = await approvedCode(method);
        const tokens = await flow.exchange(code);
        const other = await browserClient(service.resource);
        const refresh = tokens.refresh_token ?? "";
        const value =
          method === "client_secret_basic" ? refresh : tokens.access_token;
        await expect(other.revoke(value)).resolves.toMatchObject({
          status: 200,
        });
        await expect(service.tools(tokens.access_token)).resolves.toMatchObject(
          { status: 200 }
        );
        await expect(flow.revoke(value)).resolves.toMatchObject({
          status: 200,
        });
        await expect(service.tools(tokens.access_token)).resolves.toMatchObject(
          { status: 401 }
        );
        await expect(flow.refresh(refresh)).rejects.toThrow(OAuthError);
        await expect(flow.revoke(value)).resolves.toMatchObject({
          status: 200,
        });
      }
    );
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
