import { test as base, expect } from "@playwright/test";

import { extractMagicLinkToken } from "./mailpit";

/**
 * Extended Playwright test fixture that provides magic-link authentication
 * helpers. Uses Mailpit (local SMTP catch-all) to intercept real emails
 * sent by the API and extract verification tokens.
 */
export const test = base.extend<{
  /** Sign in via magic link: request it, read the email, open the link */
  signInWithMagicLink: (email: string) => Promise<void>;
  /** Generate a unique test email for isolation between test runs */
  testEmail: string;
}>({
  context: async ({ context }, use) => {
    // Rune's accessible controls take clicks from scripts only when asked to.
    await context.addInitScript(() => {
      Object.defineProperty(globalThis, "RUNE_AUTOMATION", { value: true });
    });
    await use(context);
  },

  signInWithMagicLink: async ({ page }, use) => {
    const signIn = async (email: string) => {
      await page.goto("/auth/login");
      // The app starts after its Wasm module has compiled.
      const address = page.getByRole("textbox", { name: "Email address" });
      await address.click({ timeout: 15_000 });
      await page.keyboard.type(email);
      await page.keyboard.press("Enter");
      await expect(
        page.getByRole("heading", { name: "Check your email" })
      ).toBeVisible();

      const { token } = await extractMagicLinkToken(email);
      await page.goto(`/auth/verify?token=${token}`);
      await expect(
        page.getByRole("heading", { name: "We've got this." })
      ).toBeVisible({ timeout: 15_000 });
    };

    await use(signIn);
  },

  testEmail: async ({}, use) => {
    // Each test reads its own recipient. Other workers may still need their links.
    const id = Math.random().toString(36).slice(2, 10);
    await use(`test-${id}@bubsie.test`);
  },
});

export { expect };
