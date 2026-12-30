import { passkeyOrigins } from "./passkey-origins";

describe("passkey origins", () => {
  it("uses each configured Play signing identity across Android versions", () => {
    const first = Array.from({ length: 32 }, () => "ff").join(":");
    const second = Array.from({ length: 32 }, () => "00").join(":");
    expect(
      passkeyOrigins("https://example.test", `${first}, ${second}`)
    ).toStrictEqual([
      "https://example.test",
      `android:apk-key-hash:${Buffer.alloc(32, 255).toString("base64url")}`,
      `android:apk-key-hash:${Buffer.alloc(32).toString("base64url")}`,
    ]);
  });
  it("accepts only the configured web origin by default", () => {
    expect(passkeyOrigins("https://example.test:8443/")).toStrictEqual([
      "https://example.test:8443",
    ]);
  });
  it("allows the signing certificate explicitly selected by this server", () => {
    const certificate = Array.from({ length: 32 }, (_, index) =>
      index.toString(16).padStart(2, "0")
    ).join(":");
    expect(passkeyOrigins("https://example.test", certificate)).toStrictEqual([
      "https://example.test",
      "android:apk-key-hash:AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8",
    ]);
  });
});
