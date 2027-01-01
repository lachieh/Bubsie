ALTER TABLE "timer_push" ADD COLUMN "fcm_app_id" text;--> statement-breakpoint
ALTER TABLE "timer_push" ADD COLUMN "fcm_fid" text;--> statement-breakpoint
ALTER TABLE "timer_push" ALTER COLUMN "auth" DROP NOT NULL;--> statement-breakpoint
ALTER TABLE "timer_push" ALTER COLUMN "public_key" DROP NOT NULL;