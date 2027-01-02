import { createTransport } from "nodemailer";

import { config } from "../env";

const transport = createTransport({
  auth:
    config.smtpUser && config.smtpPass
      ? { pass: config.smtpPass, user: config.smtpUser }
      : undefined,
  host: config.smtpHost,
  port: config.smtpPort,
  secure: config.smtpPort === 465,
});

const verificationLink = (token: string, join?: string) => {
  const url = new URL("/auth/verify", config.webUrl);
  url.searchParams.set("token", token);
  if (join) url.searchParams.set("join", join);
  return url.href;
};

export const sendMcpCodeEmail = async (email: string, code: string) => {
  if (!config.mcpOrigin) throw new Error("MCP is disabled");
  await transport.sendMail({
    from: config.smtpFrom,
    subject: "Your Bubsie agent sign-in code",
    text: [
      `Enter this code only on ${config.mcpOrigin} in the window where you started connecting your agent.`,
      code,
      "This code expires in 10 minutes. Never share it in a chat. You’ll choose a child and review permissions before granting access.",
      "If you didn’t start this connection, ignore this email.",
    ].join("\n\n"),
    to: email,
  });
};

export const sendMcpLoginEmail = async (email: string, token: string) => {
  if (!config.mcpOrigin) throw new Error("MCP is disabled");
  const url = new URL("/device/verify", config.mcpOrigin);
  url.hash = token;
  await transport.sendMail({
    from: config.smtpFrom,
    subject: "Review an agent connection to Bubsie",
    text: [
      `Sign in to review access to ${config.webUrl} on ${config.mcpOrigin}.`,
      url.href,
      "This link expires in 10 minutes. Never share it with an agent. Only enter a code from a connection you started. You will choose a child and review permissions before granting access.",
      "If you didn't request this, ignore the email.",
    ].join("\n\n"),
    to: email,
  });
};

export const sendDeletionCode = async (email: string, code: string) => {
  await transport.sendMail({
    from: config.smtpFrom,
    subject: "Confirm account deletion in Bubsie",
    text: [
      "You requested permanent deletion of your Bubsie account.",
      `Your account deletion code is ${code}. It expires in 15 minutes.`,
      "Return to Bubsie to enter this code and confirm deletion. This will permanently remove your entries and measurements, including those shared with other caregivers.",
      "If you didn’t request this, ignore this message. Your account will stay active. Never share this code.",
    ].join("\n\n"),
    to: email,
  });
};

export const sendMagicLinkEmail = async (
  email: string,
  token: string,
  challenge?: { code: string; native: boolean }
): Promise<void> => {
  // Only the app receives the fragment. Proxies and the web server see no token.
  const url = new URL(
    challenge?.native ? "/auth/verify" : "/auth/verify/web",
    config.webUrl
  );
  url.hash = new URLSearchParams({ token }).toString();
  const link = challenge ? url.href : verificationLink(token);
  const action = challenge?.native
    ? "Open Bubsie and sign in"
    : "Sign in to Bubsie";
  const instruction = challenge?.native
    ? "If the link opens in a browser, return to the Bubsie app and enter this sign-in code."
    : "Or enter this sign-in code where you requested it.";
  const expiry = challenge
    ? "Use the link or the code once within 15 minutes."
    : "This link works once and expires in 15 minutes.";
  const warning =
    "If you didn’t request this email, you can ignore it. Never share your sign-in details.";
  await transport.sendMail({
    from: config.smtpFrom,
    html: `
      <div style="max-width:420px;margin:24px auto;padding:24px;font:16px/1.5 system-ui,sans-serif;color:#302f29">
        <h2 style="margin:0 0 24px;font:32px Georgia,serif">Bubsie</h2>
        <a href="${link}" style="display:inline-block;background:#425c41;color:#fff;text-decoration:none;font-weight:600;padding:14px 24px;border-radius:12px">${action}</a>
        ${
          challenge
            ? `<p style="margin:24px 0 8px">${instruction}</p>
        <strong style="font:600 32px monospace;letter-spacing:4px">${challenge.code}</strong>`
            : ""
        }
        <p>${expiry}</p>
        <p style="font-size:14px;color:#615e55">${warning}</p>
      </div>
    `,
    subject: "Sign in to Bubsie",
    text: [
      `${action}: ${link}`,
      ...(challenge ? [instruction, challenge.code] : []),
      expiry,
      warning,
    ].join("\n\n"),
    to: email,
  });
};

export const sendPartnerInviteEmail = async (
  email: string,
  token: string,
  inviteCode: string
): Promise<void> => {
  const link = verificationLink(token, inviteCode);

  await transport.sendMail({
    from: config.smtpFrom,
    html: `
      <h2>You've been invited to Bubsie</h2>
      <p>Your partner is using Bubsie to track feeds, sleep, and diapers. Tap below to join their family:</p>
      <p><a href="${link}">Join Bubsie</a></p>
      <p>This link expires in 24 hours.</p>
    `,
    subject: "Join your partner on Bubsie",
    text: `Your partner invited you to Bubsie! Tap this link to join: ${link}\n\nThis link expires in 24 hours.`,
    to: email,
  });
};
