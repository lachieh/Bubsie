export type Graphql = <T>(
  query: string,
  variables?: Record<string, unknown>
) => Promise<T>;

export class OperationRefused extends Error {
  constructor(message = "Sign in to Bubsie again.") {
    super(message);
  }
}

export const graphql =
  (apiUrl: string, token?: string, writable = false): Graphql =>
  async <T>(query: string, variables?: Record<string, unknown>) => {
    // Only fixed single-operation documents defined here are ever dispatched.
    if (!writable && !query.trimStart().startsWith("query ")) {
      throw new Error("This operation requires write access.");
    }
    const response = await fetch(apiUrl, {
      body: JSON.stringify({ query, variables }),
      headers: {
        ...(token ? { Authorization: `Bearer ${token}` } : {}),
        "Content-Type": "application/json",
      },
      method: "POST",
      redirect: "error",
      signal: AbortSignal.timeout(10_000),
    }).catch(() => null);
    if (response?.status === 401) throw new OperationRefused();
    const result = (await response?.json().catch(() => null)) as {
      data?: T;
      errors?: { extensions?: { code?: string } }[];
    } | null;
    const code = result?.errors?.[0]?.extensions?.code;
    if (code === "UNAUTHENTICATED") throw new OperationRefused();
    if (code === "REFUSED")
      throw new OperationRefused(
        "Bubsie refused this operation. Check access and refresh the records."
      );
    if (!response?.ok || !result?.data || result.errors?.length) {
      throw new Error(
        "Bubsie could not confirm the result. Check the connection and retry with the same operation ID."
      );
    }
    return result.data;
  };
