import { subscriptionPath } from "./relay.js";

describe("timer relay", () => {
  it("only exposes the ntfy distributor read protocols and discards other parameters", () => {
    const topic = "/upAbcd12345678";
    expect(
      subscriptionPath(`${topic}/json?poll=1&since=none&message=ignore`, false)
    ).toBe(`${topic}/json?since=none&poll=1`);
    expect(subscriptionPath(`${topic}/ws?since=abc`, true)).toBe(
      `${topic}/ws?since=abc`
    );
    expect(subscriptionPath(`${topic}/auth`, false)).toBe(`${topic}/auth`);
    for (const path of [
      "/v1/account",
      "/other/json",
      topic,
      `${topic}/publish`,
      `${topic}/../auth`,
      `${topic}/ws`,
    ]) {
      expect(subscriptionPath(path, false)).toBeUndefined();
    }
    expect(subscriptionPath(`${topic}/json`, true)).toBeUndefined();
  });
});
