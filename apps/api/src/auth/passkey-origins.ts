// Android Credential Manager uses the app's signing identity as its origin.
// The web origin and RP ID stay tied to this installation's configured host.
export const passkeyOrigins = (webUrl: string, fingerprints?: string) => {
  const origins = [new URL(webUrl).origin];
  for (const fingerprint of fingerprints?.split(",") ?? []) {
    const bytes = Buffer.from(fingerprint.trim().replaceAll(":", ""), "hex");
    origins.push(`android:apk-key-hash:${bytes.toString("base64url")}`);
  }
  return origins;
};
