import { db, users } from "@bubsie/db";
import type { Database } from "@bubsie/db";
import { eq } from "drizzle-orm";
import type { YogaInitialContext } from "graphql-yoga";

import { verifyToken } from "./auth/jwt";
import type { JwtPayload } from "./auth/jwt";

export interface Context {
  db: Database;
  currentUser: JwtPayload | null;
  request?: Request;
}

export const createContext = async (
  ctx: YogaInitialContext
): Promise<Context> => {
  const header = ctx.request.headers.get("authorization");
  let currentUser: JwtPayload | null = null;

  if (header?.startsWith("Bearer ")) {
    const token = header.slice(7);
    const verified = await verifyToken(token);
    if (verified) {
      // A deleted account must lose access before its last JWT expires.
      const [active] = await db
        .select({ email: users.email, sub: users.id })
        .from(users)
        .where(eq(users.id, verified.sub))
        .limit(1);
      currentUser = active
        ? { ...active, caregiver: verified.caregiver }
        : null;
    }
  }

  return { currentUser, db, request: ctx.request };
};
