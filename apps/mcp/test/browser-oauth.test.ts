import { clientId, deviceGrant } from "../src/identifiers.js";
import { browserClient, callback, fixture, ticketFrom } from "./fixture.js";

const request = (input: URL) => fetch(input, { redirect: "manual" });

describe("gemini browser authorization", () => {
  let service: Awaited<ReturnType<typeof fixture>>;
  beforeAll(async () => {
    service = await fixture("https://api.example.test/graphql");
  });
  afterAll(() => service.close());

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

  it("refuses mixed or non-Google redirects, surrogate client identities and unsupported grants", async () => {
    for (const uri of [
      callback.replace("https:", "http:"),
      callback.replace(".com/", ".com.example.org/"),
      callback.replace("https://", "https://other@"),
      callback.replace(".com/", ".com:8080/"),
      callback.replace("/r/", "/x/"),
      `${callback}/../other`,
      `${callback}/%2e%2e/other`,
      `${callback}?redirect=test`,
      `${callback}#test`,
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
    vi.useFakeTimers({ toFake: ["Date"] });
    try {
      vi.advanceTimersByTime(16 * 60_000);
      await expect(
        service.post("/device/send-code", {
          ticket,
          email: "expired@example.test",
        })
      ).resolves.toMatchObject({ status: 400 });
    } finally {
      vi.useRealTimers();
    }
  });

  it("returns a retryable OAuth response when registrations are throttled", async () => {
    let response = await register({});
    for (let n = 0; n < 5 && response.status === 201; n += 1)
      response = await register({});
    expect(response.status).toBe(429);
    expect(response.headers.get("Retry-After")).toBeTruthy();
    await expect(response.json()).resolves.toStrictEqual({
      error: "temporarily_unavailable",
    });
  });
});
