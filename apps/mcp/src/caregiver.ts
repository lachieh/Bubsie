import { randomBytes } from "node:crypto";

import { decodeJwt } from "jose";

import type { HttpConfig } from "./config.js";
import { graphql, OperationRefused } from "./graphql.js";
import { accessSeconds, refreshSeconds } from "./oauth.js";
import type { Issuer } from "./oauth.js";

interface Session {
  token: string;
  refreshToken: string;
  user: { id: string };
}

interface Profile {
  me: { id: string; email: string } | null;
  canManageBabies: boolean;
  myBabies: { id: string; name: string; birthDate: string }[];
}

type Pending = NonNullable<Awaited<ReturnType<Issuer["pending"]>>>;
interface Review {
  pending: Pending;
  babies: Profile["myBabies"];
  session: Session;
  expires: number;
}
interface Connection {
  babyId: string;
  expires: number;
  scopes: string[];
  session: Session;
  refreshing?: Promise<Session>;
}

const credentials = "token refreshToken user { id }";
const profile =
  "query Caregiver { me { id email } canManageBabies myBabies { id name birthDate } }";

export const caregivers = ({ apiUrl, origin }: HttpConfig, issuer: Issuer) => {
  const approvals = new Map<string, Review>();
  const connections = new Map<string, Connection>();
  const anonymous = graphql(apiUrl, undefined, true);

  const revoke = async (subject: string) => {
    if (connections.delete(subject)) await issuer.remove(subject);
  };
  const cleanup = setInterval(() => {
    for (const [ticket, review] of approvals) {
      if (review.expires <= Date.now()) approvals.delete(ticket);
    }
    for (const [subject, connection] of connections) {
      if (connection.expires <= Date.now()) void revoke(subject);
    }
  }, 60_000);
  cleanup.unref();

  const current = async (session: Session) => {
    const data = await graphql(apiUrl, session.token)<Profile>(profile);
    if (!data.me || !data.canManageBabies || data.me.id !== session.user.id)
      throw new OperationRefused();
    return { email: data.me.email, babies: data.myBabies };
  };

  const email = async (address: string) => {
    const result = await anonymous<{ requestMcpSignIn: boolean }>(
      `
      mutation Login($email:String!, $origin:String!) {
        requestMcpSignIn(email:$email,origin:$origin)
      }`,
      { email: address, origin }
    );
    return result.requestMcpSignIn;
  };

  const review = async (code: string, token: string) => {
    const pending = await issuer.pending(code);
    if (!pending) return null;
    const { verifyMcpSignIn: session } = await anonymous<{
      verifyMcpSignIn: Session | null;
    }>(
      `mutation Verify($token:String!, $origin:String!) { verifyMcpSignIn(token:$token,origin:$origin) { ${credentials} } }`,
      { token, origin }
    );
    if (!session) return null;
    const account = await current(session);
    const ticket = randomBytes(32).toString("base64url");
    approvals.set(ticket, {
      pending,
      session,
      babies: account.babies,
      expires: Date.now() + 5 * 60_000,
    });
    return { ...account, ticket, pending };
  };

  const decide = async (ticket: string, approve: boolean, babyId: string) => {
    const reviewData = approvals.get(ticket);
    approvals.delete(ticket);
    if (!reviewData || reviewData.expires <= Date.now()) return false;
    const { pending, babies, session } = reviewData;
    if (approve) {
      const selected = babies.find((baby) => baby.id === babyId);
      if (!selected) return false;
      const account = await current(session);
      if (
        !account.babies.some(
          (baby) =>
            baby.id === babyId &&
            baby.name === selected.name &&
            baby.birthDate === selected.birthDate
        )
      )
        return false;
    }
    const decision = await issuer.decide(pending.id, approve);
    if (!decision) return false;
    if (decision.subject) {
      const ttl = pending.scopes.includes("offline_access")
        ? refreshSeconds
        : accessSeconds;
      connections.set(decision.subject, {
        babyId,
        session,
        scopes: pending.scopes,
        expires: Date.now() + ttl * 1000,
      });
    }
    return true;
  };

  const refresh = async (session: Session) => {
    const result = await anonymous<{ refreshToken: Session | null }>(
      `mutation Refresh($value:String!) { refreshToken(refreshToken:$value) { ${credentials} } }`,
      { value: session.refreshToken }
    );
    if (result.refreshToken?.user.id !== session.user.id)
      throw new OperationRefused();
    return result.refreshToken;
  };

  const resolve = async (subject: string, scopes: string[]) => {
    const connection = connections.get(subject);
    if (
      !connection ||
      connection.expires <= Date.now() ||
      scopes.some((s) => !connection.scopes.includes(s))
    )
      return null;
    try {
      // Only schedule a refresh using the upstream expiry. GraphQL verifies
      // the session, identity and active child again on every MCP request.
      const exp = decodeJwt(connection.session.token).exp ?? 0;
      if (exp * 1000 <= Date.now() + 15_000) {
        connection.refreshing ??= refresh(connection.session);
        try {
          connection.session = await connection.refreshing;
        } finally {
          connection.refreshing = undefined;
        }
      }
      const account = await current(connection.session);
      if (!account.babies.some((baby) => baby.id === connection.babyId))
        throw new OperationRefused();
      const writable = scopes.includes("mcp:write");
      return {
        babyId: connection.babyId,
        writable,
        userId: connection.session.user.id,
        request: graphql(apiUrl, connection.session.token, writable),
      };
    } catch (error) {
      if (!(error instanceof OperationRefused)) throw error;
      await revoke(subject);
      return null;
    }
  };

  return {
    email,
    review,
    decide,
    resolve,
    close: () => clearInterval(cleanup),
  };
};
