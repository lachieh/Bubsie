import { domainToASCII } from "node:url";

import { z } from "zod";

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

export const emailAddress = (raw: string) => {
  const email = raw.trim().toLowerCase();
  if (!address.safeParse(email).success)
    throw refuse("Enter a valid email address.");
  return email;
};
