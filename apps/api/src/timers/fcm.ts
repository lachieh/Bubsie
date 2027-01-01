import { createPrivateKey } from "node:crypto";

import { JWT } from "google-auth-library";
import { z } from "zod";

import type { Config } from "../config.gen.js";

const account = z.object({
  client_email: z.email(),
  private_key: z.string(),
  project_id: z.string().regex(/^[a-z][a-z0-9-]{4,28}[a-z0-9]$/u),
  type: z.literal("service_account"),
});

const client = z.object({
  apiKey: z.string().regex(/^AIza[\w-]{35}$/u),
  appId: z.string().regex(/^1:\d{1,20}:android:[\da-f]{8,64}$/u),
});

export type AndroidProject = z.infer<typeof client> & {
  projectId: string;
  relay: boolean;
};
const relayKey = /^[\w-]{32,128}$/u;

export const sendHint = async (
  projectId: string,
  fid: string,
  topic: string,
  token: string
) => {
  const response = await fetch(
    `https://fcm.googleapis.com/v1/projects/${projectId}/messages:send`,
    {
      body: JSON.stringify({
        message: {
          android: { collapse_key: "sync", priority: "high", ttl: "900s" },
          data: { sync: topic },
          fid,
        },
      }),
      headers: {
        Authorization: `Bearer ${token}`,
        "Content-Type": "application/json",
      },
      method: "POST",
      redirect: "error",
      signal: AbortSignal.timeout(10_000),
    }
  );
  if (response.status === 404) {
    const invalid = z
      .object({
        error: z.object({
          details: z.array(z.object({ errorCode: z.string().optional() })),
        }),
      })
      .safeParse(await response.json());
    if (
      invalid.success &&
      invalid.data.error.details.some(
        (detail) => detail.errorCode === "UNREGISTERED"
      )
    )
      return "expired" as const;
  } else {
    await response.body?.cancel();
  }
  if (!response.ok) throw new Error("Firebase delivery deferred");
  return "sent" as const;
};

// Only the Android client settings may leave this process. Ignore endpoint URLs
// in service account JSON and send only to Google's fixed messaging endpoint.
export const firebase = ({
  fcmApiKey,
  fcmAppId,
  fcmServiceAccount,
  fcmRelayClients,
  timerPushEnabled,
}: Pick<
  Config,
  | "fcmApiKey"
  | "fcmAppId"
  | "fcmServiceAccount"
  | "fcmRelayClients"
  | "timerPushEnabled"
>) => {
  if (
    timerPushEnabled === false ||
    !(fcmApiKey || fcmAppId || fcmServiceAccount)
  )
    return;
  try {
    const credentials = account.parse(JSON.parse(fcmServiceAccount ?? ""));
    const project = {
      ...client.parse({ apiKey: fcmApiKey, appId: fcmAppId }),
      projectId: credentials.project_id,
      relay: false,
    };
    if (createPrivateKey(credentials.private_key).asymmetricKeyType !== "rsa")
      throw new Error("Invalid key");
    const auth = new JWT({
      email: credentials.client_email,
      key: credentials.private_key,
      scopes: ["https://www.googleapis.com/auth/firebase.messaging"],
    });
    return {
      project,
      clients: new Set(
        fcmRelayClients?.split(",").filter((value) => relayKey.test(value))
      ),
      send: async (fid: string, topic: string) => {
        const { token } = await auth.getAccessToken();
        if (!token) throw new Error("Firebase authorization unavailable");
        return sendHint(project.projectId, fid, topic, token);
      },
    };
  } catch {
    console.warn(
      "Firebase messaging disabled. Check all three BUBSIE_API_FCM settings."
    );
  }
};

export type Firebase = NonNullable<ReturnType<typeof firebase>>;

export const routeId = (project: AndroidProject) =>
  project.relay ? `relay:${project.appId}` : project.appId;

const hostedProject = client.extend({
  projectId: account.shape.project_id,
  relay: z.literal(false),
});
const address = "https://api.bubsie.app/timers/android";
export const androidProvider = async (
  settings: Parameters<typeof firebase>[0] & Pick<Config, "fcmRelayToken">
): Promise<Firebase | undefined> => {
  if (settings.timerPushEnabled === false) return;
  // A partial local configuration must never fall through to the relay.
  if (settings.fcmAppId || settings.fcmServiceAccount || settings.fcmApiKey)
    return firebase(settings);
  const key = settings.fcmRelayToken;
  if (!key || !relayKey.test(key)) return;
  const headers = { Authorization: `Bearer ${key}` };
  try {
    const response = await fetch(address, {
      headers,
      redirect: "error",
      signal: AbortSignal.timeout(5000),
    });
    if (!response.ok) throw new Error("Android relay unavailable");
    const project = hostedProject.parse(await response.json());
    return {
      clients: new Set(),
      project: { ...project, relay: true },
      send: async (fid, topic) => {
        const result = await fetch(address, {
          headers: { ...headers, "Content-Type": "application/json" },
          method: "POST",
          redirect: "error",
          signal: AbortSignal.timeout(12_000),
          body: JSON.stringify({ appId: project.appId, fid, topic }),
        });
        await result.body?.cancel();
        if (result.status === 410) return "expired";
        if (result.status !== 204) throw new Error("Android relay deferred");
        return "sent";
      },
    };
  } catch {
    console.warn(
      "Android relay unavailable. Check the configured relay and restart the API."
    );
  }
};
