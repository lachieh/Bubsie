/* The outbox store against fake browser storage and Web Locks. Sending is
 * stubbed out: these tests are about what is kept, adopted and reported. */

import type { BabyEvent } from "./event-outbox";
import { deriveEvents, isRunning } from "./event-outbox";
import { RECENT_EVENTS_LIMIT } from "./history-days";

const sent = vi.hoisted(() => [] as Record<string, unknown>[]);
/** How the API answers: by default, never. */
const api = vi.hoisted(() => ({
  answer: null as null | ((variables: Record<string, unknown>) => unknown),
  session: "original",
  user: "parent-a" as string | null,
}));

vi.mock(import("./gql-request"), () => ({
  currentSession: () => api.session,
  currentUserId: () => api.user,
  RequestRefusedError: class extends Error {},
  gqlRequest: (_query: string, variables?: Record<string, unknown>) => {
    sent.push(variables ?? {});
    if (api.answer)
      return Promise.resolve(api.answer(variables ?? {})) as never;
    return Promise.withResolvers<never>().promise;
  },
}));

const USER = "parent-a";
const keyFor = (tab: string) => `bubsie_outbox:${USER}:${tab}`;

const fakeStorage = (refuse: (key: string) => boolean = () => false) => {
  const items = new Map<string, string>();
  return {
    getItem: (key: string) => items.get(key) ?? null,
    items,
    key: (index: number) => [...items.keys()][index] ?? null,
    get length() {
      return items.size;
    },
    removeItem: (key: string) => {
      items.delete(key);
    },
    setItem: (key: string, value: string) => {
      if (refuse(key)) throw new DOMException("full", "QuotaExceededError");
      items.set(key, value);
    },
  };
};

type LockTask = (lock: { name: string } | null) => unknown;

const fakeLocks = (alreadyHeld: string[] = []) => {
  const held = new Set(alreadyHeld);
  const requested: string[] = [];
  const gates = new Map<string, Promise<unknown>>();
  const request = async (
    name: string,
    options: { ifAvailable?: boolean } | LockTask,
    maybeTask?: LockTask
  ) => {
    requested.push(name);
    for (const [part, gate] of gates) if (name.includes(part)) await gate;
    const task = (maybeTask ?? options) as LockTask;
    const ifAvailable =
      typeof options === "object" && options.ifAvailable === true;
    if (held.has(name) && ifAvailable) return await task(null);
    held.add(name);
    try {
      return await task({ name });
    } finally {
      held.delete(name);
    }
  };
  return {
    /** Hold back grants of locks whose name contains `part` until the
     * returned function is called. */
    delay: (part: string) => {
      const gate = Promise.withResolvers<null>();
      gates.set(part, gate.promise);
      return () => gate.resolve(null);
    },
    held,
    query: () => Promise.resolve({ held: [...held].map((name) => ({ name })) }),
    request,
    requested,
  };
};

const pendingEntry = (id: string) => ({
  detached: false,
  event: {
    endedAt: null,
    id,
    metadata: "{}",
    startedAt: "2026-11-21T03:00:00.000Z",
    type: "feed",
  },
  exists: "no",
  id,
  op: "create",
  patch: {},
  requestId: null,
  sentOp: null,
  sentPatch: {},
  sentVersion: 0,
  status: "ready",
  version: 1,
});

const persisted = (outbox: Record<string, unknown>, hidden: string[] = []) =>
  JSON.stringify({ hidden, outbox, v: 1 });

const settle = async () => {
  for (let i = 0; i < 20; i += 1) await Promise.resolve();
};

const tabStorage = (tab: string) => {
  const session = fakeStorage();
  session.items.set("bubsie_outbox_tab", tab);
  return session;
};

/** A browser tab: its own copy of the store module over shared storage. */
const openTab = async ({
  local,
  locks,
  tab,
}: {
  local: ReturnType<typeof fakeStorage>;
  locks: ReturnType<typeof fakeLocks>;
  tab: string;
}) => {
  vi.resetModules();
  vi.stubGlobal("window", globalThis);
  vi.stubGlobal("localStorage", local);
  vi.stubGlobal("sessionStorage", tabStorage(tab));
  vi.stubGlobal("navigator", { locks });
  const store = await import("./outbox-store");
  store.startOutbox(USER);
  return store;
};

const loadStore = async ({
  local,
  locks,
}: {
  local: ReturnType<typeof fakeStorage>;
  locks?: ReturnType<typeof fakeLocks>;
}) => {
  vi.resetModules();
  vi.stubGlobal("window", globalThis);
  vi.stubGlobal("localStorage", local);
  vi.stubGlobal("sessionStorage", fakeStorage());
  vi.stubGlobal("navigator", locks ? { locks } : {});
  const store = await import("./outbox-store");
  store.startOutbox(USER);
  await settle();
  return store;
};

describe("outbox store", () => {
  afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
    api.answer = null;
    api.session = "original";
    api.user = USER;
  });

  it("rejects stale writes before the tab sees a different account or session", async () => {
    const local = fakeStorage();
    local.items.set(keyFor("closed"), persisted({ old: pendingEntry("old") }));
    const store = await loadStore({ local, locks: fakeLocks() });
    store.setOutboxBaby("child");
    const before = store.getOutboxState();

    api.user = "parent-b";
    store.dispatchOutbox({ event: pendingEntry("new").event, type: "create" });
    store.dispatchOutbox({ type: "assign", id: "old", babyId: "child" });
    store.dispatchOutbox({
      events: [pendingEntry("other").event],
      type: "loaded",
    });
    store.forgetOutbox();
    expect(store.getOutboxState()).toBe(before);

    api.user = USER;
    api.session = "new sign-in";
    store.dispatchOutbox({ id: "old", type: "delete" });
    expect(store.getOutboxState()).toBe(before);
  });

  it("holds an assigned entry until its own parent is signed in again", async () => {
    sent.length = 0;
    const local = fakeStorage();
    local.items.set(keyFor("closed"), persisted({ old: pendingEntry("old") }));
    const store = await loadStore({ local, locks: fakeLocks() });
    store.setOutboxBaby("child");
    store.dispatchOutbox({ type: "assign", id: "old", babyId: "child" });

    // Another tab changes the account before this tab sends the assignment.
    api.user = "parent-b";
    await settle();
    expect(sent).toHaveLength(0);
    api.user = null;
    store.resumeOutbox();
    await settle();
    expect(sent).toHaveLength(0);
    expect(store.getOutboxState().outbox.old.event.babyId).toBe("child");

    api.user = USER;
    store.setOutboxBaby("child");
    await settle();
    expect(sent).toMatchObject([{ id: "old", babyId: "child" }]);
    sent.length = 0;
  });

  it("keeps removed child creates separate while another child syncs", async () => {
    sent.length = 0;
    const store = await loadStore({ local: fakeStorage() });
    for (const babyId of ["removed", "active"]) {
      store.dispatchOutbox({
        type: "create",
        event: { ...pendingEntry(babyId).event, babyId },
      });
    }
    store.setOutboxBaby("active");
    await settle();
    expect(sent.map((v) => v.babyId)).toStrictEqual(["active"]);
    expect(store.getOutboxState().outbox.removed.event.babyId).toBe("removed");
    store.setOutboxBaby("removed");
    await settle();
    expect(sent.map((v) => v.babyId)).toStrictEqual(["active", "removed"]);
    sent.length = 0;
  });

  it("never assigns a legacy create to a replacement child", async () => {
    sent.length = 0;
    const local = fakeStorage();
    local.items.set(
      `bubsie_cache:${USER}:baby`,
      JSON.stringify({ id: "original" })
    );
    local.items.set(keyFor("closed"), persisted({ old: pendingEntry("old") }));
    const store = await loadStore({ local, locks: fakeLocks() });
    store.setOutboxBaby("replacement");
    await settle();
    expect(sent).toHaveLength(0);
    store.dispatchOutbox({ type: "assign", id: "old", babyId: "original" });
    expect(store.getOutboxState().outbox.old.event.babyId).toBeUndefined();
    store.setOutboxBaby("replacement", ["replacement", "original"]);
    await settle();
    expect(sent).toHaveLength(0);
    expect(store.getOutboxState().outbox.old.event.id).toBe("old");
    store.dispatchOutbox({ type: "assign", id: "old", babyId: "original" });
    await settle();
    expect(sent.map((v) => v.babyId)).toStrictEqual(["original"]);
    sent.length = 0;
  });
  describe("adopting a closed tab's outbox", () => {
    it("leaves a closed tab alone when the account changes while waiting for its lock", async () => {
      const local = fakeStorage();
      const locks = fakeLocks();
      const saved = persisted({ old: pendingEntry("old") });
      local.items.set(keyFor("closed"), saved);
      const grant = locks.delay("closed");
      const store = await loadStore({ local, locks });
      api.user = "parent-b";
      grant();
      await settle();
      expect(local.items.get(keyFor("closed"))).toBe(saved);
      expect(store.getOutboxState().outbox).toStrictEqual({});
    });

    it("keeps the closed tab's copy when this tab cannot store it", async () => {
      const local = fakeStorage((key) => !key.endsWith(":dead"));
      local.items.set(keyFor("dead"), persisted({ e1: pendingEntry("e1") }));
      const store = await loadStore({ local, locks: fakeLocks() });
      expect(local.items.has(keyFor("dead"))).toBeTruthy();
      expect(store.isOutboxDurable()).toBeFalsy();
    });

    it("moves the closed tab's entries here when there is room", async () => {
      const local = fakeStorage();
      local.items.set(keyFor("dead"), persisted({ e1: pendingEntry("e1") }));
      const store = await loadStore({ local, locks: fakeLocks() });
      expect(local.items.has(keyFor("dead"))).toBeFalsy();
      expect(Object.keys(store.getOutboxState().outbox)).toStrictEqual(["e1"]);
      expect(store.isOutboxDurable()).toBeTruthy();
    });

    it("leaves a tab that is still open alone", async () => {
      const local = fakeStorage();
      local.items.set(keyFor("alive"), persisted({ e1: pendingEntry("e1") }));
      const store = await loadStore({
        local,
        locks: fakeLocks([`bubsie-outbox:${USER}:alive`]),
      });
      expect(local.items.has(keyFor("alive"))).toBeTruthy();
      expect(store.getOutboxState().outbox).toStrictEqual({});
    });
  });

  describe("a browser without Web Locks", () => {
    it("does not treat another tab as closed and commit its pending discard", async () => {
      const local = fakeStorage();
      const other = persisted({}, ["e-shown-in-tab-a"]);
      local.items.set(keyFor("tab-a"), other);
      const store = await loadStore({ local });
      expect(local.items.get(keyFor("tab-a"))).toBe(other);
      expect(store.getOutboxState().outbox).toStrictEqual({});
    });
  });

  describe("storage that refuses writes", () => {
    it("waits for the tab lock and a successful write before reloading for another user", async () => {
      let full = true;
      const local = fakeStorage(() => full);
      const locks = fakeLocks();
      const grant = locks.delay("tab-a");
      const store = await openTab({ local, locks, tab: "tab-a" });
      store.dispatchOutbox({ event: pendingEntry("e1").event, type: "create" });
      api.user = "parent-b";
      expect(store.saveOutboxForReload()).toBeFalsy();
      grant();
      await settle();
      expect(store.saveOutboxForReload()).toBeFalsy();
      full = false;
      expect(store.saveOutboxForReload()).toBeTruthy();
      expect(
        JSON.parse(local.items.get(keyFor("tab-a")) ?? "{}")
      ).toMatchObject({
        outbox: { e1: { id: "e1" } },
      });
    });

    it("reports that unsaved entries are not stored", async () => {
      const local = fakeStorage(() => true);
      const store = await loadStore({ local, locks: fakeLocks() });
      expect(store.isOutboxDurable()).toBeTruthy();
      store.dispatchOutbox({
        event: pendingEntry("e1").event,
        type: "create",
      });
      expect(store.isOutboxDurable()).toBeFalsy();
    });

    it("recovers once a write succeeds again", async () => {
      let full = true;
      const local = fakeStorage(() => full);
      const store = await loadStore({ local, locks: fakeLocks() });
      store.dispatchOutbox({ event: pendingEntry("e1").event, type: "create" });
      full = false;
      store.dispatchOutbox({ event: pendingEntry("e2").event, type: "create" });
      expect(store.isOutboxDurable()).toBeTruthy();
    });
  });

  describe("recent events racing with outbox delivery", () => {
    const babyId = "child";
    const sleep = {
      ...pendingEntry("sleep").event,
      babyId,
      startedAt: "2026-11-01T03:00:00.000Z",
      type: "sleep",
    };
    const finished = { ...sleep, endedAt: "2026-11-21T04:00:00.000Z" };
    const read = (store: Awaited<ReturnType<typeof loadStore>>) =>
      store.loadRecentEvents(babyId, () => true);
    const response = () =>
      Promise.withResolvers<{ recentEvents: BabyEvent[] }>();

    it("recovers a partner's running sleep on the first read after signing back in", async () => {
      const local = fakeStorage();
      const entry = pendingEntry("diaper");
      const diaper = {
        ...entry.event,
        babyId,
        endedAt: entry.event.startedAt,
        type: "diaper",
      };
      const page = Array.from({ length: RECENT_EVENTS_LIMIT }, (_, index) => ({
        ...diaper,
        id: String(index),
      }));
      const cache = `bubsie_cache:${USER}:events`;
      local.items.set(cache, "[]");
      local.items.set(
        keyFor("closed"),
        persisted({ diaper: { ...entry, event: diaper, status: "waiting" } })
      );
      const first = response();
      api.answer = ({ id }) => (id ? { logEvent: diaper } : first.promise);
      const store = await loadStore({ local, locks: fakeLocks() });
      sent.length = 0;
      const loading = read(store);
      store.setOutboxBaby(babyId);
      await settle();
      expect(store.getOutboxState()).toMatchObject({
        outbox: {},
        server: [diaper],
        source: "device",
      });
      first.resolve({ recentEvents: [...page, sleep] });
      await loading;
      const state = store.getOutboxState();
      expect(state.source).toBe("server");
      expect(deriveEvents(state).filter(isRunning)).toStrictEqual([sleep]);
      expect(deriveEvents(state)).toStrictEqual([diaper, ...page, sleep]);
      expect(JSON.parse(local.items.get(cache) ?? "null")).toStrictEqual([
        diaper,
        ...page,
      ]);
      expect(sent).toMatchObject([
        { babyId, limit: RECENT_EVENTS_LIMIT },
        { babyId, id: diaper.id },
      ]);
    });

    it("keeps a delete, stop and subsequent edit ahead of a same-millisecond read", async () => {
      vi.spyOn(Date, "now").mockReturnValue(1000);
      const store = await loadStore({ local: fakeStorage() });
      store.setOutboxBaby(babyId);
      const first = response();
      const edited = { ...finished, metadata: '{"quality":"good"}' };
      api.answer = ({ id, endedAt }) => {
        if (!id) return first.promise;
        if (id === "deleted") return { deleteEvent: true };
        return { updateEvent: endedAt ? finished : edited };
      };
      store.dispatchOutbox({ events: [sleep], type: "loaded" });
      const loading = read(store);
      store.dispatchOutbox({ id: "deleted", type: "delete" });
      store.dispatchOutbox({
        changes: { endedAt: finished.endedAt },
        id: sleep.id,
        type: "update",
      });
      await settle();
      store.dispatchOutbox({
        changes: { meta: { quality: "good" } },
        id: sleep.id,
        type: "update",
      });
      await settle();
      first.resolve({ recentEvents: [sleep, { ...sleep, id: "deleted" }] });
      await loading;
      expect(deriveEvents(store.getOutboxState())).toStrictEqual([edited]);

      api.answer = () => ({ recentEvents: [finished] });
      await read(store);
      expect(deriveEvents(store.getOutboxState())).toStrictEqual([finished]);
    });

    it("keeps an unloaded running timer that was edited twice during the read", async () => {
      const store = await loadStore({ local: fakeStorage() });
      store.setOutboxBaby(babyId);
      const first = response();
      const saved = Promise.withResolvers<unknown>();
      let saves = 0;
      api.answer = ({ id }) => {
        if (!id) return first.promise;
        saves += 1;
        return saves === 1 ? saved.promise : response().promise;
      };
      const loading = read(store);
      const move = (location: string) =>
        store.dispatchOutbox({
          changes: { meta: { location } },
          eventType: "sleep",
          id: sleep.id,
          type: "update",
        });
      move("held");
      await settle();
      move("carrier");
      saved.resolve({ updateEvent: { ...sleep, metadata: "{}" } });
      await settle();
      first.resolve({ recentEvents: [sleep] });
      await loading;
      const state = store.getOutboxState();
      expect(state.source).toBe("server");
      expect(deriveEvents(state).filter(isRunning)).toMatchObject([
        { id: sleep.id, metadata: '{"location":"carrier"}' },
      ]);
    });

    it("drops an answer for a child no longer shown", async () => {
      const store = await loadStore({ local: fakeStorage() });
      const first = response();
      api.answer = () => first.promise;
      let shown = true;
      const loading = store.loadRecentEvents(babyId, () => shown);
      shown = false;
      first.resolve({ recentEvents: [sleep] });
      await loading;
      expect(store.getOutboxState().source).toBe("none");
    });

    it.each([
      { session: "second", user: "parent-b" },
      { session: "second", user: USER },
    ])("drops an answer once $user signs in again", async (next) => {
      const store = await loadStore({ local: fakeStorage() });
      const first = response();
      api.answer = () => first.promise;
      const loading = read(store);
      Object.assign(api, next);
      store.startOutbox(next.user);
      await settle();
      first.resolve({ recentEvents: [sleep] });
      await loading;
      expect(store.getOutboxState().source).toBe("none");
    });

    it("ignores a late running copy after a newer read reports the timer finished", async () => {
      const store = await loadStore({ local: fakeStorage() });
      const first = response();
      api.answer = () => first.promise;
      const loading = read(store);
      api.answer = () => ({ recentEvents: [finished] });
      await read(store);
      first.resolve({ recentEvents: [sleep] });
      await loading;
      expect(deriveEvents(store.getOutboxState())).toStrictEqual([finished]);
    });

    it("keeps confirmations needed by a second outstanding read", async () => {
      const store = await loadStore({ local: fakeStorage() });
      const first = response();
      const second = response();
      api.answer = () => first.promise;
      const earlier = read(store);
      api.answer = ({ id }) =>
        id ? { updateEvent: finished } : second.promise;
      const later = read(store);
      store.dispatchOutbox({
        changes: { endedAt: finished.endedAt },
        eventType: "sleep",
        id: sleep.id,
        type: "update",
      });
      await settle();
      first.resolve({ recentEvents: [sleep] });
      await earlier;
      expect(deriveEvents(store.getOutboxState())).toStrictEqual([finished]);
      second.resolve({ recentEvents: [sleep] });
      await later;
      expect(deriveEvents(store.getOutboxState())).toStrictEqual([finished]);
    });

    it("waits for a fresh read when more than a page of confirmations races the first", async () => {
      const store = await loadStore({ local: fakeStorage() });
      const first = response();
      const second = response();
      api.answer = () => first.promise;
      const loading = read(store);
      api.answer = ({ id }) => (id ? { deleteEvent: true } : second.promise);
      for (let index = 0; index < RECENT_EVENTS_LIMIT + 2; index += 1) {
        store.dispatchOutbox({ id: String(index), type: "delete" });
      }
      await settle();
      first.resolve({ recentEvents: [{ ...sleep, id: "0" }] });
      await settle();
      expect(store.getOutboxState().source).toBe("none");
      expect(deriveEvents(store.getOutboxState())).toStrictEqual([]);
      second.resolve({ recentEvents: [sleep] });
      await loading;
      expect(store.getOutboxState().source).toBe("server");
      expect(deriveEvents(store.getOutboxState())).toStrictEqual([sleep]);
    });
  });

  describe("sending", () => {
    it("sends the changes the request is meant to carry", async () => {
      sent.length = 0;
      const store = await loadStore({
        local: fakeStorage(),
        locks: fakeLocks(),
      });
      store.dispatchOutbox({
        events: [pendingEntry("e1").event],
        type: "loaded",
      });
      store.dispatchOutbox({
        changes: { endedAt: "2026-11-21T03:10:00.000Z" },
        id: "e1",
        type: "update",
      });
      await settle();
      expect(sent).toContainEqual(
        expect.objectContaining({
          endedAt: "2026-11-21T03:10:00.000Z",
          id: "e1",
        })
      );
    });
  });

  describe("tabs", () => {
    const discardIn = (store: Awaited<ReturnType<typeof openTab>>) => {
      store.dispatchOutbox({
        events: [pendingEntry("e1").event],
        type: "loaded",
      });
      store.dispatchOutbox({ id: "e1", type: "hide" });
    };

    it("never commits a discard another tab is still able to undo", async () => {
      const local = fakeStorage();
      const locks = fakeLocks();
      const grantB = locks.delay("tab-b");
      const b = await openTab({ local, locks, tab: "tab-b" });
      discardIn(b);
      const a = await openTab({ local, locks, tab: "tab-a" });
      await settle();
      grantB();
      await settle();
      expect(a.getOutboxState().outbox).toStrictEqual({});
      expect(b.getOutboxState().hidden).toStrictEqual(["e1"]);
      expect(
        JSON.parse(local.items.get(keyFor("tab-b")) ?? "{}")
      ).toMatchObject({ hidden: ["e1"] });
    });

    it("does not take over the outbox of the tab it was duplicated from", async () => {
      const local = fakeStorage();
      const locks = fakeLocks();
      const original = await openTab({ local, locks, tab: "copied" });
      await settle();
      discardIn(original);
      const before = local.items.get(keyFor("copied"));

      const copy = await openTab({ local, locks, tab: "copied" });
      await settle();
      expect(copy.getOutboxState().outbox).toStrictEqual({});
      expect(local.items.get(keyFor("copied"))).toBe(before);
    });

    it("names its locks after the person, so tabs of different people never collide", async () => {
      const locks = fakeLocks();
      await openTab({ local: fakeStorage(), locks, tab: "tab-a" });
      await settle();
      expect(locks.requested.length).toBeGreaterThan(0);
      for (const name of locks.requested) expect(name).toContain(USER);
    });
  });

  describe("signing out", () => {
    const create = (store: Awaited<ReturnType<typeof loadStore>>) => {
      store.setOutboxBaby("b");
      store.dispatchOutbox({ event: pendingEntry("e1").event, type: "create" });
    };

    it("sends what it can first and reports nothing left", async () => {
      api.answer = (variables) => ({
        logEvent: { ...pendingEntry("e1").event, id: variables.id },
      });
      const store = await loadStore({
        local: fakeStorage(),
        locks: fakeLocks(),
      });
      create(store);
      await expect(store.sendBeforeSignOut(1000)).resolves.toBe(0);
    });

    it("reports how many changes could not be sent, a pending discard included", async () => {
      const store = await loadStore({
        local: fakeStorage(),
        locks: fakeLocks(),
      });
      create(store);
      store.dispatchOutbox({
        events: [pendingEntry("e2").event],
        type: "loaded",
      });
      store.dispatchOutbox({ id: "e2", type: "hide" });
      await expect(store.sendBeforeSignOut(20)).resolves.toBe(2);
    });

    it("removes only this tab's unsent changes: the ones it counted", async () => {
      const local = fakeStorage();
      const locks = fakeLocks();
      const other = await openTab({ local, locks, tab: "tab-b" });
      await settle();
      other.setOutboxBaby("b");
      other.dispatchOutbox({ event: pendingEntry("e9").event, type: "create" });
      await settle();
      local.items.set(keyFor("closed"), persisted({ e8: pendingEntry("e8") }));
      locks.held.add(`bubsie-outbox:${USER}:closed`);
      const kept = [keyFor("tab-b"), keyFor("closed")].map((key) =>
        local.items.get(key)
      );

      const self = await openTab({ local, locks, tab: "tab-a" });
      await settle();
      self.setOutboxBaby("b");
      self.dispatchOutbox({ event: pendingEntry("e1").event, type: "create" });
      expect(local.items.has(keyFor("tab-a"))).toBeTruthy();
      self.forgetOutbox();

      expect(local.items.has(keyFor("tab-a"))).toBeFalsy();
      expect(
        [keyFor("tab-b"), keyFor("closed")].map((key) => local.items.get(key))
      ).toStrictEqual(kept);
      expect(self.getOutboxState().outbox).toStrictEqual({});
    });
  });
});

describe("the copy of events kept for next time", () => {
  const finished = {
    endedAt: "2026-11-21T03:20:00.000Z",
    id: "feed-1",
    metadata: "{}",
    startedAt: "2026-11-21T03:00:00.000Z",
    type: "feed",
  };
  const running = {
    endedAt: null,
    id: "sleep-1",
    metadata: "{}",
    startedAt: "2026-11-21T04:00:00.000Z",
    type: "sleep",
  };

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("opens with what the server last said", async () => {
    const local = fakeStorage();
    const first = await loadStore({ local });
    first.dispatchOutbox({ events: [finished], type: "loaded" });

    const next = await loadStore({ local });
    expect(next.getOutboxState().source).toBe("device");
    expect(next.getOutboxState().server.map((e) => e.id)).toStrictEqual([
      "feed-1",
    ]);
  });

  it("leaves out timers that were running, which may have been stopped elsewhere", async () => {
    const local = fakeStorage();
    const first = await loadStore({ local });
    first.dispatchOutbox({ events: [finished, running], type: "loaded" });

    const next = await loadStore({ local });
    expect(next.getOutboxState().server.map((e) => e.id)).toStrictEqual([
      "feed-1",
    ]);
  });
});
