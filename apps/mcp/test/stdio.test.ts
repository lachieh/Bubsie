import { execFile } from "node:child_process";
import { randomUUID } from "node:crypto";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import { promisify } from "node:util";

import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StdioClientTransport } from "@modelcontextprotocol/sdk/client/stdio.js";
import { SignJWT } from "jose";
import { build } from "vite";

import { listen } from "./fixture.js";

describe("built MCP commands", () => {
  let dir: string;
  let api: Awaited<ReturnType<typeof listen>>;
  const token = randomUUID();
  const child = { id: randomUUID(), name: "Test", birthDate: "2026-01-01" };

  beforeAll(async () => {
    dir = await mkdtemp(resolve("node_modules/.mcp-test-"));
    await build({ logLevel: "silent", build: { outDir: dir } });
    api = await listen(async (request) => {
      if (
        request.headers.get("authorization") !== `Bearer ${token}` ||
        new URL(request.url).pathname !== "/graphql"
      )
        return new Response(null, { status: 401 });
      const body = (await request.json()) as { query: string };
      if (
        !body.query.includes("myBabies") &&
        !body.query.includes("recentEvents")
      )
        return new Response(null, { status: 400 });
      return Response.json({
        data: {
          myBabies: [child],
          myHousehold: { id: randomUUID() },
          recentEvents: [],
        },
      });
    });
  });

  afterAll(async () => {
    await api?.close();
    await rm(dir, { recursive: true, force: true });
  });

  it("obtains a read-only access token without printing it in the instructions", async () => {
    const access = await new SignJWT({ scope: "mcp" })
      .setProtectedHeader({ alg: "HS256", typ: "at+jwt" })
      .sign(crypto.getRandomValues(new Uint8Array(32)));
    const issuer = await listen(async (request) => {
      const { origin, pathname } = new URL(request.url);
      const params = new URLSearchParams(await request.text());
      if (
        params.get("resource") !== `${origin}/mcp` ||
        params.get("client_id") !== "bubsie-mcp"
      )
        return new Response(null, { status: 400 });
      if (pathname === "/api/auth/device/code" && params.get("scope") === "mcp")
        return Response.json({
          user_code: "ABCD1234",
          device_code: token,
          verification_uri: `${origin}/device`,
          expires_in: 60,
          interval: 1,
        });
      if (
        pathname === "/api/auth/oauth2/token" &&
        params.get("device_code") === token
      )
        return Response.json({ access_token: access });
      return new Response(null, { status: 400 });
    });
    try {
      const { stdout, stderr } = await promisify(execFile)(
        process.execPath,
        [join(dir, "index.js"), "login", issuer.origin],
        { cwd: dir, env: { HOME: dir }, timeout: 4000 }
      );
      expect(stdout.trim()).toBe(access);
      expect(stderr).toContain("ABCD1234");
      expect(stderr).not.toContain(token);
      expect(stderr).not.toContain(access);
    } finally {
      await issuer.close();
    }
  });

  it.each(["environment", "legacy YAML"])(
    "uses the configured API and token with %s",
    async (source) => {
      const url = `${api.origin}/graphql`;
      const env: Record<string, string> = { HOME: dir, XDG_CONFIG_HOME: dir };
      if (source === "environment") {
        env.BUBSIE_MCP_API_URL = url;
        env.BUBSIE_MCP_MODE = "stdio";
        env.BUBSIE_MCP_TOKEN = token;
      } else {
        await writeFile(
          join(dir, "bubsie_mcp.config.local.yaml"),
          `api_url: ${url}\ntoken: ${token}\n`
        );
      }

      const client = new Client({ name: "test", version: "1" });
      const transport = new StdioClientTransport({
        command: process.execPath,
        args: [join(dir, "index.js")],
        cwd: dir,
        env,
      });
      try {
        await client.connect(transport);
        const { tools } = await client.listTools();
        expect(tools.map(({ name }) => name)).toStrictEqual(
          expect.arrayContaining([
            "list_babies",
            "get_active_timers",
            "log_event",
            "get_household",
            "update_event",
            "delete_event",
            "search_api",
            "execute_code",
          ])
        );
        await expect(
          client.callTool({ name: "list_babies", arguments: {} })
        ).resolves.toMatchObject({
          content: [{ text: JSON.stringify([child]) }],
        });
        await expect(
          client.callTool({
            name: "execute_code",
            arguments: { code: "return await bubsie.list_babies();" },
          })
        ).resolves.toMatchObject({
          content: [{ text: expect.stringContaining(child.id) }],
        });
        await expect(
          client.readResource({ uri: "baby://summary" })
        ).resolves.toMatchObject({
          contents: [{ text: expect.stringContaining(child.id) }],
        });
      } finally {
        await client.close();
      }
    }
  );
});
