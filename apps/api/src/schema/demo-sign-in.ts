import { parseDemoLogins, signInToDemo } from "../auth/demo.js";
import { config } from "../env.js";
import { builder } from "./builder.js";
import { refuse } from "./errors.js";
import { AuthPayloadType } from "./types.js";

// Other servers don't have this mutation at all.
if (config.demoLogins) {
  const logins = parseDemoLogins(config.demoLogins);
  builder.mutationField("demoSignIn", (t) =>
    t.field({
      args: {
        email: t.arg.string({ required: true }),
        password: t.arg.string({ required: true }),
      },
      resolve: async (_root, args) => {
        const session = await signInToDemo(
          logins,
          args.email.trim().toLowerCase(),
          args.password.trim()
        );
        if (!session) throw refuse("That demo email or password didn’t work.");
        return {
          ...session,
          user: { ...session.user, householdId: null, name: null },
        };
      },
      type: AuthPayloadType,
    })
  );
}
