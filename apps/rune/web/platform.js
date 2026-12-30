import {
  ACCOUNT_DELETED,
  RUNE_SESSION as SESSION,
  RUNE_CACHE as CACHE,
  RUNE_QUEUE as PREFIX,
  RUNE_DESTINATION as DESTINATION,
  clearDeletedAccount,
  saveLoginServer,
  savedLoginServer,
  tokenPayload,
  // oxlint-disable-next-line import/no-absolute-path -- wasm-bindgen moves this module to a versioned directory.
} from "/rune/account-storage.js";
export { saveLoginServer, savedLoginServer };
const TAB = "bubsie:rune:tab";
let queueKey;
let blockedQueue = false;
let locks;
let selectedOwner;
let held;
let activeIdentity;
let awaitingDeletion = false;
let householdWait;
let notifyBrowser;
let installPrompt;
let installed =
  matchMedia("(display-mode: standalone)").matches ||
  navigator.standalone === true;
const recovered = new Map();
let scanning = false;
let retryRecovery;

addEventListener("beforeinstallprompt", (event) => {
  event.preventDefault();
  installPrompt = event;
  notifyBrowser?.("installation");
});
addEventListener("appinstalled", () => {
  installed = true;
  installPrompt = undefined;
  notifyBrowser?.("installation");
});

export function installation() {
  if (installed) return "installed";
  return installPrompt ? "available" : "unavailable";
}

export async function install() {
  const prompt = installPrompt;
  if (!prompt) return;
  installPrompt = undefined;
  try {
    await prompt.prompt();
    const choice = await prompt.userChoice;
    if (choice.outcome === "accepted") installed = true;
  } catch {
    notifyBrowser?.("installation-error");
  } finally {
    notifyBrowser?.("installation");
  }
}

export function origin() {
  return location.origin;
}

export function pick(label, value, max) {
  const dialog = document.querySelector("#picker");
  const input = dialog.querySelector("input");
  input.type = max ? "date" : "time";
  input.max = max ?? "";
  input.value = value;
  dialog.querySelector("label").textContent = label;
  dialog.querySelector('[value="apply"]').textContent = max
    ? "Use date"
    : "Use time";
  dialog.returnValue = "";
  dialog.showModal();
  try {
    input.showPicker?.();
  } catch {
    // Some browsers require a tap directly on the visible native input.
    input.focus();
  }
  // oxlint-disable-next-line promise/avoid-new -- bridge the dialog close event to Rune
  return new Promise((resolve) => {
    dialog.addEventListener(
      "close",
      () => resolve(dialog.returnValue === "apply" ? input.value : null),
      { once: true }
    );
  });
}

const colors = [...document.querySelectorAll('meta[name="theme-color"]')].map(
  (meta) => ({ meta, media: meta.media })
);

export function appearance(scheme) {
  document.documentElement.style.colorScheme = scheme;
  for (const { meta, media } of colors) {
    if (scheme === "light dark") meta.media = media;
    else meta.media = media.includes(scheme) ? "all" : "not all";
  }
}

// Rune delivers native haptics on phones. Its WebAssembly host drops them.
export function vibrate() {
  navigator.vibrate?.(50);
}

let route;
let returning = false;
const visit = crypto.getRandomValues(new Uint32Array(2)).join("-");

export function incoming() {
  const { href } = location;
  // Do not keep single-use tokens or invitation codes in browser history.
  const { searchParams, hash } = new URL(href);
  if (hash || ["token", "code"].some((key) => searchParams.has(key)))
    history.replaceState(null, "", "/dashboard");
  return href;
}

export async function confirmTransfer(from, code) {
  try {
    const result = await fetch(new URL("/rune/confirm-device", from), {
      body: code,
      credentials: "omit",
      method: "POST",
      redirect: "error",
      signal: AbortSignal.timeout(10_000),
    });
    if (result.ok) return;
  } catch {
    // The new code is still valid on this station if the first server is down.
  }
  notifyBrowser("transfer-unconfirmed");
}

// Retain only the requested screen or join code for the lifetime of a
// magic link. Verification tokens are never written to browser storage.
export function rememberDestination(path) {
  sessionStorage.setItem(
    DESTINATION,
    JSON.stringify({ path, expires: Date.now() + 15 * 60 * 1000 })
  );
}

// Email clients usually open a new tab. Only the recipient who requested
// the link may resume this tab's pending navigation in another one.
export function shareDestination(email) {
  const pending = JSON.parse(sessionStorage.getItem(DESTINATION));
  if (pending?.expires > Date.now()) {
    const saved = JSON.stringify({ ...pending, email });
    sessionStorage.setItem(DESTINATION, saved);
    localStorage.setItem(DESTINATION, saved);
  } else {
    localStorage.removeItem(DESTINATION);
  }
}

export function takeDestination(verified) {
  const local = JSON.parse(sessionStorage.getItem(DESTINATION));
  sessionStorage.removeItem(DESTINATION);
  const shared = JSON.parse(localStorage.getItem(DESTINATION));
  const email = JSON.parse(readSession())?.tokens.user.email.toLowerCase();
  if (verified || shared?.expires <= Date.now())
    localStorage.removeItem(DESTINATION);
  if (verified && shared?.email === email && shared?.expires > Date.now())
    return shared.path;
  if (local?.expires > Date.now() && (!local.email || local.email === email))
    return local.path;
  return null;
}

export function listen(notify) {
  notifyBrowser = notify;
  addEventListener("storage", (event) => {
    if (
      event.key === ACCOUNT_DELETED &&
      event.newValue === selectedOwner?.user
    ) {
      blockedQueue = false;
      location.reload();
      return;
    }
    if (
      (event.key === SESSION || event.key === null) &&
      identity(readSession()) !== activeIdentity
    ) {
      if (awaitingDeletion && event.key === SESSION && !readSession()) {
        notify("deletion-pending");
      } else if (blockedQueue) notify("session-changed");
      else location.reload();
    }
  });
  const resume = () => {
    if (document.hidden || !navigator.onLine) householdWait?.abort();
    if (!document.hidden) notify(navigator.onLine ? "online" : "offline");
  };
  addEventListener("online", resume);
  addEventListener("offline", resume);
  addEventListener("pageshow", resume);
  document.addEventListener("visibilitychange", resume);
  addEventListener("popstate", (event) => {
    document.querySelector("#picker[open]")?.close();
    const { state: target } = event;
    const previous = route;
    route = target?.visit === visit ? target : undefined;
    if (returning) {
      returning = false;
      navigate(previous.path, previous.depth);
      return;
    }
    if (
      previous &&
      route?.path === previous.path &&
      route.depth < previous.depth
    ) {
      for (
        let remaining = previous.depth - route.depth;
        remaining > 0;
        remaining -= 1
      )
        notify("back");
    } else {
      // Forward navigation cannot reconstruct a dismissed editor's private fields.
      if (route?.depth) route = undefined;
      notify(location.href);
    }
  });
}

// Only the selected tab and sheet depth go in history. Each sheet has a
// matching entry so browser Back and the in-app close button agree.
export function navigate(path, depth) {
  const previous = route;
  route = { path, depth, visit };
  if (returning) return;
  const samePath = path === previous?.path;
  const baseDepth = samePath ? depth : 0;
  if (previous && previous.depth > baseDepth) {
    returning = true;
    history.go(baseDepth - previous.depth);
    return;
  }
  if (!samePath) {
    const week = "/history/week";
    if (
      !previous ||
      (path.startsWith(week) && previous.path.startsWith(week))
    ) {
      history.replaceState({ path, depth: 0, visit }, "", path);
    } else {
      history.pushState({ path, depth: 0, visit }, "", path);
    }
  }
  for (let index = samePath ? previous.depth : 0; index < depth; index += 1) {
    history.pushState({ path, depth: index + 1, visit }, "", path);
  }
}

export async function request(url, token, body, timeoutMs, watch) {
  const controller = new AbortController();
  if (watch) {
    householdWait?.abort();
    householdWait = controller;
  }
  const timeout = setTimeout(() => controller.abort(), timeoutMs);
  try {
    const headers = { Accept: "application/json" };
    if (token) headers.Authorization = `Bearer ${token}`;
    if (body) headers["Content-Type"] = "application/json";
    const response = await fetch(url, {
      body,
      cache: "no-store",
      credentials: "omit",
      headers,
      method: body ? "POST" : "GET",
      redirect: "error",
      signal: controller.signal,
    });
    return JSON.stringify([
      response.status,
      await response.json().catch(() => null),
    ]);
  } finally {
    clearTimeout(timeout);
    if (householdWait === controller) householdWait = undefined;
  }
}

function identity(raw) {
  if (!raw) return null;
  const { id, server, tokens } = JSON.parse(raw);
  return JSON.stringify([id, server.web, server.api, tokens.user.id]);
}

export function readSession() {
  return localStorage.getItem(SESSION);
}

function assertSession() {
  if (identity(readSession()) !== activeIdentity)
    throw new Error("Session changed");
}

export function accountDeleted(user) {
  clearDeletedAccount(user);
  activeIdentity = null;
  blockedQueue = false;
  route = undefined;
  for (const { release } of recovered.values()) release();
  recovered.clear();
}

export function writeSession(value) {
  assertSession();
  const before = readSession();
  if (value) localStorage.setItem(SESSION, value);
  else localStorage.removeItem(SESSION);
  activeIdentity = identity(value);
  if (activeIdentity !== identity(before)) {
    householdWait?.abort();
    route = undefined;
    for (const { release } of recovered.values()) release();
    recovered.clear();
  }
}

// A Web Lock lasts until the callback promise settles. The caller needs
// its release function as soon as ownership is granted, including on Safari 16.
function latch() {
  let release;
  // oxlint-disable-next-line promise/avoid-new -- bridge the Web Locks callback
  const pending = new Promise((resolve) => {
    release = resolve;
  });
  return { pending, release };
}

function claim(key, options) {
  const grant = latch();
  const lease = latch();
  const heldUntilRelease = locks.request(
    key,
    options ?? { ifAvailable: true },
    (lock) => {
      grant.release(lock ? lease.release : null);
      if (lock) return lease.pending;
    }
  );
  return Promise.race([grant.pending, heldUntilRelease]);
}

// WebKit can grant a waiting tab the lock before it receives the previous
// tab's storage update. Let that write arrive before rechecking the session.
async function waitForSessionWrite(previous) {
  if (readSession() !== previous) return;
  const changed = latch();
  const onStorage = ({ key, newValue }) => {
    if (key === null || (key === SESSION && newValue !== previous))
      changed.release();
  };
  addEventListener("storage", onStorage);
  // A tab can close or lose its connection without writing a new session.
  const timeout = setTimeout(changed.release, 500);
  await changed.pending;
  clearTimeout(timeout);
  removeEventListener("storage", onStorage);
  // Use the existing retry path if the tab still sees the old credentials.
  if (readSession() === previous) throw new Error("Session update unavailable");
}

export async function lockSession() {
  if (!locks) return () => null;
  const previous = readSession();
  const immediate = await claim(SESSION);
  if (immediate) return immediate;

  const release = await claim(SESSION, { signal: AbortSignal.timeout(15_000) });
  try {
    await waitForSessionWrite(previous);
    return release;
  } catch (error) {
    release();
    throw error;
  }
}

export async function lockDeletion() {
  const release = await lockSession();
  // Another tab without Web Locks can still expire the session. Hide
  // private data while awaiting confirmation and reload on failure.
  awaitingDeletion = true;
  return () => {
    awaitingDeletion = false;
    release();
    if (identity(readSession()) !== activeIdentity) location.reload();
  };
}

// Rune replaced a web app that kept its sign-in, settings and unsent entries
// here too. See src/previous_web.rs for how they continue.
const PREVIOUS = "bubsie_";
const PREVIOUS_QUEUE = "bubsie_outbox:";

export function lockPreviousWeb() {
  if (!locks) return () => null;
  const signal = AbortSignal.timeout(15_000);
  return claim("bubsie-session-refresh", { signal });
}

function previousBaby(user) {
  try {
    return JSON.parse(localStorage.getItem(`bubsie_cache:${user}:baby`))?.id;
  } catch {
    return null;
  }
}

export function readPreviousWeb() {
  const read = (name) => localStorage.getItem(PREVIOUS + name) ?? undefined;
  const refreshToken = read("refresh_token");
  if (!refreshToken) return null;
  return JSON.stringify({
    baby: previousBaby(tokenPayload(read("token"))?.sub),
    measurementUnit: read("measurement_unit"),
    refreshToken,
    sound: read("sound"),
    station: read("device_mode"),
    stationActions: read("station_actions"),
    volumeUnit: read("volume_unit"),
  });
}

// Its open tabs reload into Rune when their session marker goes.
export function retirePreviousWeb() {
  for (const key of Object.keys(localStorage)) {
    if (key.startsWith(PREVIOUS) && !key.startsWith(PREVIOUS_QUEUE))
      localStorage.removeItem(key);
  }
}

// One tab's unsent changes. Closing the page ended a discard's undo period,
// and a request still in flight then confirmed nothing.
function previousEntries(raw) {
  try {
    const { outbox, hidden } = JSON.parse(raw);
    const discarded = hidden.map((id) => ({ ...outbox[id], id, op: "delete" }));
    return [
      ...Object.values(outbox).filter(({ id }) => !hidden.includes(id)),
      ...discarded,
    ].map((entry) => ({
      ...entry,
      patch: { ...entry.sentPatch, ...entry.patch },
    }));
  } catch {
    return null;
  }
}

function sameOwner(left, right) {
  return (
    left?.user === right?.user &&
    left?.server?.web === right?.server?.web &&
    left?.server?.api === right?.server?.api
  );
}

function newQueue() {
  const bytes = crypto.getRandomValues(new Uint8Array(16));
  return (
    PREFIX + Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("")
  );
}

function sessionOwner() {
  const session = JSON.parse(readSession());
  return session && { server: session.server, user: session.tokens.user.id };
}

async function acquireQueue(owner) {
  const previous = sessionStorage.getItem(TAB);
  let key = previous?.startsWith(PREFIX) ? previous : newQueue();
  let release;
  if (locks) {
    try {
      release = await claim(key);
      if (!release) key = newQueue();
    } catch {
      // Private browsers may expose Web Locks but refuse all requests.
      // Stay on this tab's queue and never recover another tab's work.
      locks = undefined;
    }
  }
  if ((!locks || release) && owner) {
    const pending = JSON.parse(localStorage.getItem(key));
    if (pending && !sameOwner(pending.owner, owner)) {
      release?.();
      release = undefined;
      key = newQueue();
    }
  }
  if (locks && !release) {
    release = await claim(key);
    if (!release) throw new Error("Could not reserve this tab’s queue");
  }
  sessionStorage.setItem(TAB, key);
  held?.();
  held = release;
  queueKey = key;
  selectedOwner = owner;
}

export async function prepare() {
  if (queueKey) return;
  activeIdentity = identity(readSession());
  try {
    ({ locks } = navigator);
  } catch {
    locks = undefined;
  }
  await acquireQueue(sessionOwner());
}

export async function selectQueue(raw) {
  const owner = JSON.parse(raw);
  const pending = JSON.parse(localStorage.getItem(queueKey));
  if (pending && !sameOwner(owner, pending.owner)) await acquireQueue(owner);
  selectedOwner = owner;
  assertSession();
}

// Hold each abandoned queue until the controller has durably saved every
// entry under its own lock. Closing a tab mid-transfer leaves a recoverable copy.
export function recover() {
  if (document.hidden) return;
  clearTimeout(retryRecovery);
  if (scanning) {
    retryRecovery = setTimeout(recover, 1000);
    return;
  }
  scanQueues(true);
}

const isPrevious = (key, owner) =>
  key.startsWith(`${PREVIOUS_QUEUE}${owner.user}:`);

function claimAbandoned(key, owner) {
  // Without locks, a closed tab cannot be told from an open one. The previous
  // app's changes can still be taken, because sending them twice is harmless.
  if (isPrevious(key, owner))
    return locks ? claim(key.replace("_", "-")) : () => null;
  return claim(key);
}

function abandonedEntries(key, owner) {
  const raw = localStorage.getItem(key);
  if (isPrevious(key, owner)) return previousEntries(raw);
  const queue = JSON.parse(raw);
  return sameOwner(owner, queue?.owner) && Array.isArray(queue.entries)
    ? queue.entries
    : null;
}

async function scanQueues(retry) {
  if (scanning || document.hidden) return;
  scanning = true;
  let occupied = false;
  try {
    const owner = sessionOwner();
    if (!owner) return;
    const keys = Object.keys(localStorage).filter(
      (key) =>
        isPrevious(key, owner) ||
        (locks && held && key.startsWith(PREFIX) && key !== queueKey)
    );
    for (const key of keys) {
      if (recovered.has(key)) continue;
      const release = await claimAbandoned(key, owner);
      if (!release) {
        occupied = true;
        continue;
      }
      try {
        assertSession();
        const entries =
          sameOwner(owner, sessionOwner()) && abandonedEntries(key, owner);
        if (!entries) continue;
        recovered.set(key, {
          entries,
          previous: isPrevious(key, owner),
          release,
        });
        notifyBrowser("recover");
      } finally {
        if (!recovered.has(key)) release();
      }
    }
  } catch {
    notifyBrowser("storage-error");
  } finally {
    scanning = false;
    // The tab regaining focus can run before the closing tab releases its
    // Web Lock. Give it one more chance before the next periodic refresh.
    if (retry && occupied) {
      clearTimeout(retryRecovery);
      retryRecovery = setTimeout(() => scanQueues(false), 1000);
    }
  }
}

export function recoverable() {
  assertSession();
  const entries = (previous) =>
    [...recovered.values()]
      .filter((item) => item.previous === previous)
      .flatMap((item) => item.entries);
  return JSON.stringify({
    pending: entries(false),
    previousWeb: entries(true),
  });
}

export function readLocal() {
  const cache = JSON.parse(localStorage.getItem(CACHE));
  const pending = JSON.parse(localStorage.getItem(queueKey));
  if (pending && sameOwner(cache?.owner, pending.owner)) {
    cache.journal.outbox = pending.entries;
  } else if (pending && sameOwner(selectedOwner, pending.owner)) {
    return JSON.stringify({
      owner: selectedOwner,
      web: selectedOwner.server.web,
      journal: { outbox: pending.entries },
    });
  }
  return cache ? JSON.stringify(cache) : null;
}

function writeQueue(entries, owner) {
  if (entries.length) {
    blockedQueue = true;
    localStorage.setItem(queueKey, JSON.stringify({ entries, owner }));
  } else {
    localStorage.removeItem(queueKey);
  }
  blockedQueue = false;
}

export function writeLocal(raw) {
  const cache = JSON.parse(raw);
  const entries = cache.journal.outbox;
  if (blockedQueue && identity(readSession()) !== activeIdentity) {
    // Another tab changed accounts. Finish only this tab's private queue
    // before reloading, leaving the new session and its snapshot untouched.
    if (cache.owner && !sameOwner(selectedOwner, cache.owner))
      throw new Error("Session changed");
    writeQueue(entries, selectedOwner);
    location.reload();
    return;
  }
  assertSession();
  const owner = sessionOwner();
  if (!owner && cache.owner) {
    // An in-flight request can expire the session while local storage is
    // full. Only retry this tab's own outbox. Never restore credentials.
    if (entries.length && sameOwner(selectedOwner, cache.owner)) {
      writeQueue(entries, cache.owner);
      return;
    }
    // Remember a new server after expiration without discarding the last
    // account's queued changes. They still belong to its original server.
    const previous = JSON.parse(localStorage.getItem(CACHE));
    if (!sameOwner(previous?.owner, cache.owner))
      throw new Error("Session changed");
    previous.web = cache.web;
    localStorage.setItem(CACHE, JSON.stringify(previous));
    return;
  }
  if (!sameOwner(owner, cache.owner)) throw new Error("Session changed");
  writeQueue(entries, owner);
  cache.journal.outbox = [];
  localStorage.setItem(CACHE, JSON.stringify(cache));
  if (recovered.size) {
    const ids = new Set(entries.map((entry) => entry.id));
    for (const [key, item] of recovered) {
      const left = item.entries.filter((entry) => !ids.has(entry.id));
      if (left.length === 0) {
        localStorage.removeItem(key);
        recovered.delete(key);
        item.release();
      } else if (item.previous && left.length < item.entries.length) {
        // Never import the rest twice because one entry could not be read.
        item.entries = left;
        const outbox = Object.fromEntries(
          left.map((entry) => [entry.id, entry])
        );
        localStorage.setItem(key, JSON.stringify({ hidden: [], outbox }));
      }
    }
  }
}

function decodeBytes(value) {
  const binary = atob(value.replaceAll("-", "+").replaceAll("_", "/"));
  return Uint8Array.from(binary, (character) => character.codePointAt(0));
}

function encode(data) {
  return btoa(String.fromCodePoint(...new Uint8Array(data)))
    .replaceAll("+", "-")
    .replaceAll("/", "_")
    .replace(/=+$/u, "");
}

// Safari before 18.4 and earlier Chromium releases have WebAuthn without
// the Level 3 JSON conversion methods.
function optionsFromJSON(input, register) {
  const parse = register
    ? PublicKeyCredential.parseCreationOptionsFromJSON
    : PublicKeyCredential.parseRequestOptionsFromJSON;
  if (parse) return parse.call(PublicKeyCredential, input);
  const convert = (entry) => ({ ...entry, id: decodeBytes(entry.id) });
  const publicKey = { ...input, challenge: decodeBytes(input.challenge) };
  if (register) {
    publicKey.user = convert(input.user);
    publicKey.excludeCredentials = input.excludeCredentials?.map(convert);
  } else {
    publicKey.allowCredentials = input.allowCredentials?.map(convert);
  }
  return publicKey;
}

function credentialJSON(credential, register) {
  if (credential.toJSON) return credential.toJSON();
  const { id, rawId, type, authenticatorAttachment, response } = credential;
  const clientDataJSON = encode(response.clientDataJSON);
  return {
    authenticatorAttachment,
    clientExtensionResults: credential.getClientExtensionResults(),
    id,
    rawId: encode(rawId),
    response: register
      ? {
          attestationObject: encode(response.attestationObject),
          clientDataJSON,
          transports: response.getTransports?.(),
        }
      : {
          authenticatorData: encode(response.authenticatorData),
          clientDataJSON,
          signature: encode(response.signature),
          userHandle: response.userHandle
            ? encode(response.userHandle)
            : undefined,
        },
    type,
  };
}

export async function passkey(register, options) {
  const publicKey = optionsFromJSON(JSON.parse(options), register);
  const credential = register
    ? await navigator.credentials.create({ publicKey })
    : await navigator.credentials.get({ publicKey });
  return JSON.stringify(credentialJSON(credential, register));
}

// Rune owns the editable input and restores its HTML username hint on
// focus changes. Add the WebAuthn token only to that sign-in field.
function markUsername(field) {
  if (
    field instanceof HTMLInputElement &&
    field.getAttribute("autocomplete") === "username"
  )
    field.setAttribute("autocomplete", "username webauthn");
}

export function beginAutofill() {
  const controller = new AbortController();
  const observer = new MutationObserver((records) => {
    for (const record of records) markUsername(record.target);
  });
  observer.observe(document.body, {
    attributeFilter: ["autocomplete"],
    subtree: true,
  });
  controller.signal.addEventListener("abort", () => observer.disconnect());
  document.addEventListener("focus", (event) => markUsername(event.target), {
    capture: true,
    signal: controller.signal,
  });
  markUsername(document.activeElement);
  return controller;
}

export function endAutofill(controller) {
  controller.abort();
}

export async function canAutofill({ signal }) {
  const available =
    await globalThis.PublicKeyCredential?.isConditionalMediationAvailable?.();
  return available && !signal.aborted;
}

export async function suggest({ signal }, options) {
  if (signal.aborted) return null;
  const credential = await navigator.credentials.get({
    mediation: "conditional",
    publicKey: optionsFromJSON(JSON.parse(options), false),
    signal,
  });
  return signal.aborted || !credential
    ? null
    : JSON.stringify(credentialJSON(credential, false));
}

let audio;
export function chime() {
  try {
    audio ??= new AudioContext();
    const tone = audio.createOscillator();
    const gain = audio.createGain();
    tone.frequency.value = 880;
    gain.gain.setValueAtTime(0.1, audio.currentTime);
    gain.gain.exponentialRampToValueAtTime(0.001, audio.currentTime + 0.12);
    tone.connect(gain).connect(audio.destination);
    tone.start();
    tone.stop(audio.currentTime + 0.12);
  } catch {
    // Audio is optional on silent devices.
  }
}
