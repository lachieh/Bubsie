import { createHash } from "node:crypto";

import { version } from "../package.json" with { type: "json" };
import { fixture } from "./fixture.js";

describe("public MCP discovery", () => {
  let service: Awaited<ReturnType<typeof fixture>>;
  beforeAll(async () => {
    service = await fixture("https://api.example.test/graphql");
  });
  afterAll(() => service.close());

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
    await expect(guide.text()).resolves.toContain(
      `${service.origin}/api/auth/device/code`
    );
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
