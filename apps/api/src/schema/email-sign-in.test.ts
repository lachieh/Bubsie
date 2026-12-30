import { randomUUID } from "node:crypto";

import { db, magicLinks, refreshSessions, users } from "@bubsie/db";
import { eq, inArray } from "drizzle-orm";

const sendMail = vi.hoisted(() =>
  vi.fn<(message: { text: string; html: string }) => Promise<void>>()
);
vi.mock(import("nodemailer"), () => ({
  createTransport: vi.fn().mockReturnValue({ sendMail }),
}));

const REQUEST = `mutation($email:String!, $native:Boolean!) {
  requestEmailSignIn(email:$email, native:$native)
}`;
const CODE = `mutation($requestId:ID!, $code:String!) {
  verifySignInCode(requestId:$requestId, code:$code) { user { email } token refreshToken }
}`;
const LINK = `mutation($token:String!) {
  verifyMagicLink(token:$token) { user { email } token refreshToken }
}`;
const CODE_PATTERN = /^\d{6}$/mu;
const databaseUrl = process.env.DATABASE_URL;

interface ResponseData {
  data?: Record<string, unknown>;
  errors?: { extensions?: { code?: string } }[];
}

describe.runIf(databaseUrl)("email sign-in", () => {
  let request: (
    query: string,
    variables: Record<string, unknown>
  ) => Promise<ResponseData>;
  const addresses: string[] = [];
  const address = () => {
    const email = `signin-${randomUUID()}@example.test`;
    addresses.push(email);
    return email;
  };

  beforeAll(async () => {
    process.env.SKIP_MIGRATIONS = "1";
    process.env.BUBSIE_API_DATABASE_URL ??= databaseUrl;
    process.env.BUBSIE_API_JWT_SECRET ??= "test-secret-test-secret";
    process.env.BUBSIE_API_WEB_URL ??= "http://localhost:3000";
    process.env.BUBSIE_API_SMTP_HOST ??= "localhost";
    process.env.BUBSIE_API_SMTP_FROM ??= "test@bubsie.test";
    const { createApiYoga } = await import("../yoga.js");
    const { createContext } = await import("../context.js");
    const yoga = createApiYoga(createContext);
    request = async (query, variables) => {
      const response = await yoga.fetch("http://test/graphql", {
        body: JSON.stringify({ query, variables }),
        headers: { "Content-Type": "application/json" },
        method: "POST",
      });
      return response.json();
    };
  });

  afterEach(async () => {
    sendMail.mockReset();
    await db.delete(magicLinks).where(inArray(magicLinks.email, addresses));
    await db.delete(users).where(inArray(users.email, addresses));
    addresses.length = 0;
  });

  const issue = async (email = address(), native = true) => {
    const result = await request(REQUEST, { email, native });
    const requestId = result.data?.requestEmailSignIn;
    if (typeof requestId !== "string")
      throw new Error(`No sign-in request: ${JSON.stringify(result.errors)}`);
    const message = sendMail.mock.calls.at(-1)?.[0];
    if (!message) throw new Error("No sign-in email was sent");
    const { text, html } = message;
    const url = new URL(
      text.split(/\s+/u).find((word) => word.startsWith("http")) ?? ""
    );
    const code = text.match(CODE_PATTERN)?.[0];
    if (!code) throw new Error("Missing sign-in code");
    const token = new URLSearchParams(url.hash.slice(1)).get("token");
    if (!token) throw new Error("Missing email link token");
    return { code, email, html, requestId, text, token, url };
  };

  it.each([true, false])(
    "delivers both choices for one request (native %s)",
    async (native) => {
      const { code, html, requestId, text, token, url } = await issue(
        address(),
        native
      );
      expect(url.origin).toBe(
        new URL(process.env.BUBSIE_API_WEB_URL ?? "").origin
      );
      expect(url.pathname).toBe(native ? "/auth/verify" : "/auth/verify/web");
      expect(url.search).toBe("");
      expect(token).not.toBe(requestId);
      expect(html).toContain(`href="${url.href}"`);
      expect(html).toContain(
        native ? "Open Bubsie and sign in" : "Sign in to Bubsie"
      );
      expect(html).toContain(code);
      expect(text).toContain("15 minutes");
      expect(text).not.toContain(requestId);
    }
  );

  it("redeems a link or a code exactly once even in a race on a new account", async () => {
    const { code, email, requestId, token } = await issue();
    const replies = await Promise.all([
      request(CODE, { code, requestId }),
      request(LINK, { token }),
      request(CODE, { code, requestId }),
    ]);
    for (const reply of replies) expect(reply.errors).toBeUndefined();
    const sessions = replies
      .flatMap(({ data }) => Object.values(data ?? {}))
      .filter(Boolean);
    expect(sessions).toHaveLength(1);
    expect(sessions[0]).toMatchObject({ user: { email } });
    const saved = await db
      .select()
      .from(refreshSessions)
      .innerJoin(users, eq(refreshSessions.userId, users.id))
      .where(eq(users.email, email));
    expect(saved).toHaveLength(1);
  });

  it("accepts the code on its own request and invalidates the link", async () => {
    const { code, email, requestId, token } = await issue();
    const record = await db
      .select()
      .from(magicLinks)
      .where(eq(magicLinks.id, requestId));
    expect(record).toHaveLength(1);
    expect(record[0].codeHash).toMatch(/^[0-9a-f]{64}$/u);
    expect(record[0].token).not.toBe(token);
    const result = await request(CODE, { code, requestId });
    expect(result).toMatchObject({
      data: { verifySignInCode: { user: { email } } },
    });
    await expect(request(LINK, { token })).resolves.toStrictEqual({
      data: { verifyMagicLink: null },
    });
    await expect(request(CODE, { code, requestId })).resolves.toStrictEqual({
      data: { verifySignInCode: null },
    });
  });

  it("accepts the link once and refuses its code for an existing caregiver", async () => {
    const email = address();
    await db.insert(users).values({ email });
    const { code, requestId, token } = await issue(email, false);
    await expect(request(LINK, { token })).resolves.toMatchObject({
      data: { verifyMagicLink: { user: { email } } },
    });
    await expect(request(CODE, { code, requestId })).resolves.toStrictEqual({
      data: { verifySignInCode: null },
    });
    await expect(request(LINK, { token })).resolves.toStrictEqual({
      data: { verifyMagicLink: null },
    });
  });

  it("ties the code to a request, limits parallel guesses and leaves the email link usable", async () => {
    const { code, email, requestId, token } = await issue();
    const wrong = code === "012345" ? "654321" : "012345";
    for (const other of [token, "bad-id", randomUUID()]) {
      await expect(
        request(CODE, { code, requestId: other })
      ).resolves.toStrictEqual({ data: { verifySignInCode: null } });
    }
    const attempts = await Promise.all(
      Array.from({ length: 7 }, () => request(CODE, { code: wrong, requestId }))
    );
    for (const result of attempts)
      expect(result).toStrictEqual({ data: { verifySignInCode: null } });
    await expect(request(CODE, { code, requestId })).resolves.toStrictEqual({
      data: { verifySignInCode: null },
    });
    await expect(
      db.select().from(users).where(eq(users.email, email))
    ).resolves.toHaveLength(0);
    await expect(request(LINK, { token })).resolves.toMatchObject({
      data: { verifyMagicLink: { user: { email } } },
    });
  });

  it("expires both choices together and never accepts a code for an invitation", async () => {
    const { code, email, requestId, token } = await issue();
    await db
      .update(magicLinks)
      .set({ expiresAt: new Date(Date.now() - 1) })
      .where(eq(magicLinks.id, requestId));
    const [invite] = await db
      .insert(magicLinks)
      .values({
        email,
        expiresAt: new Date(Date.now() + 86_400_000),
        token: randomUUID(),
      })
      .returning();
    for (const id of [requestId, invite.id]) {
      await expect(
        request(CODE, { code, requestId: id })
      ).resolves.toStrictEqual({ data: { verifySignInCode: null } });
    }
    await expect(request(LINK, { token })).resolves.toStrictEqual({
      data: { verifyMagicLink: null },
    });
    await expect(request(LINK, { token: invite.token })).resolves.toMatchObject(
      { data: { verifyMagicLink: { user: { email } } } }
    );
  });

  it("serializes simultaneous resends for one normalized address", async () => {
    const email = address();
    const replies = await Promise.all(
      [email, email.toUpperCase(), ` ${email} `].map((value) =>
        request(REQUEST, { email: value, native: true })
      )
    );
    expect(sendMail.mock.calls).toHaveLength(1);
    expect(
      replies.filter(
        (result) => result.errors?.[0].extensions?.code === "REFUSED"
      )
    ).toHaveLength(2);
    expect(
      replies.filter((result) => result.data?.requestEmailSignIn)
    ).toHaveLength(1);
  });

  it("limits repeated resends over the code lifetime", async () => {
    const email = address();
    for (let n = 0; n < 5; n += 1) {
      const { requestId } = await issue(email);
      await db
        .update(magicLinks)
        .set({ createdAt: new Date(Date.now() - (n + 1) * 60_000) })
        .where(eq(magicLinks.id, requestId));
    }
    const result = await request(REQUEST, { email, native: true });
    expect(result.errors?.[0].extensions?.code).toBe("REFUSED");
    expect(sendMail).toHaveBeenCalledTimes(5);
  });

  it("allows retry after delivery fails and sends only to a single mailbox", async () => {
    const email = address();
    const rejected = await request(REQUEST, {
      email: `${email},other@example.test`,
      native: true,
    });
    expect(rejected.errors?.[0].extensions?.code).toBe("REFUSED");
    expect(sendMail).not.toHaveBeenCalled();
    sendMail.mockRejectedValueOnce(new Error("private mail transport details"));
    const result = await request(REQUEST, { email, native: true });
    expect(result.errors?.[0].extensions?.code).toBe("REFUSED");
    expect(JSON.stringify(result)).not.toContain(
      "private mail transport details"
    );
    const { code, requestId } = await issue(email);
    await expect(request(CODE, { code, requestId })).resolves.toMatchObject({
      data: { verifySignInCode: { user: { email } } },
    });
  });
});
