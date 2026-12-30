import { z } from "zod";

import { defineTool } from "./tool.js";

export const listBabies = defineTool(
  "list_babies",
  "List the active children this connection can access. Use the exact ID and confirm the child before logging.",
  z.strictObject({}),
  "mcp",
  "myBabies",
  async (_, { request, babyId }) => {
    if (babyId) {
      const { myBabies } = await request<{
        myBabies: { id: string; name: string }[];
      }>("query { myBabies { id name } }");
      return myBabies.filter((baby) => baby.id === babyId);
    }
    const { myBabies } = await request<{ myBabies: unknown[] }>(
      "query { myBabies { id name birthDate birthWeightG } }"
    );
    return myBabies;
  }
);

export const addBaby = defineTool(
  "add_baby",
  "Add a baby to your household.",
  z.strictObject({
    birthDate: z.iso.date(),
    birthWeightG: z.int().positive().optional(),
    name: z.string().trim().min(1),
  }),
  "mcp:write",
  "addBaby",
  async (args, { request }) => {
    const data = await request<{ addBaby: unknown }>(
      `
      mutation AddBaby($name: String!, $birthDate: String!, $birthWeightG: Int) {
        addBaby(name: $name, birthDate: $birthDate, birthWeightG: $birthWeightG) {
          id name birthDate birthWeightG
        }
      }`,
      args
    );
    return data.addBaby;
  }
);
