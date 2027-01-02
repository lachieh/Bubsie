import { createHash } from "node:crypto";

import { discoverOAuthServerInfo } from "@modelcontextprotocol/sdk/client/auth.js";

import { version } from "../package.json" with { type: "json" };
import { fixture } from "./fixture.js";

describe("public MCP discovery", () => {
  let service: Awaited<ReturnType<typeof fixture>>;
  beforeAll(async () => {
    service = await fixture("https://api.example.test/graphql");
  });
  afterAll(() => service.close());

  it("supports SDK discovery and Gemini's issuer-relative metadata URL", async () => {
    const issuer = `${service.origin}/api/auth`;
    const info = await discoverOAuthServerInfo(service.resource);
    expect(info.authorizationServerUrl).toBe(issuer);
    const metadata = {
      issuer,
      authorization_endpoint: `${issuer}/oauth2/authorize`,
      registration_endpoint: `${issuer}/oauth2/register`,
      revocation_endpoint: `${issuer}/oauth2/revoke`,
      token_endpoint: `${issuer}/oauth2/token`,
      code_challenge_methods_supported: ["S256"],
      grant_types_supported: expect.arrayContaining([
        "authorization_code",
        "refresh_token",
      ]),
      response_types_supported: ["code"],
      scopes_supported: ["mcp", "mcp:write", "offline_access"],
      token_endpoint_auth_methods_supported: expect.arrayContaining([
        "none",
        "client_secret_post",
        "client_secret_basic",
      ]),
    };
    expect(info.authorizationServerMetadata).toMatchObject(metadata);
    const first = await fetch(
      `${issuer}/.well-known/oauth-authorization-server`
    );
    expect(first.status).toBe(200);
    await expect(first.json()).resolves.toMatchObject(metadata);
  });

  const publicFile = async (path: string, type: string) => {
    const response = await fetch(new URL(path, service.origin), {
      headers: { origin: "https://catalog.example.test" },
    });
    expect(response.status).toBe(200);
    expect(response.headers.get("content-type")).toContain(type);
    expect(response.headers.get("access-control-allow-origin")).toBe("*");
    expect(response.headers.get("cache-control")).toContain("public");
    return response;
  };

  it("discovers the versioned MCP endpoint through the AI catalog without widening access to it", async () => {
    const catalog = await publicFile(
      "/.well-known/ai-catalog.json",
      "application/ai-catalog+json"
    );
    const { entries } = await catalog.json();
    const [entry] = entries;
    expect(entry).toMatchObject({
      type: "application/mcp-server-card+json",
      url: `${service.resource}/server-card`,
    });
    const card = await publicFile(entry.url, entry.type);
    const data = await card.json();
    expect(data).toMatchObject({
      $schema:
        "https://static.modelcontextprotocol.io/schemas/v1/server-card.schema.json",
      name: "app.bubsie/care-log",
      version,
      remotes: [{ type: "streamable-http", url: service.resource }],
    });
    expect(data).not.toHaveProperty("tools");
    expect(data.description.length).toBeLessThanOrEqual(100);
    const denied = await fetch(service.resource, {
      method: "POST",
      headers: { origin: "https://catalog.example.test" },
    });
    expect(denied.status).toBe(403);
    const wrongHost = await service.fetch(
      new Request(entry.url, { headers: { host: "other.example" } })
    );
    expect(wrongHost.status).toBe(403);
  });

  it("links to the live service description, setup guide and MCP-specific health check", async () => {
    const api = await publicFile(
      "/.well-known/api-catalog",
      "application/linkset+json"
    );
    const {
      linkset: [serviceLinks],
    } = await api.json();
    expect(serviceLinks.anchor).toBe(service.resource);
    expect(serviceLinks["service-desc"][0].href).toBe(
      `${service.resource}/server-card`
    );
    const guide = await publicFile(
      serviceLinks["service-doc"][0].href,
      "text/markdown"
    );
    const instructions = await guide.text();
    expect(instructions).toContain(`${service.origin}/api/auth/device/code`);
    expect(instructions).toContain(
      `${service.origin}/api/auth/oauth2/register`
    );
    expect(instructions).toContain("token_endpoint_auth_method=none");
    expect(instructions).toContain("Gemini on the web");
    const health = await fetch(serviceLinks.status[0].href);
    expect(health.url).toBe(`${service.resource}/readyz`);
    await expect(health.json()).resolves.toMatchObject({
      status: "ok",
      uptime: expect.any(Number),
    });
  });

  it("publishes the digest of the exact skill an agent downloads", async () => {
    const index = await publicFile(
      "/.well-known/agent-skills/index.json",
      "application/json"
    );
    const {
      skills: [skill],
    } = await index.json();
    expect(skill.type).toBe("skill-md");
    const file = await publicFile(skill.url, "text/markdown");
    const bytes = await file.bytes();
    expect(skill.digest).toBe(
      `sha256:${createHash("sha256").update(bytes).digest("hex")}`
    );
    const content = new TextDecoder().decode(bytes);
    expect(content).toContain(`name: ${skill.name}`);
    expect(content).toContain(service.resource);
    expect(content).toContain("operationId");
  });
});
