import {
  boolean,
  integer,
  jsonb,
  pgTable,
  text,
  timestamp,
  uuid,
} from "drizzle-orm/pg-core";

import { babies } from "./babies";
import { users } from "./users";

export const events = pgTable("events", {
  babyId: uuid("baby_id")
    .notNull()
    .references(() => babies.id),
  createdAt: timestamp("created_at", { withTimezone: true })
    .notNull()
    .defaultNow(),
  endedAt: timestamp("ended_at", { withTimezone: true }),
  id: uuid("id").primaryKey().defaultRandom(),
  loggedById: uuid("logged_by_id")
    .notNull()
    .references(() => users.id),
  metadata: jsonb("metadata").notNull().default({}),
  paused: boolean("paused").notNull().default(false),
  startedAt: timestamp("started_at", { withTimezone: true })
    .notNull()
    .defaultNow(),
  type: text("type").notNull(),
  version: integer("version").notNull().default(1),
});

export const eventTombstones = pgTable("event_tombstones", {
  babyId: uuid("baby_id")
    .notNull()
    .references(() => babies.id, { onDelete: "cascade" }),
  id: uuid("id").primaryKey(),
  version: integer("version").notNull(),
});

export const eventReceipts = pgTable("event_receipts", {
  babyId: uuid("baby_id").references(() => babies.id, { onDelete: "cascade" }),
  command: text("command").notNull(),
  error: text("error"),
  eventId: uuid("event_id").notNull(),
  id: uuid("id").primaryKey(),
  loggedById: uuid("logged_by_id").references(() => users.id, {
    onDelete: "cascade",
  }),
  snapshot: jsonb("snapshot").$type<typeof events.$inferSelect>(),
  userId: uuid("user_id")
    .notNull()
    .references(() => users.id, { onDelete: "cascade" }),
  version: integer("version"),
});
