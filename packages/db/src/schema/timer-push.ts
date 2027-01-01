import {
  index,
  jsonb,
  pgTable,
  text,
  timestamp,
  uuid,
} from "drizzle-orm/pg-core";

import { households } from "./households";
import { users } from "./users";

// One replaceable wake-up per phone. A later change supersedes an unsent one.
export const timerPush = pgTable(
  "timer_push",
  {
    apple: jsonb("apple").$type<{
      key: string;
      kinds: string[];
      mode: "direct" | "relay";
      startToken: string;
      tokens: { id: string; token: string }[];
    }>(),
    appleChanges: uuid("apple_changes").array().notNull().default([]),
    appleStarted: uuid("apple_started").array().notNull().default([]),
    auth: text("auth"),
    expiresAt: timestamp("expires_at", { withTimezone: true }).notNull(),
    fcmAppId: text("fcm_app_id"),
    fcmFid: text("fcm_fid"),
    householdId: uuid("household_id")
      .notNull()
      .references(() => households.id, { onDelete: "cascade" }),
    id: uuid("id").primaryKey().defaultRandom(),
    pending: uuid("pending"),
    publicKey: text("public_key"),
    sendAt: timestamp("send_at", { withTimezone: true }),
    topic: text("topic").notNull().unique(),
    userId: uuid("user_id")
      .notNull()
      .references(() => users.id, { onDelete: "cascade" }),
  },
  (table) => [
    index("timer_push_household").on(table.householdId),
    index("timer_push_due").on(table.sendAt),
  ]
);
