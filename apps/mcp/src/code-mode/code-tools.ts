import type { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import { z } from "zod";

import type { Access, Tool } from "../tools/tool.js";
import type { Executor } from "./executor.js";
import { generateTypes } from "./type-generator.js";

export const registerCodeModeTools = (
  server: McpServer,
  tools: Tool[],
  access: Access,
  executor: Executor
) => {
  const toolDescriptors = tools.map(({ name, description, inputSchema }) => ({
    name,
    description,
    inputSchema: z.toJSONSchema(inputSchema, { io: "input" }),
  }));
  const typeDefinitions = generateTypes(toolDescriptors);
  server.tool(
    "search_api",
    `Search the Bubsie API schema. Write JavaScript code that filters the \`schema\` array (each entry has name, description, inputSchema). Return the entries you need. The schema has ${String(toolDescriptors.length)} tools for baby tracking (feeds, sleep, diapers, notes).`,
    {
      code: z
        .string()
        .describe(
          "JavaScript code. `schema` is available as an array of tool descriptors. Return the filtered result."
        ),
    },
    async (args) => {
      const searchResult = await executor.execute(
        `const schema = await bubsie._getSchema(); ${args.code}`,
        { _getSchema: () => Promise.resolve(toolDescriptors) }
      );

      return {
        content: [
          {
            text: JSON.stringify({
              logs: searchResult.logs,
              result: searchResult.result,
              types: typeDefinitions,
              ...(searchResult.error ? { error: searchResult.error } : {}),
            }),
            type: "text" as const,
          },
        ],
      };
    }
  );

  server.tool(
    "execute_code",
    `Execute JavaScript code that calls Bubsie API functions. Available functions: ${toolDescriptors.map((t) => t.name).join(", ")}. Call them via bubsie.toolName(args). You can chain multiple calls. TypeScript types:\n\n${typeDefinitions}`,
    {
      code: z
        .string()
        .describe(
          "JavaScript async code. Call bubsie.list_babies(), bubsie.log_event({...}), etc. Return the final result."
        ),
    },
    async (args) => {
      const fns = Object.fromEntries(
        tools.map((tool) => [
          tool.name,
          async (input: unknown) => {
            const value = await tool.call(input ?? {}, access);
            // Code mode has always returned the GraphQL field, including
            // the bare deleteEvent boolean instead of the stdio tool wrapper.
            if (
              tool.field === "deleteEvent" &&
              value &&
              typeof value === "object" &&
              "success" in value
            )
              return { deleteEvent: value.success };
            return { [tool.field]: value };
          },
        ])
      );
      const result = await executor.execute(args.code, fns);

      return {
        content: [
          {
            text: JSON.stringify({
              logs: result.logs,
              result: result.result,
              ...(result.error ? { error: result.error } : {}),
            }),
            type: "text" as const,
          },
        ],
      };
    }
  );
};
