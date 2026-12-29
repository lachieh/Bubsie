import type { Page } from "@playwright/test";

import { test, expect } from "./fixtures/auth";
import { extractMagicLinkToken } from "./fixtures/mailpit";

const API_URL = process.env.API_URL || "http://localhost:4000/graphql";

const CREATE_HOUSEHOLD = `mutation { createHousehold { id } }`;
const ADD_BABY = `
  mutation AddBaby($name: String!, $birthDate: String!) {
    addBaby(name: $name, birthDate: $birthDate) { id }
  }
`;

async function provisionBaby(token: string) {
  const post = (query: string, variables?: Record<string, unknown>) =>
    fetch(API_URL, {
      body: JSON.stringify({ query, variables }),
      headers: {
        Authorization: `Bearer ${token}`,
        "Content-Type": "application/json",
      },
      method: "POST",
    }).then(async (r) => {
      const json = await r.json();
      if (json.errors) {
        throw new Error(json.errors[0].message);
      }
      return json.data;
    });

  await post(CREATE_HOUSEHOLD);
  const { addBaby } = await post(ADD_BABY, {
    birthDate: new Date(Date.now() - 30 * 24 * 60 * 60 * 1000)
      .toISOString()
      .slice(0, 10),
    name: "Test Baby",
  });
  return { firstId: addBaby.id, post };
}

test.describe("Profile sheet — overflow handling", () => {
  test("close button stays visible on a short viewport", async ({
    page,
    signInWithMagicLink,
    testEmail,
  }) => {
    await signInWithMagicLink(testEmail);
    const token = await page.evaluate(() =>
      localStorage.getItem("bubsie_token")
    );
    if (!token) throw new Error("No token after sign-in");
    await provisionBaby(token);

    // Force a short viewport so the profile sheet content overflows.
    await page.setViewportSize({ height: 500, width: 375 });
    await page.goto("/dashboard");
    await expect(
      page.getByRole("heading", { name: "Log Activity" })
    ).toBeVisible({ timeout: 10_000 });

    await page.getByRole("button", { name: "Settings" }).click();

    const sheet = page.getByRole("dialog", { name: "Profile" });
    await expect(sheet).toBeVisible();

    const closeButton = sheet.getByRole("button", { name: "Close profile" });

    // The close button must be visible AND fully inside the viewport — not
    // pushed off the top of the screen by overlong content.
    await expect(closeButton).toBeVisible();
    await expect(closeButton).toBeInViewport({ ratio: 1 });

    // The sheet itself must not extend above the top of the viewport.
    const sheetBox = await sheet.boundingBox();
    expect(sheetBox).not.toBeNull();
    expect(sheetBox!.y).toBeGreaterThanOrEqual(0);

    // Clicking close dismisses the sheet.
    await closeButton.click();
    await expect(sheet).toBeHidden({ timeout: 5000 });
  });

  test("close button is reachable after scrolling profile content", async ({
    page,
    signInWithMagicLink,
    testEmail,
  }) => {
    await signInWithMagicLink(testEmail);
    const token = await page.evaluate(() =>
      localStorage.getItem("bubsie_token")
    );
    if (!token) throw new Error("No token after sign-in");
    await provisionBaby(token);

    await page.setViewportSize({ height: 500, width: 375 });
    await page.goto("/dashboard");
    await expect(
      page.getByRole("heading", { name: "Log Activity" })
    ).toBeVisible({ timeout: 10_000 });

    await page.getByRole("button", { name: "Settings" }).click();
    const sheet = page.getByRole("dialog", { name: "Profile" });
    await expect(sheet).toBeVisible();

    // Scroll the sheet's interior all the way down. The body of the sheet
    // is the first scrollable descendant; the header containing the close
    // button is a sibling and should not scroll with it.
    await sheet.evaluate((el) => {
      const scroller = el.querySelector<HTMLElement>(".overflow-y-auto");
      if (scroller) scroller.scrollTop = scroller.scrollHeight;
    });

    // Close button is still pinned in the header — visible, in viewport,
    // and clickable.
    const closeButton = sheet.getByRole("button", { name: "Close profile" });
    await expect(closeButton).toBeVisible();
    await expect(closeButton).toBeInViewport({ ratio: 1 });

    await closeButton.click();
    await expect(sheet).toBeHidden({ timeout: 5000 });
  });

  test("sheet fits within the viewport on a typical mobile size", async ({
    page,
    signInWithMagicLink,
    testEmail,
  }) => {
    await signInWithMagicLink(testEmail);
    const token = await page.evaluate(() =>
      localStorage.getItem("bubsie_token")
    );
    if (!token) throw new Error("No token after sign-in");
    await provisionBaby(token);

    // iPhone SE-ish — height where overflow used to happen.
    await page.setViewportSize({ height: 667, width: 375 });
    await page.goto("/dashboard");
    await expect(
      page.getByRole("heading", { name: "Log Activity" })
    ).toBeVisible({ timeout: 10_000 });

    await page.getByRole("button", { name: "Settings" }).click();
    const sheet = page.getByRole("dialog", { name: "Profile" });
    // The panel is visible before its slide-in animation has finished.
    await expect(sheet).toBeInViewport({ ratio: 1 });
  });
});

test("Settings opened during a slow first load stays open", async ({
  page,
  signInWithMagicLink,
  testEmail,
}) => {
  await signInWithMagicLink(testEmail);
  const token = await page.evaluate(() => localStorage.getItem("bubsie_token"));
  if (!token) throw new Error("No token after sign-in");
  await provisionBaby(token);
  const opened = Promise.withResolvers<void>();
  await page.route(API_URL, async (route) => {
    const body = route.request().postData();
    if (body?.includes("myBabies { id name birthDate gender }"))
      await opened.promise;
    await route.continue();
  });
  await page.goto("/dashboard");
  await page.getByRole("button", { name: "Settings" }).click();
  const sheet = page.getByRole("dialog", { name: "Profile" });
  await expect(sheet).toBeVisible();
  opened.resolve();
  await expect(page.getByRole("heading", { name: "Test Baby" })).toBeAttached();
  await expect(sheet).toBeVisible();
});

test("remove and restore the last child from Settings", async ({
  page,
  signInWithMagicLink,
  testEmail,
}, testInfo) => {
  await signInWithMagicLink(testEmail);
  const token = await page.evaluate(() => localStorage.getItem("bubsie_token"));
  if (!token) throw new Error("No token after sign-in");
  await provisionBaby(token);
  await page.goto("/dashboard");
  await page.getByRole("button", { name: "Settings" }).click();
  const remove = page.getByRole("button", { name: "Remove Test Baby" });
  await remove.click();
  const dialog = page.getByRole("alertdialog", { name: "Remove Test Baby?" });
  await expect(dialog).toContainText("History and measurements are saved");
  await dialog.scrollIntoViewIfNeeded();
  await page.screenshot({ path: testInfo.outputPath("confirm.png") });
  await dialog.getByRole("button", { name: "Cancel" }).click();
  await remove.click();
  const next = dialog.getByRole("button", { name: "Continue" });
  const input = dialog.getByRole("textbox", {
    name: "Enter Test Baby to remove",
  });
  await expect(remove).toHaveCount(0);
  await next.click();
  await expect(remove).toBeDisabled();
  await input.fill("test baby");
  await expect(remove).toBeDisabled();
  await input.fill("Test Baby");
  await expect(remove).toBeEnabled();
  await dialog.getByRole("button", { name: "Cancel" }).click();
  await remove.click();
  await next.click();
  await expect(input).toHaveValue("");
  await input.fill("  Test Baby  ");
  await expect(remove).toBeEnabled();
  await page.screenshot({ path: testInfo.outputPath("typed.png") });
  await remove.click();
  const restore = page.getByRole("button", { name: "Restore Test Baby" });
  await expect(restore).toBeVisible({ timeout: 15000 });
  await page.screenshot({ path: testInfo.outputPath("removed.png") });
  await restore.click();
  await expect(
    page.getByRole("heading", { name: "Log Activity" })
  ).toBeVisible();
  await page.getByRole("button", { name: "Settings" }).click();
  await expect(remove).toBeVisible();
  await page.screenshot({ path: testInfo.outputPath("restored.png") });
});

test("a caregiver change closes the original draft and exits setup on restoration", async ({
  page,
  signInWithMagicLink,
  testEmail,
  request,
}) => {
  await signInWithMagicLink(testEmail);
  const token = await page.evaluate(() => localStorage.getItem("bubsie_token"));
  if (!token) throw new Error("No token after sign-in");
  await provisionBaby(token);
  const post = async (
    query: string,
    auth: string,
    variables: Record<string, unknown> = {}
  ) => {
    const response = await request.post(API_URL, {
      headers: { Authorization: `Bearer ${auth}` },
      data: { query, variables },
    });
    const result = await response.json();
    expect(result.errors).toBeUndefined();
    return result.data;
  };
  const family = await post(
    "query{myHousehold{inviteCode} myBabies{id}}",
    token
  );
  const email = `partner-${testEmail}`;
  await post("mutation($email:String!){requestMagicLink(email:$email)}", "", {
    email,
  });
  const magic = await extractMagicLinkToken(email);
  const session = await post(
    "mutation($token:String!){verifyMagicLink(token:$token){token}}",
    "",
    { token: magic.token }
  );
  const partner = session.verifyMagicLink.token;
  await post(
    "mutation($code:String!){joinHousehold(inviteCode:$code){id}}",
    partner,
    { code: family.myHousehold.inviteCode }
  );
  const sibling = await post(ADD_BABY, partner, {
    name: "Aspen",
    birthDate: "2026-10-01",
  });
  const change = async (id: string, name: string, archived: boolean) => {
    await post(
      "mutation($id:String!,$name:String!,$archive:Boolean!){setBabyArchived(id:$id,name:$name,confirmedName:$name,archived:$archive)}",
      partner,
      { id, name, archive: archived }
    );
    await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  };
  await page.goto("/dashboard");
  await expect(page.getByRole("heading", { name: "Test Baby" })).toBeVisible();
  await page.getByRole("button", { name: "Settings" }).click();
  const siblingRemove = page.getByRole("button", { name: "Remove Aspen" });
  await expect(siblingRemove).toBeVisible();
  await change(sibling.addBaby.id, "Aspen", true);
  await expect(siblingRemove).toHaveCount(0);
  await expect(
    page.getByRole("button", { name: "Restore Aspen" })
  ).toBeVisible();
  await change(sibling.addBaby.id, "Aspen", false);
  await expect(siblingRemove).toBeVisible();
  await page.goto("/history/list");
  await page.getByRole("button", { name: "Add past entry" }).click();
  const draft = page.getByRole("dialog", { name: "Add entry" });
  await expect(draft).toBeVisible();
  await change(family.myBabies[0].id, "Test Baby", true);
  await expect(draft).toHaveCount(0);
  await change(sibling.addBaby.id, "Aspen", true);
  await expect(
    page.getByRole("button", { name: "Restore Aspen" })
  ).toBeVisible();
  await change(sibling.addBaby.id, "Aspen", false);
  await expect(
    page.getByRole("heading", { name: "Log Activity" })
  ).toBeVisible();
});

test("a visible station resumes after the last child returns", async ({
  page,
  signInWithMagicLink,
  testEmail,
  request,
}) => {
  await signInWithMagicLink(testEmail);
  const token = await page.evaluate(() => localStorage.getItem("bubsie_token"));
  if (!token) throw new Error("No token after sign-in");
  await provisionBaby(token);
  const post = async (query: string) => {
    const response = await request.post(API_URL, {
      headers: { Authorization: `Bearer ${token}` },
      data: { query },
    });
    const result = await response.json();
    expect(result.errors).toBeUndefined();
    return result.data;
  };
  const { myBabies } = await post("query {myBabies{id}}");
  const change = (archived: boolean) =>
    post(
      `mutation {setBabyArchived(id:"${myBabies[0].id}",name:"Test Baby",confirmedName:"Test Baby",archived:${archived})}`
    );
  await change(true);
  await page.clock.install();
  await page.goto("/station");
  await expect(
    page.getByText("Waiting for a caregiver", { exact: false })
  ).toBeVisible();
  await change(false);
  await page.clock.fastForward(61000);
  await expect(page.getByText("Test Baby", { exact: true })).toBeVisible();
});

async function seedUnassignedEntry(
  page: Page,
  type: "note" | "sleep" = "note"
) {
  await expect(page.getByRole("heading", { name: "Test Baby" })).toBeVisible();
  return page.evaluate((eventType) => {
    const cache = Object.keys(localStorage).find(
      (key) => key.startsWith("bubsie_cache:") && key.endsWith(":baby")
    );
    if (!cache) throw new Error("Child cache missing");
    const id = crypto.randomUUID();
    const startedAt = new Date().toISOString();
    const event = {
      id,
      startedAt,
      endedAt: eventType === "note" ? startedAt : null,
      metadata:
        eventType === "note" ? JSON.stringify({ text: "First smile" }) : "{}",
      type: eventType,
    };
    const entry = {
      event,
      id,
      detached: false,
      op: "create",
      status: "ready",
      exists: "no",
      version: 1,
      sentVersion: 0,
      sentPatch: {},
      patch: {},
      sentOp: null,
      requestId: null,
    };
    localStorage.setItem(
      `bubsie_outbox:${cache.split(":")[1]}:legacy`,
      JSON.stringify({ v: 1, hidden: [], outbox: { [id]: entry } })
    );
    return id;
  }, type);
}

test("unassigned offline timers remain hidden across reload until the caregiver assigns them", async ({
  page,
  signInWithMagicLink,
  testEmail,
}) => {
  await signInWithMagicLink(testEmail);
  const token = await page.evaluate(() => localStorage.getItem("bubsie_token"));
  if (!token) throw new Error("No token after sign-in");
  await provisionBaby(token);
  await page.goto("/dashboard");
  await expect(
    page.getByRole("heading", { name: "Log Activity" })
  ).toBeVisible();
  await seedUnassignedEntry(page, "sleep");
  await page.goto("/history/list");
  const empty = page.getByText(/Nothing logged yet/u);
  await expect(empty).toBeVisible();
  await page.reload();
  await expect(empty).toBeVisible();
  await page.goto("/dashboard");
  await page.getByRole("button", { name: "Settings" }).click();
  const assign = page.getByRole("button", { name: "Save for Test Baby" });
  await assign.click();
  await expect(assign).toHaveCount(0);
  await page.goto("/history/list");
  await expect(
    page.getByRole("button", { name: /sleep/i }).first()
  ).toBeVisible();
  await page.reload();
  await expect(
    page.getByRole("button", { name: /sleep/i }).first()
  ).toBeVisible();
});

// A paired session has the same canManageBabies=false as a refreshed
// pre-migration login. Leaving station mode does not change that permission.
async function pairStation(
  page: Page,
  post: Awaited<ReturnType<typeof provisionBaby>>["post"]
) {
  await page.goto("/auth/device");
  const code = await page.getByText(/^[A-Z2-9]{4}-[A-Z2-9]{4}$/u).innerText();
  const approval = await post(
    "mutation($code:String!){approveDeviceCode(code:$code)}",
    { code }
  );
  expect(approval.approveDeviceCode).toBe(true);
  await expect(page).toHaveURL(/\/station$/u, { timeout: 10_000 });
}

test("a non-manager can choose the second child for an offline entry after leaving station mode", async ({
  page,
  signInWithMagicLink,
  testEmail,
}) => {
  await signInWithMagicLink(testEmail);
  const token = await page.evaluate(() => localStorage.getItem("bubsie_token"));
  if (!token) throw new Error("No token after sign-in");
  const { firstId, post } = await provisionBaby(token);
  const { addBaby: second } = await post(ADD_BABY, {
    birthDate: "2026-10-01",
    name: "Aspen",
  });
  const records = () =>
    post(
      "query($a:String!,$b:String!){first:recentEvents(babyId:$a){id} second:recentEvents(babyId:$b){id babyId}}",
      { a: firstId, b: second.id }
    );
  await pairStation(page, post);
  const id = await seedUnassignedEntry(page);
  // Force a real refresh of the short-lived access token on reload.
  await page.clock.setFixedTime(new Date(Date.now() + 60 * 60 * 1000));
  const refresh = page.waitForResponse(
    (response) =>
      response.url() === API_URL &&
      response.request().postData()?.includes("mutation RefreshToken") === true
  );
  await page.reload();
  const result = await (await refresh).json();
  expect(Boolean(result.data?.refreshToken?.token)).toBe(true);
  await page.clock.setFixedTime(new Date());
  await expect(page.getByText("1 entry needs a child")).toBeVisible();
  const save = page.getByRole("button", { name: "Save for Aspen" });
  await page.goto("/history/list");
  await page.getByRole("button", { name: "Settings" }).click();
  await expect(page.getByText(testEmail)).toBeVisible();
  await expect(save).toHaveCount(0);
  await page.goto("/station");
  await page.getByRole("button", { name: "Station settings" }).click();
  await expect(save).toHaveCount(0);
  await page.getByRole("button", { name: "Exit station mode" }).click();
  await expect(
    page.getByText("Choose a child in Settings to save 1 entry")
  ).toBeVisible();
  await page.getByRole("button", { name: "Settings", exact: true }).click();
  await expect(page.getByText(testEmail)).toBeVisible();
  await expect(
    page.getByRole("button", { name: /^(Remove|Restore) /u })
  ).toHaveCount(0);
  await page.getByRole("button", { name: "Sign out", exact: true }).click();
  await page.getByRole("button", { name: "Stay signed in" }).click();
  expect(await records()).toEqual({ first: [], second: [] });
  await expect(
    page.getByRole("button", { name: "Save for Test Baby" })
  ).toBeVisible();
  await save.click();
  await expect(save).toHaveCount(0);
  await expect
    .poll(records)
    .toEqual({ first: [], second: [{ id, babyId: second.id }] });
  await page.reload();
  await page.getByRole("button", { name: "Settings" }).click();
  await expect(page.getByText(testEmail)).toBeVisible();
  await expect(
    page.getByRole("button", { name: /^(Save for|Remove|Restore) /u })
  ).toHaveCount(0);
  expect(await records()).toEqual({
    first: [],
    second: [{ id, babyId: second.id }],
  });
});

test("a legacy entry waits for an active child and a fresh choice after removal", async ({
  page,
  signInWithMagicLink,
  testEmail,
}) => {
  await signInWithMagicLink(testEmail);
  const token = await page.evaluate(() => localStorage.getItem("bubsie_token"));
  if (!token) throw new Error("No token after sign-in");
  const { firstId, post } = await provisionBaby(token);
  const archive = (archived: boolean) =>
    post(
      'mutation($id:String!,$archived:Boolean!){setBabyArchived(id:$id,name:"Test Baby",confirmedName:"Test Baby",archived:$archived)}',
      { id: firstId, archived }
    );
  await pairStation(page, post);
  const id = await seedUnassignedEntry(page);
  await page.reload();
  await page.getByRole("button", { name: "Station settings" }).click();
  await page.getByRole("button", { name: "Exit station mode" }).click();
  await page.getByRole("button", { name: "Settings", exact: true }).click();
  const save = page.getByRole("button", { name: "Save for Test Baby" });
  await expect(save).toBeVisible();
  await archive(true);
  await save.click();
  await expect(
    page.getByText(/This child is no longer available/u)
  ).toBeVisible();
  await page.goto("/dashboard");
  await expect(page).toHaveURL(/\/dashboard\/setup$/u);
  await page.reload();
  await expect(
    page.getByRole("heading", { name: "Tell us about your little one" })
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: /^(Save for|Restore|Remove) /u })
  ).toHaveCount(0);
  await archive(false);
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await expect(page.getByRole("heading", { name: "Test Baby" })).toBeVisible();
  await page.getByRole("button", { name: "Settings" }).click();
  await expect(save).toBeVisible();
  const records = () =>
    post("query($id:String!){recentEvents(babyId:$id){id}}", { id: firstId });
  expect(await records()).toEqual({ recentEvents: [] });
  await save.click();
  await expect.poll(records).toEqual({ recentEvents: [{ id }] });
});

async function switchCaregiver(
  tab: Page,
  post: Awaited<ReturnType<typeof provisionBaby>>["post"],
  email: string,
  inviteCode?: string
) {
  await post("mutation($email:String!){requestMagicLink(email:$email)}", {
    email,
  });
  const magic = await extractMagicLinkToken(email);
  const join = inviteCode ? `&join=${inviteCode}` : "";
  await tab.goto(`/auth/verify?token=${magic.token}${join}`);
  await expect(tab.getByRole("heading", { name: "Test Baby" })).toBeVisible();
}

test("refocusing after a missed storage event closes drafts from an earlier sign-in", async ({
  context,
  page,
  signInWithMagicLink,
  testEmail,
}) => {
  await signInWithMagicLink(testEmail);
  const token = await page.evaluate(() => localStorage.getItem("bubsie_token"));
  if (!token) throw new Error("No token after sign-in");
  const { post } = await provisionBaby(token);
  await page.goto("/history/list");
  await page.getByRole("button", { name: "Add past entry" }).click();
  const draft = page.getByRole("dialog", { name: "Add entry" });
  await expect(draft).toBeVisible();
  await page.evaluate(() =>
    window.addEventListener(
      "storage",
      (event) => event.stopImmediatePropagation(),
      true
    )
  );
  await switchCaregiver(await context.newPage(), post, testEmail);
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await expect(draft).toHaveCount(0);
  await expect(
    page.getByRole("button", { name: "Add past entry" })
  ).toBeEnabled();
});

test.describe("Offline caregiver changes", () => {
  // Playwright must intercept both log requests, including after the tab reloads.
  test.use({ serviceWorkers: "block" });

  test("a refocused tab keeps each caregiver's offline entries with their own account", async ({
    context,
    page,
    signInWithMagicLink,
    testEmail,
  }) => {
    await signInWithMagicLink(testEmail);
    const token = await page.evaluate(() =>
      localStorage.getItem("bubsie_token")
    );
    if (!token) throw new Error("No token after sign-in");
    const { firstId, post } = await provisionBaby(token);
    const { me, myHousehold } = await post(
      "query { me { id } myHousehold { inviteCode } }"
    );
    const pending = () =>
      page.evaluate(() =>
        Object.keys(localStorage)
          .filter((key) => key.startsWith("bubsie_outbox:"))
          .flatMap((key) => {
            const { outbox } = JSON.parse(localStorage.getItem(key) ?? "{}");
            return Object.keys(outbox).map((id) => ({
              id,
              owner: key.split(":")[1],
              type: outbox[id].event.type,
            }));
          })
      );
    const records = () =>
      post(
        `query($id:String!) {
          sleep: lastEvent(babyId: $id, type: "sleep") { id loggedById }
          diaper: lastEvent(babyId: $id, type: "diaper") { id loggedById }
        }`,
        { id: firstId }
      );

    // Keep both taps local until we can check which account owns each write.
    await page.route(API_URL, (route) =>
      route.request().postData()?.includes("mutation LogEvent")
        ? route.abort()
        : route.continue()
    );
    await page.goto("/dashboard");
    await page.getByRole("button", { name: "Sleep", exact: true }).click();
    await expect
      .poll(pending)
      .toEqual([{ id: expect.any(String), owner: me.id, type: "sleep" }]);
    const [sleep] = await pending();

    const partner = await context.newPage();
    const email = `partner-${testEmail}`;
    await switchCaregiver(partner, post, email, myHousehold.inviteCode);
    const { householdMembers } = await post(
      "query { householdMembers { id email } }"
    );
    const other = householdMembers.find(
      (member: { email: string }) => member.email === email
    );
    await page.bringToFront();
    await page.evaluate(() => window.dispatchEvent(new Event("focus")));
    await page.getByRole("button", { name: "Settings", exact: true }).click();
    await expect(
      page.locator("section").filter({ hasText: "Your account" })
    ).toContainText(email);
    await page.getByRole("button", { name: "Close profile" }).click();
    await page.getByRole("button", { name: "Diaper", exact: true }).click();
    await expect(
      page.getByText("Saving 1 entry", { exact: true })
    ).toBeVisible();
    await expect(
      page.getByRole("button", { name: "Sleep", exact: true })
    ).toBeEnabled();
    const entries = await pending();
    const diaper = entries.find((entry) => entry.type === "diaper");
    expect(entries).toHaveLength(2);
    expect(entries).toContainEqual(sleep);
    expect(diaper?.owner).toBe(other.id);
    await page.unroute(API_URL);
    await page.evaluate(() => window.dispatchEvent(new Event("online")));
    const saved = { id: diaper?.id, loggedById: other.id };
    await expect.poll(records).toEqual({ diaper: saved, sleep: null });
    await expect.poll(pending).toEqual([sleep]);

    await switchCaregiver(partner, post, testEmail);
    await page.bringToFront();
    await page.evaluate(() => window.dispatchEvent(new Event("focus")));
    await expect.poll(records).toEqual({
      diaper: saved,
      sleep: { id: sleep.id, loggedById: me.id },
    });
    await expect.poll(pending).toEqual([]);
  });

  test("a recovered diaper upload keeps a running sleep from the first server read", async ({
    page,
    signInWithMagicLink,
    testEmail,
  }) => {
    await signInWithMagicLink(testEmail);
    const token = await page.evaluate(() =>
      localStorage.getItem("bubsie_token")
    );
    if (!token) throw new Error("No token after sign-in");
    const { firstId, post } = await provisionBaby(token);
    await page.goto("/dashboard");
    const diaper = page.getByRole("button", { name: "Diaper", exact: true });
    await expect(diaper).toBeEnabled();

    const snapshot = Promise.withResolvers<void>();
    const deliver = Promise.withResolvers<void>();
    let recovering = false;
    await page.route(API_URL, async (route) => {
      const body = route.request().postData();
      if (body?.includes("mutation LogEvent")) {
        if (!recovering) return route.abort();
        await snapshot.promise;
      }
      if (recovering && body?.includes("query RecentEvents")) {
        const response = await route.fetch();
        snapshot.resolve();
        await deliver.promise;
        return route.fulfill({ response });
      }
      return route.continue();
    });
    const hasUpload = () =>
      page.evaluate(() =>
        Object.keys(localStorage).some((key) =>
          key.startsWith("bubsie_outbox:")
        )
      );
    await diaper.click();
    await expect.poll(hasUpload).toBe(true);
    const { logEvent: sleep } = await post(
      "mutation($id:String!){logEvent(babyId:$id,type:sleep,sleepMeta:{location:crib}){id}}",
      { id: firstId }
    );

    recovering = true;
    try {
      await page.reload();
      await expect.poll(hasUpload).toBe(false);
    } finally {
      deliver.resolve();
    }
    const finish = page.getByRole("button", { name: /^Done, Sleep/u });
    await expect(finish).toBeVisible();
    await finish.click();
    await expect
      .poll(async () => {
        const { recentEvents } = await post(
          "query($id:String!){recentEvents(babyId:$id){id type endedAt}}",
          { id: firstId }
        );
        return recentEvents;
      })
      .toEqual([
        { id: sleep.id, type: "sleep", endedAt: expect.any(String) },
        { id: expect.any(String), type: "diaper", endedAt: expect.any(String) },
      ]);
  });
});

test("a different parent in the same household cannot assign or discard an entry", async ({
  context,
  page,
  signInWithMagicLink,
  testEmail,
}) => {
  await signInWithMagicLink(testEmail);
  const token = await page.evaluate(() => localStorage.getItem("bubsie_token"));
  if (!token) throw new Error("No token after sign-in");
  const { post } = await provisionBaby(token);
  await page.goto("/dashboard");
  const id = await seedUnassignedEntry(page);
  await page.reload();
  await page.getByRole("button", { name: "Settings" }).click();
  const save = page.getByRole("button", { name: "Save for Test Baby" });
  await expect(save).toBeVisible();
  const { myHousehold } = await post("query { myHousehold { inviteCode } }");
  const email = `partner-${testEmail}`;
  const partner = await context.newPage();
  await switchCaregiver(partner, post, email, myHousehold.inviteCode);
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await expect(page.getByRole("dialog", { name: "Profile" })).toHaveCount(0);
  await page.getByRole("button", { name: "Settings", exact: true }).click();
  await expect(
    page.locator("section").filter({ hasText: "Your account" })
  ).toContainText(email);
  await expect(save).toHaveCount(0);
  await expect(page.getByText(/Choose a child in Settings/u)).toHaveCount(0);
  await page.getByRole("button", { name: "Sign out", exact: true }).click();
  await expect(page).toHaveURL(/\/auth\/login$/u);
  await expect(partner).toHaveURL(/\/auth\/login$/u);
  const pending = await page.evaluate((entryId) => {
    const key = Object.keys(localStorage).find((item) =>
      item.startsWith("bubsie_outbox:")
    );
    return (
      key &&
      JSON.parse(localStorage.getItem(key) ?? "{}").outbox[entryId]?.event
    );
  }, id);
  expect(pending?.id).toEqual(id);
  expect(pending).not.toHaveProperty("babyId");
  await switchCaregiver(partner, post, testEmail);
  await partner.getByRole("button", { name: "Settings" }).click();
  await expect(
    partner.getByRole("button", { name: "Save for Test Baby" })
  ).toHaveAttribute("data-entry", id);
});

test("a feed changed to solids is filed by its start and gets its end back", async ({
  page,
  signInWithMagicLink,
  testEmail,
}) => {
  await signInWithMagicLink(testEmail);
  const token = await page.evaluate(() => localStorage.getItem("bubsie_token"));
  if (!token) throw new Error("No token after sign-in");
  const { firstId, post } = await provisionBaby(token);
  const minute = 60_000;
  const started = Math.floor(Date.now() / minute - 40) * minute;
  const ended = started + 20 * minute;
  await post(
    `mutation($id: String!, $start: String!, $end: String!) {
      logEvent(babyId: $id, type: feed, startedAt: $start, endedAt: $end,
        feedMeta: { method: breast, side: left }) { id }
    }`,
    {
      end: new Date(ended).toISOString(),
      id: firstId,
      start: new Date(started).toISOString(),
    }
  );
  const clock = (at: number) =>
    new RegExp(
      new Date(at)
        .toLocaleTimeString("en-US", { hour: "numeric", minute: "2-digit" })
        .replaceAll(/\s/gu, String.raw`\s`),
      "u"
    );
  const sheet = page.getByRole("dialog", { name: "Edit entry" });
  const time = (name: string) => sheet.getByRole("slider", { name });
  const save = async () => {
    await sheet.getByRole("button", { name: "Save" }).click();
    await expect(sheet).toBeHidden();
  };

  await page.goto("/dashboard");
  await page.getByRole("button", { name: /^Feed, Breast/u }).click();
  await expect(time("Ended")).toHaveAttribute("aria-valuetext", clock(ended));
  await sheet.getByText("Solid", { exact: true }).click();
  await expect(time("Time")).toHaveAttribute("aria-valuetext", clock(started));
  await save();

  await page.getByRole("button", { name: /^Feed, Solid/u }).click();
  await sheet.getByText("Breast", { exact: true }).click();
  await expect(time("Ended")).toHaveAttribute("aria-valuetext", clock(ended));
  await time("Started").fill("-50");
  await save();
  await expect
    .poll(async () => {
      const { recentEvents } = await post(
        "query($id:String!){recentEvents(babyId:$id){startedAt endedAt}}",
        { id: firstId }
      );
      const [feed] = recentEvents;
      return {
        endedAt: Date.parse(feed.endedAt),
        startedEarlier: Date.parse(feed.startedAt) < started,
      };
    })
    .toEqual({ endedAt: ended, startedEarlier: true });
});
