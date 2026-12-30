import { setTimeout as wait } from "node:timers/promises";

import { z } from "zod";

import { originUrl } from "./config.js";
import { clientId, deviceGrant, scopes } from "./identifiers.js";

const deviceResponse = z.object({
  user_code: z.string().regex(/^[A-Z0-9-]{8,12}$/u),
  device_code: z.string().min(1),
  expires_in: z.int().positive().max(3600),
  interval: z.int().positive().max(60).default(5),
  verification_uri: z.url(),
});

const tokenResponse = z.union([
  z.object({ access_token: z.string().regex(/^[A-Za-z0-9._~-]+$/u) }),
  z.object({ error: z.string() }),
]);

export const login = async (args: string[]) => {
  const parsed = originUrl.safeParse(args[0]);
  if (!parsed.success || args.length > 2 || (args[1] && args[1] !== "--write"))
    throw new Error(
      "Usage: bubsie-mcp login https://mcp.example.org [--write]"
    );
  if (process.stdout.isTTY)
    throw new Error(
      "Capture stdout in a private variable or secret store before signing in."
    );
  const origin = parsed.data;
  const post = async (path: string, fields: Record<string, string>) => {
    const response = await fetch(origin + path, {
      method: "POST",
      body: new URLSearchParams({
        client_id: clientId,
        resource: `${origin}/mcp`,
        ...fields,
      }),
      redirect: "error",
      signal: AbortSignal.timeout(15_000),
    });
    return response.json().catch(() => null);
  };
  const code = deviceResponse.safeParse(
    await post("/api/auth/device/code", {
      scope: args[1] ? scopes.join(" ") : "mcp",
    })
  );
  if (!code.success || code.data.verification_uri !== `${origin}/device`)
    throw new Error("The server did not return a valid Bubsie device code.");

  const { user_code, verification_uri, expires_in, device_code } = code.data;
  const expires = Date.now() + expires_in * 1000;
  let { interval } = code.data;
  process.stderr.write(
    `Open ${verification_uri} and sign in with your caregiver email.\nEnter code ${user_code} and review access. Keep the email link private.\n`
  );
  while (Date.now() + interval * 1000 < expires) {
    await wait(interval * 1000);
    const response = tokenResponse.safeParse(
      await post("/api/auth/oauth2/token", {
        grant_type: deviceGrant,
        device_code,
      })
    );
    if (!response.success) throw new Error("Unexpected token response.");
    if ("access_token" in response.data) {
      process.stdout.write(`${response.data.access_token}\n`);
      return;
    }
    if (response.data.error === "slow_down") interval += 5;
    else if (response.data.error !== "authorization_pending")
      throw new Error("Connection denied or expired. Start a new connection.");
  }
  throw new Error("Device code expired. Start a new connection.");
};
