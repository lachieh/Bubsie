import { isIPv4 } from "node:net";

import type { Context, Hono, MiddlewareHandler } from "hono";
import { html } from "hono/html";
import { z } from "zod";

import type { caregivers } from "./caregiver.js";
import type { HttpConfig } from "./config.js";

const page = (
  title: string,
  content: ReturnType<typeof html>
) => html`<!doctype html>
  <html lang="en">
    <head>
      <meta charset="utf-8" />
      <meta name="viewport" content="width=device-width, initial-scale=1" />
      <link rel="icon" href="/icons/icon-small.svg" type="image/svg+xml" />
      <title>${title} · Bubsie</title>
      <style>
        body {
          background: #f9f7f1;
          color: #213e3c;
          font:
            1.05rem/1.5 system-ui,
            sans-serif;
          margin: 0;
        }
        main {
          max-width: 30rem;
          margin: auto;
          padding: clamp(1.25rem, 6vw, 4rem) 1.25rem;
          overflow-wrap: anywhere;
        }
        strong {
          color: #125f55;
        }
        h1 {
          font-size: 1.8rem;
          line-height: 1.15;
          margin: 0.65rem 0;
        }
        input,
        button {
          font: inherit;
          border: 1px solid #617570;
          border-radius: 0.6rem;
          padding: 0.65rem;
          background: white;
          color: inherit;
        }
        input:not([type="radio"], [type="checkbox"]) {
          box-sizing: border-box;
          width: 100%;
          margin-top: 0.25rem;
        }
        input[type="radio"],
        input[type="checkbox"] {
          accent-color: #125f55;
          width: 1.15rem;
          height: 1.15rem;
          vertical-align: middle;
        }
        label {
          display: block;
          padding: 0.5rem 0;
        }
        button {
          margin: 0.75rem 0.25rem 0 0;
          cursor: pointer;
        }
        button[value="allow"],
        button:not([value]) {
          background: #125f55;
          color: white;
          border-color: #125f55;
        }
        fieldset {
          border: 0;
          padding: 0;
          margin: 1rem 0;
        }
        legend {
          font-weight: 600;
        }
      </style>
    </head>
    <body>
      <main>
        <strong>Bubsie</strong>
        <h1>${title}</h1>
        ${content}
      </main>
    </body>
  </html>`;

const expired = () =>
  page(
    "Start again",
    html`<p>
      This sign-in, code or selection is no longer available. Start a new
      connection from your agent.
    </p>`
  );

const cancel = html`<button
  formaction="/device/cancel"
  formnovalidate
  value="cancel"
>
  Cancel
</button>`;
const returnAddress = (redirect: string) => html`
  <p>
    Continue only if you started this connection and trust the app at this
    return address.
  </p>
  <p><strong dir="ltr">${redirect}</strong></p>
`;

const formHost = /^[a-z\d-]+(?:\.[a-z\d-]+)*$/iu;

const formDestination = (redirect: string) => {
  const url = new URL(redirect);
  if (url.protocol !== "https:" && url.protocol !== "http:")
    return url.protocol;
  // CSP host sources cannot match IP literals other than 127.0.0.1.
  if (
    !formHost.test(url.hostname) ||
    (isIPv4(url.hostname) && url.hostname !== "127.0.0.1")
  )
    return null;
  return url.origin;
};

const policy = (redirect?: string) => {
  const target = redirect && formDestination(redirect);
  return `default-src 'none'; img-src 'self'; script-src 'self'; style-src 'unsafe-inline'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'${target ? ` ${target}` : ""}`;
};

const returnToClient = (c: Context, redirect: string) => {
  c.header("Referrer-Policy", "no-referrer");
  if (formDestination(redirect)) return c.redirect(redirect, 303);
  // Complete the same-origin form submission before navigating to an IP literal.
  c.header("Refresh", `0; url=${redirect}`);
  return c.html(
    page(
      "Returning to your app",
      html`<p>
        <a href="${redirect}" rel="noreferrer">Continue to the app</a>
      </p>`
    )
  );
};

const codePage = (
  { ticket, redirect }: { ticket: string; redirect: string },
  retry = false
) =>
  page(
    "Check your email",
    html` ${returnAddress(redirect)}
      <p>
        If that address belongs to a caregiver, we’ll send a six-digit code.
        Enter it here within 10 minutes. Never share it in chat.
      </p>
      ${retry
        ? html`<p role="alert">
            That code didn’t work. Check the code and try again.
          </p>`
        : ""}
      <form action="/device/code" method="post">
        <input type="hidden" name="ticket" value="${ticket}" />
        <label
          >Sign-in code<input
            required
            name="code"
            autocomplete="one-time-code"
            inputmode="numeric"
            pattern="[0-9]{6}"
            maxlength="6"
        /></label>
        <button>Review access</button>
        ${cancel}
      </form>`
  );

export const registerDevice = (
  app: Hono,
  { apiUrl, origin }: HttpConfig,
  accounts: ReturnType<typeof caregivers>
) => {
  const reviewPage = (
    review: NonNullable<Awaited<ReturnType<typeof accounts.review>>>
  ) => {
    const { email, babies, pending, ticket } = review;
    const writable = pending.scopes.includes("mcp:write");
    const deviceLabel = writable
      ? "Allow reading and logging"
      : "Allow reading";
    const refresh = pending.scopes.includes("offline_access");
    return page(
      "Allow this connection?",
      html` ${pending.kind === "browser"
          ? returnAddress(pending.redirect)
          : html`<p>
              Check that <strong>${pending.code}</strong> matches the code in
              your agent.
            </p>`}
        <p>
          Signed in as <strong>${email}</strong> on ${new URL(apiUrl).origin}.
          Bubsie MCP at ${origin} will let the agent
        </p>
        <ul>
          <li>
            Read the selected child’s name, recent entries, notes and timers.
          </li>
          ${writable && pending.kind === "device"
            ? html`<li>
                <strong>Log new entries and start timers as you.</strong>
              </li>`
            : ""}
          <li>
            ${refresh
              ? "Renew access for up to 8 hours."
              : "Connect for up to 15 minutes."}
          </li>
        </ul>
        <p>Your agent may store the information it reads.</p>
        <form action="/device/decision" method="post">
          <input type="hidden" name="ticket" value="${ticket}" />
          <fieldset>
            <legend>
              ${babies.length
                ? "Choose one child"
                : "No active children available"}
            </legend>
            ${babies.map(
              (baby) =>
                html`<label
                  ><input
                    type="radio"
                    name="baby"
                    required
                    value="${baby.id}"
                  />
                  ${baby.name} · ${baby.birthDate} · ${baby.id.slice(-6)}</label
                >`
            )}
          </fieldset>
          ${writable && pending.kind === "browser" && babies.length
            ? html`<label
                ><input type="checkbox" name="logging" value="yes" /> Also let
                this agent log new entries and start timers as me.</label
              >`
            : ""}
          <button name="decision" value="deny" formnovalidate>Deny</button>
          ${babies.length
            ? html`<button name="decision" value="allow">
                ${pending.kind === "browser"
                  ? "Allow selected access"
                  : deviceLabel}
              </button>`
            : ""}
        </form>`
    );
  };

  const protect: MiddlewareHandler = async (c, next) => {
    if (c.req.method === "POST" && c.req.header("origin") !== origin)
      return c.body(null, 403);
    c.header("Content-Security-Policy", policy());
    c.header("Referrer-Policy", "strict-origin");
    await next();
  };
  app.use("/device/*", protect);
  app.get("/api/auth/oauth2/authorize", protect, async (c) => {
    const start = await accounts.authorize(new URL(c.req.url).searchParams);
    if (!start) return c.html(expired(), 400);
    c.header("Content-Security-Policy", policy(start.redirect));
    return c.html(
      page(
        "Connect an app to Bubsie",
        html` <p>
            Sign in with your caregiver email for ${new URL(apiUrl).origin}.
            You’ll choose one child and review access before returning to the
            app.
          </p>
          ${returnAddress(start.redirect)}
          <form action="/device/send-code" method="post">
            <input type="hidden" name="ticket" value="${start.ticket}" />
            <label
              >Email address<input
                required
                type="email"
                autocomplete="email"
                name="email"
                maxlength="254"
            /></label>
            <button>Email me a code</button>
            ${cancel}
          </form>`
      )
    );
  });
  app.post("/device/cancel", async (c) => {
    const form = await c.req.parseBody();
    const decision = await accounts.cancel(String(form.ticket));
    if (!decision) return c.html(expired(), 400);
    return returnToClient(c, decision.redirect);
  });
  app.post("/device/send-code", async (c) => {
    const form = await c.req.parseBody();
    const email = z.email().max(254).safeParse(form.email);
    if (!email.success) return c.text("Enter a valid email address.", 400);
    const step = await accounts.sendCode(String(form.ticket), email.data);
    if (!step) return c.html(expired(), 400);
    c.header("Content-Security-Policy", policy(step.redirect));
    return c.html(codePage(step));
  });
  app.post("/device/code", async (c) => {
    const form = await c.req.parseBody();
    const review = await accounts.verifyCode(
      String(form.ticket),
      String(form.code).trim()
    );
    if (!review) return c.html(expired(), 400);
    if ("retry" in review) {
      c.header("Content-Security-Policy", policy(review.retry.redirect));
      return c.html(codePage(review.retry, true), 400);
    }
    if (review.pending.kind === "browser")
      c.header("Content-Security-Policy", policy(review.pending.redirect));
    return c.html(reviewPage(review));
  });

  app.get("/device", (c) =>
    c.html(
      page(
        "Connect your agent",
        html` <p>
            Sign in with your caregiver email for ${new URL(apiUrl).origin}.
            You’ll choose one child and review what your agent can do.
          </p>
          <form action="/device/email" method="post">
            <label
              >Email address<input
                required
                autocomplete="email"
                type="email"
                name="email"
            /></label>
            <button>Email me a sign-in link</button>
          </form>`
      )
    )
  );

  app.post("/device/email", async (c) => {
    const form = await c.req.parseBody();
    const email = z.email().max(254).safeParse(form.email);
    if (!email.success) return c.text("Enter a valid email address.", 400);
    if (!(await accounts.email(email.data))) return c.html(expired(), 400);
    return c.html(
      page(
        "Check your email",
        html` <p>
            If that address belongs to a caregiver, you’ll get a link to review
            access. Open it and enter the code shown by your agent. Links expire
            in 10 minutes.
          </p>
          <p>Keep your email link private. Never paste it into a chat.</p>`
      )
    );
  });

  // URL fragments stay out of requests and access logs. Email scanners can
  // open the page without consuming the sign-in link.
  app.get("/device/verify.js", (c) =>
    c.body(
      `
    const token = location.hash.slice(1);
    history.replaceState(null, "", "/device/verify");
    document.querySelector('input[name="token"]').value = token;
  `,
      200,
      { "Content-Type": "text/javascript" }
    )
  );

  app.get("/device/verify", (c) =>
    c.html(
      page(
        "Check your device code",
        html` <p>
            Only use a code from an agent you’re connecting yourself. Someone
            else’s code would give them access to your child’s records.
          </p>
          <form action="/device/review" method="post" autocomplete="off">
            <input type="hidden" name="token" />
            <label
              >Device code<input
                required
                name="code"
                autocapitalize="characters"
                maxlength="12"
            /></label>
            <button>Review access</button>
          </form>
          <script src="/device/verify.js"></script>`
      )
    )
  );

  app.post("/device/review", async (c) => {
    const form = await c.req.parseBody();
    const token = z.uuid().safeParse(form.token);
    const code = String(form.code).replaceAll(/[\s-]/gu, "").toUpperCase();
    if (!token.success || code.length !== 8) return c.html(expired(), 400);
    const review = await accounts.review(code, token.data);
    if (!review) return c.html(expired(), 400);
    return c.html(reviewPage(review));
  });

  app.post("/device/decision", async (c) => {
    const form = await c.req.parseBody();
    const allow = form.decision === "allow";
    if (!allow && form.decision !== "deny") return c.html(expired(), 400);
    const decision = await accounts.decide(
      String(form.ticket),
      allow,
      String(form.baby),
      form.logging === "yes"
    );
    if (!decision) return c.html(expired(), 400);
    if (decision.redirect) return returnToClient(c, decision.redirect);
    return c.html(
      page(
        allow ? "Connection approved" : "Access denied",
        html`<p>You can close this page and return to your agent.</p>`
      )
    );
  });
};
