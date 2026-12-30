import { randomUUID } from "node:crypto";

import { magicLinks, users } from "@bubsie/db";
import { and, eq, gt, like } from "drizzle-orm";
import { z } from "zod";

import { mcpLinkKey, verifyMagicLink } from "../auth/magic-link.js";
import { sendMcpLoginEmail } from "../email/send.js";
import { config } from "../env.js";
import { builder } from "./builder.js";
import { refuse } from "./errors.js";
import { AuthPayloadType } from "./types.js";

builder.mutationField("requestMcpSignIn", (t) =>
  t.boolean({
    args: {
      email: t.arg.string({ required: true }),
      origin: t.arg.string({ required: true }),
    },
    resolve: async (_root, args, ctx) => {
      if (!config.mcpOrigin || config.mcpOrigin !== args.origin)
        throw refuse("MCP is not enabled for this origin");
      const email = args.email.trim().toLowerCase();
      if (!z.email().max(254).safeParse(email).success)
        throw refuse("Enter one email address");
      const token = await ctx.db.transaction(async (tx) => {
        const [user] = await tx
          .select({ id: users.id })
          .from(users)
          .where(eq(users.email, email))
          .for("update");
        if (!user) return;
        const [recent] = await tx
          .select({ id: magicLinks.id })
          .from(magicLinks)
          .where(
            and(
              eq(magicLinks.email, email),
              like(magicLinks.token, "mcp:%"),
              gt(magicLinks.createdAt, new Date(Date.now() - 60_000))
            )
          )
          .limit(1);
        if (recent) return;
        const value = randomUUID();
        await tx.insert(magicLinks).values({
          email,
          expiresAt: new Date(Date.now() + 10 * 60_000),
          token: mcpLinkKey(args.origin, value),
        });
        return value;
      });
      if (token) {
        try {
          await sendMcpLoginEmail(email, token);
        } catch {
          // An error only for known addresses would reveal who has an account.
          await ctx.db
            .delete(magicLinks)
            .where(eq(magicLinks.token, mcpLinkKey(args.origin, token)));
        }
      }
      return true;
    },
  })
);

builder.mutationField("verifyMcpSignIn", (t) =>
  t.field({
    args: {
      origin: t.arg.string({ required: true }),
      token: t.arg.string({ required: true }),
    },
    nullable: true,
    resolve: async (_root, { origin, token }) => {
      if (
        !config.mcpOrigin ||
        config.mcpOrigin !== origin ||
        !z.uuid().safeParse(token).success
      )
        return null;
      const session = await verifyMagicLink(token, origin);
      if (!session) return null;
      return {
        ...session,
        user: { ...session.user, householdId: null, name: null },
      };
    },
    type: AuthPayloadType,
  })
);
