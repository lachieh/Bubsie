import { POST } from "./route";

const apiUrl = "https://api.example.test/graphql";
const station = "https://family.example.test";
const code = "ABCD5678";
const send = vi.fn<typeof fetch>();
const getConfig = vi.hoisted(() => vi.fn());
vi.mock(import("@/lib/env"), () => ({ getConfig }));

const checkIn = (origin: string, body = code) =>
  POST(
    new Request("https://app.example.test/rune/confirm-device", {
      method: "POST",
      body,
      headers: { origin },
    })
  );

const state = () =>
  Response.json({ data: { deviceCodeRedirect: { webUrl: station } } });

describe("station transfer confirmation", () => {
  beforeEach(() => {
    getConfig.mockResolvedValue({ apiUrl });
    send.mockReset();
    vi.stubGlobal("fetch", send);
  });

  afterEach(() => vi.unstubAllGlobals());

  it("ignores missing origins and malformed station codes", async () => {
    const untrusted = await checkIn("null");
    const malformed = await checkIn(station, "INVALID0");
    expect(untrusted.status).toBe(403);
    expect(malformed.status).toBe(400);
    expect(send).not.toHaveBeenCalled();
  });

  it("only lets the chosen server acknowledge its own code", async () => {
    send.mockResolvedValueOnce(state());
    const result = await checkIn("https://elsewhere.example.test");
    expect(result.status).toBe(403);
    expect(result.headers.has("access-control-allow-origin")).toBeFalsy();
    expect(send.mock.calls).toHaveLength(1);
  });

  it("returns no session or response data to the destination", async () => {
    send
      .mockResolvedValueOnce(state())
      .mockResolvedValueOnce(
        Response.json({ data: { confirmDeviceCodeRedirect: true } })
      );
    const result = await checkIn(station);
    expect(result.status).toBe(204);
    expect(result.headers.get("access-control-allow-origin")).toBe(station);
    expect(result.body).toBeNull();
    expect(send).toHaveBeenCalledTimes(2);
    for (const [url, options] of send.mock.calls) {
      expect(url).toBe(apiUrl);
      expect(options?.headers).toStrictEqual({
        "Content-Type": "application/json",
      });
      expect(JSON.parse(String(options?.body)).variables).toStrictEqual({
        code,
      });
    }
  });

  it("does not confirm a code if the server refuses it or goes offline", async () => {
    send
      .mockResolvedValueOnce(state())
      .mockResolvedValueOnce(
        Response.json({ data: { confirmDeviceCodeRedirect: false } })
      );
    const refused = await checkIn(station);
    expect(refused.status).toBe(409);
    send.mockRejectedValueOnce(new Error("Unavailable"));
    const offline = await checkIn(station);
    expect(offline.status).toBe(502);
  });
});
