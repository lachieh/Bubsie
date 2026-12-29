import { randomUUID } from "node:crypto";

import type { Page } from "@playwright/test";

import { expect, test } from "./fixtures/auth";
import { extractMagicLinkToken } from "./fixtures/mailpit";

/* The first open after Rune replaced the original web app. That app's code is
 * gone, so these tests write its browser records as version 0.6.0 did. */

const API_URL = process.env.API_URL || "http://localhost:4000/graphql";

const request = async (
  query: string,
  variables: Record<string, unknown> = {},
  token?: string
) => {
  const response = await fetch(API_URL, {
    body: JSON.stringify({ query, variables }),
    headers: {
      "Content-Type": "application/json",
      ...(token ? { Authorization: `Bearer ${token}` } : {}),
    },
    method: "POST",
  });
  const { data, errors } = await response.json();
  if (errors) throw new Error(errors[0].message);
  return data;
};

const button = (page: Page, name: string | RegExp) =>
  page.getByRole("button", { exact: true, name });
const heading = (page: Page, name: string | RegExp) =>
  page.getByRole("heading", { exact: true, name });

async function caregiver(babies: string[]) {
  const email = `upgrade-${randomUUID()}@example.test`;
  const requestLink =
    "mutation($email:String!){requestMagicLink(email:$email)}";
  await request(requestLink, { email });
  const magic = await extractMagicLinkToken(email);
  const { verifyMagicLink: session } = await request(
    "mutation($token:String!){verifyMagicLink(token:$token){token refreshToken user{id}}}",
    { token: magic.token }
  );
  const post = (query: string, variables?: Record<string, unknown>) =>
    request(query, variables, session.token);
  await post("mutation{createHousehold{id}}");
  const ids: string[] = [];
  for (const name of babies) {
    const { addBaby } = await post(
      'mutation($name:String!){addBaby(name:$name,birthDate:"2026-10-01"){id}}',
      { name }
    );
    ids.push(addBaby.id);
  }
  const events = async (id: string) => {
    const { recentEvents } = await post(
      "query($id:String!){recentEvents(babyId:$id){id type endedAt metadata}}",
      { id }
    );
    return recentEvents as { endedAt: string | null; id: string }[];
  };
  return { babies: ids, email, events, post, session };
}

type Caregiver = Awaited<ReturnType<typeof caregiver>>;

const unsent = (fields: Record<string, unknown>, op = "create") => {
  const id = randomUUID();
  const event = {
    endedAt: null,
    id,
    startedAt: new Date(Date.now() - 20 * 60_000).toISOString(),
    ...fields,
  };
  return { event, exists: "maybe", id, op, patch: {}, status: "waiting" };
};

/** Leave the browser as the original app did when its last tab closed. */
async function usePreviousApp(
  page: Page,
  { babies, session }: Caregiver,
  {
    entries = [],
    settings = {},
  }: {
    entries?: { id: string }[];
    settings?: Record<string, string>;
  } = {}
) {
  await page.goto("/privacy");
  const { id: user } = session.user;
  const records = {
    [`bubsie_cache:${user}:baby`]: JSON.stringify({ id: babies[0] }),
    bubsie_refresh_token: session.refreshToken,
    bubsie_session: randomUUID(),
    bubsie_token: session.token,
    ...settings,
    ...(entries.length > 0 && {
      [`bubsie_outbox:${user}:${randomUUID()}`]: JSON.stringify({
        hidden: [],
        outbox: Object.fromEntries(entries.map((entry) => [entry.id, entry])),
        v: 1,
      }),
    }),
  };
  await page.evaluate((items) => {
    for (const [key, value] of Object.entries(items))
      localStorage.setItem(key, value);
  }, records);
}

async function openApp(page: Page, path = "/dashboard") {
  await page.goto(path);
  await expect(page.locator("[data-rune-a11y]").getByRole("main")).toBeVisible({
    timeout: 15_000,
  });
}

const previousKeys = (page: Page) =>
  page.evaluate(() =>
    Object.keys(localStorage).filter((key) => key.startsWith("bubsie_"))
  );

test("the first open keeps the sign-in, settings and unsent entries", async ({
  page,
}) => {
  const parent = await caregiver(["River"]);
  const [babyId] = parent.babies;
  const { logEvent: nap } = await parent.post(
    "mutation($id:String!){logEvent(babyId:$id,type:sleep,sleepMeta:{location:crib}){id startedAt}}",
    { id: babyId }
  );
  const endedAt = new Date().toISOString();
  const bottle = unsent({
    babyId,
    endedAt,
    metadata: JSON.stringify({ amountMl: 90, method: "bottle" }),
    type: "feed",
  });
  const stop = {
    event: { ...nap, babyId, endedAt, metadata: "{}", type: "sleep" },
    exists: "yes",
    id: nap.id,
    op: "update",
    patch: { endedAt },
    status: "waiting",
  };
  await usePreviousApp(page, parent, {
    entries: [bottle, stop],
    settings: { bubsie_volume_unit: "ml" },
  });
  await openApp(page);
  await expect(heading(page, "River")).toBeVisible();
  await expect(button(page, /^Edit Feed at .*Bottle.*90 ml/u)).toHaveCount(1);
  await expect
    .poll(async () => {
      const events = await parent.events(babyId);
      return events.map((event) => event.id).toSorted();
    })
    .toEqual([bottle.id, nap.id].toSorted());
  await expect
    .poll(async () => {
      const events = await parent.events(babyId);
      return events.every((event) => event.endedAt);
    })
    .toBe(true);
  await expect.poll(() => previousKeys(page)).toEqual([]);
  await page.reload();
  await expect(button(page, /^Edit Feed at .*90 ml · 20 min$/u)).toHaveCount(1);
});

test("an entry that never recorded its child waits for the caregiver", async ({
  page,
}) => {
  const parent = await caregiver(["River", "Aspen"]);
  const [river, aspen] = parent.babies;
  const note = unsent({
    metadata: JSON.stringify({ text: "First smile" }),
    type: "note",
  });
  await usePreviousApp(page, parent, { entries: [note] });
  await openApp(page);
  await expect(page.getByText(/which child they’re for/u)).toBeVisible();
  const row = button(page, /^Edit Note at .*First smile/u);
  await expect(row).toHaveAccessibleName(/Not saved$/u);
  expect(await parent.events(river)).toEqual([]);
  // The list can hold this button under the sticky header.
  await button(page, /^Retry saving Note at /u).evaluate((node) =>
    (node as HTMLElement).click()
  );
  await expect(row).toHaveAccessibleName(/First smile$/u);
  const saved = await parent.events(river);
  expect(saved.map((event) => event.id)).toEqual([note.id]);
  expect(await parent.events(aspen)).toEqual([]);
});

test("an unreadable entry stays behind without holding back the others", async ({
  page,
}) => {
  const parent = await caregiver(["River"]);
  const [babyId] = parent.babies;
  const metadata = JSON.stringify({ soiled: true, wet: false });
  const diaper = unsent({ babyId, metadata, type: "diaper" });
  const unreadable = unsent({ babyId, metadata: "{", type: "diaper" });
  await usePreviousApp(page, parent, { entries: [diaper, unreadable] });
  await openApp(page);
  await expect(button(page, /^Edit Diaper at .*Soiled$/u)).toHaveCount(1);
  const saved = await parent.events(babyId);
  expect(saved.map((event) => event.id)).toEqual([diaper.id]);
  const left = await page.evaluate(() => {
    const queue = Object.keys(localStorage).find((key) =>
      key.startsWith("bubsie_outbox:")
    );
    const { outbox } = JSON.parse(localStorage.getItem(queue ?? "") ?? "{}");
    return Object.keys(outbox);
  });
  expect(left).toEqual([unreadable.id]);
});

test("a station tablet opens in station mode with its chosen buttons", async ({
  page,
}) => {
  const parent = await caregiver(["River"]);
  await usePreviousApp(page, parent, {
    settings: {
      bubsie_device_mode: "1",
      bubsie_station_actions: JSON.stringify(["diaper", "note"]),
    },
  });
  await openApp(page, "/station");
  await expect(heading(page, /^Station$/iu)).toBeVisible();
  await expect(button(page, "Diaper")).toBeEnabled();
  await expect(button(page, "Note")).toBeEnabled();
  await expect(button(page, "Sleep")).toHaveCount(0);
});

test("an ended sign-in keeps unsent entries until the caregiver returns", async ({
  page,
}) => {
  const parent = await caregiver(["River"]);
  const [babyId] = parent.babies;
  const diaper = unsent({
    babyId,
    metadata: JSON.stringify({ soiled: false, wet: true }),
    type: "diaper",
  });
  await usePreviousApp(page, parent, {
    entries: [diaper],
    settings: { bubsie_refresh_token: "ended" },
  });
  await openApp(page);
  await expect(heading(page, "Sign in or get started")).toBeVisible();
  expect(await previousKeys(page)).toEqual([
    expect.stringContaining("bubsie_outbox:"),
  ]);
  await request("mutation($email:String!){requestMagicLink(email:$email)}", {
    email: parent.email,
  });
  const { token } = await extractMagicLinkToken(parent.email);
  await openApp(page, `/auth/verify?token=${token}`);
  await expect(button(page, /^Edit Diaper at /u)).toHaveCount(1);
  await expect
    .poll(async () => (await parent.events(babyId)).map((event) => event.id))
    .toEqual([diaper.id]);
  await expect.poll(() => previousKeys(page)).toEqual([]);
});

test("the app's worker removes the caches of earlier versions", async ({
  page,
}) => {
  await page.goto("/privacy");
  await page.evaluate(async () => {
    await caches.open("bubsie-v3");
    await caches.open("bubsie-rune-earlier");
  });
  await openApp(page);
  await expect
    .poll(
      () =>
        page.evaluate(async () => {
          const workers = await navigator.serviceWorker.getRegistrations();
          const names = await caches.keys();
          return {
            caches: names.map((name) => name.slice(0, 12)),
            earlier: names.includes("bubsie-rune-earlier"),
            workers: workers.map((worker) => worker.active?.scriptURL),
          };
        }),
      { timeout: 15_000 }
    )
    .toEqual({
      caches: ["bubsie-rune-"],
      earlier: false,
      workers: [new URL("/sw.js", page.url()).href],
    });
});
