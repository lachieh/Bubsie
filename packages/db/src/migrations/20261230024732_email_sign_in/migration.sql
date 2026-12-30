ALTER TABLE "magic_links" ADD COLUMN "code_attempts" integer DEFAULT 0 NOT NULL;--> statement-breakpoint
ALTER TABLE "magic_links" ADD COLUMN "code_hash" varchar(64);--> statement-breakpoint
CREATE INDEX "magic_links_email_created_idx" ON "magic_links" ("email","created_at");