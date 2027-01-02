import { once } from "node:events";

import { createAdaptorServer } from "@hono/node-server";
import {
  discoverOAuthServerInfo,
  exchangeAuthorization,
  refreshAuthorization,
  registerClient,
  startAuthorization,
} from "@modelcontextprotocol/sdk/client/auth.js";

import { createHttpService } from "../src/http.js";
import { clientId, deviceGrant } from "../src/identifiers.js";

const ticketField = /name="ticket" value="([^"]+)"/u;
export const jsonResponse = (res: Response) => res.json();
export const callback =
  "https://oauth-redirect.googleusercontent.com/r/bubsie-example";
export const ticketFrom = (body: string) => {
  const ticket = body.match(ticketField)?.[1];
  if (!ticket) throw new Error("Missing consent ticket");
  return ticket;
};

export const browserClient = async (
  resource: string,
  method = "none",
  scope = "mcp mcp:write offline_access",
  redirect = callback
) => {
  const {
    authorizationServerUrl: issuer,
    authorizationServerMetadata: metadata,
  } = await discoverOAuthServerInfo(resource);
  const clientInformation = await registerClient(issuer, {
    metadata,
    clientMetadata: {
      redirect_uris: [redirect],
      token_endpoint_auth_method: method,
      grant_types: ["authorization_code", "refresh_token"],
      response_types: ["code"],
    },
  });
  const options = { metadata, clientInformation };
  const state = "gemini +/=&~?";
  const { authorizationUrl, codeVerifier } = await startAuthorization(issuer, {
    ...options,
    redirectUrl: redirect,
    scope,
    state,
  });
  return {
    authorizationUrl,
    clientInformation,
    state,
    revoke: (token: string) => {
      const body = new URLSearchParams({ token });
      const { client_id: id, client_secret: secret } = clientInformation;
      const headers = new Headers();
      if (method === "client_secret_basic") {
        headers.set(
          "Authorization",
          `Basic ${Buffer.from(`${id}:${secret}`).toString("base64")}`
        );
      } else {
        body.set("client_id", id);
        if (secret) body.set("client_secret", secret);
      }
      return fetch(`${issuer}/oauth2/revoke`, {
        method: "POST",
        headers,
        body,
      });
    },
    exchange: (
      authorizationCode: string,
      overrides: {
        codeVerifier?: string;
        redirectUri?: string;
        resource?: URL;
      } = {}
    ) =>
      exchangeAuthorization(issuer, {
        ...options,
        authorizationCode,
        codeVerifier,
        redirectUri: redirect,
        ...overrides,
      }),
    refresh: (refreshToken: string) =>
      refreshAuthorization(issuer, { ...options, refreshToken }),
  };
};

export const listen = async (
  fetcher: (request: Request) => Response | Promise<Response>
) => {
  const server = createAdaptorServer({ fetch: fetcher });
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  const address = server.address();
  if (!address || typeof address === "string") throw new Error("No test port");
  return {
    origin: `http://127.0.0.1:${address.port}`,
    close: async () => {
      server.close();
      await once(server, "close");
    },
  };
};

const unavailable = () => new Response(null, { status: 503 });

export const fixture = async (apiUrl: string) => {
  let serve: Parameters<typeof listen>[0] = unavailable;
  const listener = await listen((req) => serve(req));
  const { origin } = listener;
  const service = await createHttpService({
    origin,
    apiUrl,
    listenHost: "127.0.0.1",
    mode: "http",
    port: 0,
    allowedOrigins: ["https://agent.example"],
  });
  serve = service.fetch;
  const resource = `${origin}/mcp`;
  const post = (path: string, body: Record<string, string>, source = origin) =>
    fetch(origin + path, {
      method: "POST",
      redirect: "manual",
      body: new URLSearchParams(body),
      headers: { Origin: source },
    });
  const authorize = async (scope = "mcp") => {
    const res = await post("/api/auth/device/code", {
      client_id: clientId,
      resource,
      scope,
    });
    if (!res.ok) throw new Error(`Device code failed ${res.status}`);
    const codes = (await res.json()) as {
      user_code: string;
      device_code: string;
      verification_uri: string;
    };
    return {
      ...codes,
      review: async (token: string) => {
        const page = await post("/device/review", {
          code: codes.user_code,
          token,
        });
        const body = await page.text();
        const ticket = body.match(ticketField)?.[1];
        if (!ticket) throw new Error(`Review failed (${page.status})`);
        return { ticket, body };
      },
      exchange: () =>
        post("/api/auth/oauth2/token", {
          client_id: clientId,
          resource,
          grant_type: deviceGrant,
          device_code: codes.device_code,
        }),
    };
  };
  const rpc = (body: unknown, token?: string, extra?: Record<string, string>) =>
    fetch(resource, {
      method: "POST",
      headers: {
        Accept: "application/json, text/event-stream",
        "Content-Type": "application/json",
        ...(token ? { Authorization: `Bearer ${token}` } : {}),
        ...extra,
      },
      body: JSON.stringify(body),
    });
  const tools = (token?: string) =>
    rpc({ jsonrpc: "2.0", id: 1, method: "tools/list" }, token);
  const call = (
    token: string,
    name: string,
    args: Record<string, unknown> = {},
    extra?: Record<string, string>
  ) =>
    rpc(
      {
        jsonrpc: "2.0",
        id: 1,
        method: "tools/call",
        params: { name, arguments: args },
      },
      token,
      extra
    );
  return {
    origin,
    resource,
    authorize,
    post,
    rpc,
    tools,
    call,
    fetch: service.fetch,
    close: async () => {
      await listener.close();
      service.close();
    },
  };
};

export interface Tokens {
  access_token: string;
  refresh_token?: string;
  scope: string;
}
export const result = async (res: Response) => {
  const response = (await res.json()) as {
    result?: { isError?: boolean; content: { text: string }[] };
  };
  if (!response.result || response.result.isError)
    throw new Error(
      `Tool failed (${res.status}): ${response.result?.content[0].text}`
    );
  return JSON.parse(response.result.content[0].text);
};
