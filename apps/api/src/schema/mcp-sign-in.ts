import { randomUUID } from "node:crypto";

import { magicLinks, users } from "@bubsie/db";
import type { Database } from "@bubsie/db";
import { and, eq, gt, like } from "drizzle-orm";
import { z } from "zod";

import {
  emailChallenge,
  mcpCodeKey,
  mcpLinkKey,
  verifyMcpCode,
  verifyMcpLink,
} from "../auth/magic-link.js";
import type { AuthTokens } from "../auth/session.js";
import { sendMcpCodeEmail, sendMcpLoginEmail } from "../email/send.js";
import { config } from "../env.js";
import { builder } from "./builder.js";
import { emailAddress } from "./email-address.js";
import { refuse } from "./errors.js";
import { AuthPayloadType } from "./types.js";

const requestSignIn = async (
  db: Database,
  args: { origin: string; email: string },
  method: "code" | "link"
) => {
  const { origin } = args;
  if (!config.mcpOrigin || config.mcpOrigin !== origin)
    throw refuse("MCP is not enabled for this origin");
  const email = emailAddress(args.email);
  const challenge = method === "code" ? emailChallenge() : null;
  const id = challenge?.id ?? randomUUID();
  const token = randomUUID();
  const deliver = await db.transaction(async (tx) => {
    const [user] = await tx
      .select({ id: users.id })
      .from(users)
      .where(eq(users.email, email))
      .for("update");
    if (!user) return false;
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
    if (recent) return false;
    await tx.insert(magicLinks).values({
      codeHash: challenge?.codeHash,
      email,
      expiresAt: new Date(Date.now() + 10 * 60_000),
      id,
      token: challenge ? mcpCodeKey(origin, id) : mcpLinkKey(origin, token),
    });
    return true;
  });
  if (deliver) {
    try {
      await (challenge
        ? sendMcpCodeEmail(email, challenge.code)
        : sendMcpLoginEmail(email, token));
    } catch {
      // An error only for known addresses would reveal who has an account.
      await db.delete(magicLinks).where(eq(magicLinks.id, id));
    }
  }
  return id;
};

const payload = (session: AuthTokens | null) =>
  session && {
    ...session,
    user: { ...session.user, householdId: null, name: null },
  };

builder.mutationField("requestMcpSignIn", (t) =>
  t.boolean({
    args: {
      email: t.arg.string({ required: true }),
      origin: t.arg.string({ required: true }),
    },
    resolve: async (_root, args, ctx) => {
      await requestSignIn(ctx.db, args, "link");
      return true;
    },
  })
);

builder.mutationField("requestMcpSignInCode", (t) =>
  t.id({
    args: {
      email: t.arg.string({ required: true }),
      origin: t.arg.string({ required: true }),
    },
    resolve: (_root, args, ctx) => requestSignIn(ctx.db, args, "code"),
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
      return payload(await verifyMcpLink(token, origin));
    },
    type: AuthPayloadType,
  })
);

builder.mutationField("verifyMcpSignInCode", (t) =>
  t.field({
    args: {
      code: t.arg.string({ required: true }),
      origin: t.arg.string({ required: true }),
      requestId: t.arg.id({ required: true }),
    },
    nullable: true,
    resolve: async (_root, { code, origin, requestId }) => {
      if (!config.mcpOrigin || config.mcpOrigin !== origin) return null;
      return payload(await verifyMcpCode(String(requestId), code, origin));
    },
    type: AuthPayloadType,
  })
);
