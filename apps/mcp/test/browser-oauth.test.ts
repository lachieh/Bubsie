import { clientId, deviceGrant } from "../src/identifiers.js";
import { browserClient, callback, fixture, ticketFrom } from "./fixture.js";

const request = (input: URL) => fetch(input, { redirect: "manual" });

describe("browser authorization for MCP clients", () => {
  let service: Awaited<ReturnType<typeof fixture>>;
  beforeAll(async () => {
    service = await fixture("https://api.example.test/graphql");
    vi.useFakeTimers({ toFake: ["Date"] });
  });
  beforeEach(() => {
    vi.advanceTimersByTime(61_000);
  });
  afterAll(async () => {
    vi.useRealTimers();
    await service.close();
  });

  const register = (data: Record<string, unknown>) =>
    fetch(`${service.origin}/api/auth/oauth2/register`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ redirect_uris: [callback], ...data }),
    });

  it("accepts Google's six documented callback families and defaults to client_secret_basic", async () => {
    const redirects = ["", "-sandbox", "-test"].flatMap((suffix) =>
      ["a", "r"].map(
        (mode) =>
          `https://oauth-redirect${suffix}.googleusercontent.com/${mode}/bubsie-dev`
      )
    );
    const response = await register({
      redirect_uris: redirects,
      client_name: "Untrusted",
      logo_uri: "https://example.test/image",
    });
    expect(response.status).toBe(201);
    expect(response.headers.get("cache-control")).toBe("no-store");
    const client = await response.json();
    expect(client).toMatchObject({
      client_id: expect.any(String),
      client_secret: expect.any(String),
      redirect_uris: redirects,
      token_endpoint_auth_method: "client_secret_basic",
    });
    expect(client).not.toHaveProperty("logo_uri");
    expect(client.client_name).not.toBe("Untrusted");
  });

  it("registers mixed public client callbacks without a secret or a claimed brand", async () => {
    const redirects = [
      "http://localhost:8787/callback",
      "http://127.0.0.1:1/callback",
      "http://[::1]:65535/callback",
      "https://example.com/cb",
      "https://example.net:8443/path/cb?source=desktop",
      "com.example.reader:/oauth2redirect",
      "cursor://anysphere.cursor-mcp/oauth/callback",
    ];
    const response = await register({
      client_name: "Google Connected Apps",
      redirect_uris: redirects,
      token_endpoint_auth_method: "none",
    });
    expect(response.status).toBe(201);
    const client = await response.json();
    expect(client).toMatchObject({
      client_id: expect.any(String),
      redirect_uris: redirects,
      token_endpoint_auth_method: "none",
    });
    expect(client).not.toHaveProperty("client_secret");
    expect(client.client_name).not.toContain("Google");
  });

  it("rejects the entire registration for an unsafe redirect, forged identity or unsupported grant", async () => {
    for (const uri of [
      callback.replace("https:", "http:"),
      callback.replace("https://", "https://other@"),
      `${callback}#test`,
      "http://localhost.example.com/callback",
      "http://localhost./callback",
      "http://localhost@127.0.0.1/callback",
      "http://127.1/callback",
      "http://0.0.0.0:8787/callback",
      "http://192.168.1.1/callback",
      "http://[::2]/callback",
      "http://127.0.0.1:65536/callback",
      "https://example.org/callback#",
      "https://*.example.org/callback",
      "https://example.org/callback\r\n",
      "https://example.org/callback?code=previous",
      "https://example.org/callback?%73tate=previous",
      ...["javascript", "vbscript", "data", "file", "ftp", "blob"].map(
        (scheme) => `${scheme}://example.org/callback`
      ),
      "//example.org/callback",
      "/callback",
    ]) {
      const response = await register({ redirect_uris: [callback, uri] });
      expect(response.status).toBe(400);
      await expect(response.json()).resolves.toStrictEqual({
        error: "invalid_redirect_uri",
      });
    }
    for (const input of [
      { grant_types: ["client_credentials"] },
      { grant_types: ["authorization_code", deviceGrant] },
      { response_types: ["token"] },
      { client_id: clientId },
      { client_secret: "untrusted" },
      { require_pkce: false },
      { skip_consent: true },
      { scope: "mcp admin" },
      { token_endpoint_auth_method: "other" },
    ])
      await expect(register(input)).resolves.toMatchObject({ status: 400 });
  });

  it("only authorizes the registered loopback port, path and query, including on cancellation", async () => {
    const redirect = "http://localhost:8787/callback?connector=local";
    const { authorizationUrl, state } = await browserClient(
      service.resource,
      "none",
      "mcp",
      redirect
    );
    for (const uri of [
      redirect.replace("8787", "8788"),
      redirect.replace("localhost", "127.0.0.1"),
      redirect.replace("callback", "return"),
      redirect.replace("=local", "=other"),
      redirect.split("?")[0],
    ]) {
      const other = new URL(authorizationUrl);
      other.searchParams.set("redirect_uri", uri);
      const res = await request(other);
      expect(res.status).toBe(400);
      expect(res.headers.has("location")).toBeFalsy();
    }
    const page = await request(authorizationUrl);
    expect(page.status).toBe(200);
    const body = await page.text();
    expect(body).toContain(redirect);
    expect(body).not.toMatch(/Google|Gemini/u);
    expect(page.headers.get("content-security-policy")).toContain(
      "form-action 'self' http://localhost:8787"
    );
    const denial = await service.post("/device/cancel", {
      ticket: ticketFrom(body),
    });
    const location = new URL(denial.headers.get("location") ?? "");
    expect(location.href).toMatch(
      /^http:\/\/localhost:8787\/callback\?connector=local&/u
    );
    expect(location.searchParams.get("state")).toBe(state);
    expect(location.searchParams.get("error")).toBe("access_denied");
    expect(location.searchParams.has("code")).toBeFalsy();
  });

  it("returns to IPv6 on cancellation without allowing arbitrary form submissions", async () => {
    const redirect = "http://[::1]:8787/callback";
    const { authorizationUrl, state } = await browserClient(
      service.resource,
      "none",
      "mcp",
      redirect
    );
    const start = await request(authorizationUrl);
    expect(start.headers.get("content-security-policy")).toMatch(
      /form-action 'self'$/u
    );
    const denial = await service.post("/device/cancel", {
      ticket: ticketFrom(await start.text()),
    });
    expect(denial.status).toBe(200);
    expect(denial.headers.get("referrer-policy")).toBe("no-referrer");
    const destination = denial.headers.get("refresh")?.split("url=")[1] ?? "";
    expect(destination.startsWith(`${redirect}?`)).toBeTruthy();
    const { searchParams } = new URL(destination);
    expect(searchParams.get("state")).toBe(state);
    expect(searchParams.get("error")).toBe("access_denied");
    expect(searchParams.has("code")).toBeFalsy();
  });

  it("requires an exact registered callback and a single, scoped authorization code request with S256", async () => {
    const { authorizationUrl: url, clientInformation } = await browserClient(
      service.resource
    );
    expect(clientInformation.client_secret).toBeUndefined();
    for (const [key, value] of [
      ["client_id", clientId],
      ["client_id", "unknown"],
      ["redirect_uri", `${callback}-other`],
      ["response_type", "token"],
      ["resource", service.origin],
      ["code_challenge", ""],
      ["code_challenge_method", "plain"],
      ["scope", "mcp admin"],
      ["scope", "mcp:write"],
      ["prompt", "none"],
      ["user_id", "unknown"],
    ]) {
      const invalid = new URL(url);
      invalid.searchParams.set(key, value);
      const response = await request(invalid);
      expect(response.status).toBe(400);
      expect(response.headers.has("location")).toBeFalsy();
    }
    const duplicate = new URL(url);
    duplicate.searchParams.append("redirect_uri", callback);
    await expect(request(duplicate)).resolves.toMatchObject({ status: 400 });
    await expect(
      service.post("/api/auth/device/code", {
        client_id: clientInformation.client_id,
        scope: "mcp",
        resource: service.resource,
      })
    ).resolves.toMatchObject({ status: 400 });
    await expect(
      service.post("/api/auth/oauth2/consent", {})
    ).resolves.toMatchObject({ status: 404 });
    await expect(
      service.post("/api/auth/oauth2/token", {
        client_id: clientId,
        resource: service.resource,
        grant_type: "authorization_code",
      })
    ).resolves.toMatchObject({ status: 400 });
  });

  it("offers cancellation before email and requires a fresh same-origin ticket for every step", async () => {
    const { authorizationUrl, state } = await browserClient(service.resource);
    authorizationUrl.searchParams.delete("scope");
    const response = await fetch(authorizationUrl);
    expect(response.status).toBe(200);
    expect(response.headers.get("content-security-policy")).toContain(
      "frame-ancestors 'none'"
    );
    expect(response.headers.get("cache-control")).toBe("no-store");
    const ticket = ticketFrom(await response.text());
    await expect(
      service.post("/device/cancel", { ticket }, "https://agent.example")
    ).resolves.toMatchObject({ status: 403 });
    const denied = await service.post("/device/cancel", { ticket });
    expect(denied.status).toBe(303);
    const url = new URL(denied.headers.get("location") ?? "");
    expect(url.searchParams.get("state")).toBe(state);
    expect(url.searchParams.get("error")).toBe("access_denied");
    expect(url.searchParams.has("code")).toBeFalsy();
    await expect(
      service.post("/device/cancel", { ticket })
    ).resolves.toMatchObject({ status: 400 });
  });

  it("expires unconfirmed sign-ins without contacting the API", async () => {
    const { authorizationUrl } = await browserClient(service.resource);
    const page = await fetch(authorizationUrl);
    const ticket = ticketFrom(await page.text());
    vi.advanceTimersByTime(16 * 60_000);
    await expect(
      service.post("/device/send-code", {
        ticket,
        email: "expired@example.test",
      })
    ).resolves.toMatchObject({ status: 400 });
  });

  it("returns a retryable OAuth response when registrations are throttled", async () => {
    for (let n = 0; n < 5; n += 1) {
      const result = await register({
        redirect_uris: [`http://localhost:${8787 + n}/callback`],
        token_endpoint_auth_method: "none",
      });
      expect(result.status).toBe(201);
    }
    const response = await register({});
    expect(response.status).toBe(429);
    expect(response.headers.get("Retry-After")).toBeTruthy();
    await expect(response.json()).resolves.toStrictEqual({
      error: "temporarily_unavailable",
    });
  });
});
