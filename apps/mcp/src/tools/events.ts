import { z } from "zod";

import { defineTool } from "./tool.js";

const eventFields =
  "id version babyId type startedAt endedAt metadata loggedById";
const eventType = z.enum(["feed", "sleep", "diaper", "note", "pump"]);
const babyId = z.uuid().describe("Child ID returned by list_babies");
const filter = { babyId, type: eventType.optional() };
const instant = z.iso.datetime({ offset: true });
const operationId = z
  .uuid()
  .describe(
    "New UUID for this action. Reuse it and the same fields on retries."
  );
const text = z.string().trim().min(1).max(4000);
const metadata = {
  amountMl: z.int().positive().optional().describe("Whole milliliters"),
  color: z.enum(["yellow", "green", "brown", "black", "red"]).optional(),
  foodDesc: text.optional(),
  location: z.enum(["crib", "bassinet", "held", "carrier", "other"]).optional(),
  method: z.enum(["breast", "bottle", "formula", "solid"]).optional(),
  notes: text.optional(),
  quality: z.enum(["good", "restless", "poor"]).optional(),
  side: z.enum(["left", "right", "both"]).optional(),
  soiled: z.boolean().optional(),
  text: text.optional(),
  wet: z.boolean().optional(),
};

const metaArgs = `$feedMeta: FeedMetadataInput, $diaperMeta: DiaperMetadataInput,
  $noteMeta: NoteMetadataInput, $sleepMeta: SleepMetadataInput, $pumpMeta: PumpMetadataInput`;
const metaFields = `feedMeta: $feedMeta, diaperMeta: $diaperMeta, noteMeta: $noteMeta,
  sleepMeta: $sleepMeta, pumpMeta: $pumpMeta`;

export const readEvents = [
  defineTool(
    "get_recent_events",
    "Read recent care entries, newest first. Use get_active_timers for running timers outside this page.",
    z.strictObject({ ...filter, limit: z.int().min(1).max(100).default(20) }),
    "mcp",
    "recentEvents",
    async (args, { request }) => {
      const data = await request<{ recentEvents: unknown[] }>(
        `
        query RecentEvents($babyId: String!, $type: String, $limit: Int) {
          recentEvents(babyId: $babyId, type: $type, limit: $limit) { ${eventFields} }
        }`,
        args
      );
      return data.recentEvents;
    }
  ),
  defineTool(
    "get_last_event",
    "Read the last entry, optionally for one type of care.",
    z.strictObject(filter),
    "mcp",
    "lastEvent",
    async (args, { request }) => {
      const data = await request<{ lastEvent: unknown }>(
        `
        query LastEvent($babyId: String!, $type: String) {
          lastEvent(babyId: $babyId, type: $type) { ${eventFields} }
        }`,
        args
      );
      return data.lastEvent;
    }
  ),
  defineTool(
    "get_active_timers",
    "Read all running sleep, feed and pump timers for this child.",
    z.strictObject({ babyId }),
    "mcp",
    "recentEvents",
    async (args, { request }) => {
      // An empty recent page leaves just the API's durationEvent selection.
      const data = await request<{ recentEvents: unknown[] }>(
        `
        query Timers($babyId: String!) {
          recentEvents(babyId: $babyId, limit: 0, includeRunning: true) { ${eventFields} }
        }`,
        args
      );
      return data.recentEvents;
    }
  ),
];

const times = { startedAt: instant.optional(), endedAt: instant.optional() };
const logInput = z.strictObject({
  ...metadata,
  ...times,
  babyId,
  operationId,
  type: eventType,
  startTimer: z
    .boolean()
    .optional()
    .describe("Set true only to start a running sleep, feed or pump timer."),
});
type Entry = z.infer<typeof logInput>;

const permittedFields = {
  diaper: ["wet", "soiled", "color", "notes"],
  feed: ["method", "side", "amountMl", "foodDesc", "notes"],
  note: ["text"],
  pump: ["side", "amountMl", "notes"],
  sleep: ["location", "quality", "notes"],
};

const eventMetadata = (
  type: Entry["type"],
  values: Record<string, unknown>
) => {
  if (Object.keys(values).some((key) => !permittedFields[type].includes(key)))
    throw new Error("Provide only the fields for this type of entry.");
  if (type === "feed" && !values.method)
    throw new Error("Specify the feeding method.");
  if (type === "note" && !values.text) throw new Error("Enter the note text.");
  if (type === "pump" && !values.side)
    throw new Error("Specify the pump side.");
  if (type === "diaper") {
    if (!values.wet && !values.soiled)
      throw new Error("Specify wet, soiled or both.");
    return { wet: false, soiled: false, ...values };
  }
  return values;
};

const endTime = (entry: Omit<Entry, "operationId">, remote: boolean) => {
  const { type, startedAt, endedAt, startTimer, method } = entry;
  if (endedAt && (!startedAt || Date.parse(endedAt) < Date.parse(startedAt)))
    throw new Error("Supply a start time at or before the end time.");
  const single = type === "diaper" || type === "note" || method === "solid";
  if (startTimer && (endedAt || single))
    throw new Error("This entry cannot start a timer.");
  if (single && endedAt && endedAt !== startedAt)
    throw new Error("A single event cannot have a duration.");
  if (!remote || endedAt || startTimer) return endedAt;
  if (single && type !== "feed") return startedAt;
  if (method && method !== "breast") {
    if (!startedAt) throw new Error("Specify the feeding time.");
    return startedAt;
  }
  throw new Error(
    "Supply both timestamps or explicitly set startTimer to true."
  );
};

export const logEvent = (remote: boolean) =>
  defineTool(
    "log_event",
    "Log one confirmed entry. Use method for feeds, side for pumps, wet or soiled for diapers and text for notes. Supply ISO timestamps with a zone. Use a fresh operationId per entry and keep it on retries. Timers need explicit startTimer or both timestamps.",
    remote
      ? logInput
      : logInput.extend({ operationId: operationId.optional() }),
    "mcp:write",
    "logEvent",
    async (args, { request }) => {
      const {
        babyId: child,
        startedAt,
        endedAt,
        startTimer,
        type,
        operationId: operation,
        ...values
      } = args;
      const data = await request<{ logEvent: unknown }>(
        `
      mutation LogEvent($babyId: String!, $type: EventType!, $operationId: ID,
        $startedAt: String, $endedAt: String, ${metaArgs}) {
        logEvent(babyId: $babyId, type: $type, operationId: $operationId,
          startedAt: $startedAt, endedAt: $endedAt, ${metaFields}) { ${eventFields} }
      }`,
        {
          babyId: child,
          startedAt,
          endedAt: endTime({ ...args, endedAt, startTimer }, remote),
          operationId: operation,
          type,
          [`${type}Meta`]: eventMetadata(type, values),
        }
      );
      return data.logEvent;
    }
  );

const edit = {
  id: z.uuid(),
  expectedVersion: z.int().positive().optional(),
  operationId: operationId.optional(),
};

export const editEvents = [
  defineTool(
    "update_event",
    "Edit an event. Include its current version as expectedVersion. Metadata replaces the whole previous value.",
    z.strictObject({
      ...edit,
      ...metadata,
      ...times,
      type: eventType.optional(),
    }),
    "mcp:write",
    "updateEvent",
    async (args, { request }) => {
      const {
        id,
        expectedVersion,
        operationId: operation,
        startedAt,
        endedAt,
        type,
        ...values
      } = args;
      if (!type && Object.keys(values).length)
        throw new Error("Specify the event type to edit metadata.");
      const result = await request<{ updateEvent: unknown }>(
        `
        mutation Update($id: String!, $operationId: ID, $expectedVersion: Int,
          $startedAt: String, $endedAt: String, ${metaArgs}) {
          updateEvent(id: $id, operationId: $operationId, expectedVersion: $expectedVersion,
            startedAt: $startedAt, endedAt: $endedAt, ${metaFields}) { ${eventFields} }
        }`,
        {
          id,
          expectedVersion,
          operationId: operation,
          startedAt,
          endedAt,
          ...(type && Object.keys(values).length
            ? { [`${type}Meta`]: eventMetadata(type, values) }
            : {}),
        }
      );
      return result.updateEvent;
    }
  ),
  defineTool(
    "delete_event",
    "Delete an event by ID. Include its current version as expectedVersion.",
    z.strictObject(edit),
    "mcp:write",
    "deleteEvent",
    async (args, { request }) => {
      const data = await request<{ deleteEvent: boolean }>(
        `
        mutation Delete($id: String!, $operationId: ID, $expectedVersion: Int) {
          deleteEvent(id: $id, operationId: $operationId, expectedVersion: $expectedVersion)
        }`,
        args
      );
      return { success: data.deleteEvent };
    }
  ),
];
