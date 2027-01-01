import { createHmac, timingSafeEqual } from "node:crypto";

import { z } from "zod";

// A locked iPhone can return the update token for one push-to-start without
// accessing the user's Keychain session. The registration's random topic stays
// between the phone and its API. Replacing or removing it revokes old grants.
const signature = (topic: string, event: string, until: number) =>
  createHmac("sha256", topic)
    .update(`activity-token/${event}/${until}`)
    .digest();

export const grantActivity = (topic: string, event: string) => {
  const until = Math.floor(Date.now() / 1000) + 9 * 3600;
  return { until, proof: signature(topic, event, until).toString("base64url") };
};

export const activityToken = z.string().regex(/^(?:[0-9a-f]{2}){32,256}$/u);
export const handoff = z.strictObject({
  id: z.uuid(),
  proof: z.string().regex(/^[A-Za-z0-9_-]{43}$/u),
  token: activityToken,
  until: z.int().positive(),
  installation: z.uuid(),
});

export const allowsActivity = (topic: string, value: z.infer<typeof handoff>) =>
  value.until > Math.floor(Date.now() / 1000) &&
  timingSafeEqual(
    signature(topic, value.id, value.until),
    Buffer.from(value.proof, "base64url")
  );
