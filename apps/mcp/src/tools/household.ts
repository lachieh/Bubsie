import { z } from "zod";

import { defineTool } from "./tool.js";

export const householdTools = [
  defineTool(
    "get_household",
    "Get your current household and invite code.",
    z.strictObject({}),
    "mcp",
    "myHousehold",
    async (_, { request }) => {
      const data = await request<{ myHousehold: unknown }>(
        "query { myHousehold { id inviteCode createdAt } }"
      );
      return data.myHousehold;
    }
  ),
  defineTool(
    "create_household",
    "Create a new household.",
    z.strictObject({}),
    "mcp:write",
    "createHousehold",
    async (_, { request }) => {
      const data = await request<{ createHousehold: unknown }>(
        "mutation { createHousehold { id inviteCode } }"
      );
      return data.createHousehold;
    }
  ),
  defineTool(
    "join_household",
    "Join a household with a partner's invite code.",
    z.strictObject({ inviteCode: z.string().trim().min(1) }),
    "mcp:write",
    "joinHousehold",
    async (args, { request }) => {
      const data = await request<{ joinHousehold: unknown }>(
        `
        mutation JoinHousehold($inviteCode: String!) {
          joinHousehold(inviteCode: $inviteCode) { id inviteCode }
        }`,
        args
      );
      return data.joinHousehold;
    }
  ),
];
