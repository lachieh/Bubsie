ALTER TABLE "babies" ADD COLUMN "archived_at" timestamp with time zone;--> statement-breakpoint
ALTER TABLE "refresh_sessions" ADD COLUMN "caregiver" boolean DEFAULT false NOT NULL;