import { getConfig } from "@/lib/env";

const CODE = /^[A-HJ-NP-Z2-9]{8}$/u;

// A browser station checks in from its new origin. Only that origin can
// acknowledge this code. Keep GraphQL and the caller's credentials separate.
export const POST = async (request: Request) => {
  const origin = request.headers.get("origin");
  if (!origin || origin === "null" || request.headers.has("authorization")) {
    return new Response(null, { status: 403 });
  }
  const code = await request.text();
  if (!CODE.test(code)) return new Response(null, { status: 400 });

  const { apiUrl } = await getConfig();
  const send = async (query: string) => {
    const response = await fetch(apiUrl, {
      body: JSON.stringify({ query, variables: { code } }),
      cache: "no-store",
      headers: { "Content-Type": "application/json" },
      method: "POST",
      redirect: "error",
      signal: AbortSignal.timeout(4000),
    });
    if (!response.ok) throw new Error("Could not reach the pairing service");
    return response.json();
  };

  try {
    const state = await send(
      "query($code:String!){deviceCodeRedirect(code:$code){webUrl}}"
    );
    if (state?.data?.deviceCodeRedirect?.webUrl !== origin) {
      return new Response(null, { status: 403 });
    }
    const result = await send(
      "mutation($code:String!){confirmDeviceCodeRedirect(code:$code)}"
    );
    if (result?.data?.confirmDeviceCodeRedirect !== true) {
      return new Response(null, { status: 409 });
    }
    return new Response(null, {
      headers: { "Access-Control-Allow-Origin": origin, Vary: "Origin" },
      status: 204,
    });
  } catch {
    return new Response(null, { status: 502 });
  }
};
