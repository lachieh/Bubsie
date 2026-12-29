import { test, expect } from "./fixtures/auth";
import { extractMagicLinkToken } from "./fixtures/mailpit";

const API_URL = process.env.API_URL || "http://localhost:4000/graphql";

const CREATE_HOUSEHOLD = `mutation { createHousehold { id } }`;
const ADD_BABY = `
  mutation AddBaby($name: String!, $birthDate: String!) {
    addBaby(name: $name, birthDate: $birthDate) { id }
  }
`;

async function provisionBaby(token: string): Promise<void> {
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
  await post(ADD_BABY, {
    birthDate: new Date(Date.now() - 30 * 24 * 60 * 60 * 1000)
      .toISOString()
      .slice(0, 10),
    name: "Test Baby",
  });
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
  await page.evaluate(() => {
    const cache = Object.keys(localStorage).find(
      (key) => key.startsWith("bubsie_cache:") && key.endsWith(":baby")
    );
    if (!cache) throw new Error("Child cache missing");
    const id = crypto.randomUUID();
    const event = {
      id,
      startedAt: new Date().toISOString(),
      endedAt: null,
      metadata: "{}",
      type: "sleep",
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
  });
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
