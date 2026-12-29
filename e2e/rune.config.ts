import { defineConfig, devices } from "@playwright/test";

import base from "../playwright.config";

// Chrome exposes its platform accessibility tree and virtual authenticator over CDP.
const extraBrowsers = [
  ["webkit", "Desktop Safari"],
  ["mobile-safari", "iPhone 13"],
  ["firefox", "Desktop Firefox"],
] as const;

export default defineConfig({
  ...base,
  projects: [
    ...(base.projects ?? []),
    ...extraBrowsers.map(([name, device]) => ({
      grepInvert: /@cdp/u,
      name,
      use: devices[device],
    })),
  ],
  testDir: ".",
  testMatch: ["account.test.ts", "rune.test.ts", "upgrade.test.ts"],
});
