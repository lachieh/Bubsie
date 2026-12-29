import { expect, test } from "./fixtures/auth";
import { deletionCode } from "./fixtures/mailpit";

test("the public policy and account deletion help work without sign-in", async ({
  page,
}) => {
  const external = new Set<string>();
  await page.route("**/*", async (route) => {
    const url = new URL(route.request().url());
    if (!["localhost", "127.0.0.1"].includes(url.hostname))
      external.add(url.hostname);
    await route.continue();
  });
  await page.goto("/");
  await page.getByRole("link", { name: "Privacy policy" }).click();
  await expect(
    page.getByRole("heading", { name: "Privacy policy" })
  ).toBeVisible();
  await expect(
    page.getByRole("heading", { name: "Who can see your log" })
  ).toBeVisible();
  await expect(
    page.getByText(/Hellotimber, LLC operates Bubsie/u)
  ).toBeVisible();
  await expect(
    page.getByRole("link", { name: "Contact support" })
  ).toHaveAttribute("href", "mailto:accounts@hellotimber.com");
  await page.getByRole("link", { name: "Delete account" }).click();
  await expect(page).toHaveURL(/\/account\/delete$/u);
  await expect(
    page.getByRole("textbox", { name: "Account email" })
  ).toBeEditable();
  await expect(page.getByText(/last caregiver/u)).toBeVisible();
  await expect(page.getByText(/edits or notes you added/u)).toBeVisible();
  expect([...external]).toStrictEqual([]);
});

test("a signed-out caregiver can request deletion with an international domain", async ({
  page,
  testEmail,
}) => {
  const address = testEmail.replace("bubsie.test", "bücher.test");
  await page.goto("/account/delete");
  await page.getByRole("textbox", { name: "Account email" }).fill(address);
  await page.getByRole("button", { name: "Send deletion code" }).click();
  await expect(
    page.getByRole("textbox", { name: "Deletion code" })
  ).toBeFocused();
  await expect(page.getByRole("main").getByRole("status")).toContainText(
    address
  );
});

test("a signed-in account needs a fresh code and explicit confirmation, then clears local records", async ({
  page,
  signInWithMagicLink,
  testEmail,
}) => {
  await signInWithMagicLink(testEmail);
  await expect(page).toHaveURL(/\/dashboard\/setup$/u);
  const menu = page.getByRole("navigation", { name: "Account and privacy" });
  await expect(
    menu.getByRole("link", { name: "Privacy policy" })
  ).toHaveAttribute("href", "/privacy");
  await menu.getByRole("link", { name: "Delete account" }).click();
  const email = page.getByRole("textbox", { name: "Account email" });
  await expect(email).toHaveValue(testEmail);
  await expect(email).not.toBeEditable();
  await page.getByRole("button", { name: "Send deletion code" }).click();
  const code = page.getByRole("textbox", { name: "Deletion code" });
  await expect(code).toBeFocused();
  const sent = await deletionCode(testEmail);
  const submit = page.getByRole("button", {
    name: "Permanently delete account",
  });
  await code.fill(sent === "00000000" ? "11111111" : "00000000");
  await expect(submit).toBeDisabled();
  await page.getByRole("checkbox").check();
  await code.fill(sent === "22222222" ? "33333333" : "22222222");
  await expect(page.getByRole("checkbox")).not.toBeChecked();
  await expect(submit).toBeDisabled();
  await page.getByRole("checkbox").check();
  await submit.click();
  await expect(page.getByRole("main").getByRole("alert")).toContainText(
    "incorrect or expired"
  );
  await expect(page.getByRole("checkbox")).not.toBeChecked();
  await code.fill(sent);
  await page.getByRole("checkbox").check();
  await submit.click();
  await expect(
    page.getByRole("heading", { name: "Account deleted" })
  ).toBeFocused();
  const empty = await page.evaluate(
    () =>
      !localStorage.getItem("bubsie_token") &&
      !localStorage.getItem("bubsie_refresh_token")
  );
  expect(empty).toBeTruthy();
  await page.goto("/dashboard");
  await expect(page).toHaveURL(/\/auth\/login/u);
});

test("a caregiver can finish deletion even when the browser blocks site storage", async ({
  context,
  signInWithMagicLink,
  testEmail,
}) => {
  const address = testEmail.replace("@", "+care@");
  await signInWithMagicLink(address);
  const page = await context.newPage();
  await page.addInitScript(() => {
    Object.defineProperty(window, "localStorage", {
      get() {
        throw new DOMException("Storage disabled", "SecurityError");
      },
    });
  });
  await page.goto("/account/delete");
  await page.getByRole("textbox", { name: "Account email" }).fill(address);
  await page.getByRole("button", { name: "Send deletion code" }).click();
  const input = page.getByRole("textbox", { name: "Deletion code" });
  await expect(input).toBeFocused();
  await input.fill(await deletionCode(address));
  await page.getByRole("checkbox").check();
  await page
    .getByRole("button", { name: "Permanently delete account" })
    .click();
  await expect(
    page.getByRole("heading", { name: "Account deleted" })
  ).toBeVisible();
  await expect(page.getByRole("main").getByRole("alert")).toContainText(
    "Clear this browser’s site data"
  );
});
