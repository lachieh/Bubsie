import { createCipheriv, randomBytes } from "node:crypto";

// APNs and the optional relay only need routing metadata. Encrypt even the
// event id, category and start time. Names and notes never leave the journal.
export const seal = (
  key: string,
  state: {
    id: string;
    kind: string;
    start: number;
    proof?: string;
    until?: number;
    installation?: string;
  }
) => {
  const nonce = randomBytes(12);
  const cipher = createCipheriv(
    "aes-256-gcm",
    Buffer.from(key, "base64"),
    nonce
  );
  const body = cipher.update(JSON.stringify(state).padEnd(256));
  return Buffer.concat([
    nonce,
    body,
    cipher.final(),
    cipher.getAuthTag(),
  ]).toString("base64");
};
