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
  token: string
): Promise<void> => {
  const link = verificationLink(token);

  await transport.sendMail({
    from: config.smtpFrom,
    html: `
      <h2>Sign in to Bubsie</h2>
      <p>Click the link below to sign in:</p>
      <p><a href="${link}">Sign in to Bubsie</a></p>
      <p>This link expires in 15 minutes.</p>
    `,
    subject: "Sign in to Bubsie",
    text: `Click this link to sign in: ${link}\n\nThis link expires in 15 minutes.`,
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
