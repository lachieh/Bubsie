import { index, pgTable, text, timestamp, uuid } from "drizzle-orm/pg-core";

import { households } from "./households";
import { users } from "./users";

// One replaceable wake-up per phone. A later change supersedes an unsent one.
export const timerPush = pgTable(
  "timer_push",
  {
    auth: text("auth").notNull(),
    expiresAt: timestamp("expires_at", { withTimezone: true }).notNull(),
    householdId: uuid("household_id")
      .notNull()
      .references(() => households.id, { onDelete: "cascade" }),
    id: uuid("id").primaryKey().defaultRandom(),
    pending: uuid("pending"),
    publicKey: text("public_key").notNull(),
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
