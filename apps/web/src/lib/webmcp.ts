import type { Config } from "@/config.gen";

import { searchDescription, searchPublicPages } from "./public-pages";

const properties = {
  title: "Search Bubsie help",
  description: searchDescription,
  inputSchema: {
    type: "object",
    properties: { query: { type: "string", maxLength: 256 } },
    required: ["query"],
    additionalProperties: false,
  },
  outputSchema: {
    type: "object",
    properties: {
      results: {
        type: "array",
        items: {
          type: "object",
          properties: {
            text: { type: "string" },
            title: { type: "string" },
            url: { type: "string" },
          },
          required: ["title", "text", "url"],
        },
      },
    },
    required: ["results"],
  },
};

type Execute = (input: { query: string }) => Promise<unknown>;
interface Tool {
  name: string;
  execute: Execute;
}
interface ModelContext {
  registerTool: (
    tool: Tool & typeof properties & { annotations: { readOnlyHint: boolean } },
    options: { signal: AbortSignal }
  ) => Promise<void> | void;
}

declare global {
  interface Window {
    toolManager?: {
      registerTool: (
        tool: Tool & {
          naturalLanguageProperties: typeof properties & {
            annotations: { effectHint: "none" };
          };
          signal: AbortSignal;
        }
      ) => Promise<void>;
    };
  }
  interface Document {
    modelContext?: ModelContext;
  }
  interface Navigator {
    modelContext?: ModelContext;
  }
}

export const registerHelpSearch = async (
  site: Pick<Config, "origin" | "mcpOrigin" | "sourceUrl">,
  signal: AbortSignal
) => {
  const name = "search_bubsie_help";
  const execute = ({ query }: { query: string }) => {
    if (typeof query !== "string" || query.length > 256)
      return Promise.reject(new Error("Enter up to 256 characters"));
    return Promise.resolve({ results: searchPublicPages(site, query) });
  };
  if (window.toolManager?.registerTool) {
    await window.toolManager.registerTool({
      name,
      naturalLanguageProperties: {
        ...properties,
        annotations: { effectHint: "none" },
      },
      execute,
      signal,
    });
    return;
  }
  const context = document.modelContext ?? navigator.modelContext;
  if (!context?.registerTool) return;
  await context.registerTool(
    {
      ...properties,
      annotations: { readOnlyHint: true },
      name,
      execute: async (input) => {
        const { results } = await execute(input);
        return {
          content: [{ type: "text", text: JSON.stringify(results) }],
          structuredContent: { results },
        };
      },
    },
    { signal }
  );
};
