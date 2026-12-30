import {
  index,
  integer,
  pgTable,
  text,
  timestamp,
  uuid,
  varchar,
} from "drizzle-orm/pg-core";

export const magicLinks = pgTable(
  "magic_links",
  {
    codeAttempts: integer("code_attempts").notNull().default(0),
    codeHash: varchar("code_hash", { length: 64 }),
    createdAt: timestamp("created_at", { withTimezone: true })
      .notNull()
      .defaultNow(),
    email: text("email").notNull(),
    expiresAt: timestamp("expires_at", { withTimezone: true }).notNull(),
    id: uuid("id").primaryKey().defaultRandom(),
    token: text("token").notNull().unique(),
    usedAt: timestamp("used_at", { withTimezone: true }),
  },
  (table) => [
    index("magic_links_email_created_idx").on(table.email, table.createdAt),
  ]
);
