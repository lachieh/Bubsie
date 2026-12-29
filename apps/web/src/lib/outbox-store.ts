"use client";

/**
 * The one copy of the event outbox for this browser tab.
 *
 * The dashboard, history and station layouts each mount their own
 * `BabyContextProvider`, so the outbox cannot live in component state: it
 * would die on every tab switch. It lives here, at module scope, so every
 * provider in the tab shares it, and every change is written to localStorage
 * before `dispatchOutbox` returns, so a reload or a closed app loses nothing.
 *
 * If a write fails (storage full, blocked, private mode) the outbox keeps
 * working for this page and `isOutboxDurable()` turns false, so the sync
 * status can tell the person their unsaved entries are not stored.
 *
 * Each tab keeps its own key (`bubsie_outbox:<user>:<tab>`) and holds the
 * Web Lock of the same name for as long as it is open. Ownership is never
 * inferred, always held:
 * - a tab reads or writes its own key only once it holds that key's lock,
 *   so a tab duplicated from this one (which copies the tab id) cannot get
 *   it and starts a key of its own;
 * - a tab adopts another tab's key only while holding that key's lock, which
 *   it can only get once that tab has gone, so a discard still inside its
 *   undo window in a live tab is never committed elsewhere.
 * Without Web Locks a closed tab cannot be told from an open one, so nothing
 * is adopted.
 */

import type { ZodType } from "zod";
import { z } from "zod";

import { readDevice, writeDevice } from "./app-cache";
import type {
  BabyEvent,
  EventsAction,
  EventsState,
  OutboxEntry,
  PersistedOutbox,
} from "./event-outbox";
import {
  eventsReducer,
  initialEventsState,
  isEmptyOutbox,
  isRunning,
  toPersisted,
  unsavedTotal,
} from "./event-outbox";
import {
  currentSession,
  currentUserId,
  RequestRefusedError,
  gqlRequest,
} from "./gql-request";
import { RECENT_EVENTS_LIMIT } from "./history-days";
import { randomUUID } from "./random-uuid";

const KEY_PREFIX = "bubsie_outbox:";
const TAB_ID_KEY = "bubsie_outbox_tab";
const MAX_TRACKED_WRITES = RECENT_EVENTS_LIMIT + 1;
/** The lock that owns a key: named after the person and the tab. */
const lockFor = (user: string, tab: string) => `bubsie-outbox:${user}:${tab}`;

const GET_RECENT_EVENTS = `
  query RecentEvents($babyId: String!, $limit: Int) {
    recentEvents(babyId: $babyId, limit: $limit, includeRunning: true) {
      id babyId type startedAt endedAt metadata
    }
  }
`;

const LOG_EVENT = `
  mutation LogEvent(
    $id: String
    $babyId: String!
    $type: EventType!
    $startedAt: String
    $endedAt: String
    $feedMeta: FeedMetadataInput
    $sleepMeta: SleepMetadataInput
    $diaperMeta: DiaperMetadataInput
    $noteMeta: NoteMetadataInput
    $pumpMeta: PumpMetadataInput
  ) {
    logEvent(
      id: $id
      babyId: $babyId
      type: $type
      startedAt: $startedAt
      endedAt: $endedAt
      feedMeta: $feedMeta
      sleepMeta: $sleepMeta
      diaperMeta: $diaperMeta
      noteMeta: $noteMeta
      pumpMeta: $pumpMeta
    ) {
      id babyId type startedAt endedAt metadata
    }
  }
`;

const DELETE_EVENT = `
  mutation DeleteEvent($id: String!) {
    deleteEvent(id: $id)
  }
`;

const UPDATE_EVENT = `
  mutation UpdateEvent(
    $id: String!
    $startedAt: String
    $endedAt: String
    $feedMeta: FeedMetadataInput
    $sleepMeta: SleepMetadataInput
    $diaperMeta: DiaperMetadataInput
    $noteMeta: NoteMetadataInput
    $pumpMeta: PumpMetadataInput
  ) {
    updateEvent(
      id: $id
      startedAt: $startedAt
      endedAt: $endedAt
      feedMeta: $feedMeta
      sleepMeta: $sleepMeta
      diaperMeta: $diaperMeta
      noteMeta: $noteMeta
      pumpMeta: $pumpMeta
    ) {
      id babyId type startedAt endedAt metadata
    }
  }
`;

type SendResult =
  | { kind: "ok"; event: BabyEvent | null }
  /** Not sent: no network, or the previously deployed worker queued it. That
   * worker's copy is never replayed (see register-sw.ts), so this page sends
   * it again. */
  | { kind: "unsent" }
  | { kind: "failed"; definite: boolean };

const sendEntry = async (
  entry: OutboxEntry,
  requestId: string,
  forBaby: string | null
): Promise<SendResult> => {
  // An update carries what send-start moved into it, not what has changed
  // since (that goes in the next request).
  const { event, id, op, sentPatch: patch } = entry;
  try {
    if (op === "delete") {
      const data = await gqlRequest<{ deleteEvent: boolean } | null>(
        DELETE_EVENT,
        { clientMutationId: requestId, id }
      );
      return data ? { event: null, kind: "ok" } : { kind: "unsent" };
    }

    if (op === "create") {
      const data = await gqlRequest<{ logEvent: BabyEvent } | null>(LOG_EVENT, {
        babyId: forBaby,
        clientMutationId: requestId,
        id,
        startedAt: event.startedAt,
        type: event.type,
        ...(event.endedAt ? { endedAt: event.endedAt } : {}),
        [`${event.type}Meta`]: JSON.parse(event.metadata),
      });
      return data ? { event: data.logEvent, kind: "ok" } : { kind: "unsent" };
    }

    const data = await gqlRequest<{ updateEvent: BabyEvent } | null>(
      UPDATE_EVENT,
      {
        clientMutationId: requestId,
        id,
        ...(patch.meta ? { [`${event.type}Meta`]: patch.meta } : {}),
        ...(patch.startedAt ? { startedAt: patch.startedAt } : {}),
        ...(patch.endedAt === undefined ? {} : { endedAt: patch.endedAt }),
      }
    );
    return data ? { event: data.updateEvent, kind: "ok" } : { kind: "unsent" };
  } catch (error) {
    return { definite: error instanceof RequestRefusedError, kind: "failed" };
  }
};

/* ── State ─────────────────────────────────────────────────── */

interface Owner {
  session: string;
  user: string;
  latestRead: number;
  appliedRead: number;
  writes: { id: string; overridesReadsThrough: number }[];
}

let state: EventsState = initialEventsState;
const listeners = new Set<() => void>();
let owner: Owner | null = null;
let tabId: string | null = null;
let babyId: string | null = null;

let activeBabies = new Set<string>();
let sendingAllowed = false;
let releaseTab: (() => void) | null = null;
let flushScheduled = false;
/** Whether the last write of this tab's outbox reached storage. */
let durable = true;
/** Whether this tab owns its key yet (holds its lock, or has no locks). */
let ownsKey = false;

const storageKey = () =>
  owner && tabId ? `${KEY_PREFIX}${owner.user}:${tabId}` : null;

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === "object" && value !== null;

const readPersisted = (key: string): PersistedOutbox | null => {
  try {
    const parsed: unknown = JSON.parse(localStorage.getItem(key) ?? "null");
    if (
      !isRecord(parsed) ||
      parsed.v !== 1 ||
      !isRecord(parsed.outbox) ||
      !Array.isArray(parsed.hidden)
    ) {
      return null;
    }
    return parsed as unknown as PersistedOutbox;
  } catch {
    return null;
  }
};

/** Write this tab's outbox. Returns whether it reached storage. */
const write = (): boolean => {
  const key = storageKey();
  // Until this tab owns its key, changes wait in memory (a few milliseconds
  // at start-up) and are written as soon as it does.
  if (!key || !ownsKey) return true;
  const persisted = toPersisted(state);
  try {
    if (isEmptyOutbox(persisted)) localStorage.removeItem(key);
    else localStorage.setItem(key, JSON.stringify(persisted));
    durable = true;
  } catch {
    // Storage full or blocked. The outbox still works for this page, and
    // the sync status warns that unsaved entries are not stored.
    durable = false;
  }
  return durable;
};

const notify = () => {
  for (const listener of listeners) listener();
};

const EVENTS_CACHE = "events";

const keptEventsSchema = z.array(
  z.object({
    endedAt: z.string().nullable(),
    id: z.string(),
    babyId: z.string().optional(),
    metadata: z.string(),
    startedAt: z.string(),
    type: z.string(),
  })
) satisfies ZodType<BabyEvent[]>;

/** Credentials can change before the browser delivers the storage event. */
export const currentUserOwnsOutbox = (
  profileId: string | null = owner?.user ?? null
) =>
  owner !== null &&
  owner.user === profileId &&
  owner.session === currentSession() &&
  owner.user === currentUserId();

const hasLocalResult = (before: EventsState, id: string) =>
  before.outbox[id]?.sentOp === "delete" ||
  state.server.some((event) => event.id === id);

export const dispatchOutbox = (action: EventsAction) => {
  if (!currentUserOwnsOutbox()) return false;
  if (action.type === "assign" && !activeBabies.has(action.babyId))
    return false;
  const before = state;
  const bound =
    action.type === "create" && !action.event.babyId && babyId
      ? { ...action, event: { ...action.event, babyId } }
      : action;
  state = eventsReducer(state, bound);
  if (state === before) return false;
  if (
    action.type === "send-ok" &&
    owner &&
    owner.latestRead > owner.appliedRead &&
    hasLocalResult(before, action.id)
  ) {
    owner.writes.push({
      id: action.id,
      overridesReadsThrough: owner.latestRead,
    });
    if (owner.writes.length > MAX_TRACKED_WRITES) owner.writes.shift();
  }
  if (state.outbox !== before.outbox || state.hidden !== before.hidden) {
    write();
  }
  // Running timers are left out: one may have been stopped on another phone
  // since, and showing it as running invites stopping it again.
  if (state.source !== "none" && state.server !== before.server) {
    writeDevice(
      owner?.user ?? null,
      EVENTS_CACHE,
      state.server.filter((event) => !isRunning(event))
    );
  }
  notify();
  return true;
};

export const getOutboxState = () => state;

export const isOutboxDurable = () => durable;

/** Don't abandon the only copy while waiting on a lock or a failed write. */
export const saveOutboxForReload = () =>
  unsavedTotal(state) === 0 || (ownsKey && (durable || write()));

export const getServerOutboxState = () => initialEventsState;

export const subscribeOutbox = (listener: () => void) => {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
};

/* ── Sending ───────────────────────────────────────────────── */

const send = async (id: string, requestId: string, forBaby: string | null) => {
  const entry = state.outbox[id];
  if (entry?.requestId !== requestId || !currentUserOwnsOutbox()) return;
  const result = await sendEntry(entry, requestId, forBaby);
  if (result.kind === "ok") {
    dispatchOutbox({
      id,
      requestId,
      result: result.event,
      type: "send-ok",
    });
  } else {
    dispatchOutbox({
      definite: result.kind === "failed" && result.definite,
      id,
      requestId,
      type: "send-failed",
    });
  }
};

/** Claims each ready entry synchronously (it becomes `sending` before this
 * returns), so a second caller can never pick up the same entry. */
const flush = () => {
  if (!sendingAllowed || !currentUserOwnsOutbox()) return;

  for (const entry of Object.values(state.outbox)) {
    if (entry.status !== "ready") continue;
    const forBaby = entry.event.babyId ?? null;
    if (entry.event.babyId && !activeBabies.has(entry.event.babyId)) continue;
    // A create waits until the provider knows which baby it is for.
    if (entry.op === "create" && !forBaby) continue;
    const requestId = randomUUID();
    if (dispatchOutbox({ id: entry.id, requestId, type: "send-start" }))
      void send(entry.id, requestId, forBaby);
  }
};

const scheduleFlush = () => {
  if (flushScheduled) return;
  flushScheduled = true;
  queueMicrotask(() => {
    flushScheduled = false;
    flush();
  });
};

// Every change may make an entry ready to send.
listeners.add(scheduleFlush);

export const setOutboxBaby = (
  id: string | null,
  active: string[] = id ? [id] : []
) => {
  if (!currentUserOwnsOutbox()) return;
  activeBabies = new Set(active);
  babyId = id;
  scheduleFlush();
};

/** The network may be back: send what was waiting. Called on start, when
 * the browser comes online or the page becomes visible, and after every
 * successful poll. */
export const resumeOutbox = () => {
  dispatchOutbox({ type: "resume" });
};

export const loadRecentEvents = async (
  forBaby: string,
  isCurrent: () => boolean
) => {
  const claim = owner;
  if (!claim || !currentUserOwnsOutbox()) return;
  for (;;) {
    claim.latestRead += 1;
    const read = claim.latestRead;
    const data = await gqlRequest<{ recentEvents: BabyEvent[] } | null>(
      GET_RECENT_EVENTS,
      { babyId: forBaby, limit: RECENT_EVENTS_LIMIT }
    );
    const superseded = read <= claim.appliedRead;
    if (
      !data ||
      superseded ||
      owner !== claim ||
      !currentUserOwnsOutbox() ||
      !isCurrent()
    )
      return;
    const writes = claim.writes.filter(
      ({ overridesReadsThrough }) => overridesReadsThrough >= read
    );
    const mayHaveDroppedWrites = writes.length === MAX_TRACKED_WRITES;
    if (mayHaveDroppedWrites) {
      if (read < claim.latestRead) return;
      continue;
    }
    claim.appliedRead = read;
    claim.writes = writes.filter(
      ({ overridesReadsThrough }) => overridesReadsThrough > read
    );
    dispatchOutbox({
      confirmedDuringRead: new Set(writes.map(({ id }) => id)),
      events: data.recentEvents,
      type: "loaded",
    });
    resumeOutbox();
    return;
  }
};

/* ── Tabs ──────────────────────────────────────────────────── */

const readTabId = (): string => {
  try {
    const existing = sessionStorage.getItem(TAB_ID_KEY);
    if (existing) return existing;
    const created = randomUUID();
    sessionStorage.setItem(TAB_ID_KEY, created);
    return created;
  } catch {
    return randomUUID();
  }
};

const newTabId = (): string => {
  const created = randomUUID();
  try {
    sessionStorage.setItem(TAB_ID_KEY, created);
  } catch {
    /* this tab keeps the id in memory only */
  }
  return created;
};

const ownerKeys = (user: string) => {
  const prefix = `${KEY_PREFIX}${user}:`;
  const keys: { key: string; tab: string }[] = [];
  try {
    for (let i = 0; i < localStorage.length; i += 1) {
      const key = localStorage.key(i);
      if (key?.startsWith(prefix)) {
        keys.push({ key, tab: key.slice(prefix.length) });
      }
    }
  } catch {
    /* storage unavailable: nothing to adopt */
  }
  return keys;
};

/** Move a closed tab's entries into this tab's outbox. The closed tab's copy
 * is removed only once ours is safely written; otherwise this tab leaves it
 * where it is, durable, for a later attempt. */
const adoptKey = (key: string) => {
  const persisted = readPersisted(key);
  if (!persisted) return;
  const before = state;
  state = eventsReducer(state, { persisted, type: "adopt" });
  if (!write()) {
    state = before;
    notify();
    return;
  }
  notify();
  try {
    localStorage.removeItem(key);
  } catch {
    /* a leftover copy is adopted again later; resends are idempotent */
  }
};

/** Adopt every outbox of this user whose tab has gone, holding each one's
 * lock while doing so: a lock that cannot be had means its tab is open. */
const adoptOrphans = async (locks: LockManager, claim: Owner) => {
  const adoptIfFree = (key: string) => (lock: Lock | null) => {
    if (lock && owner === claim && currentUserOwnsOutbox()) adoptKey(key);
  };
  for (const { key, tab } of ownerKeys(claim.user)) {
    if (tab === tabId) continue;
    await locks.request(
      lockFor(claim.user, tab),
      { ifAvailable: true },
      adoptIfFree(key)
    );
  }
};

/** Hold a key's lock for as long as the page lives. Resolves `false` if a
 * live tab already holds it (a duplicated tab copies sessionStorage). */
// Promise.withResolvers would read better but needs Safari 17.4.
// oxlint-disable promise/avoid-new -- a lock is held until a promise settles
const holdLock = (locks: LockManager, claim: Owner, tab: string) =>
  new Promise<boolean>((resolve, reject) => {
    const hold = (lock: Lock | null) => {
      if (!lock || owner !== claim) return resolve(false);
      resolve(true);
      return new Promise<null>((_resolve) => {
        releaseTab = () => _resolve(null);
      });
    };
    const acquire = async () => {
      try {
        await locks.request(
          lockFor(claim.user, tab),
          { ifAvailable: true },
          hold
        );
      } catch (error) {
        reject(error);
      }
    };
    void acquire();
  });
// oxlint-enable promise/avoid-new

/** This tab now owns its key: merge what an earlier page left in it with
 * what this page has recorded since, and write the result. */
const loadOwnKey = () => {
  ownsKey = true;
  const key = storageKey();
  const own = key ? readPersisted(key) : null;
  if (own) state = eventsReducer(state, { persisted: own, type: "adopt" });
  write();
  notify();
};

/** Take ownership of this tab's key, then of any key whose tab has gone. */
const claimKeys = async (claim: Owner) => {
  const { locks } = navigator;
  if (locks && tabId && !(await holdLock(locks, claim, tabId))) {
    if (owner !== claim) return;
    // A live tab owns this key: it was copied with the tab. Use our own.
    tabId = newTabId();
    await holdLock(locks, claim, tabId);
  }
  if (owner !== claim) return;
  loadOwnKey();
  if (locks) await adoptOrphans(locks, claim);
};

/** Load this tab's outbox for the signed-in user and start sending. Safe to
 * call from every provider mount within the same session. */
export const startOutbox = (user: string | null) => {
  if (!user || user !== currentUserId() || currentUserOwnsOutbox(user)) return;
  const claim: Owner = {
    appliedRead: 0,
    latestRead: 0,
    session: currentSession(),
    user,
    writes: [],
  };
  releaseTab?.();
  releaseTab = null;
  sendingAllowed = false;
  ownsKey = false;
  owner = claim;
  babyId = null;
  activeBabies.clear();
  tabId = readTabId();
  state = initialEventsState;
  durable = true;
  const kept = readDevice(user, EVENTS_CACHE, keptEventsSchema);
  if (kept) state = eventsReducer(state, { events: kept, type: "restored" });
  notify();
  void (async () => {
    try {
      await claimKeys(claim);
    } catch {
      // Locks refused: behave as a browser without them.
      if (owner === claim && !ownsKey) loadOwnKey();
    }
    if (owner !== claim) return;
    sendingAllowed = true;
    scheduleFlush();
    resumeOutbox();
  })();
};

/** Pick up outboxes left by tabs that have since closed. */
export const adoptClosedTabs = () => {
  if (!owner || !currentUserOwnsOutbox() || !sendingAllowed || !navigator.locks)
    return;
  const { locks } = navigator;
  const claim = owner;
  void (async () => {
    try {
      await adoptOrphans(locks, claim);
    } catch {
      /* tried again on the next visit */
    }
  })();
};

/* ── Signing out ───────────────────────────────────────────── */

/** Before the person signs out: commit pending discards (the undo window
 * ends with the session), try to send everything, and resolve with how many
 * changes are still unsent once nothing is in flight, or after `withinMs`. */
export const sendBeforeSignOut = (withinMs: number): Promise<number> => {
  for (const id of state.hidden) dispatchOutbox({ id, type: "delete" });
  dispatchOutbox({ type: "retry" });
  // oxlint-disable-next-line promise/avoid-new -- resolves on a store change or a timeout
  return new Promise((resolve) => {
    // Filled in below: finish() and check() refer to each other's handles.
    const handles: {
      timer?: ReturnType<typeof setTimeout>;
      unsubscribe?: () => void;
    } = {};
    let done = false;
    const finish = () => {
      if (done) return;
      done = true;
      clearTimeout(handles.timer);
      handles.unsubscribe?.();
      // oxlint-disable-next-line promise/no-multiple-resolved -- `done` makes this run once
      resolve(unsavedTotal(state));
    };
    const check = () => {
      // After the flush that follows every change, so ready entries that can
      // be sent are already sending.
      queueMicrotask(() => {
        const inFlight = Object.values(state.outbox).some(
          (entry) => entry.status === "sending"
        );
        if (!inFlight) finish();
      });
    };
    handles.timer = setTimeout(finish, withinMs);
    handles.unsubscribe = subscribeOutbox(check);
    check();
  });
};

/** The person chose to sign out with this tab's changes unsent: remove
 * them, and only them. Other tabs' outboxes are theirs (this tab holds no
 * lock on them); they stay keyed to this person and are adopted the next
 * time they sign in on this device. */
export const forgetOutbox = (user = currentUserId()) => {
  if (!owner || owner.user !== user) return;
  const key = ownsKey ? storageKey() : null;
  releaseTab?.();
  releaseTab = null;
  owner = null;
  ownsKey = false;
  sendingAllowed = false;
  state = initialEventsState;
  if (key) {
    try {
      localStorage.removeItem(key);
    } catch {
      /* nothing more can be done for it */
    }
  }
  notify();
};
