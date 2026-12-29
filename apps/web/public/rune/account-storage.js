// The Next.js and canvas clients can be signed in as different caregivers
// in the same browser. Only erase the account the server just deleted.
export const ACCOUNT_DELETED = "bubsie:account-deleted";
export const RUNE_SESSION = "bubsie:rune:session";
export const RUNE_CACHE = "bubsie:rune:cache";
export const RUNE_QUEUE = "bubsie:rune:queue:";
export const RUNE_DESTINATION = "bubsie:rune:destination";
const LOGIN_SERVER = "bubsie:login-server";
const WEB_ADDRESS = /^https?:\/\/[^/\s\\][^\s\\]*$/iu;

/** @param {string} address Bubsie's web address, not the GraphQL endpoint. */
export function loginServerOrigin(address) {
  const value = address.trim();
  if (!WEB_ADDRESS.test(value) || value.includes("?") || value.includes("#"))
    return null;
  try {
    const url = new URL(value);
    if (url.username || url.password || url.port === "0") return null;
    return url.origin;
  } catch {
    return null;
  }
}

// This is a destination for the signed-out screen only. Session credentials
// and GraphQL requests always stay with the installation that issued them.
export function savedLoginServer() {
  try {
    const saved = localStorage.getItem(LOGIN_SERVER);
    const origin = saved && loginServerOrigin(saved);
    return origin && origin !== location.origin ? origin : null;
  } catch {
    return null;
  }
}

/** @param {string} address Validated web origin selected on the login screen. */
export function saveLoginServer(address) {
  const origin = loginServerOrigin(address);
  if (!origin) throw new Error("Invalid Bubsie server address");
  if (origin === location.origin) localStorage.removeItem(LOGIN_SERVER);
  else localStorage.setItem(LOGIN_SERVER, origin);
}

/**
 * These fields are for local display and cache ownership only.
 * @param {string | null} token Stored access token
 * @returns {{email?:string,exp?:number,sub?:string} | null} Unverified account display fields
 */
export function tokenPayload(token) {
  if (!token) return null;
  try {
    const part = token.split(".")[1].replaceAll("-", "+").replaceAll("_", "/");
    const bytes = Uint8Array.from(atob(part), (c) => c.codePointAt(0));
    return JSON.parse(new TextDecoder().decode(bytes));
  } catch {
    return null;
  }
}

function read(key) {
  try {
    return JSON.parse(localStorage.getItem(key));
  } catch {
    return null;
  }
}

/** @param {string} user Deleted account ID from the API */
export function clearDeletedAccount(user) {
  const token = tokenPayload(localStorage.getItem("bubsie_token"));
  if (token?.sub === user) {
    localStorage.removeItem("bubsie_token");
    localStorage.removeItem("bubsie_refresh_token");
    localStorage.removeItem("bubsie_auth_redirect");
    localStorage.removeItem("bubsie_device_mode");
    localStorage.setItem("bubsie_session", "deleted");
    sessionStorage.removeItem("bubsie_amount_prompts_skipped");
  }
  const rune = read(RUNE_SESSION)?.tokens?.user;
  if (rune?.id === user) {
    localStorage.removeItem(RUNE_SESSION);
    sessionStorage.removeItem(RUNE_DESTINATION);
    if (read(RUNE_DESTINATION)?.email === rune.email)
      localStorage.removeItem(RUNE_DESTINATION);
  }
  if (read(RUNE_CACHE)?.owner?.user === user)
    localStorage.removeItem(RUNE_CACHE);
  for (const key of Object.keys(localStorage)) {
    if (
      key.startsWith(`bubsie_cache:${user}:`) ||
      key.startsWith(`bubsie_outbox:${user}:`) ||
      (key.startsWith(RUNE_QUEUE) && read(key)?.owner?.user === user)
    )
      localStorage.removeItem(key);
  }
  // Invalidate live tabs, including ones with an unsaved draft in memory.
  localStorage.setItem(ACCOUNT_DELETED, user);
  localStorage.removeItem(ACCOUNT_DELETED);
}
