import { randomBytes } from "node:crypto";

import { decodeJwt } from "jose";

import type { BrowserGrant } from "./browser-oauth.js";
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

type DeviceGrant = NonNullable<Awaited<ReturnType<Issuer["pending"]>>>;
type Pending = DeviceGrant | BrowserGrant;
interface SignIn {
  pending: BrowserGrant;
  requestId?: string;
  attempts: number;
}
interface Review {
  pending: Pending;
  babies: Profile["myBabies"];
  session: Session;
  expires: number;
}
interface Connection {
  babyId: string;
  clientId: string;
  expires: number;
  scopes: string[];
  session: Session;
  refreshing?: Promise<Session>;
}

const credentials = "token refreshToken user { id }";
const profile =
  "query Caregiver { me { id email } canManageBabies myBabies { id name birthDate } }";

export const caregivers = ({ apiUrl, origin }: HttpConfig, issuer: Issuer) => {
  const signIns = new Map<string, SignIn>();
  const approvals = new Map<string, Review>();
  const connections = new Map<string, Connection>();
  const anonymous = graphql(apiUrl, undefined, true);

  const revoke = async (subject: string) => {
    if (connections.delete(subject)) await issuer.remove(subject);
  };
  const cleanup = setInterval(() => {
    for (const [ticket, signIn] of signIns) {
      if (signIn.pending.expires <= Date.now()) signIns.delete(ticket);
    }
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

  const prepareReview = async (pending: Pending, session: Session) => {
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

  const review = async (code: string, token: string) => {
    const pending = await issuer.pending(code);
    if (!pending) return null;
    const { verifyMcpSignIn: session } = await anonymous<{
      verifyMcpSignIn: Session | null;
    }>(
      `mutation Verify($token:String!, $origin:String!) { verifyMcpSignIn(token:$token,origin:$origin) { ${credentials} } }`,
      { token, origin }
    );
    return session && prepareReview(pending, session);
  };

  const saveSignIn = (signIn: SignIn) => {
    const ticket = randomBytes(32).toString("base64url");
    signIns.set(ticket, signIn);
    return ticket;
  };
  const takeSignIn = (ticket: string) => {
    const signIn = signIns.get(ticket);
    signIns.delete(ticket);
    return signIn && signIn.pending.expires > Date.now() ? signIn : null;
  };
  const authorize = async (params: URLSearchParams) => {
    const pending = await issuer.authorize(params);
    if (!pending || signIns.size >= 1024) return null;
    const ticket = saveSignIn({ pending, attempts: 0 });
    return { ticket, redirect: pending.redirect };
  };
  const cancel = (ticket: string) => {
    const signIn = takeSignIn(ticket);
    if (!signIn) return null;
    return issuer.browserDecision(signIn.pending, false, []);
  };
  const sendCode = async (ticket: string, address: string) => {
    const signIn = takeSignIn(ticket);
    if (!signIn || signIn.requestId) return null;
    const { requestMcpSignInCode: requestId } = await anonymous<{
      requestMcpSignInCode: string;
    }>(
      `mutation LoginCode($email:String!, $origin:String!) {
        requestMcpSignInCode(email:$email,origin:$origin)
      }`,
      { email: address, origin }
    );
    if (!requestId) return null;
    return saveSignIn({ ...signIn, requestId });
  };
  const verifyCode = async (ticket: string, code: string) => {
    const signIn = takeSignIn(ticket);
    if (!signIn?.requestId) return null;
    const { verifyMcpSignInCode: session } = await anonymous<{
      verifyMcpSignInCode: Session | null;
    }>(
      `mutation VerifyCode($requestId:ID!, $code:String!, $origin:String!) {
        verifyMcpSignInCode(requestId:$requestId,code:$code,origin:$origin) { ${credentials} }
      }`,
      { requestId: signIn.requestId, code, origin }
    );
    if (session) return prepareReview(signIn.pending, session);
    const attempts = signIn.attempts + 1;
    if (attempts >= 5) return null;
    return { retry: saveSignIn({ ...signIn, attempts }) };
  };

  const decide = async (
    ticket: string,
    approve: boolean,
    babyId: string,
    logging: boolean
  ) => {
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
    const granted = pending.scopes.filter(
      (scope) => pending.kind === "device" || logging || scope !== "mcp:write"
    );
    const decision =
      pending.kind === "browser"
        ? await issuer.browserDecision(pending, approve, granted)
        : await issuer.decide(pending.id, approve);
    if (!decision) return false;
    if (decision.subject) {
      const ttl = pending.scopes.includes("offline_access")
        ? refreshSeconds
        : accessSeconds;
      connections.set(decision.subject, {
        babyId,
        clientId: pending.clientId,
        session,
        scopes: granted,
        expires: Date.now() + ttl * 1000,
      });
    }
    return { redirect: decision.redirect };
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

  const resolve = async (
    subject: string,
    scopes: string[],
    clientId: string
  ) => {
    const connection = connections.get(subject);
    if (
      !connection ||
      connection.clientId !== clientId ||
      connection.expires <= Date.now() ||
      scopes.some((s) => !connection.scopes.includes(s))
    )
      return null;
    try {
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
    authorize,
    cancel,
    email,
    review,
    decide,
    resolve,
    revoke,
    sendCode,
    verifyCode,
    close: () => clearInterval(cleanup),
  };
};
