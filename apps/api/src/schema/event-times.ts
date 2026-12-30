import { events } from "@bubsie/db/schema";
import { and, eq, inArray, or, sql } from "drizzle-orm";

const INSTANT_EVENT_TYPES = new Set(["diaper", "note"]);

// Older solid feeds can have a null end, but are still a single moment.
export const durationEvent = or(
  inArray(events.type, ["pump", "sleep"]),
  and(
    eq(events.type, "feed"),
    sql`${events.metadata}->>'method' is distinct from 'solid'`
  )
);

export const isInstantEventType = (type: string): boolean =>
  INSTANT_EVENT_TYPES.has(type);

export const isTimer = (type: string, metadata: unknown) =>
  !isInstantEventType(type) &&
  !(
    type === "feed" &&
    metadata &&
    typeof metadata === "object" &&
    "method" in metadata &&
    metadata.method === "solid"
  );

export function normalizeEventEndTime(
  type: string,
  startedAt: Date,
  endedAt: Date | null
): Date | null {
  if (isInstantEventType(type)) return startedAt;
  return endedAt;
}
