import { domainToASCII } from "node:url";

import { z } from "zod";

import {
  deleteAccount,
  requestAccountDeletion,
} from "../auth/account-deletion.js";
import type { Context } from "../context.js";
import { builder } from "./builder.js";
import { refuse } from "./errors.js";

// Keep the exact address used at sign-in. Validate a single mailbox with
// placeholders for SMTPUTF8 characters, then check the encoded domain too.
const nonAscii = /[^\p{ASCII}]/gu;
const invalidCharacter = /[\s\p{Cc}\p{Cs}]/u;
const address = z
  .string()
  .max(254)
  .refine((email) => {
    if (
      invalidCharacter.test(email) ||
      !z.regexes.html5Email.test(email.replace(nonAscii, "x"))
    )
      return false;
    const domain = email.slice(email.indexOf("@") + 1);
    return z.regexes.html5Email.test(`x@${domainToASCII(domain)}`);
  });
const accountEmail = (ctx: Context, raw: string) => {
  const email = raw.trim().toLowerCase();
  if (!address.safeParse(email).success)
    throw refuse("Enter a valid email address.");
  if (ctx.currentUser && ctx.currentUser.email.toLowerCase() !== email)
    throw refuse("Use the email address for your current account.");
  return email;
};

// The public account page also works after uninstalling Bubsie. Possession
// of a fresh, single-use deletion code is required even for a signed-in user.
builder.mutationField("requestAccountDeletion", (t) =>
  t.field({
    args: { email: t.arg.string({ required: true }) },
    resolve: (_root, args, ctx) =>
      requestAccountDeletion(ctx.db, accountEmail(ctx, args.email)),
    type: "Boolean",
  })
);

builder.mutationField("deleteAccount", (t) =>
  t.field({
    args: {
      code: t.arg.string({ required: true }),
      confirmed: t.arg.boolean({ required: true }),
      email: t.arg.string({ required: true }),
    },
    resolve: async (_root, args, ctx) => {
      if (!args.confirmed)
        throw refuse("Confirm you want to permanently delete your account.");
      const id = await deleteAccount(
        ctx.db,
        accountEmail(ctx, args.email),
        args.code.trim()
      );
      if (!id)
        throw refuse(
          "This code is incorrect or expired. Check the latest email or request another code."
        );
      return id;
    },
    type: "ID",
  })
);
