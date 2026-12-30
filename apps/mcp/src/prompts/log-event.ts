import type { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import { z } from "zod";

export const registerPrompts = (server: McpServer) => {
  server.prompt(
    "log-event",
    "Template for logging a baby event. Use this when a voice assistant needs to log a feed, sleep, pump, diaper or note.",
    {
      details: z
        .string()
        .describe("Natural language description, e.g. 'bottle feed 4oz'"),
      type: z
        .enum(["feed", "sleep", "diaper", "note", "pump"])
        .describe("Event type"),
    },
    (args) => ({
      messages: [
        {
          content: {
            text: `Log a ${args.type} event: ${args.details}.\n\nCall list_babies and confirm the child and details before using log_event. Ask about missing details and whether to start a timer. Use a new operationId for this entry and reuse it on retries.`,
            type: "text" as const,
          },
          role: "user" as const,
        },
      ],
    })
  );
};
