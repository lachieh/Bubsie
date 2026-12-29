import { randomUUID } from "node:crypto";

import { expect, test } from "@playwright/test";
import type { Locator, Page } from "@playwright/test";

import {
  deletionCode,
  extractMagicLinkToken,
  getMessageById,
  getMessagesForEmail,
} from "./fixtures/mailpit";
import { runeServer } from "./fixtures/rune-server";

const button = (page: Page, name: string | RegExp) =>
  page.getByRole("button", { name, exact: true });
const heading = (page: Page, name: string) =>
  page.getByRole("heading", { name, exact: true });
const field = (page: Page, name: string) =>
  page.getByRole("textbox", { name, exact: true });

// The document load event can precede Wasm compilation and Rune's first
// frame. Keep that startup budget separate from normal UI assertions.
async function waitForRune(page: Page) {
  await expect(page.locator("[data-rune-a11y]").getByRole("main")).toBeVisible({
    timeout: 15000,
  });
}

async function openRune(page: Page, path = "/rune") {
  await page.goto(path);
  await waitForRune(page);
}

async function reloadRune(page: Page) {
  await page.reload();
  await waitForRune(page);
}

async function pressCanvas(page: Page, target: Locator, touch: boolean) {
  const canvas = page.locator("canvas[data-rune-canvas]");
  await expect(target).toBeInViewport();
  let position: { x: number; y: number } | undefined;
  await expect(async () => {
    const first = await target.boundingBox();
    const origin = await canvas.boundingBox();
    await page.evaluate(() => new Promise(requestAnimationFrame));
    const bounds = await target.boundingBox();
    expect(bounds).toEqual(first);
    if (!bounds || !origin)
      throw new Error("Missing accessible control or canvas");
    position = {
      x: bounds.x + bounds.width / 2 - origin.x,
      y: bounds.y + bounds.height / 2 - origin.y,
    };
  }).toPass({ timeout: 5000 });
  if (!position) throw new Error("Missing canvas position");
  if (touch) await canvas.tap({ position });
  else await canvas.click({ position });
}

async function emailLink(email: string, origin: string) {
  const [message] = await getMessagesForEmail(email);
  const { Text } = await getMessageById(message.ID);
  const link = Text.split(/\s+/u).find((part) => part.includes("/rune?token="));
  if (!link) throw new Error("Expected an email link back to Rune");
  const url = new URL(link);
  expect(url.origin).toBe(new URL(origin).origin);
  return url.href;
}

async function enter(page: Page, name: string, value: string) {
  await field(page, name).click();
  await page.keyboard.type(value);
}

async function requestEmail(page: Page, email: string, origin = page.url()) {
  await expect(heading(page, "Sign in or get started")).toBeVisible();
  await enter(page, "Email address", email);
  await page.keyboard.press("Enter");
  await expect(heading(page, "Check your email")).toBeVisible();
  return emailLink(email, origin);
}

async function signIn(page: Page, email: string, path = "/rune") {
  await openRune(page, path);
  await openRune(page, await requestEmail(page, email));
}

async function openLog(page: Page, path = "/rune") {
  const email = `rune-${randomUUID()}@example.test`;
  await signIn(page, email, path);
  await createFamily(page);
  if (path === "/rune") await expect(button(page, "Diaper")).toBeEnabled();
  return email;
}

async function createFamily(page: Page) {
  await expect(heading(page, "We've got this.")).toBeVisible({
    timeout: 15000,
  });
  await expect(page).toHaveURL(/\/rune$/u);
  await button(page, "Let’s get started").click();
  await field(page, "Name").click();
  await page.keyboard.type("River");
  await openSheet(button(page, "Birthday"), "Choose a date");
  await button(page, "Use date").click();
  await button(page, "Add more").click();
  const gender = await scrollToButton(page, "Gender (optional)");
  await gender.click();
  const girl = await scrollToButton(page, "Girl");
  await girl.click();
  await expect(girl).toHaveCount(0);
  await expect(gender).toContainText("Girl");
  await (await scrollToButton(page, "Start tracking")).click();
}

function scrollToButton(page: Page, name: string | RegExp) {
  return scrollToControl(page, button(page, name));
}

async function scrollToControl(page: Page, target: Locator) {
  const bounds = page.viewportSize();
  if (!bounds) throw new Error("Expected a browser viewport");
  const touch = await page.evaluate(
    () => matchMedia("(pointer: coarse)").matches
  );
  await expect(target).toBeAttached();
  const position = () =>
    target.evaluate((node) => {
      const { x, y, width, height } = node.getBoundingClientRect();
      const surface = node.closest('[role="dialog"]')?.getBoundingClientRect();
      const mid =
        ((surface?.top ?? 0) + (surface?.bottom ?? window.innerHeight)) / 2;
      return {
        margin: (surface?.left ?? 0) + 10,
        mid,
        reachable: node.contains(
          document.elementFromPoint(x + width / 2, y + height / 2)
        ),
        up: y + height / 2 < mid,
      };
    });
  await expect(async () => {
    const { margin, mid, reachable, up } = await position();
    if (reachable) return;
    if (touch) await page.keyboard.press(up ? "PageUp" : "PageDown");
    else {
      // The middle of a sheet can be a textbox, and the outside is inert.
      await page.mouse.move(margin, mid);
      await page.mouse.wheel(0, ((up ? -1 : 1) * bounds.height) / 2);
    }
    await expect
      .poll(async () => (await position()).reachable, { timeout: 800 })
      .toBe(true);
  }).toPass({ timeout: 6000 });
  return target;
}

async function waitForSheet(
  page: Page,
  name: string,
  role: "dialog" | "alertdialog" = "dialog"
) {
  const sheet = page.getByRole(role, { name, exact: true });
  // The accessible controls can hold their first positions until the slide finishes.
  await expect(sheet).toBeInViewport({ ratio: 0.999 });
  await expect(heading(page, name)).toBeVisible();
  return sheet;
}

async function openSheet(trigger: Locator, name: string) {
  await trigger.click();
  return waitForSheet(trigger.page(), name);
}

async function openSetting(page: Page, name: string) {
  await openSheet(button(page, "Settings"), "Profile");
  return scrollToButton(page, name);
}

async function signOut(
  page: Page,
  label: "Sign out" | "Sign out and discard" = "Sign out"
) {
  await (await openSetting(page, "Sign out")).click();
  const dialog = await waitForSheet(page, "Sign out?", "alertdialog");
  await dialog.getByRole("button", { name: label, exact: true }).click();
}

test.beforeEach(async ({ context }, testInfo) => {
  test.setTimeout(60000);
  context.setDefaultTimeout(10000);
  if (testInfo.tags.includes("@canvas")) return;
  await context.addInitScript(() => {
    Object.defineProperty(globalThis, "RUNE_AUTOMATION", { value: true });
  });
});

test(
  "normal canvas input follows the app's accessible bounds",
  { tag: "@canvas" },
  async ({ page, isMobile }) => {
    await openRune(page);
    await expect(heading(page, "Sign in or get started")).toBeVisible();
    await pressCanvas(page, button(page, "Use a link"), isMobile);
    await expect(heading(page, "Check your email")).toBeVisible();
    await expect(field(page, "Sign-in or invitation link")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(heading(page, "Sign in or get started")).toBeVisible();
  }
);

test(
  "the canvas and its accessible controls follow larger browser text",
  { tag: "@canvas" },
  async ({ page, isMobile }) => {
    await page.setViewportSize({ width: 320, height: 568 });
    await openRune(page);
    const email = field(page, "Email address");
    await expect(email).toBeVisible();
    const height = () =>
      email.evaluate((node) => node.getBoundingClientRect().height);
    const normal = await height();
    await page.addStyleTag({ content: "html { font-size: 200% }" });
    await expect.poll(height).toBeGreaterThan(normal);
    await pressCanvas(page, email, isMobile);
    await page.keyboard.type("caregiver");
    await page.keyboard.press("Enter");
    await expect(
      page.locator("[data-rune-a11y]").getByRole("alert")
    ).toContainText("Enter a valid email address.");
    await expect(page.locator("canvas[data-rune-canvas]")).toHaveCount(1);
  }
);

test(
  "a caregiver can sign in, log and undo using the canvas alone",
  { tag: "@canvas" },
  async ({ page, isMobile }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    const press = (target: Locator) => pressCanvas(page, target, isMobile);
    await openRune(page);
    const email = `canvas-${randomUUID()}@example.test`;
    await press(field(page, "Email address"));
    await page.keyboard.type(email);
    await press(button(page, "Send magic link"));
    await expect(heading(page, "Check your email")).toBeVisible();
    await openRune(page, await emailLink(email, page.url()));
    await press(button(page, "Let’s get started"));
    await press(field(page, "Name"));
    await page.keyboard.type("Arlo");
    await expect(button(page, "Start tracking")).toBeDisabled();
    await press(button(page, "Birthday"));
    await waitForSheet(page, "Choose a date");
    await press(button(page, "Use date"));
    await press(button(page, "Start tracking"));
    await expect(button(page, "Diaper")).toBeEnabled();
    await press(button(page, "Diaper"));
    const entry = button(page, /^Edit Diaper at /u);
    await expect(entry).toHaveCount(1);
    await press(button(page, "Undo"));
    await expect(entry).toHaveCount(0);
    await press(button(page, "Diaper"));
    await press(entry);
    await waitForSheet(page, "Edit entry");
    await press(button(page, "Soiled"));
    await press(button(page, "Save"));
    await expect(entry).toHaveAccessibleName(/Wet and soiled/u);
    await press(button(page, "History"));
    await expect(
      page.getByRole("navigation", { name: "History views" })
    ).toBeVisible();
    await expect(
      page.getByRole("button", { name: "History", pressed: true })
    ).toHaveCount(1);
    await press(button(page, "Settings"));
    await waitForSheet(page, "Profile");
    const signOut = button(page, "Sign out");
    await expect(async () => {
      if (isMobile) await page.keyboard.press("PageDown");
      else {
        await page.mouse.move(190, 320);
        await page.mouse.wheel(0, 500);
      }
      await expect(signOut).toBeInViewport({ ratio: 0.95, timeout: 800 });
    }).toPass({ timeout: 6000 });
    await press(signOut);
    await waitForSheet(page, "Sign out?", "alertdialog");
    await press(button(page, "Cancel"));
    await expect(heading(page, "Profile")).toBeVisible();
  }
);

test(
  "the normal canvas exposes keyboard input and assistive actions in the document",
  { tag: "@canvas" },
  async ({ page }) => {
    await openRune(page);
    const tree = page.locator("[data-rune-a11y]");
    await expect(tree.getByRole("main")).toBeVisible();
    await expect(tree.getByRole("heading", { level: 1 })).toHaveText(
      "Sign in or get started"
    );
    await page.keyboard.press("Tab");
    await page.keyboard.type("incomplete");
    await page.keyboard.press("Enter");
    await expect(tree.getByRole("alert")).toContainText(
      "Enter a valid email address."
    );
    // Assistive activation fires a click without a preceding pointer gesture.
    await button(page, "Use a link").evaluate((node) =>
      (node as HTMLElement).click()
    );
    await expect(field(page, "Sign-in or invitation link")).toBeVisible();
    await expect(field(page, "Email address")).toHaveCount(0);
    await page.keyboard.press("Escape");
    await expect(
      tree.getByRole("textbox", { name: "Email address" })
    ).toHaveText("incomplete");
  }
);

test(
  "the browser accessibility tree exposes the active screen without hidden input proxies",
  { tag: ["@canvas", "@cdp"] },
  async ({ page, context }) => {
    const cdp = await context.newCDPSession(page);
    await cdp.send("Accessibility.enable");
    const controls = async () => {
      const { nodes } = await cdp.send("Accessibility.getFullAXTree");
      return nodes
        .filter(
          (node) =>
            !node.ignored &&
            ["heading", "button", "textbox"].includes(node.role?.value)
        )
        .map((node) => `${node.role?.value} ${node.name?.value}`);
    };
    await openRune(page);
    await expect
      .poll(controls)
      .toEqual([
        "heading Sign in or get started",
        "textbox Email address",
        "button Send magic link",
        "button Sign in with a passkey",
        "button Set up a station",
        "button Use a link",
        "button Advanced",
        "button Privacy policy",
      ]);
    await page.keyboard.press("Tab");
    await page.keyboard.type("sam");
    await expect
      .poll(async () => {
        const { nodes } = await cdp.send("Accessibility.getFullAXTree");
        return nodes
          .filter((node) => !node.ignored && node.role?.value === "textbox")
          .map((node) => [node.name?.value, node.value?.value]);
      })
      .toEqual([["Email address", "sam"]]);
    await button(page, "Use a link").evaluate((node) =>
      (node as HTMLElement).click()
    );
    await expect
      .poll(controls)
      .toEqual([
        "button Back",
        "heading Check your email",
        "textbox Sign-in or invitation link",
        "button Continue",
      ]);
  }
);

test(
  "conditional passkey autofill yields to email on the normal canvas",
  { tag: "@canvas" },
  async ({ page, isMobile }) => {
    await page.addInitScript(() => {
      Object.defineProperty(
        PublicKeyCredential,
        "isConditionalMediationAvailable",
        {
          value: () => Promise.resolve(true),
        }
      );
      Object.defineProperty(navigator, "credentials", {
        value: {
          get(options: CredentialRequestOptions) {
            const { mediation, publicKey, signal } = options;
            const log = document.documentElement.dataset;
            if (mediation !== "conditional" || !publicKey?.challenge || !signal)
              throw new Error("Expected a cancellable passkey suggestion");
            log.offer = "active";
            return new Promise<null>((resolve) => {
              signal.addEventListener("abort", () => {
                log.offer = "cancelled";
                resolve(null);
              });
            });
          },
        },
      });
    });
    await openRune(page);
    await expect(page.locator("html")).toHaveAttribute("data-offer", "active");
    await pressCanvas(page, field(page, "Email address"), isMobile);
    await expect(page.locator("input:focus")).toHaveAttribute(
      "autocomplete",
      "username webauthn"
    );
    await page.keyboard.type(`offer-${randomUUID()}@example.test`);
    await page.keyboard.press("Enter");
    await expect(heading(page, "Check your email")).toBeVisible();
    await expect(page.locator("html")).toHaveAttribute(
      "data-offer",
      "cancelled"
    );
    await expect(button(page, "Dismiss message")).toHaveCount(0);
  }
);

test("a cancelled station ignores a late approval", async ({
  page,
  browser,
}) => {
  await openLog(page);
  const station = await browser.newPage({ serviceWorkers: "block" });
  const release = Promise.withResolvers<void>();
  try {
    await station.addInitScript(() => {
      Object.defineProperty(globalThis, "RUNE_AUTOMATION", { value: true });
    });
    const polling = Promise.withResolvers<void>();
    await station.route("**/graphql", async (route) => {
      if (route.request().postData()?.includes("pollDeviceCode")) {
        polling.resolve();
        await release.promise;
      }
      await route.continue();
    });
    await openRune(station, page.url());
    await expect(button(station, "Set up a station")).toBeVisible();
    await button(station, "Set up a station").click();
    const code = await station.getByText(/^[A-Z2-9]{8}$/u).innerText();
    await polling.promise;
    await button(station, "Back").click();
    await expect(heading(station, "Sign in or get started")).toBeVisible();
    await page.bringToFront();
    await openRune(page, `/rune?approve=${code}`);
    await button(page, "Approve device").click();
    await expect(heading(page, "Log Activity")).toBeVisible();
    await station.bringToFront();
    const pollResponse = station.waitForResponse((response) =>
      Boolean(response.request().postData()?.includes("pollDeviceCode"))
    );
    release.resolve();
    const reply = await pollResponse;
    expect((await reply.json()).data.pollDeviceCode.status).toBe("approved");
    await expect(button(station, "Set up a station")).toBeVisible();
    await button(station, "Set up a station").click();
    await expect(station.getByText(/^[A-Z2-9]{8}$/u)).not.toHaveText(code);
    await expect(
      station.getByRole("img", { name: "Station pairing QR code" })
    ).toBeVisible();
    expect(
      await station.evaluate(
        () => localStorage.getItem("bubsie:rune:session") !== null
      )
    ).toBe(false);
  } finally {
    release.resolve();
    await station.close();
  }
});

test("a station can be paired from another browser and exit to the shared log", async ({
  page,
  browser,
}) => {
  await openLog(page);
  const station = await browser.newPage();
  try {
    await station.addInitScript(() => {
      Object.defineProperty(globalThis, "RUNE_AUTOMATION", { value: true });
    });
    await openRune(station, page.url());
    await button(station, "Set up a station").click();
    await expect(
      station.getByRole("img", { name: "Station pairing QR code" })
    ).toBeVisible();
    const code = await station.getByText(/^[A-Z2-9]{8}$/u).innerText();
    await openRune(page, `/rune?approve=${code}`);
    await expect(heading(page, "Pair a device")).toBeVisible();
    await expect(page).toHaveURL(/\/rune$/u);
    await button(page, "Approve device").click();
    await expect(
      station.getByRole("heading", { name: /^Station$/iu })
    ).toBeVisible({ timeout: 15000 });
    await button(station, "Diaper").click();
    await openSheet(button(station, "Station settings"), "Station settings");
    await (await scrollToButton(station, "Exit station mode")).click();
    await expect(button(station, /^Edit Diaper at /u)).toHaveCount(1);
    await page.bringToFront();
    await expect
      .poll(
        async () => {
          await page.evaluate(() => window.dispatchEvent(new Event("online")));
          return button(page, /^Edit Diaper at /u).count();
        },
        { timeout: 15000 }
      )
      .toBe(1);
  } finally {
    await station.close();
  }
});

const secondWeb = process.env.BUBSIE_TEST_SECOND_WEB;

test(
  "the canvas lets a signed-out visitor edit and save the server by keyboard",
  { tag: "@canvas" },
  async ({ page, isMobile }) => {
    await openRune(page);
    const advanced = button(page, "Advanced");
    const address = field(page, "Server URL");
    await pressCanvas(page, advanced, isMobile);
    await expect(advanced).toHaveAttribute("aria-expanded", "true");
    await pressCanvas(page, address, isMobile);
    // The browser can be emulating a different platform from Playwright's host.
    await page.keyboard.press("End");
    await page.keyboard.press("Shift+Home");
    await page.keyboard.type("https://family.example.test:8443");
    await page.keyboard.press("Enter");
    await expect(advanced).toHaveAttribute("aria-expanded", "false");
    await expect(button(page, "Open server")).toBeVisible();
    await reloadRune(page);
    await pressCanvas(page, advanced, isMobile);
    await expect(address).toHaveText("https://family.example.test:8443");
    await pressCanvas(page, button(page, "Use default"), isMobile);
    await expect(field(page, "Email address")).toBeVisible();
  }
);

for (const path of ["/auth/login", "/rune"]) {
  test(`${path} keeps the saved server if a replacement is invalid or cannot be stored`, async ({
    page,
  }) => {
    if (path === "/rune") await openRune(page);
    else await page.goto(path);
    const advanced = button(page, "Advanced");
    const address = field(page, "Server URL");
    const save = button(page, "Save server");
    await expect(advanced).toHaveAttribute("aria-expanded", "false");
    await advanced.click();
    await address.click();
    await address.fill("https://family.example.test/");
    await (await scrollToButton(page, "Save server")).click();
    await expect(advanced).toHaveAttribute("aria-expanded", "false");
    await advanced.click();
    await address.click();
    await address.fill("https://other.example.test/?token=private");
    await save.click();
    await expect(page.getByText(/Enter a server URL like/u)).toBeVisible();
    await address.click();
    await address.fill("https://other.example.test");
    await blockStorageWrites(page, "bubsie:login-server");
    await save.click();
    await expect(page.getByText(/storage/i)).toBeVisible();
    await expect(address).toHaveValue("https://other.example.test");
    await page.reload();
    await advanced.click();
    await expect(address).toHaveValue("https://family.example.test");
    await (await scrollToButton(page, "Use default")).click();
    await expect(field(page, "Email address")).toBeVisible();
    await page.reload();
    await expect(field(page, "Email address")).toBeVisible();
  });
}

test("Advanced saves a server offline before sign-in and can restore the default", async ({
  page,
  baseURL,
}) => {
  if (!baseURL) throw new Error("Missing test URL");
  await using site = await runeServer(baseURL);
  await openRune(page, `${site.origin}/rune`);
  await page.evaluate(() => navigator.serviceWorker.ready.then(() => true));
  const advanced = button(page, "Advanced");
  const address = field(page, "Server URL");
  await expect(advanced).toHaveAttribute("aria-expanded", "false");
  await expect(address).toHaveCount(0);
  await enter(page, "Email address", "local@example.test");
  await (await scrollToButton(page, "Advanced")).click();
  await expect(advanced).toHaveAttribute("aria-expanded", "true");
  await expect(field(page, "Email address")).toHaveValue("local@example.test");
  await expect(address).toHaveValue(site.origin);
  await address.click();
  await address.fill("https://person:password@host.example.test");
  await expect(button(page, "Send magic link")).toBeDisabled();
  await page.keyboard.press("Enter");
  await expect(
    page.locator("[data-rune-a11y]").getByRole("alert")
  ).toContainText("Enter a server URL");
  await advanced.click();
  await expect(address).toHaveCount(0);
  await expect(button(page, "Send magic link")).toBeEnabled();
  await advanced.click();
  await expect(address).toHaveValue(site.origin);
  site.network.connected = false;
  await address.click();
  await address.fill("http://Family.Local:3456/dashboard");
  await (await scrollToButton(page, "Save server")).click();
  await expect(button(page, "Open server")).toBeVisible();
  await reloadRune(page);
  await expect(button(page, "Open server")).toBeVisible();
  await expect(field(page, "Email address")).toHaveCount(0);
  await expect(address).toHaveCount(0);
  await advanced.click();
  await expect(address).toHaveValue("http://family.local:3456");
  await (await scrollToButton(page, "Use default")).click();
  await expect(field(page, "Email address")).toBeVisible();
  await reloadRune(page);
  await expect(button(page, "Open server")).toHaveCount(0);
  await advanced.click();
  await expect(address).toHaveValue(site.origin);
});

if (secondWeb) {
  test("both sign-ins remember the chosen server and keep authentication on that origin", async ({
    page,
    baseURL,
  }) => {
    const email = `server-${randomUUID()}@example.test`;
    await page.goto("/auth/login");
    const advanced = button(page, "Advanced");
    const address = field(page, "Server URL");
    await expect(address).toHaveCount(0);
    await advanced.click();
    await expect(advanced).toHaveAttribute("aria-expanded", "true");
    await address.fill(`${secondWeb}/`);
    await button(page, "Save server").click();
    await page.getByRole("link", { name: "Open server" }).click();
    await expect(page).toHaveURL(`${secondWeb}/auth/login`);
    const webEmail = `web-server-${randomUUID()}@example.test`;
    await field(page, "Email address").fill(webEmail);
    await button(page, "Send magic link").click();
    await expect(heading(page, "Check your email")).toBeVisible();
    const webLink = await extractMagicLinkToken(webEmail);
    expect(new URL(webLink.url).origin).toBe(secondWeb);
    await openRune(page);
    await expect(button(page, "Open server")).toBeVisible();
    await advanced.click();
    await expect(address).toHaveValue(secondWeb);
    await advanced.click();
    await expect(address).toHaveCount(0);
    await button(page, "Open server").click();
    await expect(page).toHaveURL(`${secondWeb}/rune`);
    await waitForRune(page);
    const url = await requestEmail(page, email, secondWeb);
    await openRune(page, url);
    await expect(heading(page, "We've got this.")).toBeVisible();
    await openRune(page, `${baseURL}/rune`);
    await expect(button(page, "Open server")).toBeVisible();
    await advanced.click();
    await (await scrollToButton(page, "Use default")).click();
    await expect(field(page, "Email address")).toBeVisible();
    await page.goto("/auth/login");
    await expect(field(page, "Email address")).toBeVisible();
  });

  test("a saved server leaves invitations and station approvals on the issuing site", async ({
    page,
  }) => {
    await page.goto("/auth/login");
    await button(page, "Advanced").click();
    await field(page, "Server URL").fill(secondWeb);
    await button(page, "Save server").click();
    const open = page.getByRole("link", { name: "Open server" });
    await expect(open).toBeVisible();
    await page.goto("/auth/login?redirect=%2Fauth%2Fapprove%3Fcode%3DABCD2345");
    await expect(field(page, "Email address")).toBeVisible();
    await expect(open).toHaveCount(0);
    await openRune(page, "/rune?join=abcd1234");
    await expect(field(page, "Email address")).toBeVisible();
    await expect(button(page, "Open server")).toHaveCount(0);
    await openRune(page, "/rune?approve=ABCD2345");
    await button(page, "Sign in to approve").click();
    await expect(field(page, "Email address")).toBeVisible();
    await openRune(page);
    await expect(button(page, "Open server")).toBeVisible();
    await expect
      .poll(() =>
        page.evaluate(async () => {
          const worker = navigator.serviceWorker.controller;
          return (
            worker?.scriptURL === `${location.origin}/rune-sw.js` &&
            (await caches.match("/rune/pkg/bubsie_bg.wasm"))?.ok
          );
        })
      )
      .toBe(true);
  });

  test("a station changes servers before the caregiver approves it", async ({
    page,
    browser,
    request,
  }) => {
    await openLog(page);
    const family = new URL(page.url()).origin;
    const station = await browser.newPage();
    try {
      await station.addInitScript(() => {
        Object.defineProperty(globalThis, "RUNE_AUTOMATION", { value: true });
      });
      await openRune(station, `${secondWeb}/rune`);
      await button(station, "Set up a station").click();
      const code = await station.getByText(/^[A-Z2-9]{8}$/u).innerText();

      await page.bringToFront();
      await openRune(page, `${secondWeb}/rune?approve=${code}`);
      await button(page, "Use my own server").click();
      const address = field(page, "Server address");
      await expect(async () => {
        await address.click();
        await expect(address).toBeFocused({ timeout: 500 });
      }).toPass({ timeout: 5000 });
      await address.fill(family);
      await expect(address).toHaveValue(family);
      await button(page, "Continue").click();
      await expect(button(page, "Waiting for your station…")).toBeVisible();
      await station.bringToFront();
      await expect(heading(station, "Switch server?")).toBeVisible({
        timeout: 15000,
      });
      const rejected = await request.post(`${secondWeb}/rune/confirm-device`, {
        data: code,
        headers: { Origin: "https://other.example.test" },
      });
      expect(rejected.status()).toBe(403);
      await button(station, "Open server").click();
      await expect(heading(station, "Pair this station?")).toBeVisible();
      await expect(station).toHaveURL(`${family}/rune`);
      await expect(page).toHaveURL(`${secondWeb}/rune`);
      await button(station, "Continue pairing").click();
      await expect(station.getByText(code, { exact: true })).toBeVisible();
      await page.bringToFront();
      await expect(button(page, "Approve device")).toBeVisible({
        timeout: 15000,
      });
      await expect(page).toHaveURL(`${family}/rune`);
      await button(page, "Approve device").click();
      await station.bringToFront();
      await expect(
        station.getByRole("heading", { name: /^Station$/iu })
      ).toBeVisible({ timeout: 15000 });
      await expect(heading(station, "River")).toBeVisible();
      await openRune(station, `${secondWeb}/rune`);
      await expect(heading(station, "Sign in or get started")).toBeVisible();

      await page.bringToFront();
      await page.goto("about:blank");
      const fragment = new URLSearchParams({ station: code, from: secondWeb });
      await openRune(page, `${family}/rune#${fragment}`);
      await expect(
        page.getByText("Sign out before pairing this station.")
      ).toBeVisible();
      await expect(page).toHaveURL(`${family}/rune`);
      await expect(heading(page, "River")).toBeVisible();
      await expect(button(page, "Continue pairing")).toHaveCount(0);
    } finally {
      await station.close();
    }
  });
}

test("the browser's install prompt is available through Rune Settings", async ({
  page,
}) => {
  await openLog(page);
  await page.evaluate(() => {
    const event = new Event("beforeinstallprompt", { cancelable: true });
    Object.defineProperties(event, {
      prompt: { value: () => window.dispatchEvent(new Event("appinstalled")) },
      userChoice: { value: Promise.resolve({ outcome: "accepted" }) },
    });
    window.dispatchEvent(event);
  });
  await (await openSetting(page, "Install Bubsie")).click();
  await expect(page.getByText("App installed")).toBeVisible();
  await expect(button(page, "Install Bubsie")).toHaveCount(0);
});

test("the canvas, selected theme and browser chrome follow the saved preference", async ({
  page,
}) => {
  await openLog(page);
  const activeColor = page.locator('meta[name="theme-color"][media="all"]');
  await (await openSetting(page, "Light")).click();
  await expect(button(page, "Light")).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("html")).toHaveCSS("color-scheme", "light");
  await expect(activeColor).toHaveAttribute("content", "#f8f1e7");
  await button(page, "Dark").click();
  await expect(activeColor).toHaveAttribute("content", "#0e0b05");
  await reloadRune(page);
  await expect(page.locator("html")).toHaveCSS("color-scheme", "dark");
  await openSetting(page, "Dark");
  await expect(button(page, "Dark")).toHaveAttribute("aria-pressed", "true");
  await expect(activeColor).toHaveAttribute("content", "#0e0b05");
});

test("one canvas supplies a navigable document with keyboard-operated sign in", async ({
  page,
}) => {
  await openRune(page);
  const canvas = page.locator("canvas[data-rune-canvas]");
  await expect(canvas).toBeVisible();
  await expect(canvas).toHaveCount(1);
  const tree = page.locator("[data-rune-a11y]");
  await expect(tree.getByRole("main")).toBeVisible();
  await expect(
    tree.getByRole("heading", { level: 1, name: "Sign in or get started" })
  ).toBeVisible();
  await expect(
    tree.getByRole("textbox", { name: "Email address" })
  ).toBeVisible();
  await page.keyboard.press("Tab");
  await page.keyboard.type("incomplete");
  await page.keyboard.press("Enter");
  await expect(tree.getByText("Enter a valid email address.")).toBeVisible();
  await button(page, "Use a link").click();
  await expect(field(page, "Sign-in or invitation link")).toBeVisible();
  await page.goBack();
  await expect(field(page, "Email address")).toBeVisible();
});

async function focusSlider(page: Page) {
  // Rune keeps focus on the canvas and points at the current control.
  const canvas = page.locator("canvas[data-rune-canvas]");
  await expect
    .poll(
      async () => {
        await page.keyboard.press("Tab");
        await page.evaluate(() => new Promise(requestAnimationFrame));
        return canvas.evaluate((node) => {
          const id = node.getAttribute("aria-activedescendant");
          return id && document.getElementById(id)?.getAttribute("role");
        });
      },
      { intervals: [100], timeout: 5000 }
    )
    .toBe("slider");
}

test("editing on Home slides a dialog over the log and keeps the actions visible", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await openLog(page);
  await button(page, "Diaper").click();
  const row = button(page, /^Edit Diaper at /u);
  await expect(row).toBeInViewport();
  const original = await row.boundingBox();
  if (!original) throw new Error("Missing entry bounds");
  const sheet = await openSheet(row, "Edit entry");
  await expect(button(page, "Home")).toHaveCount(0);
  const bounds = await sheet.boundingBox();
  if (!bounds) throw new Error("Missing edit sheet bounds");
  expect(bounds.y).toBeGreaterThan(200);
  expect(bounds.y + bounds.height).toBeCloseTo(844, 0);
  await expect(button(page, "Save")).toBeInViewport({ ratio: 1 });
  await expect(button(page, "Delete")).toBeInViewport({ ratio: 1 });
  await button(page, "Soiled").click();
  await page.keyboard.press("Escape");
  await expect(sheet).toHaveCount(0);
  await expect(row).toHaveAccessibleName(/Wet(, Pending)?$/u);
  // Removing the pending text can change the line box by a fraction of a pixel.
  await expect
    .poll(async () => (await row.boundingBox())?.y)
    .toBeCloseTo(original.y, 0);
  await openSheet(row, "Edit entry");
  await button(page, "Soiled").click();
  await button(page, "Save").click();
  await expect(row).toHaveAccessibleName(/Wet and soiled/u);
  await openSheet(row, "Edit entry");
  await button(page, "Delete").click();
  await expect(button(page, "Tap again to delete")).toBeVisible();
  await button(page, "Close").click();
  await expect(sheet).toHaveCount(0);
  // Close returns keyboard focus to the log row that opened the sheet.
  await page.keyboard.press("Enter");
  await waitForSheet(page, "Edit entry");
  await expect(button(page, "Delete")).toBeVisible();
  await page.goBack();
  await expect(sheet).toHaveCount(0);
  await expect(row).toHaveCount(1);
});

test("the time slider announces the chosen interval and responds to arrow keys", async ({
  page,
}) => {
  await openLog(page);
  await button(page, "History").click();
  await openSheet(button(page, "Add past entry"), "Add entry");
  await button(page, "Diaper").click();
  const when = page.getByRole("slider", { name: /^Time, minutes/u });
  await expect(when).toHaveAttribute("aria-valuetext", "Now");
  await focusSlider(page);
  await page.keyboard.press("ArrowLeft");
  await expect(when).toHaveAttribute("aria-valuetext", /^5 min ago/u);
  await page.keyboard.press("ArrowRight");
  await expect(when).toHaveAttribute("aria-valuetext", "Now");
  await button(page, "Add").click();
  await expect(button(page, /^Edit Diaper at /u)).toHaveCount(1);
});

test("Averages explains why today's first log needs more complete days", async ({
  page,
}) => {
  await openLog(page);
  await button(page, "History").click();
  await button(page, "Averages").click();
  await expect(heading(page, "Nothing logged yet")).toBeVisible();
  await button(page, "Home").click();
  await button(page, "Diaper").click();
  await button(page, "History").click();
  await expect(
    heading(page, "Not enough days yet to show a typical week")
  ).toBeVisible();
  await expect(page.locator("[data-rune-a11y]")).toContainText(
    "0 of 3 full days logged"
  );
  await reloadRune(page);
  await expect(
    heading(page, "Not enough days yet to show a typical week")
  ).toBeVisible();
  await expect(button(page, "Averages")).toHaveAttribute(
    "aria-pressed",
    "true"
  );
});

test("a family can log, share a week and return to it through browser history", async ({
  page,
}) => {
  await openLog(page);
  await button(page, "Diaper").click();
  await expect(button(page, /^Edit Diaper at /u)).toHaveCount(1);
  await button(page, "History").click();
  await button(page, "Week").click();
  await expect(page).toHaveURL(/view=week&week=\d{4}-\d{2}-\d{2}$/u);
  await expect(button(page, "Week")).toHaveAttribute("aria-pressed", "true");
  await expect(button(page, "Previous event")).toBeDisabled();
  await expect(button(page, "Next event")).toBeEnabled();
  await button(page, "Next event").click();
  await expect(button(page, "Next event")).toBeDisabled();
  await openSheet(button(page, /^Edit Today · Diaper,/u), "Edit entry");
  await page.goBack();
  await expect(button(page, "Week")).toHaveAttribute("aria-pressed", "true");
  await button(page, "Previous week").click();
  await expect(button(page, "Next week")).toBeEnabled();
  const selected = page.url();
  const picker = button(page, /^Choose week,/u);
  await picker.click();
  const calendar = page.getByRole("dialog", { name: "Choose a week" });
  await expect(
    calendar.getByRole("heading", { name: /^\w+ \d{4}$/u })
  ).toBeVisible();
  await page.goBack();
  await expect(calendar).toBeHidden();
  await expect(picker).toBeVisible();
  await button(page, "Growth").click();
  await expect(button(page, "Weight")).toBeVisible();
  await page.goBack();
  await expect(page).toHaveURL(selected);
  await expect(picker).toBeVisible();
  await reloadRune(page);
  await expect(picker).toBeVisible();
  await expect(page).toHaveURL(selected);
  await button(page, "Home").click();
  await expect(button(page, /^Edit Diaper at /u)).toHaveCount(1);
});

test("web sign-in can open a Rune invitation without caching route prefetches", async ({
  page,
}) => {
  const preloaded: string[] = [];
  page.on("request", (request) => {
    const url = new URL(request.url());
    if (url.searchParams.has("_rsc")) preloaded.push(url.pathname);
  });
  await page.goto("/auth/login");
  await expect(field(page, "Email address")).toBeVisible();
  await expect
    .poll(
      () => page.evaluate(() => navigator.serviceWorker.controller?.state),
      {
        timeout: 15000,
      }
    )
    .toBe("activated");
  expect(preloaded).toEqual([]);

  const route = "/privacy?_rsc=signin";
  const prefetch = page.waitForResponse(
    (response) => response.url() === new URL(route, page.url()).href
  );
  await page.evaluate(async (path) => {
    const response = await fetch(path, { headers: { RSC: "1" } });
    await response.text();
  }, route);
  const response = await prefetch;
  expect(response.ok()).toBe(true);
  expect(response.fromServiceWorker()).toBe(false);
  const offline = await page.evaluate(async () => ({
    font: Boolean(await caches.match("/fonts/InstrumentSerif-Regular.ttf")),
    icon: Boolean(await caches.match("/icons/icon.svg")),
  }));
  expect(offline).toEqual({ font: true, icon: true });

  await openRune(page, "/rune?join=abcd1234");
  await expect(field(page, "Email address")).toBeVisible();
});

test("the web and Rune service workers keep their own scopes and caches", async ({
  page,
}) => {
  await openRune(page);
  await expect(heading(page, "Sign in or get started")).toBeVisible();
  await page.evaluate(async () => {
    await navigator.serviceWorker.ready;
    await navigator.serviceWorker.register("/sw.js");
  });
  await expect
    .poll(() =>
      page.evaluate(async () => {
        const root = await navigator.serviceWorker.getRegistration("/");
        return root?.active?.state;
      })
    )
    .toBe("activated");
  await reloadRune(page);
  await expect(heading(page, "Sign in or get started")).toBeVisible();
  const result = await page.evaluate(async () => {
    const root = await navigator.serviceWorker.getRegistration("/");
    return {
      app: navigator.serviceWorker.controller?.scriptURL,
      cached: Boolean(await caches.match("/rune/index.html")),
      root: root?.active?.scriptURL,
    };
  });
  const { origin } = new URL(page.url());
  expect(result).toEqual({
    app: `${origin}/rune-sw.js`,
    cached: true,
    root: `${origin}/sw.js`,
  });
});

async function openOfflineLog(page: Page, origin: string, baseURL: string) {
  const email = `offline-${randomUUID()}@example.test`;
  await openRune(page, `${origin}/rune`);
  // The email navigation creates a fresh client. Finish installing its
  // worker before leaving the first page, including on slow WebKit starts.
  await expect
    .poll(
      () =>
        page.evaluate(async () => {
          const worker = await navigator.serviceWorker.getRegistration();
          return worker?.active?.state;
        }),
      { timeout: 15000 }
    )
    .toBe("activated");
  const link = new URL(await requestEmail(page, email, baseURL));
  await openRune(page, origin + link.pathname + link.search);
  await createFamily(page);
  await expect(button(page, "Diaper")).toBeEnabled();
  await expect
    .poll(() => page.evaluate(() => navigator.serviceWorker.controller?.state))
    .toBe("activated");
}

test("a tab can restore its own offline log when Web Locks are denied", async ({
  page,
  context,
  baseURL,
}) => {
  if (!baseURL) throw new Error("Set the Bubsie web origin");
  await using site = await runeServer(baseURL);
  await context.addInitScript(() => {
    Object.defineProperty(navigator, "locks", {
      value: {
        request() {
          throw new DOMException("Web Locks unavailable", "SecurityError");
        },
      },
    });
  });
  await openOfflineLog(page, site.origin, baseURL);
  site.network.connected = false;
  await button(page, "Diaper").click();
  const edit = /^Edit Diaper at /u;
  await expect(button(page, edit)).toHaveCount(1);
  await reloadRune(page);
  await expect(button(page, edit)).toHaveCount(1);
  const other = await context.newPage();
  await openRune(other, `${site.origin}/rune`);
  await expect(button(other, "Diaper")).toBeEnabled();
  await expect(button(other, edit)).toHaveCount(0);
  await page.bringToFront();
  site.network.connected = true;
  await page.evaluate(() => window.dispatchEvent(new Event("online")));
  await expect
    .poll(() =>
      page.evaluate(() =>
        Object.keys(localStorage).some((key) =>
          key.startsWith("bubsie:rune:queue:")
        )
      )
    )
    .toBe(false);
  await reloadRune(other);
  await expect(button(other, edit)).toHaveCount(1);
});

test("offline changes survive reload and transfer only after the writing tab closes", async ({
  page,
  context,
  baseURL,
}) => {
  if (!baseURL) throw new Error("Set the Bubsie web origin");
  await using site = await runeServer(baseURL);
  const home = `${site.origin}/rune`;
  await openOfflineLog(page, site.origin, baseURL);
  const other = await context.newPage();
  await openRune(other, home);
  await expect(button(other, "Diaper")).toBeEnabled();
  await page.bringToFront();
  site.network.connected = false;
  await button(page, "Diaper").click();
  const edit = /^Edit Diaper at /u;
  await expect(button(page, edit)).toHaveCount(1);
  await reloadRune(page);
  await expect(button(page, edit)).toHaveCount(1);
  await other.bringToFront();
  await other.evaluate(() => window.dispatchEvent(new Event("online")));
  await expect(button(other, edit)).toHaveCount(0);
  await page.close();
  site.network.connected = true;
  await other.evaluate(() => window.dispatchEvent(new Event("online")));
  await expect(button(other, edit)).toHaveCount(1, { timeout: 20000 });
  await expect
    .poll(() =>
      other.evaluate(
        () =>
          Object.keys(localStorage).filter((key) =>
            key.startsWith("bubsie:rune:queue:")
          ).length
      )
    )
    .toBe(0);
  const fresh = await context.newPage();
  await openRune(fresh, home);
  await expect(button(fresh, "Diaper")).toBeEnabled();
  await expect(button(fresh, edit)).toHaveCount(1);
});

test("startup can retry when device storage becomes available", async ({
  page,
}) => {
  await page.addInitScript(() => {
    const get = Storage.prototype.getItem;
    Storage.prototype.getItem = function getItem(key) {
      if (key === "bubsie:rune:session") {
        throw new DOMException("Storage blocked", "SecurityError");
      }
      return get.call(this, key);
    };
    window.addEventListener(
      "allow-storage",
      () => {
        Storage.prototype.getItem = get;
      },
      { once: true }
    );
  });
  await openRune(page);
  await expect(button(page, "Try again")).toBeEnabled();
  await button(page, "Dismiss message").click();
  await page.evaluate(() => window.dispatchEvent(new Event("allow-storage")));
  await button(page, "Try again").click();
  await expect(field(page, "Email address")).toBeVisible();
});

async function blockStorageWrites(page: Page, prefix = "bubsie:rune:queue:") {
  await page.evaluate((blockedPrefix) => {
    const set = Storage.prototype.setItem;
    Storage.prototype.setItem = function setItem(key, value) {
      if (key.startsWith(blockedPrefix)) {
        throw new DOMException("Storage full", "QuotaExceededError");
      }
      set.call(this, key, value);
    };
    window.addEventListener(
      "allow-storage",
      () => {
        Storage.prototype.setItem = set;
      },
      { once: true }
    );
  }, prefix);
}

test("storage failure keeps the entry visible and retry syncs it once", async ({
  page,
}) => {
  await openLog(page);
  let writes = 0;
  page.on("request", (request) => {
    if (request.postData()?.includes("logEvent(")) writes += 1;
  });
  await blockStorageWrites(page);
  await button(page, "Diaper").click();
  const edit = /^Edit Diaper at /u;
  await expect(button(page, edit)).toHaveCount(1);
  await expect(
    page.locator("[data-rune-a11y]").getByRole("alert")
  ).toContainText("Keep the app open");
  await expect(button(page, "Undo")).toBeEnabled();
  expect(writes).toBe(0);
  await page.evaluate(() => window.dispatchEvent(new Event("allow-storage")));
  await button(page, "Retry").evaluate((node) => (node as HTMLElement).click());
  await expect.poll(() => writes).toBe(1);
  await expect
    .poll(() =>
      page.evaluate(() =>
        Object.keys(localStorage).some((key) =>
          key.startsWith("bubsie:rune:queue:")
        )
      )
    )
    .toBe(false);
  await reloadRune(page);
  await expect(button(page, "Diaper")).toBeEnabled();
  await expect(button(page, edit)).toHaveCount(1);
  expect(writes).toBe(1);
});

test("a confirmed discard after storage failure lets the caregiver sign out", async ({
  page,
}) => {
  const email = await openLog(page);
  await blockStorageWrites(page);
  await button(page, "Diaper").click();
  await expect(button(page, "Retry")).toBeEnabled({ timeout: 10000 });
  await signOut(page, "Sign out and discard");
  await expect(field(page, "Email address")).toBeVisible();
  await signIn(page, email);
  await expect(button(page, "Diaper")).toBeEnabled();
  await expect(button(page, /^Edit Diaper at /u)).toHaveCount(0);
});

test("sign-out in another tab protects an entry that could not be saved", async ({
  page,
  context,
}) => {
  const email = await openLog(page);
  const other = await context.newPage();
  await openRune(other);
  await expect(button(other, "Diaper")).toBeEnabled();
  await page.bringToFront();
  await blockStorageWrites(page);
  await button(page, "Diaper").click();
  await expect(button(page, "Retry")).toBeEnabled({ timeout: 10000 });
  await other.bringToFront();
  await signOut(other);
  await expect(field(other, "Email address")).toBeVisible();
  await page.bringToFront();
  await expect(heading(page, "Keep your unsynced entries")).toBeVisible();
  await expect(page.locator("[data-rune-a11y]")).not.toContainText("River");
  await page.evaluate(() => window.dispatchEvent(new Event("allow-storage")));
  await button(page, "Retry").click();
  await expect(field(page, "Email address")).toBeVisible();
  await signIn(page, email);
  await expect(button(page, /^Edit Diaper at /u)).toHaveCount(1);
});

test("signing out removes the household from the accessible tree in every tab", async ({
  page,
  context,
}) => {
  await openLog(page);
  const other = await context.newPage();
  await openRune(other, "/rune?view=growth");
  await expect(heading(other, "River")).toBeVisible();
  await expect(button(other, "Growth")).toHaveAttribute("aria-pressed", "true");
  await expect(button(other, "Weight")).toBeVisible();
  await page.bringToFront();
  await signOut(page);
  for (const tab of [page, other]) {
    await expect(field(tab, "Email address")).toBeVisible({ timeout: 15000 });
    await expect(tab.locator("[data-rune-a11y]")).not.toContainText("River");
    await expect(button(tab, "Settings")).toHaveCount(0);
  }
});

test.describe("Session renewal", () => {
  // Browser workers can handle Fetch before Playwright sees the mocked responses.
  test.use({ serviceWorkers: "block" });

  test("a session expiring during a failed local save protects the last entry", async ({
    page,
  }) => {
    const email = await openLog(page);
    await blockStorageWrites(page);
    await button(page, "Diaper").click();
    await expect(button(page, "Retry")).toBeEnabled({ timeout: 10000 });
    await page.route("**/graphql", async (route) => {
      const { query } = route.request().postDataJSON() as { query: string };
      if (query.includes("refreshToken(")) {
        await route.fulfill({
          json: {
            errors: [
              { message: "Session expired", extensions: { code: "REFUSED" } },
            ],
          },
        });
      } else {
        await route.fulfill({ status: 401, json: {} });
      }
    });
    await button(page, "Growth").click();
    await expect(heading(page, "Keep your unsynced entries")).toBeVisible();
    await expect(page.locator("[data-rune-a11y]")).not.toContainText("River");
    await page.unroute("**/graphql");
    await page.evaluate(() => window.dispatchEvent(new Event("allow-storage")));
    await button(page, "Retry").click();
    await expect(field(page, "Email address")).toBeVisible();
    await signIn(page, email);
    await expect(button(page, /^Edit Diaper at /u)).toHaveCount(1);
    await reloadRune(page);
    await expect(button(page, /^Edit Diaper at /u)).toHaveCount(1);
  });

  test("two tabs renew the same expired session only once", async ({
    page,
    context,
  }) => {
    await openLog(page);
    const other = await context.newPage();
    await openRune(other);
    await expect(button(other, "Diaper")).toBeEnabled();
    const blocked = Promise.withResolvers<void>();
    let initialRequests = 0;
    let renewals = 0;
    await context.route("**/graphql", async (route) => {
      const request = route.request();
      const { query } = request.postDataJSON() as { query: string };
      if (query.includes("refreshToken(")) renewals += 1;
      if (initialRequests < 2 && query.includes("measurements(")) {
        initialRequests += 1;
        if (initialRequests === 2) blocked.resolve();
        await blocked.promise;
        await route.fulfill({ status: 401, json: {} });
        return;
      }
      await route.continue();
    });
    await Promise.all(
      [page, other].map((tab) => button(tab, "Growth").click())
    );
    for (const tab of [page, other]) {
      await expect(tab.getByText("No weight recorded yet")).toBeVisible({
        timeout: 15000,
      });
    }
    expect(initialRequests).toBe(2);
    expect(renewals).toBe(1);
  });

  test("a refused refresh preserves an offline entry for its original caregiver", async ({
    page,
  }) => {
    test.setTimeout(90000);
    const first = await openLog(page);
    await page.route("**/graphql", async (route) => {
      const { query } = route.request().postDataJSON() as { query: string };
      if (query.includes("logEvent(")) {
        await route.fulfill({ status: 401, json: {} });
      } else if (query.includes("refreshToken(")) {
        await route.fulfill({
          json: {
            errors: [
              { message: "Session expired", extensions: { code: "REFUSED" } },
            ],
          },
        });
      } else {
        await route.continue();
      }
    });
    await button(page, "Diaper").click();
    await expect(heading(page, "Sign in or get started")).toBeVisible({
      timeout: 15000,
    });
    await page.unroute("**/graphql");
    await openLog(page);
    const edit = /^Edit Diaper at /u;
    await expect(button(page, edit)).toHaveCount(0);
    await signOut(page);
    await expect(field(page, "Email address")).toBeVisible();
    await signIn(page, first);
    await expect(button(page, edit)).toHaveCount(1, { timeout: 15000 });
    await expect
      .poll(() =>
        page.evaluate(
          () =>
            Object.keys(localStorage).filter((key) =>
              key.startsWith("bubsie:rune:queue:")
            ).length
        )
      )
      .toBe(0);
    await reloadRune(page);
    await expect(button(page, edit)).toHaveCount(1);
  });
});

test("a shared week survives email sign-in and a new family's setup", async ({
  page,
}) => {
  await openLog(page, "/rune?view=week&week=2026-03-10");
  await expect(
    page.getByRole("navigation", { name: "History views" })
  ).toBeVisible();
  await expect(page).toHaveURL(/\/rune\?view=week&week=2026-03-08$/u);
  await expect(button(page, /^Choose week, Mar 8/u)).toBeVisible();
});

test("a pairing request follows the email into a new tab without retaining its token", async ({
  page,
  context,
}) => {
  await openRune(page, "/rune?%61pprove=ABCD-EFGH");
  await expect(heading(page, "Pair a device")).toBeVisible();
  await expect(page).toHaveURL(/\/rune$/u);
  await button(page, "Sign in to approve").click();
  const link = await requestEmail(page, `pair-${randomUUID()}@example.test`);
  const other = await context.newPage();
  await page.close();
  await openRune(other, link);
  await expect(heading(other, "Pair a device")).toBeVisible();
  await expect(button(other, "Approve device")).toBeEnabled();
  await expect(other).toHaveURL(/\/rune$/u);
  const storage = await other.evaluate(() =>
    JSON.stringify([localStorage, sessionStorage])
  );
  expect(storage).not.toContain(new URL(link).searchParams.get("token"));
  expect(storage).not.toContain("ABCDEFGH");
});

test("an invited caregiver joins the same log and can undo a quick entry", async ({
  page,
  browser,
}) => {
  await openLog(page);
  await button(page, "Diaper").click();
  await openSheet(button(page, "Settings"), "Profile");
  const email = `partner-${randomUUID()}@example.test`;
  await enter(page, "Partner's email", email);
  await button(page, "Send invite").click();
  await expect(page.getByText("Invitation sent")).toBeVisible();
  const partner = await browser.newPage();
  try {
    await partner.addInitScript(() => {
      Object.defineProperty(globalThis, "RUNE_AUTOMATION", { value: true });
    });
    await openRune(partner, await emailLink(email, page.url()));
    await expect(heading(partner, "Join your partner")).toBeVisible();
    await expect(partner).toHaveURL(/\/rune$/u);
    await button(partner, "Join family").click();
    const diaper = button(partner, /^Edit Diaper at /u);
    await expect(diaper).toHaveCount(1);
    await button(partner, "Diaper").click();
    await expect(diaper).toHaveCount(2);
    await button(partner, "Undo").click();
    await expect(diaper).toHaveCount(1);
    await reloadRune(partner);
    await expect(button(partner, "Diaper")).toBeEnabled();
    await expect(diaper).toHaveCount(1);
  } finally {
    await partner.close();
  }
});

async function startSleepOnDashboard(page: Page) {
  const email = await openLog(page);
  await page.goto("/auth/login");
  await field(page, "Email address").fill(email);
  await button(page, "Send magic link").click();
  await expect(heading(page, "Check your email")).toBeVisible();
  const { url } = await extractMagicLinkToken(email);
  expect(new URL(url, page.url()).origin).toBe(new URL(page.url()).origin);
  await page.goto(url);
  await button(page, "Sleep").click();
  const row = button(page, /^Sleep, Crib\. started .*in progress\.$/u);
  await expect(row).toBeVisible();
  return row;
}

async function editorLayout(
  page: Page,
  size: { width: number; height: number }
) {
  await page.setViewportSize(size);
  const sheet = page.getByRole("dialog", { name: "Edit entry" });
  await expect
    .poll(async () => (await sheet.boundingBox())?.width)
    .toBeCloseTo(size.width, 0);
  // On mobile Chrome the width can update a frame before 100dvh catches up.
  // A clipped sheet would hide the title and shift every control we compare.
  await expect(sheet).toBeInViewport({ ratio: 0.999 });
  const controls = [
    sheet,
    button(page, "Close"),
    sheet.getByRole("textbox", { name: /^Notes/u }),
    button(page, "Delete"),
    button(page, "Save"),
  ];
  return Promise.all(
    controls.map(async (control) => {
      const rect = await control.boundingBox();
      if (!rect) throw new Error(`Missing editor control ${control}`);
      return { control: control.toString(), rect };
    })
  );
}

test("Rune matches the web sleep editor on tall and short phones", async ({
  page,
}) => {
  test.setTimeout(90_000);
  await page.emulateMedia({ reducedMotion: "reduce" });
  const tall = { width: 449, height: 910 };
  const sizes = [
    tall,
    { width: 390, height: 844 },
    { width: 320, height: 568 },
  ];
  await page.setViewportSize(tall);
  const sleep = await startSleepOnDashboard(page);
  await sleep.click();
  const reference = [];
  for (const size of sizes) {
    reference.push({ size, controls: await editorLayout(page, size) });
  }

  await page.setViewportSize(tall);
  await openRune(page);
  await (
    await scrollToButton(page, /^Edit Sleep at .*in progress, Crib/u)
  ).click();
  for (const { size, controls } of reference) {
    const actual = await editorLayout(page, size);
    for (const [i, { control, rect }] of actual.entries()) {
      const expected = controls[i].rect;
      // WebKit and the canvas can round a control's bounds a CSS pixel apart.
      for (const key of ["x", "y", "width", "height"] as const) {
        expect(
          Math.abs(rect[key] - expected[key]),
          `${control} ${key} at ${size.width}×${size.height}`
        ).toBeLessThanOrEqual(1);
      }
    }
  }
});

test("a timer started on the Next.js dashboard can be finished and edited in Rune", async ({
  page,
}) => {
  await startSleepOnDashboard(page);

  await openRune(page);
  await expect(button(page, /^Edit Sleep at .*in progress, Crib/u)).toHaveCount(
    1
  );
  await button(page, "Done").click();
  await expect(button(page, "Done")).toHaveCount(0);
  await openSheet(await scrollToButton(page, /^Edit Sleep at /u), "Edit entry");
  await field(page, "Notes (optional)").fill("Morning nap");
  await button(page, "Save").click();
  await expect(button(page, /^Edit Sleep at .*Morning nap$/u)).toHaveCount(1);

  await page.goto("/dashboard");
  await expect(
    button(page, /^Sleep, Crib.*Note: Morning nap\.$/u)
  ).toBeVisible();
  await expect(button(page, /^Sleep, Crib/u)).toHaveCount(1);
  await expect(button(page, /^Done, Sleep/u)).toHaveCount(0);
});

test("two babies keep separate entries through editing, undo and reload", async ({
  page,
}) => {
  await openLog(page);
  const diaper = button(page, /^Edit Diaper at /u);
  await button(page, "Diaper").click();
  await expect(diaper).toHaveCount(1);
  await openSheet(await openSetting(page, "+ Add baby"), "Add a baby");
  await enter(page, "Name", "Aspen");
  await button(page, "Boy").click();
  await button(page, "Add baby").click();
  await expect(heading(page, "Aspen")).toBeVisible();
  await expect(button(page, "Diaper")).toBeEnabled();
  await expect(diaper).toHaveCount(0);

  await button(page, "History").click();
  await openSheet(button(page, "Add past entry"), "Add entry");
  await button(page, "Note").click();
  await enter(page, "Note", "First smile");
  await button(page, "Add").click();
  await openSheet(
    await scrollToButton(page, /^Edit Note at .*First smile/u),
    "Edit entry"
  );
  await field(page, "Note").fill("First smile after bath");
  await button(page, "Save").click();
  const note = await scrollToButton(
    page,
    /^Edit Note at .*First smile after bath/u
  );
  await openSheet(note, "Edit entry");
  await button(page, "Delete").click();
  await expect(heading(page, "Edit entry")).toBeVisible();
  await button(page, "Tap again to delete").click();
  await expect(note).toHaveCount(0);
  await button(page, "Undo").click();
  await expect(note).toHaveCount(1);
  await (await openSetting(page, "River")).click();
  await expect(diaper).toHaveCount(1);
  await expect(note).toHaveCount(0);
  await reloadRune(page);
  await expect(heading(page, "River")).toBeVisible();
  await expect(diaper).toHaveCount(1);
  await (await openSetting(page, "Aspen")).click();
  await expect(note).toHaveCount(1);
  await expect(diaper).toHaveCount(0);
});

test("a pump timer keeps its exact amount in History after reload", async ({
  page,
}) => {
  await openLog(page);
  await button(page, "Pump").click();
  await button(page, "Start pumping, left side").click();
  await button(page, "Done").click();
  await expect(
    page.getByRole("group", { name: "How much did you pump?" })
  ).toBeVisible();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page.getByText(/^Pump finished/u)).toHaveCount(0);
  await button(page, "millilitres").click();
  await button(page, "Pick amount").click();
  await enter(page, "Exact amount (ml)", "91");
  await button(page, "Save").click();
  await expect(
    page.getByText(/^Pump finished · .* · (91 ml|3\.1 oz)$/u)
  ).toBeVisible();
  const pump = button(page, /^Edit Pump at .*(91 ml|3\.1 oz)/u);
  await expect(pump).toHaveCount(1);
  await expect(button(page, "Start pumping, both sides")).toBeEnabled();
  await button(page, "History").click();
  await expect(pump).toHaveCount(1);
  await reloadRune(page);
  await expect(pump).toHaveCount(1);
  await expect(button(page, /^Edit Pump at /u)).toHaveCount(1);
  await openSheet(pump, "Edit entry");
  await button(page, "Pick amount").click();
  const amount = page.getByRole("textbox", { name: /^Exact amount/u });
  const inOunces = (await amount.getAttribute("aria-label"))?.includes("oz");
  expect(
    Math.round(Number(await amount.inputValue()) * (inOunces ? 29.5735 : 1))
  ).toBe(91);
});

test("the growth chart announces each reading as the keyboard moves between dates", async ({
  page,
}) => {
  await openLog(page);
  await (await openSetting(page, "kg and cm")).click();
  await openSheet(await scrollToButton(page, "Edit River"), "Edit baby");
  await openSheet(button(page, "Birthday"), "Choose a date");
  await expect(button(page, "Next day")).toBeDisabled();
  await button(page, "Previous day").click();
  await button(page, "Use date").click();
  await enter(page, "Birth weight (kg)", "3.25");
  await button(page, "Save").click();
  await waitForSheet(page, "Profile");
  await button(page, "Close").click();
  await button(page, "Growth").click();
  await expect(
    page.locator("#growth-readout").getByText("3.25 kg", { exact: true })
  ).toBeVisible();
  await openSheet(
    await scrollToButton(page, "Add measurement"),
    "Add measurement"
  );
  await enter(page, "Weight (kg)", "3.34");
  await button(page, "Save").click();
  const chart = page.getByRole("slider", {
    name: "Weight chart, 2 measurements",
  });
  await expect(chart).toHaveAttribute(
    "aria-valuetext",
    /3\.34 kg · .*percentile/u
  );
  await focusSlider(page);
  await page.keyboard.press("ArrowLeft");
  await expect(chart).toHaveAttribute(
    "aria-valuetext",
    /3\.25 kg · .*percentile/u
  );
  await page.keyboard.press("ArrowLeft");
  await expect(chart).toHaveAttribute("aria-valuenow", "0");
  await page.keyboard.press("End");
  await expect(chart).toHaveAttribute(
    "aria-valuetext",
    /3\.34 kg · .*percentile/u
  );
  await page.keyboard.press("ArrowRight");
  await expect(chart).toHaveAttribute("aria-valuenow", "1");
});

test("growth records support all three charts, edits and confirmed removal", async ({
  page,
}) => {
  await openLog(page);
  await button(page, "Growth").click();
  await (await scrollToButton(page, "kg and cm")).click();
  await openSheet(
    await scrollToButton(page, "Add measurement"),
    "Add measurement"
  );
  await enter(page, "Weight (kg)", "3.52");
  await enter(page, "Length (cm)", "52.5");
  await enter(page, "Head circumference (cm)", "35.3");
  await button(page, "Save").click();
  await expect(
    page.locator("#growth-readout").getByText("3.52 kg", { exact: true })
  ).toBeVisible();
  await (await scrollToButton(page, "Length")).click();
  await expect(page.getByText("52.5 cm", { exact: true })).toBeVisible();
  await button(page, "Head").click();
  await expect(page.getByText("35.3 cm", { exact: true })).toBeVisible();
  const edit = /^Edit measurement,/u;
  await openSheet(await scrollToButton(page, edit), "Edit measurement");
  await scrollToControl(page, field(page, "Notes (optional)"));
  await enter(page, "Notes (optional)", "At the clinic");
  await button(page, "Save").click();
  await expect(button(page, edit)).toHaveAccessibleDescription(
    /At the clinic/u
  );
  await reloadRune(page);
  await expect(button(page, edit)).toHaveAccessibleDescription(
    /At the clinic/u
  );
  await openSheet(await scrollToButton(page, edit), "Edit measurement");
  await button(page, "Delete measurement").click();
  await expect(
    page.getByRole("dialog", { name: "Edit measurement" })
  ).toBeVisible();
  await button(page, "Tap again to delete").click();
  await expect(
    page.getByText(/^No (?:weight|head circumference) recorded yet/u)
  ).toBeVisible();
  await reloadRune(page);
  await expect(page.getByText("No weight recorded yet")).toBeVisible();
});

test(
  "register, use and remove a resident passkey",
  { tag: "@cdp" },
  async ({ page, context }, testInfo) => {
    const cdp = await context.newCDPSession(page);
    await cdp.send("WebAuthn.enable");
    await cdp.send("WebAuthn.addVirtualAuthenticator", {
      options: {
        automaticPresenceSimulation: true,
        hasResidentKey: true,
        hasUserVerification: true,
        isUserVerified: true,
        protocol: "ctap2",
        transport: "internal",
      },
    });
    if (testInfo.project.name === "mobile-chrome") {
      await page.addInitScript(() => {
        for (const name of [
          "parseCreationOptionsFromJSON",
          "parseRequestOptionsFromJSON",
        ]) {
          Object.defineProperty(PublicKeyCredential, name, {
            value: undefined,
          });
        }
        Object.defineProperty(PublicKeyCredential.prototype, "toJSON", {
          value: undefined,
        });
      });
    }
    await openLog(page);
    await openSheet(await openSetting(page, "Passkeys"), "Passkeys");
    await field(page, "Name (optional)").click();
    await page.keyboard.type("Test device");
    await button(page, "Add passkey").click();
    await expect(button(page, "Remove Test device")).toBeVisible({
      timeout: 15000,
    });
    await button(page, "Close").click();
    await button(page, "Close").click();
    // The virtual authenticator automatically accepts a matching suggestion.
    // Exercise the explicit button first on a browser without suggestions.
    await page.evaluate(() => {
      PublicKeyCredential.isConditionalMediationAvailable = () =>
        Promise.resolve(false);
    });
    await signOut(page);
    await button(page, "Sign in with a passkey").click();
    await expect(button(page, "Diaper")).toBeEnabled({ timeout: 15000 });
    await page.evaluate(() => {
      PublicKeyCredential.isConditionalMediationAvailable = () =>
        Promise.resolve(true);
    });
    await signOut(page);
    await expect(button(page, "Diaper")).toBeEnabled({ timeout: 15000 });
    await openSheet(await openSetting(page, "Passkeys"), "Passkeys");
    await button(page, "Remove Test device").click();
    await waitForSheet(page, "Remove this passkey?", "alertdialog");
    await button(page, "Remove passkey").click();
    await expect(
      page.getByText("No passkeys yet. Add one above for faster sign in.")
    ).toBeVisible();
  }
);

test("the signed-out privacy policy is readable offline from the app's accessible tree", async ({
  page,
  context,
}) => {
  await openRune(page);
  await expect(heading(page, "Sign in or get started")).toBeVisible();
  await context.setOffline(true);
  await (await scrollToButton(page, "Privacy policy")).click();
  await expect(heading(page, "Privacy policy")).toBeVisible();
  await expect(heading(page, "Who can see your log")).toBeVisible();
  await expect(
    heading(page, "Your choices and account deletion")
  ).toBeAttached();
  await button(page, "Back").click();
  await expect(heading(page, "Sign in or get started")).toBeVisible();
});

test("a caregiver can review, cancel and permanently delete a Rune account in Settings", async ({
  page,
  context,
}) => {
  const email = await openLog(page);
  const second = await context.newPage();
  await openRune(second);
  await expect(button(second, "Diaper")).toBeEnabled();
  await (await openSetting(page, "Delete account")).click();
  await expect(heading(page, "Delete account")).toBeVisible();
  await (await scrollToButton(page, "Send deletion code")).click();
  await expect(heading(page, "Check your email")).toBeVisible();
  const code = await deletionCode(email);
  await enter(page, "Deletion code", code);
  await button(page, "Review deletion").click();
  await expect(heading(page, "Delete your account?")).toBeVisible();
  await button(page, "Cancel").click();
  await expect(field(page, "Deletion code")).toHaveValue(code);
  await expect(button(second, "Diaper")).toBeEnabled();
  await button(page, "Review deletion").click();
  await button(page, "Permanently delete account").click();
  await expect(heading(page, "Account deleted")).toBeVisible();
  await expect(heading(second, "Sign in or get started")).toBeVisible({
    timeout: 15000,
  });
  await button(page, "Continue").click();
  await expect(heading(page, "Sign in or get started")).toBeVisible();
  await reloadRune(page);
  await expect(heading(page, "Sign in or get started")).toBeVisible();
  expect(await page.evaluate(() => JSON.stringify(localStorage))).not.toContain(
    email
  );
});

test("the public deletion page works after uninstall and clears only that account's browser records", async ({
  page,
  context,
}) => {
  const email = await openLog(page);
  const web = await context.newPage();
  await web.goto("/account/delete");
  const account = web.getByRole("textbox", { name: "Account email" });
  await expect(account).toHaveValue("");
  await account.fill(email);
  await web.getByRole("button", { name: "Send deletion code" }).click();
  const input = web.getByRole("textbox", { name: "Deletion code" });
  await expect(input).toBeVisible();
  await input.fill(await deletionCode(email));
  await web.getByRole("checkbox").check();
  await web.evaluate(() => {
    const user = JSON.parse(localStorage.getItem("bubsie:rune:session") ?? "{}")
      .tokens.user.id as string;
    for (const owner of [user, "elsewhere"]) {
      localStorage.setItem(`bubsie_outbox:${owner}:other`, "unsynced");
      localStorage.setItem(`bubsie_cache:${owner}:baby`, "saved");
      localStorage.setItem(
        `bubsie:rune:queue:${owner}`,
        JSON.stringify({ owner: { user: owner }, entries: [] })
      );
    }
  });
  await web.getByRole("button", { name: "Permanently delete account" }).click();
  await expect(
    web.getByRole("heading", { name: "Account deleted" })
  ).toBeVisible();
  await expect(heading(page, "Sign in or get started")).toBeVisible({
    timeout: 15000,
  });
  const keys = await web.evaluate(() =>
    Object.keys(localStorage)
      .filter(
        (key) =>
          key.startsWith("bubsie_outbox:") ||
          key.startsWith("bubsie_cache:") ||
          key.startsWith("bubsie:rune:queue:")
      )
      .sort()
  );
  expect(keys).toStrictEqual([
    "bubsie:rune:queue:elsewhere",
    "bubsie_cache:elsewhere:baby",
    "bubsie_outbox:elsewhere:other",
  ]);
  expect(await web.evaluate(() => JSON.stringify(localStorage))).not.toContain(
    email
  );
});

test("Rune restores a removed child and their history", async ({
  page,
}, testInfo) => {
  await openLog(page);
  await button(page, "Diaper").click();
  const entry = button(page, /^Edit Diaper at /u);
  await expect(entry).toHaveCount(1);
  await (await openSetting(page, "Remove River")).click();
  const dialog = await waitForSheet(page, "Remove child?", "alertdialog");
  await expect(dialog).toContainText("Remove River");
  await page.screenshot({ path: testInfo.outputPath("rune-confirm.png") });
  await button(page, "Cancel").click();
  await (await scrollToButton(page, "Remove River")).click();
  await waitForSheet(page, "Remove child?", "alertdialog");
  const remove = button(page, "Remove child");
  await expect(remove).toHaveCount(0);
  await button(page, "Continue").click();
  const input = field(page, "Enter River to remove");
  await expect(remove).toBeDisabled();
  await input.fill("river");
  await expect(remove).toBeDisabled();
  await input.fill("River");
  await expect(remove).toBeEnabled();
  await button(page, "Cancel").click();
  await (await scrollToButton(page, "Remove River")).click();
  await waitForSheet(page, "Remove child?", "alertdialog");
  await button(page, "Continue").click();
  await expect(remove).toBeDisabled();
  await input.fill("  River  ");
  await expect(remove).toBeEnabled();
  await page.screenshot({ path: testInfo.outputPath("rune-typed.png") });
  await remove.click();
  await expect(button(page, "Restore River")).toBeVisible();
  await reloadRune(page);
  const restore = await scrollToButton(page, "Restore River");
  await page.screenshot({ path: testInfo.outputPath("rune-removed.png") });
  await restore.click();
  await expect(heading(page, "River")).toBeVisible();
  await expect(entry).toHaveCount(1);
  await page.screenshot({ path: testInfo.outputPath("rune-restored.png") });
});
