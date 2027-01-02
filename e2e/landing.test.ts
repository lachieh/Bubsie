import { expect, test } from "./fixtures/auth";

test.describe("Landing page", () => {
  test("offers Markdown and WebMCP help without signing in", async ({
    page,
    request,
  }) => {
    const markdown = await request.get("/", {
      headers: { Accept: "text/markdown" },
    });
    expect(markdown.headers()["content-type"]).toContain("text/markdown");
    expect(markdown.headers().vary).toContain("Accept");
    await expect(markdown.text()).resolves.toContain(
      "/.well-known/search?q={query}"
    );

    await page.addInitScript(() => {
      Object.defineProperty(window, "toolManager", {
        value: {
          registerTool: async (tool: {
            execute: (input: { query: string }) => Promise<unknown>;
          }) => {
            const result = await tool.execute({ query: "delete account" });
            document.documentElement.dataset.publicHelp =
              JSON.stringify(result);
          },
        },
      });
    });
    await page.goto("/");
    await expect(page.locator("html")).toHaveAttribute(
      "data-public-help",
      /\/account\/delete/u
    );
    await expect(page.locator('meta[name="agent:endpoint"]')).toHaveAttribute(
      "content",
      /\/\.well-known\/search\?q=\{query\}$/u
    );
  });

  test("renders hero content and CTA", async ({ page }) => {
    await page.goto("/");

    await expect(page.getByText("Shared baby tracking")).toBeVisible();
    await expect(
      page.getByRole("heading", { name: "Start every feed with one tap." })
    ).toBeVisible();
    await expect(
      page.getByRole("link", { name: "Start tracking" }).first()
    ).toBeVisible();
  });

  test("CTA opens the app's sign-in screen", async ({ page }) => {
    await page.goto("/");
    await page.getByRole("link", { name: "Start tracking" }).first().click();
    await expect(page.locator("canvas[data-rune-canvas]")).toBeVisible();
    await expect(
      page.getByRole("textbox", { name: "Email address" })
    ).toBeVisible({ timeout: 15_000 });
  });

  test("a signed-in caregiver goes straight to the app", async ({
    page,
    signInWithMagicLink,
    testEmail,
  }) => {
    await signInWithMagicLink(testEmail);
    await page.goto("/");
    await expect(page).toHaveURL(/\/dashboard$/u);
  });

  test("mobile viewport renders without horizontal overflow", async ({
    page,
  }) => {
    await page.setViewportSize({ height: 812, width: 375 });
    await page.goto("/");

    const body = page.locator("body");
    const bodyBox = await body.boundingBox();
    // No horizontal scrollbar — body should not exceed viewport width
    expect(bodyBox?.width).toBeLessThanOrEqual(375);
  });
});
