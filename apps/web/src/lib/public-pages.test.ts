import { NextRequest } from "next/server";

import { GET as search } from "@/app/.well-known/search/route";
import { GET as robots } from "@/app/robots.txt/route";
import sitemap from "@/app/sitemap";
import { proxy } from "@/proxy";

import { registerHelpSearch } from "./webmcp";

const origin = "https://bubsie.example.test";
const apiUrl = "https://api.example.test/graphql";
const getConfig = vi.hoisted(() => vi.fn());
vi.mock(import("@/lib/env"), () => ({ getConfig }));

describe("public site discovery", () => {
  beforeEach(() =>
    getConfig.mockResolvedValue({ apiUrl, origin, mcpOrigin: origin })
  );
  afterEach(() => vi.unstubAllGlobals());

  it("lists only public pages and advertises the configured catalog and sitemap", async () => {
    await expect(sitemap()).resolves.toStrictEqual(
      ["/", "/privacy", "/account/delete"].map((path) => ({
        url: origin + path,
      }))
    );
    const response = await robots();
    const rules = await response.text();
    expect(rules).toContain("User-agent: OAI-SearchBot");
    expect(rules).toContain("Disallow: /dashboard");
    expect(rules).toContain("Content-Signal: search=yes");
    expect(rules).toContain(`Sitemap: ${origin}/sitemap.xml`);
    expect(rules).toContain(`Agentmap: ${origin}/.well-known/ai-catalog.json`);
  });

  it.each([
    "*/*",
    "text/html",
    "text/markdown;q=0, */*",
    "text/html, text/markdown;q=0.5",
  ])("keeps HTML as the default for %s", async (accept) => {
    const response = await proxy(
      new NextRequest(origin, { headers: { accept } })
    );
    expect(response.headers.get("x-middleware-next")).toBe("1");
    expect(response.headers.get("link")).toContain('rel="api-catalog"');
    expect(response.headers.get("vary")).toContain("Accept");
  });

  it.each([
    ["/", "Bubsie shared baby tracking"],
    ["/privacy", "Who can see your log"],
    ["/account/delete", "Request a code"],
  ])(
    "serves public Markdown at %s without reflecting request data",
    async (path, text) => {
      const response = await proxy(
        new NextRequest(`https://other.example${path}?name=private`, {
          headers: { accept: "text/markdown, text/html;q=0.3" },
        })
      );
      expect(response.headers.get("content-type")).toBe(
        "text/markdown; charset=utf-8"
      );
      expect(response.headers.get("vary")).toContain("Accept");
      const body = await response.text();
      expect(body).toContain(text);
      expect(body).toContain(`${origin}/.well-known/search?q={query}`);
      expect(body).not.toContain("other.example");
      expect(body).not.toContain("name=private");
    }
  );

  it("omits MCP discovery on installations without an agent server", async () => {
    getConfig.mockResolvedValue({ apiUrl, origin });
    const response = await proxy(
      new NextRequest(origin, { headers: { accept: "text/markdown" } })
    );
    expect(response.headers.get("link")).not.toContain("ai-catalog");
    await expect(response.text()).resolves.not.toContain("/mcp");
    const rules = await robots();
    await expect(rules.text()).resolves.not.toContain("Agentmap");
  });

  it("searches public help without echoing a query or looking up family information", async () => {
    const find = (q: string) =>
      search(new Request(`${origin}/.well-known/search?q=${q}`));
    const response = await find("caregiver%20mcp");
    expect(response.headers.get("content-type")).toContain("text/markdown");
    await expect(response.text()).resolves.toContain(
      `[Connect an agent with MCP](${origin}/auth.md)`
    );
    const gemini = await find("Gemini");
    await expect(gemini.text()).resolves.toContain(
      "leave the client ID and secret blank"
    );
    const desktop = await find("localhost");
    await expect(desktop.text()).resolves.toContain("Check the return address");
    const none = await find("unmatchedname123");
    await expect(none.text()).resolves.toBe(
      "# Search results\n\nNo matching public pages.\n"
    );
    await expect(find("a".repeat(257))).resolves.toMatchObject({ status: 400 });
  });

  it("registers a read-only browser search with cancellation and a working result", async () => {
    const registerTool = vi
      .fn<NonNullable<Window["toolManager"]>["registerTool"]>()
      .mockResolvedValue();
    vi.stubGlobal("window", { toolManager: { registerTool } });
    const { signal } = new AbortController();
    await registerHelpSearch({ origin, mcpOrigin: origin }, signal);
    const [[tool]] = registerTool.mock.calls;
    expect(tool.signal).toBe(signal);
    expect(tool.naturalLanguageProperties.annotations.effectHint).toBe("none");
    await expect(tool.execute({ query: "MCP" })).resolves.toMatchObject({
      results: expect.arrayContaining([
        expect.objectContaining({ url: `${origin}/auth.md` }),
      ]),
    });
  });

  it("supports the flat Chrome WebMCP API without exposing account actions", async () => {
    const registerTool =
      vi.fn<NonNullable<Document["modelContext"]>["registerTool"]>();
    vi.stubGlobal("window", {});
    vi.stubGlobal("document", { modelContext: { registerTool } });
    const { signal } = new AbortController();
    await registerHelpSearch({ origin }, signal);
    const [[tool, options]] = registerTool.mock.calls;
    expect(options.signal).toBe(signal);
    expect(tool.annotations.readOnlyHint).toBeTruthy();
    await expect(
      tool.execute({ query: "delete account" })
    ).resolves.toMatchObject({
      structuredContent: {
        results: expect.arrayContaining([
          expect.objectContaining({ url: `${origin}/account/delete` }),
        ]),
      },
    });
  });
});
