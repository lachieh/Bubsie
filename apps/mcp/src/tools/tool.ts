import type { z } from "zod";

import type { Graphql } from "../graphql.js";

export interface Access {
  babyId?: string;
  request: Graphql;
  writable: boolean;
}

export const defineTool = <T extends z.ZodObject>(
  name: string,
  description: string,
  inputSchema: T,
  scope: "mcp" | "mcp:write",
  field: string,
  run: (args: z.infer<T>, access: Access) => Promise<unknown>
) => ({
  description,
  field,
  inputSchema,
  name,
  scope,
  call(input: unknown, access: Access) {
    if (scope === "mcp:write" && !access.writable) {
      throw new Error("This operation requires mcp:write.");
    }
    const args = inputSchema.parse(input);
    if (access.babyId && "babyId" in args && args.babyId !== access.babyId) {
      throw new Error("This child is unavailable.");
    }
    return run(args, access);
  },
});

export type Tool = ReturnType<typeof defineTool>;
