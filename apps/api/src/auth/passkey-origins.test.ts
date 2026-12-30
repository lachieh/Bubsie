import { passkeyOrigins } from "./passkey-origins";

describe("passkey origins", () => {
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
  it("allows every certificate Play signs the app with", () => {
    const [older, newer] = ["00", "ff"].map((byte) =>
      Array.from({ length: 32 }, () => byte).join(":")
    );
    expect(
      passkeyOrigins("https://example.test", `${older},${newer}`)
    ).toStrictEqual([
      "https://example.test",
      `android:apk-key-hash:${"A".repeat(43)}`,
      `android:apk-key-hash:${"_".repeat(42)}8`,
    ]);
  });
});
