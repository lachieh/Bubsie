// Android Credential Manager uses the app's signing identity as its origin.
// The web origin and RP ID stay tied to this installation's configured host.
export const passkeyOrigins = (webUrl: string, fingerprints?: string) => [
  new URL(webUrl).origin,
  ...(fingerprints?.split(",") ?? []).map((fingerprint) => {
    const bytes = Buffer.from(fingerprint.replaceAll(":", ""), "hex");
    return `android:apk-key-hash:${bytes.toString("base64url")}`;
  }),
];
