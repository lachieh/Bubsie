import { defineConfig } from "@bubsie/standard-config";
import { z } from "zod";

export const secureUrl = z.url().refine((value) => {
  if (!URL.canParse(value)) return false;
  const url = new URL(value);
  return (
    !url.username &&
    !url.password &&
    !url.search &&
    !url.hash &&
    (url.protocol === "https:" ||
      (url.protocol === "http:" &&
        ["localhost", "127.0.0.1", "[::1]"].includes(url.hostname)))
  );
}, "Use HTTPS, or HTTP on loopback for development");

export const originUrl = secureUrl.refine(
  (url) => URL.canParse(url) && new URL(url).origin === url,
  "Use an origin without a path or trailing slash"
);

const port = z.int().min(1).max(65_535).default(8262);

const variants = z.discriminatedUnion("mode", [
  z.object({
    apiUrl: z.url().describe("Bubsie GraphQL API URL"),
    mode: z.literal("stdio"),
    port,
    token: z.string().min(1).describe("Local Bubsie access token"),
  }),
  z.object({
    allowedOrigins: z
      .array(originUrl)
      .default([])
      .describe("Additional browser origins allowed to call /mcp"),
    apiUrl: secureUrl.describe("Trusted Bubsie GraphQL API URL"),
    listenHost: z
      .string()
      .min(1)
      .default("127.0.0.1")
      .describe("Address to listen on. Containers need 0.0.0.0"),
    mode: z.literal("http"),
    origin: originUrl.describe("Public origin of this MCP server"),
    port,
  }),
]);

export type HttpConfig = Extract<z.infer<typeof variants>, { mode: "http" }>;

export default defineConfig({
  prefix: "bubsie_mcp",
  schema: z.preprocess((value) => {
    if (!value || typeof value !== "object") return value;
    // Older .config/bubsie_mcp.local.yaml files used api_url. Environment
    // overrides from standard-config already use camelCase.
    const legacy = "api_url" in value ? value.api_url : undefined;
    return { apiUrl: legacy, mode: "stdio", ...value };
  }, variants),
});
