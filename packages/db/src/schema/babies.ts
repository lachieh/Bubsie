import {
  date,
  index,
  integer,
  pgTable,
  text,
  timestamp,
  uuid,
} from "drizzle-orm/pg-core";

import { households } from "./households";

export const babies = pgTable("babies", {
  archivedAt: timestamp("archived_at", { withTimezone: true }),
  birthDate: date("birth_date").notNull(),
  birthWeightG: integer("birth_weight_g"),
  createdAt: timestamp("created_at", { withTimezone: true })
    .notNull()
    .defaultNow(),
  gender: text("gender"),
  householdId: uuid("household_id")
    .notNull()
    .references(() => households.id),
  id: uuid("id").primaryKey().defaultRandom(),
  name: text("name").notNull(),
});

export const babyArchivePeriods = pgTable(
  "baby_archive_periods",
  {
    archivedAt: timestamp("archived_at", { withTimezone: true }).notNull(),
    babyId: uuid("baby_id")
      .notNull()
      .references(() => babies.id, { onDelete: "cascade" }),
    id: uuid("id").primaryKey().defaultRandom(),
    restoredAt: timestamp("restored_at", { withTimezone: true }).notNull(),
  },
  (period) => [
    index("baby_archive_periods_restore_idx").on(
      period.babyId,
      period.restoredAt
    ),
  ]
);
