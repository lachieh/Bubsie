// Android Credential Manager uses the app's signing identity as its origin.
// The web origin and RP ID stay tied to this installation's configured host.
export const passkeyOrigins = (webUrl: string, fingerprint?: string) => {
  const origins = [new URL(webUrl).origin];
  if (fingerprint) {
    const bytes = Buffer.from(fingerprint.replaceAll(":", ""), "hex");
    origins.push(`android:apk-key-hash:${bytes.toString("base64url")}`);
  }
  return origins;
};
