import { defineConfig } from "@bubsie/standard-config";
import { z } from "zod";

const fingerprint = "(?:[A-Fa-f0-9]{2}:){31}[A-Fa-f0-9]{2}";
const fingerprints = new RegExp(`^${fingerprint}(?:, *${fingerprint})*$`, "u");

const origin = z.url().refine((value) => {
  if (!URL.canParse(value)) return false;
  const url = new URL(value);
  return (
    value === url.origin &&
    (url.protocol === "https:" ||
      (url.protocol === "http:" &&
        ["localhost", "127.0.0.1", "[::1]"].includes(url.hostname)))
  );
}, "Use an HTTPS origin without a trailing slash, or HTTP on loopback");

export default defineConfig({
  prefix: "bubsie_web",
  public: ["apiUrl", "mcpOrigin", "sourceUrl"],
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
    mcpOrigin: origin
      .optional()
      .describe("Advertise this MCP server on the public site"),
    origin: origin
      .optional()
      .describe(
        "Canonical public site origin for the sitemap and agent discovery"
      ),
    sourceUrl: z
      .url()
      .optional()
      .describe("Source code link shown on the homepage (hidden if unset)"),
  }),
});
