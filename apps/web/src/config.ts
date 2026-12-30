import { defineConfig } from "@bubsie/standard-config";
import { z } from "zod";

const fingerprint = "(?:[A-Fa-f0-9]{2}:){31}[A-Fa-f0-9]{2}";
const fingerprints = new RegExp(`^${fingerprint}(?:, *${fingerprint})*$`, "u");

export default defineConfig({
  prefix: "bubsie_web",
  public: ["apiUrl", "sourceUrl"],
  schema: z.object({
    androidCertificateSha256: z
      .string()
      .regex(fingerprints)
      .optional()
      .describe(
        "Comma-separated SHA-256 fingerprints of the trusted Bubsie Android app signing certificates"
      ),
    appleTeamId: z
      .string()
      .regex(/^[A-Z0-9]{10}$/)
      .optional()
      .describe(
        "Apple Developer Team ID for Bubsie universal links and passkeys"
      ),
    apiUrl: z.url().describe("Public URL of the GraphQL API"),
    sourceUrl: z
      .url()
      .optional()
      .describe("Source code link shown on the homepage (hidden if unset)"),
  }),
});
