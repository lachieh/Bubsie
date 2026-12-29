CREATE TABLE "baby_archive_periods" (
	"archived_at" timestamp with time zone NOT NULL,
	"baby_id" uuid NOT NULL,
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid(),
	"restored_at" timestamp with time zone NOT NULL
);
--> statement-breakpoint
CREATE INDEX "baby_archive_periods_restore_idx" ON "baby_archive_periods" ("baby_id","restored_at");--> statement-breakpoint
ALTER TABLE "baby_archive_periods" ADD CONSTRAINT "baby_archive_periods_baby_id_babies_id_fkey" FOREIGN KEY ("baby_id") REFERENCES "babies"("id") ON DELETE CASCADE;