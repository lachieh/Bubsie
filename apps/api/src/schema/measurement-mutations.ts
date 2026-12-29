import { measurements } from "@bubsie/db";
import { desc, eq } from "drizzle-orm";

import { builder } from "./builder";
import { refuse } from "./errors";
import { requireHousehold, requireBabyAccess } from "./household-access";
import { MeasurementType } from "./measurement-types";

// --- Queries ---

builder.queryField("measurements", (t) =>
  t.field({
    args: {
      babyId: t.arg.string({ required: true }),
      limit: t.arg.int({ required: false }),
    },
    resolve: (_root, args, ctx) =>
      ctx.db.transaction(async (tx) => {
        const { householdId } = await requireHousehold(ctx, tx);
        await requireBabyAccess(tx, args.babyId, householdId);

        return tx
          .select()
          .from(measurements)
          .where(eq(measurements.babyId, args.babyId))
          .orderBy(desc(measurements.measuredAt))
          .limit(args.limit ?? 50);
      }),
    type: [MeasurementType],
  })
);

// --- Mutations ---

builder.mutationField("addMeasurement", (t) =>
  t.field({
    args: {
      babyId: t.arg.string({ required: true }),
      headMm: t.arg.int({ required: false }),
      lengthMm: t.arg.int({ required: false }),
      measuredAt: t.arg.string({ required: false }),
      notes: t.arg.string({ required: false }),
      weightG: t.arg.int({ required: false }),
    },
    resolve: (_root, args, ctx) =>
      ctx.db.transaction(async (tx) => {
        const { householdId, userId } = await requireHousehold(ctx, tx);
        await requireBabyAccess(tx, args.babyId, householdId);

        const [measurement] = await tx
          .insert(measurements)
          .values({
            babyId: args.babyId,
            headMm: args.headMm ?? null,
            lengthMm: args.lengthMm ?? null,
            loggedById: userId,
            measuredAt: args.measuredAt
              ? new Date(args.measuredAt)
              : new Date(),
            notes: args.notes ?? null,
            weightG: args.weightG ?? null,
          })
          .returning();

        return measurement;
      }),
    type: MeasurementType,
  })
);

builder.mutationField("updateMeasurement", (t) =>
  t.field({
    args: {
      headMm: t.arg.int({ required: false }),
      id: t.arg.string({ required: true }),
      lengthMm: t.arg.int({ required: false }),
      measuredAt: t.arg.string({ required: false }),
      notes: t.arg.string({ required: false }),
      weightG: t.arg.int({ required: false }),
    },
    resolve: (_root, args, ctx) =>
      ctx.db.transaction(async (tx) => {
        const { householdId } = await requireHousehold(ctx, tx);

        const [existing] = await tx
          .select()
          .from(measurements)
          .where(eq(measurements.id, args.id))
          .limit(1);
        if (!existing) throw refuse("Measurement not found");
        await requireBabyAccess(tx, existing.babyId, householdId);

        const updates: Record<string, unknown> = {};
        if (args.weightG !== undefined) updates.weightG = args.weightG;
        if (args.lengthMm !== undefined) updates.lengthMm = args.lengthMm;
        if (args.headMm !== undefined) updates.headMm = args.headMm;
        if (args.notes !== undefined) updates.notes = args.notes;
        if (args.measuredAt) updates.measuredAt = new Date(args.measuredAt);

        if (Object.keys(updates).length === 0) return existing;

        const [updated] = await tx
          .update(measurements)
          .set(updates)
          .where(eq(measurements.id, args.id))
          .returning();

        return updated;
      }),
    type: MeasurementType,
  })
);

builder.mutationField("deleteMeasurement", (t) =>
  t.field({
    args: {
      id: t.arg.string({ required: true }),
    },
    resolve: (_root, args, ctx) =>
      ctx.db.transaction(async (tx) => {
        const { householdId } = await requireHousehold(ctx, tx);

        const [existing] = await tx
          .select()
          .from(measurements)
          .where(eq(measurements.id, args.id))
          .limit(1);
        if (!existing) throw refuse("Measurement not found");
        await requireBabyAccess(tx, existing.babyId, householdId);

        await tx.delete(measurements).where(eq(measurements.id, args.id));
        return true;
      }),
    type: "Boolean",
  })
);
