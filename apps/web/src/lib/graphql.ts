import { fetchPublicConfig } from "@bubsie/standard-config/client";

import type { PublicConfig } from "@/config.gen";

/** The server understood the request and refused it, with a message for the
 * person. Decided by the error's code (see apps/api/src/schema/errors.ts). */
export class RequestRefusedError extends Error {
  override name = "RequestRefusedError";
}

const REFUSAL_CODES = new Set([
  "REFUSED",
  "BAD_USER_INPUT",
  "GRAPHQL_PARSE_FAILED",
  "GRAPHQL_VALIDATION_FAILED",
]);

interface Reply<T> {
  data?: T;
  errors?: { extensions?: { code?: string }; message: string }[];
}

export const graphql = async <T>(
  query: string,
  variables: Record<string, unknown>
): Promise<T | undefined> => {
  const { apiUrl } = await fetchPublicConfig<PublicConfig>();
  const response = await fetch(apiUrl, {
    body: JSON.stringify({ query, variables }),
    headers: { "Content-Type": "application/json" },
    method: "POST",
  });
  const { data, errors = [] } = (await response.json()) as Reply<T>;
  const [error] = errors;
  if (error && REFUSAL_CODES.has(error.extensions?.code ?? ""))
    throw new RequestRefusedError(error.message);
  if (error || !response.ok)
    throw new Error(error?.message ?? `HTTP ${response.status}`);
  return data;
};
