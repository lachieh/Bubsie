import { defineConfig } from "@bubsie/standard-config";
import { z } from "zod";

const fingerprint = "(?:[A-Fa-f0-9]{2}:){31}[A-Fa-f0-9]{2}";
const fingerprints = new RegExp(`^${fingerprint}(?:, *${fingerprint})*$`, "u");

// Reviewers type these, and nothing limits guesses, so they must be long.
const demoLogin = "[^\\s:,]+@[^\\s:,]+:[^\\s:,]{16,}";
const demoLogins = new RegExp(`^${demoLogin}(,${demoLogin})*$`, "u");

export default defineConfig({
  prefix: "bubsie_api",
  schema: z.object({
    androidCertificateSha256: z
      .string()
      .regex(fingerprints)
      .optional()
      .describe(
        "Comma-separated SHA-256 fingerprints of the trusted Bubsie Android app signing certificates"
      ),
    apnsCredentials: z
      .string()
      .optional()
      .describe("Private Apple Live Activity provider settings as JSON"),
    apnsRelayClients: z
      .string()
      .optional()
      .describe(
        "Comma-separated relay keys accepted by the App Store provider"
      ),
    apnsRelayToken: z
      .string()
      .optional()
      .describe(
        "Opt in to the Bubsie Live Activity relay with this server's key"
      ),
    databaseUrl: z.string().describe("PostgreSQL connection string"),
    demoLogins: z
      .string()
      .regex(demoLogins, "Use email:password pairs separated by commas")
      .optional()
      .describe(
        "Reusable email:password logins for app store reviewers, separated by commas. Only for a server without real families"
      ),
    fcmApiKey: z
      .string()
      .optional()
      .describe("Firebase Android client API key"),
    fcmAppId: z
      .string()
      .optional()
      .describe("Firebase Android app ID for app.bubsie.mobile"),
    fcmRelayClients: z
      .string()
      .optional()
      .describe(
        "Comma-separated relay keys accepted by the Google Play provider"
      ),
    fcmRelayToken: z
      .string()
      .optional()
      .describe("Opt in to the Bubsie Android relay with this server's key"),
    fcmServiceAccount: z
      .string()
      .optional()
      .describe(
        "Private JSON service account key or X.509 workload identity for Firebase"
      ),
    jwtSecret: z.string().min(16).describe("Secret key for signing JWTs"),
    mcpOrigin: z
      .url()
      .refine((value) => {
        if (!URL.canParse(value)) return false;
        const url = new URL(value);
        return (
          value === url.origin &&
          (url.protocol === "https:" ||
            (url.protocol === "http:" &&
              ["localhost", "127.0.0.1", "[::1]"].includes(url.hostname)))
        );
      }, "Use an HTTPS origin without a trailing slash, or HTTP on loopback")
      .optional()
      .describe("Trusted MCP service origin for caregiver sign-in links"),
    port: z.number().default(4000).describe("HTTP server port"),
    rpName: z
      .string()
      .default("Bubsie")
      .describe("Relying Party display name shown by passkey prompts"),
    smtpFrom: z
      .string()
      .min(1)
      .describe("Sender email address, e.g. noreply@example.com"),
    smtpHost: z.string().min(1).describe("SMTP server hostname"),
    smtpPass: z
      .string()
      .default("")
      .describe("SMTP password (Resend API key for smtp.resend.com)"),
    smtpPort: z.number().default(1025).describe("SMTP server port"),
    smtpUser: z
      .string()
      .default("")
      .describe("SMTP username ('resend' for smtp.resend.com)"),
    timerPushEnabled: z
      .boolean()
      .default(true)
      .describe("Allow background partner timer delivery on Android and iOS"),
    webUrl: z
      .url()
      .describe(
        "Public URL of the web app, used for CORS, passkeys, and email links"
      ),
  }),
});
