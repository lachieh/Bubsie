import { generateKeyPairSync, randomBytes, randomUUID } from "node:crypto";

import { applePayload, appleProvider, packet } from "./apple.js";
import { seal } from "./envelope.js";
import { androidProvider, firebase, sendHint, routeId } from "./fcm.js";
import { hostedDelivery } from "./hosted.js";

const appId = "1:123456789:android:0123456789abcdef";
const apiKey = `AIza${"a".repeat(35)}`;
const projectId = "demo-bubsie";
const fid = "c123456789012345678901";
const topic = randomUUID();

describe("partner timer delivery", () => {
  it("disables incomplete messaging projects and returns only client settings", () => {
    const { privateKey } = generateKeyPairSync("rsa", { modulusLength: 2048 });
    const settings = {
      fcmApiKey: apiKey,
      fcmAppId: appId,
      fcmServiceAccount: JSON.stringify({
        type: "service_account",
        client_email: "test@example.test",
        project_id: projectId,
        private_key: privateKey.export({ type: "pkcs8", format: "pem" }),
      }),
    };
    expect(firebase({})).toBeUndefined();
    expect(firebase({ ...settings, timerPushEnabled: false })).toBeUndefined();
    expect(firebase(settings)?.project).toStrictEqual({
      apiKey,
      appId,
      projectId,
      relay: false,
    });
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    try {
      expect(firebase({ ...settings, fcmApiKey: "" })).toBeUndefined();
      expect(
        firebase({ ...settings, fcmServiceAccount: "garbage" })
      ).toBeUndefined();
      expect(JSON.stringify(warn.mock.calls)).not.toContain("PRIVATE KEY");
    } finally {
      warn.mockRestore();
    }
  });

  it("sends one opaque wake and expires only unregistered installations", async () => {
    const send = vi.spyOn(globalThis, "fetch");
    try {
      send.mockResolvedValueOnce(new Response(null, { status: 200 }));
      await expect(sendHint(projectId, fid, topic, "test")).resolves.toBe(
        "sent"
      );
      expect(send.mock.calls[0][0]).toBe(
        "https://fcm.googleapis.com/v1/projects/demo-bubsie/messages:send"
      );
      expect(JSON.parse(String(send.mock.calls[0][1]?.body))).toStrictEqual({
        message: {
          android: { collapse_key: "sync", priority: "high", ttl: "900s" },
          data: { sync: topic },
          fid,
        },
      });
      send.mockResolvedValueOnce(
        Response.json(
          { error: { details: [{ errorCode: "UNREGISTERED" }] } },
          { status: 404 }
        )
      );
      await expect(sendHint(projectId, fid, topic, "test")).resolves.toBe(
        "expired"
      );
      for (const status of [404, 429, 500]) {
        send.mockResolvedValueOnce(Response.json({ error: {} }, { status }));
        await expect(sendHint(projectId, fid, topic, "test")).rejects.toThrow(
          "deferred"
        );
      }
    } finally {
      send.mockRestore();
    }
  });

  it("never forwards the journal, key, event ID or sound to the Apple relay", async () => {
    const relayKey = randomBytes(32).toString("hex");
    expect(appleProvider({})).toBeUndefined();
    expect(
      appleProvider({ timerPushEnabled: false, apnsRelayToken: relayKey })
    ).toBeUndefined();
    const provider = appleProvider({ apnsRelayToken: relayKey });
    const id = randomUUID();
    const key = randomBytes(32).toString("base64");
    const sealed = seal(key, { id, kind: "sleep", start: 12_345 });
    const message = {
      event: "start",
      sealed,
      token: randomBytes(64).toString("hex"),
    } as const;
    expect(
      packet.safeParse({ ...message, baby: "example" }).success
    ).toBeFalsy();
    const send = vi
      .spyOn(globalThis, "fetch")
      .mockResolvedValueOnce(new Response(null, { status: 204 }));
    try {
      await expect(provider?.send(message)).resolves.toBe("sent");
      expect(JSON.parse(String(send.mock.calls[0][1]?.body))).toStrictEqual(
        message
      );
      const push = applePayload(message);
      expect(push.aps).toMatchObject({
        "content-state": { sealed },
        event: "start",
        "attributes-type": "CareTimer",
        "input-push-token": 1,
      });
      expect(push.aps).not.toHaveProperty("alert.sound");
      expect(push.aps["content-state"]).toStrictEqual({ sealed });
      expect(JSON.stringify(push)).not.toContain(key);
      expect(JSON.stringify(push)).not.toContain(id);
      const end = applePayload({ ...message, event: "end" });
      expect(end.aps).not.toHaveProperty("alert");
      expect(end.aps).toHaveProperty("dismissal-date", end.aps.timestamp - 1);
    } finally {
      send.mockRestore();
    }
  });
});

describe("relay consent", () => {
  const fcmRelayToken = randomBytes(32).toString("hex");
  const project = { appId, apiKey, projectId, relay: false };
  it("never discovers a relay for a disabled or partially configured server", async () => {
    const network = vi
      .spyOn(globalThis, "fetch")
      .mockRejectedValue(new Error("unexpected call"));
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    try {
      await expect(
        androidProvider({ timerPushEnabled: false, fcmRelayToken })
      ).resolves.toBeUndefined();
      await expect(androidProvider({})).resolves.toBeUndefined();
      await expect(
        androidProvider({ fcmAppId: appId, fcmRelayToken })
      ).resolves.toBeUndefined();
      expect(network).not.toHaveBeenCalled();
    } finally {
      network.mockRestore();
      warn.mockRestore();
    }
  });
  it("only relays a refresh for an authorized receiver and project", async () => {
    const send = vi.fn(() => Promise.resolve("sent" as const));
    const relay = hostedDelivery(undefined, {
      clients: new Set([fcmRelayToken]),
      project,
      send,
    });
    await expect(relay.request("/android")).resolves.toMatchObject({
      status: 403,
    });
    const headers = {
      Authorization: `Bearer ${fcmRelayToken}`,
      "Content-Type": "application/json",
    };
    const answer = await relay.request("/android", { headers });
    await expect(answer.json()).resolves.toStrictEqual(project);
    const post = (payload: unknown) =>
      relay.request("/android", {
        headers,
        method: "POST",
        body: JSON.stringify(payload),
      });
    await expect(
      post({ appId, fid, topic, title: "not allowed" })
    ).resolves.toMatchObject({ status: 400 });
    await expect(post({ appId: "other", fid, topic })).resolves.toMatchObject({
      status: 400,
    });
    await expect(post({ appId, fid, topic })).resolves.toMatchObject({
      status: 204,
    });
    expect(send.mock.calls).toHaveLength(1);
    expect(send).toHaveBeenCalledWith(fid, topic);
  });
  it("keeps a relay route separate from a direct subscription", async () => {
    const network = vi
      .spyOn(globalThis, "fetch")
      .mockResolvedValueOnce(Response.json(project))
      .mockResolvedValueOnce(new Response(null, { status: 204 }));
    try {
      const provider = await androidProvider({ fcmRelayToken });
      if (!provider) throw new Error("missing relay");
      expect(routeId(provider.project)).not.toBe(routeId(project));
      await expect(provider.send(fid, topic)).resolves.toBe("sent");
      expect(JSON.parse(String(network.mock.calls[1][1]?.body))).toStrictEqual({
        fid,
        topic,
        appId,
      });
    } finally {
      network.mockRestore();
    }
  });
});
