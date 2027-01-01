ALTER TABLE "timer_push" ADD COLUMN "apple" jsonb;--> statement-breakpoint
ALTER TABLE "timer_push" ADD COLUMN "apple_changes" uuid[] DEFAULT '{}'::uuid[] NOT NULL;--> statement-breakpoint
ALTER TABLE "timer_push" ADD COLUMN "apple_started" uuid[] DEFAULT '{}'::uuid[] NOT NULL;